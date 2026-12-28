//! Loopback-only inference. No proxy, redirects, credentials or fallback to a cloud model.
use super::*;
use ledger::Spent;

fn endpoint(p: Provider, setup: &Setup) -> Result<String> {
    setup.validate(p)?;
    let port = setup.port.or(p.port()).context("Choose a local server")?;
    Ok(format!("http://127.0.0.1:{port}"))
}
fn client(seconds: u64) -> ureq::Agent {
    ureq::Agent::config_builder()
        .proxy(None)
        .max_redirects(0)
        .timeout_connect(Some(Duration::from_secs(3)))
        .timeout_global(Some(Duration::from_secs(seconds)))
        .build()
        .into()
}

pub(super) fn connect(p: Provider, setup: &Setup, shared: &Shared) -> Result<Connected> {
    lock(&shared.progress).stage("Looking for local models");
    let base = endpoint(p, setup)?;
    let path = if p == Provider::Ollama {
        "/api/tags"
    } else {
        "/v1/models"
    };
    let mut response = client(10)
        .get(format!("{base}{path}"))
        .call()
        .with_context(|| {
            format!(
                "Cannot reach {} at {base}. Check the server and port.",
                p.title()
            )
        })?;
    ensure!(
        response.status().is_success(),
        "The local server refused model discovery."
    );
    let bytes = response
        .body_mut()
        .with_config()
        .limit(4_194_304)
        .read_to_vec()?;
    let catalog: Value = serde_json::from_slice(&bytes).context("Expected a local model list")?;
    let (key, field) = if p == Provider::Ollama {
        ("models", "name")
    } else {
        ("data", "id")
    };
    let mut models: Vec<_> = catalog[key]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|m| m["remote_host"].is_null() && m["remote_model"].is_null())
        .filter_map(|m| m[field].as_str())
        .filter(|id| {
            !id.is_empty()
                && id.len() <= 256
                && !id.contains(char::is_control)
                && !id.ends_with(":cloud")
                && !id.ends_with("-cloud")
        })
        .map(|id| (id.to_string(), false))
        .collect();
    models.sort();
    models.dedup();
    let model = models
        .first()
        .context("No local models found. Install or load a model and reconnect.")?
        .0
        .clone();
    Ok(Connected {
        model,
        models,
        setup: setup.clone(),
        ..Default::default()
    })
}

pub(super) fn send(
    p: Provider,
    shared: Arc<Shared>,
    r: Request,
    selected: &Connected,
    mut options: Options,
) -> Result<Output> {
    use crate::producer::attachments::Kind;
    ensure!(
        !r.audio
            && !r
                .attachments
                .iter()
                .any(|f| matches!(f.kind, Kind::Image(_))),
        "Local models receive text and audio measurements. Remove the mix or image first."
    );
    let model = &selected.model;
    let available = connect(p, &selected.setup, &shared)?;
    ensure!(
        available.models.iter().any(|(id, _)| id == model),
        "This model is no longer available. Refresh local models before sending."
    );
    let url = format!("{}/v1/chat/completions", endpoint(p, &selected.setup)?);
    let cancel = || shared.cancel.load(SeqCst);
    let stage = |s| lock(&shared.progress).stage(s);
    stage("Preparing your project");
    options.listen = false;
    options.web = false;
    options.online = false;
    options.board = shared.board.clone();
    options.log = shared.log.clone();
    options.draft = shared.draft.clone();
    let mut prompt = r.prepare(None)?;
    prompt.configure(&options, false);
    if !r.attachments.is_empty() {
        prompt.data["attachments"] = Value::Array(
            r.attachments
                .iter()
                .enumerate()
                .map(|(i, f)| f.describe(i, false))
                .collect(),
        );
    }
    prompt.check()?;
    let mut draft = prompt.workspace(&r, options, false, &cancel, &stage);
    let tools:Vec<_>=crate::producer::tools().as_array().unwrap().iter().map(|t|json!({
        "type":"function","function":{"name":t["name"],"description":t["description"],"parameters":t["inputSchema"]}
    })).collect();
    let mut instructions = crate::producer::INSTRUCTIONS.to_string();
    if selected.setup.text_only {
        instructions.push_str("\nNo tools are available. Return exactly one JSON object with a message string, an edits array and an actions array. Use empty arrays for an answer without changes.");
    }
    let mut messages = vec![
        json!({"role":"system","content":instructions}),
        json!({"role":"user","content":prompt.data.to_string()}),
    ];
    let started = Instant::now();
    let mut spent = Spent::default();
    let http = client(480);
    let result = (|| {
        for _ in 0..32 {
            ensure!(!cancel(), "Cancelled");
            let mut request = json!({"model":model,"messages":messages,"stream":true,"stream_options":{"include_usage":true}});
            if !selected.setup.text_only {
                request["tools"] = json!(tools);
            }
            let bytes = serde_json::to_vec(&request)?;
            ensure!(
                bytes.len() <= 4_194_304,
                "Local session is too large. Try a smaller request."
            );
            stage("Sending request");
            shared.submitted.store(true, SeqCst);
            lock(&shared.progress).sent();
            let mut response=http.post(&url).header("Content-Type","application/json").send(&bytes)
            .context("Local model request failed. Check the context size or try text-only mode in Providers.")?;
            ensure!(
                response.status().is_success(),
                "Local model refused the request."
            );
            let reply = read(response.body_mut().as_reader(), &shared, &mut spent)?;
            ensure!(!cancel(), "Cancelled");
            let text = reply["content"].as_str().unwrap_or_default();
            let Some(calls) = reply["tool_calls"].as_array().filter(|v| !v.is_empty()) else {
                let proposal = draft.finish(text)?;
                return Ok(Output::Reply(proposal));
            };
            ensure!(
                !selected.setup.text_only && calls.len() <= 32,
                "Unexpected local tool request"
            );
            shared.log.text(text);
            messages.push(reply.clone());
            for call in calls {
                ensure!(!cancel(), "Cancelled");
                let name = call["function"]["name"]
                    .as_str()
                    .context("Missing tool name")?;
                let args = &call["function"]["arguments"];
                let args = match args.as_str() {
                    Some(s) => serde_json::from_str(s)?,
                    None => args.clone(),
                };
                let answer = draft.call(name, &args);
                messages
                    .push(json!({"role":"tool","tool_call_id":call["id"],"content":answer.text}));
            }
        }
        bail!("Local model exceeded 32 steps. Try a smaller request.")
    })();
    if result.is_ok() || spent.tokens() > 0 {
        spent.turns = 1;
        spent.seconds = started.elapsed().as_secs();
        ledger::note(p, model, spent);
    }
    result
}

