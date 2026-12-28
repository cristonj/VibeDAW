//! ACP clients that manage their own accounts. Discovery never sends a prompt.
use super::*;

pub(super) fn configure(cmd: &mut Command, dir: &Path, provider: Provider) -> Result<()> {
    match provider {
        Provider::OpenCode => {
            // V2 uses ordered permissions. Require this agent again at send time, so an
            // incompatible client or an override cannot silently select the coding agent.
            let config = json!({
                "share":"disabled", "default_agent":"cue",
                "agents":{"cue":{
                    "mode":"primary", "description":"Cue for Vibe",
                    "permissions":[
                        {"action":"*","resource":"*","effect":"deny"},
                        {"action":"vibe_*","resource":"*","effect":"allow"}
                    ]
                }}
            });
            fs::write(dir.join("opencode.json"), serde_json::to_vec(&config)?)?;
            cmd.arg("acp");
        }
        Provider::Grok => {
            // Only Grok's MCP discovery and dispatch tools. No shell, file or web tools.
            let profile = dir.join("cue.md");
            fs::write(
                &profile,
                "---\nname: cue\ndescription: Cue for Vibe\ntools: search_tool, use_tool\nmcpInheritance:\n  named: [vibe]\n---\nUse only Vibe's music tools.",
            )?;
            cmd.args(["agent", "--no-leader", "--agent-profile"])
                .arg(profile)
                .arg("stdio")
                .env("GROK_DISABLE_API_KEY_AUTH", "1")
                .env("GROK_DISABLE_AUTOUPDATER", "1")
                .env("GROK_MANAGED_MCPS_ENABLED", "false");
            for source in ["CLAUDE", "CURSOR", "CODEX"] {
                for kind in ["MCPS", "HOOKS", "SKILLS", "RULES", "AGENTS", "SESSIONS"] {
                    cmd.env(format!("GROK_{source}_{kind}_ENABLED"), "false");
                }
            }
        }
        Provider::Muse => {
            // Trust only the disposable directory we created, to start the stdio relay.
            cmd.args([
                "acp",
                "--provider",
                "meta",
                "--preset",
                "empty",
                "--no-session-log",
                "--contributor-mode",
                "off",
                "--disable-shell",
                "--disable-write",
                "--disable-request-user-input",
                "--trust-workspace",
                "-c",
                "tools.web_search.mode=\"off\"",
                "-c",
                "tools.web_fetch.enabled=false",
            ]);
        }
        _ => {
            let preset = provider.preset().context("Choose an ACP client")?;
            cmd.args(preset.args);
        }
    }
    Ok(())
}

fn check_mode(provider: Provider, session: &Value) -> Result<()> {
    if provider == Provider::OpenCode {
        ensure!(
            acp::option(session, "mode").is_some_and(|m| m["currentValue"] == "cue"),
            "OpenCode did not load Cue’s restricted agent. Choose the latest OpenCode 2 CLI in Configure and reconnect."
        );
    }
    Ok(())
}

fn start(rpc: &mut Rpc, provider: Provider, servers: Value) -> Result<(String, Value)> {
    let init = acp::initialize(rpc)?;
    let (id, session) = acp::start(rpc, &init, json!({"mcpServers":servers}))?;
    check_mode(provider, &session)?;
    Ok((id, session))
}

fn catalog(provider: Provider, session: &Value) -> Result<Connected> {
    let current = acp::current_model(session);
    let mut ids = match acp::option(session, "model") {
        Some(option) => acp::values(option),
        None if session["models"]["availableModels"]
            .as_array()
            .is_some_and(|m| !m.is_empty()) =>
        {
            let mut ids = Vec::new();
            for m in session["models"]["availableModels"].as_array().unwrap() {
                if let Some(id) = m["modelId"].as_str()
                    && !ids.iter().any(|s| s == id)
                {
                    ids.push(id.to_owned());
                }
            }
            ids
        }
        // Some clients expose only the configured account default.
        None if current.is_empty() && provider != Provider::OpenCode => vec!["default".into()],
        None => vec![current.to_owned()],
    };
    ids.retain(|id| {
        !id.is_empty()
            && id.len() <= 256
            && !id.contains(char::is_control)
            && (provider != Provider::OpenCode
                || id
                    .split_once('/')
                    .is_some_and(|(p, m)| !p.is_empty() && !m.is_empty()))
    });
    let model = ids
        .iter()
        .find(|id| *id == current)
        .or(ids.first())
        .context("No available models. Sign in with the client and reconnect.")?
        .clone();
    let levels = acp::efforts(session);
    let efforts = if levels.is_empty() || model != current {
        vec![]
    } else {
        vec![(model.clone(), levels)]
    };
    Ok(Connected {
        model,
        models: ids.into_iter().map(|id| (id, false)).collect(),
        efforts,
        ..Default::default()
    })
}

pub(super) fn connect(rpc: &mut Rpc, provider: Provider) -> Result<Connected> {
    let (_, session) = start(rpc, provider, json!([]))?;
    catalog(provider, &session)
}

pub(super) fn open(mut rpc: Rpc, provider: Provider) -> Result<Session> {
    let server = tools::Server::open()?;
    let (id, session) = start(&mut rpc, provider, server.acp()?)?;
    Ok(Session::new(rpc, (provider, false), &id, server, session))
}

pub(super) fn turn(
    s: &mut Session,
    r: Request,
    expected: Option<&Connected>,
    mut options: Options,
) -> Result<Output> {
    ensure!(
        !r.audio,
        "Remove the mix or choose a model that can listen."
    );
    let provider = s.provider();
    let selected = expected.context("Connect this client first")?;
    let offered = catalog(provider, &s.catalog)?;
    let model = &selected.model;
    ensure!(
        offered.models.iter().any(|(id, _)| id == model),
        "This model is no longer available. Refresh models before sending."
    );
    if acp::current_model(&s.catalog) != model {
        s.rpc.stage("Selecting model");
        if acp::option(&s.catalog, "model").is_some() {
            acp::choose(&mut s.rpc, &mut s.catalog, &s.id, "model", model)?;
        } else if s.catalog["models"]["availableModels"]
            .as_array()
            .is_some_and(|m| !m.is_empty())
        {
            // ACP v1 also has a legacy model selector with an empty success response.
            let reply = s.rpc.call(
                "session/set_model",
                json!({"sessionId":s.id,"modelId":model}),
            )?;
            ensure!(
                reply["currentModelId"]
                    .as_str()
                    .is_none_or(|id| id == model),
                "The provider changed models. Reconnect before sending."
            );
        }
    }
    if let Some(level) = selected.checked_effort()? {
        acp::choose(&mut s.rpc, &mut s.catalog, &s.id, "thought_level", level)?;
        ensure!(
            acp::current_model(&s.catalog) == model,
            "The active model changed. Reconnect before sending."
        );
    }
    check_mode(provider, &s.catalog)?;
    options.listen = false;
    acp::prompt(s, r, options, false)
}
