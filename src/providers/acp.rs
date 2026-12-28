//! Shared Agent Client Protocol transport, model selection and prompt delivery.
use super::*;
use base64::{Engine, engine::general_purpose::STANDARD};

pub(super) fn initialize(rpc: &mut Rpc) -> Result<Value> {
    rpc.call(
        "initialize",
        json!({"protocolVersion":1,"clientInfo":client(),"clientCapabilities":{"fs":{"readTextFile":false,"writeTextFile":false},"terminal":false}}),
    )
}
/// Starts a session. The result also says whether its models can hear.
pub(super) fn start(rpc: &mut Rpc, init: &Value, mut params: Value) -> Result<(String, Value)> {
    rpc.stage("Opening session");
    params["cwd"] = json!(rpc.dir.path());
    let mut session = rpc.call("session/new", params)?;
    let id = session["sessionId"]
        .as_str()
        .context("Missing provider session ID")?
        .to_owned();
    session["hears"] = json!(init["agentCapabilities"]["promptCapabilities"]["audio"] == true);
    session["images"] = json!(init["agentCapabilities"]["promptCapabilities"]["image"] == true);
    Ok((id, session))
}
/// The select option for one category, such as `model` or `thought_level`.
pub(super) fn option<'a>(session: &'a Value, category: &str) -> Option<&'a Value> {
    session["configOptions"].as_array()?.iter().find(|o| {
        o["type"] == "select"
            && o["id"].is_string()
            && (o["category"] == category || o["id"] == category)
    })
}
/// Values of a select option, whose choices may be listed flat or in groups.
pub(super) fn values(option: &Value) -> Vec<String> {
    let mut found: Vec<String> = vec![];
    for entry in option["options"].as_array().into_iter().flatten() {
        let group = entry["options"].as_array().map(Vec::as_slice);
        for choice in group.unwrap_or(std::slice::from_ref(entry)) {
            if let Some(v) = choice["value"].as_str()
                && !v.is_empty()
                && !found.iter().any(|x| x == v)
            {
                found.push(v.into());
            }
        }
    }
    found
}
pub(super) fn current_model(session: &Value) -> &str {
    option(session, "model")
        .map_or(&session["models"]["currentModelId"], |o| &o["currentValue"])
        .as_str()
        .unwrap_or_default()
}
pub(super) fn efforts(session: &Value) -> Vec<String> {
    option(session, "thought_level")
        .map(values)
        .unwrap_or_default()
}
/// Changes one advertised option of this session and requires the client to confirm it.
pub(super) fn choose(
    rpc: &mut Rpc,
    session: &mut Value,
    id: &str,
    category: &str,
    value: &str,
) -> Result<()> {
    let config = option(session, category)
        .filter(|o| values(o).iter().any(|v| v == value))
        .map(|o| o["id"].clone())
        .context("Selection is no longer offered")?;
    let reply = rpc.call(
        "session/set_config_option",
        json!({"sessionId":id,"configId":config,"value":value}),
    )?;
    session["configOptions"] = reply["configOptions"].clone();
    ensure!(
        option(session, category).is_some_and(|o| o["currentValue"] == value),
        "The client did not confirm the selection"
    );
    Ok(())
}
pub(super) fn apply_effort(
    rpc: &mut Rpc,
    catalog: &mut Value,
    id: &str,
    model: &str,
    effort: &str,
    model_changed: &'static str,
) -> Result<()> {
    choose(rpc, catalog, id, "thought_level", effort)
        .context("Selected reasoning effort is unavailable. Reconnect to refresh the list.")?;
    ensure!(current_model(catalog) == model, "{model_changed}");
    Ok(())
}
pub(super) fn prompt(
    s: &mut Session,
    r: Request,
    mut options: Options,
    hears: bool,
) -> Result<Output> {
    options.web = false;
    let first = s.is_new();
    let (message, audio) = s.message(&r, &options, hears)?;
    let mut text = format!("Musician and session data (JSON)\n{}", message.data);
    if first {
        text = format!("{}\n\n{text}", *crate::producer::INSTRUCTIONS);
    }
    if s.provider().external() {
        text = format!(
            "Use only the vibe MCP tools. If they are unavailable, return a JSON object with message, edits and actions instead of calling any other tools.\n{text}"
        );
    }
    let mut prompt = vec![json!({"type":"text","text":text})];
    if let Some(wav) = audio {
        prompt.push(audio_part(&wav));
    }
    for f in &r.attachments {
        use crate::producer::attachments::Kind;
        match f.kind {
            Kind::Image(mime) => {
                ensure!(
                    s.catalog["images"] == true,
                    "This client cannot accept images. Remove the image or switch providers."
                );
                prompt
                    .push(json!({"type":"image","mimeType":mime,"data":STANDARD.encode(&f.bytes)}));
            }
            Kind::Audio(_) if hears => prompt.push(audio_part(&f.bytes)),
            _ => {}
        }
    }
    let id = s.id.clone();
    let sounds = s.sounds.clone().unwrap_or_default();
    lock(&sounds).clear();
    s.run(&r, &message, hears, options, move |rpc| {
        // ACP allows only one active prompt. Wait for its terminal response before
        // continuing on the same session, without resending media or restarting tools.
        let mut batch = lock(&rpc.shared.steering).acp_batch(&id, true);
        loop {
            if !batch.is_empty() {
                let text = format!("Apply these musician updates in order to the current request. Keep the existing draft and inspect it before repeating any edits.\n{}", Value::Array(batch));
                prompt.push(json!({"type":"text","text":text}));
            }
            let result = rpc.call("session/prompt", json!({"sessionId":id,"prompt":prompt}))?;
            let mut steering = lock(&rpc.shared.steering);
            ensure!(
                result["stopReason"] == "end_turn" ||
                    (result["stopReason"] == "cancelled" && steering.cancelling()),
                "The provider stopped before completing the turn"
            );
            let heard = std::mem::take(&mut *lock(&sounds));
            batch = steering.acp_batch(&id, !heard.is_empty());
            if batch.is_empty() && heard.is_empty() {
                return Ok(());
            }
            prompt.clear();
            if !heard.is_empty() {
                let text = "Here is what you asked to hear, in order. Continue with the musician's request.";
                prompt.push(json!({"type":"text","text":text}));
                prompt.extend(heard.iter().map(audio_part));
            }
            rpc.answer.clear();
            rpc.stream = Default::default();
        }
    })
}
fn audio_part(wav: impl AsRef<[u8]>) -> Value {
    json!({"type":"audio","mimeType":"audio/wav","data":STANDARD.encode(wav)})
}