/// Accumulate streamed OpenAI-compatible deltas, including fragmented tool arguments.
fn read(from: impl Read, shared: &Shared, spent: &mut Spent) -> Result<Value> {
    let mut text = String::new();
    let mut calls = Vec::new();
    let mut progress = progress::Stream::default();
    let mut complete = false;
    let mut latest = Spent::default();
    let mut reader = BufReader::new(from.take(8_388_608));
    let mut line = String::new();
    loop {
        ensure!(!shared.cancel.load(SeqCst), "Cancelled");
        line.clear();
        if reader.read_line(&mut line)? == 0 {
            break;
        }
        let row = line.trim();
        if row.is_empty() || row.starts_with(':') || row.starts_with("event:") {
            continue;
        }
        let data = row.strip_prefix("data:").unwrap_or(row).trim();
        if data == "[DONE]" {
            complete = true;
            break;
        }
        let v: Value = serde_json::from_str(data).context("Invalid local model response")?;
        ensure!(
            v["error"].is_null(),
            "The local server could not complete this request."
        );
        let usage = &v["usage"];
        if usage.is_object() {
            latest = Spent {
                input: usage["prompt_tokens"].as_u64().unwrap_or_default(),
                output: usage["completion_tokens"].as_u64().unwrap_or_default(),
                cached: usage["prompt_tokens_details"]["cached_tokens"]
                    .as_u64()
                    .unwrap_or_default(),
                ..Default::default()
            };
        }
        let c = &v["choices"][0];
        if let Some(reason) = c["finish_reason"].as_str() {
            ensure!(
                matches!(reason, "stop" | "tool_calls"),
                "Local generation stopped early. Check the model’s context window."
            );
            complete = true;
        }
        let delta = if c["message"].is_object() {
            complete = true;
            &c["message"]
        } else {
            &c["delta"]
        };
        if let Some(chunk) = delta["content"].as_str() {
            text.push_str(chunk);
            ensure!(text.len() <= 524288, "Cue response exceeded 512 KiB");
            let update = json!({"update":{"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":chunk}}});
            if let Some(event) = progress.update("session/update", &update) {
                lock(&shared.progress).event(event);
            }
        } else {
            lock(&shared.progress).event(progress::Event::Reply);
        }
        for (i, part) in delta["tool_calls"]
            .as_array()
            .into_iter()
            .flatten()
            .enumerate()
        {
            let index = part["index"].as_u64().unwrap_or(i as u64);
            ensure!(index < 32, "Too many tool calls");
            let index = index as usize;
            calls.resize_with(
                calls.len().max(index + 1),
                || json!({"type":"function","function":{}}),
            );
            let call = &mut calls[index];
            if part["id"].is_string() {
                call["id"] = part["id"].clone();
            }
            let f = &part["function"];
            if f["name"].is_string() {
                call["function"]["name"] = f["name"].clone();
            }
            if let Some(args) = f["arguments"].as_str() {
                let current = &mut call["function"]["arguments"];
                if current.is_null() {
                    *current = json!("");
                }
                let Value::String(buffer) = current else {
                    bail!("Invalid tool arguments")
                };
                buffer.push_str(args);
            } else if f["arguments"].is_object() {
                call["function"]["arguments"] = json!(f["arguments"].to_string());
            }
        }
    }
    spent.add(latest);
    ensure!(complete, "The local reply was interrupted.");
    let mut reply = json!({"role":"assistant","content":text});
    if !calls.is_empty() {
        for (i, call) in calls.iter_mut().enumerate() {
            if call["id"].is_null() {
                call["id"] = json!(format!("call_{i}"));
            }
        }
        reply["tool_calls"] = Value::Array(calls);
    }
    Ok(reply)
}

#[test]
fn repeated_usage_counts_once_per_completion_and_interrupted_streams_fail() -> Result<()> {
    let shared = Shared::default();
    let mut spent = Spent::default();
    let usage = json!({"usage":{"prompt_tokens":80,"completion_tokens":5,"prompt_tokens_details":{"cached_tokens":50}}});
    let event = json!({"choices":[{"delta":{"content":"OK"}}]});
    let bytes = format!("data: {event}\n\ndata: {usage}\n\ndata: {usage}\n\ndata: [DONE]\n\n");
    for _ in 0..2 {
        assert_eq!(
            read(bytes.as_bytes(), &shared, &mut spent)?["content"],
            "OK"
        );
    }
    assert_eq!((spent.input, spent.cached, spent.output), (160, 100, 10));
    assert!(read(event.to_string().as_bytes(), &shared, &mut spent).is_err());
    Ok(())
}
