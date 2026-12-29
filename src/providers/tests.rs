//! Tests provider protocol handling and session behavior.

use super::*;
use base64::{Engine, engine::general_purpose::STANDARD};

// Launch this test binary only for the real child-process pipe IO and lifecycle tests.
// Protocol tests run `run_scripted_client` in-process over `Rpc::from_parts`.
#[test]
fn stalled_subprocess() {
    if env::var_os("VIBE_STALL_SUBPROCESS").is_none() {
        return;
    }
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out);
    let _ = out.flush();
    for line in std::io::stdin().lock().lines() {
        let Ok(line) = line else { break };
        let msg: Value = serde_json::from_str(&line).unwrap();
        match msg["method"].as_str().unwrap_or_default() {
            "stall" => thread::sleep(Duration::from_secs(60)),
            "ping" => {
                let _ = writeln!(out, "not json noise");
                let _ = writeln!(
                    out,
                    "{}",
                    json!({"jsonrpc":"2.0","id":msg["id"],"result":{"pong":msg["params"]}})
                );
                let _ = out.flush();
            }
            "exit" => break,
            _ => {}
        }
    }
}

fn run_scripted_client(
    case: String,
    writes: mpsc::Receiver<Value>,
    out: mpsc::SyncSender<Value>,
    cancel: &AtomicBool,
) {
    let mut authenticated = false;
    let mut logins = 0;
    let mut turns = 0;
    let mut tools = Value::Null;
    let mut prompt_id = Value::Null;
    let mut model = if matches!(case.as_str(), "google-model-change" | "google-select") {
        "gemini-different"
    } else {
        "gemini-test"
    }
    .to_string();
    let mut effort = "low".to_string();
    for msg in writes {
        let answer = json!({"message":"Tempo","edits":[{"op":"tempo","bpm":111}]}).to_string();
        if case == "claude" {
            assert_eq!(msg["type"], "user");
            let blocks = msg["message"]["content"].as_array().unwrap();
            assert_eq!(blocks.len(), 2);
            assert!(
                blocks[0]["text"]
                    .as_str()
                    .unwrap()
                    .contains("Analysis only")
            );
            assert_eq!(blocks[1]["type"], "image");

            let _ = out.send(json!({"type":"assistant","message":{"content":[{"type":"text","text":"Checking the tempo"},{"type":"tool_use"}]}}));
            let _ = out.send(
                json!({"type":"result","subtype":"success","is_error":false,"result":answer}),
            );
            return;
        }
        let params = &msg["params"];
        let id = &msg["id"];
        let answer =
            json!({"message":"Listening test","edits":[{"op":"tempo","bpm":111}]}).to_string();
        let reply = |v: Value| {
            let _ = out.send(json!({"jsonrpc":"2.0","id":id,"result":v}));
        };
        let notice = |method: &str, params: Value| {
            let _ = out.send(json!({"jsonrpc":"2.0","method":method,"params":params}));
        };
        match msg["method"].as_str().unwrap_or_default() {
            "initialize" => reply(
                json!({"authMethods":[{"id":"oauth-personal"}],"agentCapabilities":{"promptCapabilities":{"audio":true,"image":true}}}),
            ),
            "initialized" => {}
            "account/login/start" => {
                assert_eq!(params["type"], "chatgpt");
                authenticated = case != "login-failure";
                logins += 1;
                reply(json!({"loginId":"a","authUrl":"https://auth.openai.com/example"}));
                notice(
                    "account/login/completed",
                    json!({"success":authenticated,"loginId":"a"}),
                )
            }
            "account/logout" => {
                assert!(msg.get("params").is_none());
                authenticated = false;
                reply(json!({}))
            }
            "account/read" if case.starts_with("login") => reply(if authenticated {
                json!({"account":{"type":"chatgpt","email":format!("artist{logins}@example.org"),"planType":"plus","workspaceName":"Studio"}})
            } else {
                json!({"account":null})
            }),
            "account/read" => {
                reply(json!({"account":{"type":if case=="key"{"apiKey"}else{"chatgpt"}}}))
            }
            "model/list" if params["cursor"] == "next" => reply(
                json!({"data":[{"model":"plain","inputModalities":["text"]}],"nextCursor":null}),
            ),
            "model/list" => reply(json!({"data":[{
                "model":"mock","isDefault":true,"inputModalities":["text","audio","image"],
                "supportedReasoningEfforts":[
                    {"reasoningEffort":"low","description":""},
                    {"reasoningEffort":"high","description":""}
                ]
            }],"nextCursor":"next"})),
            "thread/start" => {
                assert!(
                    params["baseInstructions"]
                        .as_str()
                        .unwrap()
                        .contains("You are Cue")
                );
                assert_eq!(params["sandbox"], "read-only");
                assert_eq!(params["ephemeral"], true);
                assert_eq!(params["config"]["mcp_servers.files.enabled"], false);
                tools = params["config"]["mcp_servers.vibe"].clone();
                assert_eq!(tools["default_tools_approval_mode"], "approve");
                reply(
                    json!({"thread":{"id":"demo"},"modelProvider":"openai","sandbox":{"type":"readOnly"},"model":"mock"}),
                )
            }
            "config/read" => reply(json!({"config":{"mcp_servers":{"files":{"command":"files"}}}})),
            // Antigravity drops audio from tool results, so it arrives as a message.
            "session/prompt" if case == "google-tools-listen" && turns > 0 => {
                assert_eq!(params["prompt"].as_array().unwrap().len(), 2);
                let wav = STANDARD.decode(params["prompt"][1]["data"].as_str().unwrap());
                assert!(wav.unwrap().starts_with(b"RIFF"));
                notice(
                    "session/update",
                    json!({"update":{"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"Done"}}}),
                );
                reply(json!({"stopReason":"end_turn"}));
            }
            "turn/start" | "session/prompt" if case.contains("tools") => {
                turns += 1;
                let mut vibe = tools::tests::Peer::from_config(&tools);
                let answer = use_tools(&case, &mut vibe, cancel);
                if case.starts_with("external-") || case.starts_with("google") {
                    if case.starts_with("external-") {
                        let text = params["prompt"][0]["text"].as_str().unwrap();
                        assert!(text.contains("Musician and session data"));
                        assert_eq!(params["prompt"].as_array().unwrap().len(), 1);
                        if !case.contains("muse") {
                            assert_eq!(model, "second/test");
                        }
                    }
                    assert_eq!(params["sessionId"], "demo");
                    for update in [
                        json!({"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"Reading the verse"}}),
                        json!({"sessionUpdate":"tool_call","title":"Run mcp_vibe_edit"}),
                        json!({"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":answer}}),
                    ] {
                        notice("session/update", json!({"update":update}));
                    }
                    reply(json!({"stopReason":"end_turn"}))
                } else {
                    assert_eq!(params["threadId"], "demo");
                    reply(json!({"turn":{"id":"turn"}}));
                    for item in [
                        json!({"type":"agentMessage","phase":"commentary","text":"Reading the verse"}),
                        json!({"type":"agentMessage","text":answer}),
                    ] {
                        notice("item/completed", json!({"item":item}));
                    }
                    notice(
                        "turn/completed",
                        json!({"turn":{"id":"turn","status":"completed"}}),
                    )
                }
            }
            // Only a session's first message brings the song and the chat so far.
            "turn/start" if case == "follow" => {
                let text = params["input"][0]["text"].as_str().unwrap();
                let data: Value = serde_json::from_str(text).unwrap();
                turns += 1;
                assert_eq!(data["session"].is_null(), turns > 1);
                assert_eq!(data["session_changes"].is_null(), turns == 1);
                reply(json!({"turn":{"id":"turn"}}));
                let text = turns.to_string();
                notice(
                    "item/completed",
                    json!({"item":{"type":"agentMessage","text":text}}),
                );
                notice(
                    "turn/completed",
                    json!({"turn":{"id":"turn","status":"completed"}}),
                );
            }
            "turn/start" if case == "steer" => reply(json!({"turn":{"id":"turn"}})),
            "turn/steer" => {
                assert_eq!(params["expectedTurnId"], "turn");
                let text = params["input"][0]["text"].as_str().unwrap();
                let data: Value = serde_json::from_str(text).unwrap();
                let text = data["musician_request"].as_str().unwrap();
                assert_eq!(data["selection"]["range_beats"]["start"], 8.);
                if text == "Late" {
                    let _ = out.send(json!({"jsonrpc":"2.0","id":id,"error":{"code":-32600}}));
                    notice(
                        "turn/completed",
                        json!({"turn":{"id":"turn","status":"completed"}}),
                    );
                } else {
                    reply(json!({"turnId":"turn"}));
                    notice(
                        "item/completed",
                        json!({"item":{"type":"agentMessage","text":text}}),
                    );
                    notice(
                        "item/completed",
                        json!({"threadId":"child","item":{"type":"agentMessage","text":"Child output"}}),
                    );
                }
            }
            "turn/start" => {
                assert_eq!(
                    params.get("effort"),
                    (case == "effort").then_some(&json!("high"))
                );
                let inputs = params["input"].as_array().unwrap();
                let data: Value =
                    serde_json::from_str(inputs[0]["text"].as_str().unwrap()).unwrap();
                assert_eq!(data["musician_request"], "Listen");
                assert_eq!(!data["excerpt"].is_null(), case != "text");
                if case == "codex" {
                    assert_eq!(data["attachments"][0]["text"], "verse");
                    assert_eq!(inputs[2]["type"], "localImage");
                    assert!(
                        fs::read(inputs[2]["path"].as_str().unwrap())
                            .unwrap()
                            .starts_with(b"\x89PNG")
                    );
                    assert_eq!(inputs[3]["type"], "localAudio");
                }
                if case == "text" {
                    assert_eq!(inputs.len(), 1)
                } else {
                    assert_eq!(inputs[1]["type"], "localAudio");
                    let file = fs::read(inputs[1]["path"].as_str().unwrap()).unwrap();
                    assert!(file.starts_with(b"RIFF"));
                }
                reply(json!({"turn":{"id":"demo-turn"}}));
                notice(
                    "item/started",
                    json!({"item":{"type":"reasoning","summary":["private"]}}),
                );
                notice(
                    "item/completed",
                    json!({"item":{"type":"agentMessage","text":answer}}),
                );
                notice(
                    "turn/completed",
                    json!({"turn":{"id":"demo-turn","status":"completed"}}),
                );
            }
            "authenticate" => {
                assert!(case.starts_with("google-connect"), "unexpected sign-in");
                assert_eq!(params["methodId"], "oauth-personal");
                authenticated = true;
                reply(json!({}))
            }
            "session/new" if case == "google-signed-out" => {
                let _ = out.send(json!({"jsonrpc":"2.0","id":id,"error":{"code":-32000,"message":"Authentication required"}}));
            }
            "session/new" if case.starts_with("external-legacy") => {
                tools = params["mcpServers"][0].clone();
                model = "first/test".into();
                reply(
                    json!({"sessionId":"demo","models":{"currentModelId":model,"availableModels":[
                    {"modelId":"first/test"},{"modelId":"second/test"},{"modelId":"second/test"}]}}),
                )
            }
            "session/set_model" if case.starts_with("external-legacy") => {
                assert_eq!(params["modelId"], "second/test");
                model = "second/test".into();
                reply(json!({}))
            }
            "session/new" if case.starts_with("external-") => {
                tools = params["mcpServers"][0].clone();
                assert_eq!(tools.is_null(), !case.contains("tools"));
                model = "first/test".into();
                reply(json!({"sessionId":"demo", "configOptions":external_options(&case,&model)}))
            }
            "session/set_config_option" if case.starts_with("external-") => {
                assert_eq!(params["configId"], "model");
                let value = &params["value"];
                assert_eq!(value, "second/test");
                if !case.contains("stale") {
                    model = value.as_str().unwrap().into();
                }
                reply(json!({"configOptions":external_options(&case,&model)}))
            }
            "session/new" => {
                assert_eq!(authenticated, case.starts_with("google-connect"));
                tools = params["mcpServers"][0].clone();
                // Checking a sign-in starts no servers.
                assert_eq!(
                    tools.is_null(),
                    case.contains("connect") || case.contains("resume")
                );
                let mut session = json!({"sessionId":"demo","models":{"currentModelId":model}});
                if matches!(
                    case.as_str(),
                    "google-select" | "google-connect" | "google-resume"
                ) {
                    session["configOptions"] = google_options(&model, &effort);
                }
                reply(session)
            }
            "session/set_config_option" => {
                assert_eq!(params["sessionId"], "demo");
                let value = params["value"].as_str().unwrap().to_string();
                match params["configId"].as_str().unwrap() {
                    "model" => model = value,
                    "thinking" => effort = value,
                    other => panic!("Unexpected option {other}"),
                }
                reply(json!({"configOptions":google_options(&model, &effort)}))
            }
            "session/prompt" if case == "google-steer" => {
                assert_eq!(params["sessionId"], "demo");
                if prompt_id.is_null() {
                    prompt_id = id.clone();
                    let mut vibe = tools::tests::Peer::from_config(&tools);
                    let r = vibe.tool("edit", json!({"edits":[{"op":"tempo","bpm":104}]}));
                    assert_eq!(r["isError"], false);
                    notice(
                        "session/update",
                        json!({"update":{"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"Unfinished"}}}),
                    );
                } else {
                    let inputs = params["prompt"].as_array().unwrap();
                    assert_eq!(inputs.len(), 1);
                    let text = inputs[0]["text"].as_str().unwrap();
                    let data: Value = serde_json::from_str(text.lines().last().unwrap()).unwrap();
                    assert_eq!(data[0]["musician_request"], "Brighter");
                    assert_eq!(data[0]["selection"]["range_beats"]["start"], 8.);
                    assert_eq!(data[1]["musician_request"], "Only the chorus");
                    notice(
                        "session/update",
                        json!({"update":{"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"Adjusted"}}}),
                    );
                    reply(json!({"stopReason":"end_turn"}));
                }
            }
            "session/cancel" if case == "google-steer" => {
                assert!(id.is_null());
                assert_eq!(params["sessionId"], "demo");
                let _ = out.send(
                    json!({"jsonrpc":"2.0","id":prompt_id,"result":{"stopReason":"cancelled"}}),
                );
            }
            "session/prompt" => {
                prompt_id = id.clone();
                if case == "google-select" {
                    assert_eq!((model.as_str(), effort.as_str()), ("gemini-test", "high"));
                }
                let text = params["prompt"][0]["text"].as_str().unwrap();
                assert!(text.contains("peak_dbfs"));
                if case == "google" {
                    assert!(text.contains("verse.txt"));
                    assert_eq!(params["prompt"][2]["mimeType"], "image/png");
                    assert_eq!(params["prompt"][3]["mimeType"], "audio/wav");
                }
                let audio = &params["prompt"][1];
                assert_eq!(audio["type"], "audio");
                assert_eq!(audio["mimeType"], "audio/wav");
                assert!(
                    STANDARD
                        .decode(audio["data"].as_str().unwrap())
                        .unwrap()
                        .starts_with(b"RIFF")
                );
                let _ = out.send(
                    json!({"jsonrpc":"2.0","method":"session/request_permission","id":42,"params":{}}),
                );
                notice(
                    "session/update",
                    json!({"update":{"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":answer}}}),
                );
            }
            "" if id == 42 => {
                assert_eq!(msg["result"]["outcome"]["outcome"], "cancelled");
                let _ = out.send(
                    json!({"jsonrpc":"2.0","id":prompt_id,"result":{"stopReason":"end_turn"}}),
                );
            }
            other => panic!("Unexpected method {other}"),
        }
    }
}
fn external_options(case: &str, model: &str) -> Value {
    if case.contains("muse") {
        return json!([{"id":"mode","type":"select","currentValue":"promptUnmatched"}]);
    }
    let mode = if case.contains("override") {
        "build"
    } else {
        "cue"
    };
    json!([
        {"id":"mode","type":"select","currentValue":mode},
        {"id":"model","type":"select","currentValue":model,"options":[
            {"options":[{"value":"first/test"},{"value":"first/test"}]},
            {"options":[{"value":"second/test"},{"value":""}]}
        ]}
    ])
}

#[test]
fn external_clients_discover_without_a_song_and_edit_only_after_selection() -> Result<()> {
    for (provider, name) in [
        (Provider::OpenCode, "opencode"),
        (Provider::Grok, "grok"),
        (Provider::Muse, "muse"),
        (Provider::Kimi, "legacy"),
        (Provider::Custom(0), "generic"),
    ] {
        let mut rpc = fixture(&format!("external-{name}"))?;
        let mut c = external::connect(&mut rpc, provider)?;
        assert!(!rpc.shared.submitted.load(SeqCst));
        assert!(!c.audio);
        if provider == Provider::Muse {
            assert_eq!(c.model, "default");
        } else {
            assert_eq!(c.models.len(), 2);
            assert!(c.select_model("second/test"));
        }
        let mut s = external::open(fixture(&format!("external-{name}-tools"))?, provider)?;
        let Output::Reply(p) =
            external::turn(&mut s, request(false), Some(&c), Options::default())?
        else {
            panic!()
        };
        assert_eq!(p.message, "Done");
        assert_eq!(p.changes.len(), 1);
        assert_eq!(p.actions.len(), 1);
    }
    Ok(())
}

#[test]
fn opencode_rejects_wrong_agent_stale_model_or_mix_before_submission() -> Result<()> {
    let p = Provider::OpenCode;
    assert!(external::connect(&mut fixture("external-override")?, p).is_err());
    for (model, mix) in [
        ("second/test", false),
        ("missing/test", false),
        ("first/test", true),
    ] {
        let mut s = external::open(fixture("external-stale-tools")?, p)?;
        let c = choice(model, None);
        assert!(external::turn(&mut s, request(mix), Some(&c), Options::default()).is_err());
        assert!(!s.rpc.shared.submitted.load(SeqCst));
    }
    Ok(())
}

#[test]
#[ignore = "opens installed client sessions without sending a song or prompt"]
fn external_client_handshakes() -> Result<()> {
    for p in [Provider::OpenCode, Provider::Grok, Provider::Muse] {
        if p.executable().is_none() {
            continue;
        }
        let shared = Arc::<Shared>::default();
        let mut rpc = Rpc::configured(p, shared.clone(), false)?;
        match resumed(connect(&mut rpc, p, false))? {
            Output::Connected(c) => {
                assert!(c.models.iter().any(|(id, _)| id == &c.model));
                println!("{p:?} offered {} models", c.models.len());
            }
            Output::SignedOut => println!("{p:?} requires sign-in"),
            Output::Reply(_) => panic!("Unexpected reply during setup"),
        }
        assert!(!shared.submitted.load(SeqCst));
    }
    Ok(())
}

fn google_options(model: &str, effort: &str) -> Value {
    let mut options = json!([{
        "id":"model","category":"model","type":"select","currentValue":model,
        "options":[
            {"value":"gemini-different"},
            {"group":"more","options":[
                {"value":"gemini-test"},{"value":"gemini-plain"},{"value":"claude-other"}
            ]}
        ]
    }]);
    if model != "gemini-plain" {
        options.as_array_mut().unwrap().push(json!({
            "id":"thinking","category":"thought_level","type":"select","currentValue":effort,
            "options":[{"value":"low"},{"value":"high"}]
        }));
    }
    options
}
fn wait_until(mut ready: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(60);
    while !ready() {
        assert!(Instant::now() < end, "Timed out waiting for test condition");
        thread::sleep(Duration::from_millis(5));
    }
}
fn fixture(case: &str) -> Result<Rpc> {
    let case = case.to_owned();
    let shared = Arc::<Shared>::default();
    let dir = tempfile::Builder::new().prefix(SESSION).tempdir()?;
    let lease = session_lease(dir.path())?;
    let (to_client, writes) = mpsc::sync_channel::<Value>(16);
    let (out, lines) = mpsc::sync_channel::<Value>(64);
    let alive = Arc::new(AtomicBool::new(true));
    let running = alive.clone();
    let job = shared.clone();
    thread::spawn(move || {
        run_scripted_client(case, writes, out, &job.cancel);
        running.store(false, SeqCst);
    });
    let mut rpc = Rpc::from_parts(dir, lease, shared, lines, move |msg| {
        to_client.send(msg.clone()).is_ok()
    })?;
    rpc.mock_alive = Some(alive);
    // Unoptimized audio work is slow on a busy computer.
    rpc.deadline = Instant::now() + Duration::from_secs(60);
    Ok(rpc)
}
fn subprocess_fixture(shared: Arc<Shared>) -> Result<Rpc> {
    let dir = tempfile::tempdir()?;
    let mut cmd = Command::new(env::current_exe()?);
    cmd.args([
        "--exact",
        "providers::tests::stalled_subprocess",
        "--nocapture",
    ])
    .env("VIBE_STALL_SUBPROCESS", "1")
    .current_dir(dir.path())
    .stdin(Stdio::piped())
    .stdout(Stdio::piped());
    let mut rpc = Rpc::launch(cmd, dir, shared)?;
    rpc.deadline = Instant::now() + Duration::from_secs(60);
    Ok(rpc)
}
#[test]
fn login_logout_switch_and_reject_wrong_identity() -> Result<()> {
    let mut rpc = fixture("login")?;
    initialize_codex(&mut rpc)?;
    let first = chatgpt(&mut rpc, true, |_| Ok(()))?;
    assert_eq!(first, "artist1@example.org · Studio · plus");
    assert!(matches!(logout(&mut rpc)?, Output::SignedOut));
    assert!(chatgpt(&mut rpc, false, |_| panic!()).is_err());
    let second = chatgpt(&mut rpc, true, |_| Ok(()))?;
    assert_eq!(second, "artist2@example.org · Studio · plus");
    let mut failed = fixture("login-failure")?;
    assert!(chatgpt(&mut failed, true, |_| Ok(())).is_err());
    Ok(())
}
#[test]
#[cfg(all(windows, target_arch = "x86_64"))]
fn google_switch_command_finds_t3_client_without_path() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let home = temp.path().join("Artist's Studio $1");
    let base = home.join(".t3/tools/antigravity-acp/win32-x64");
    let exe = base.join("versions/build-123/agy.exe");
    fs::create_dir_all(exe.parent().unwrap())?;
    fs::write(&exe, "")?;
    fs::write(base.join("active.json"), r#"{"releaseId":"build-123"}"#)?;
    let found = t3_client_dir(&home).unwrap().join("agy.exe");
    assert!(found.is_file());
    Ok(())
}
#[cfg(unix)]
#[test]
fn desktop_cli_requires_execute_permission() -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("Artist's studio $HOME");
    fs::write(&path, b"")?;
    fs::set_permissions(&path, fs::Permissions::from_mode(0o600))?;
    assert!(!executable_file(&path));
    fs::set_permissions(&path, fs::Permissions::from_mode(0o700))?;
    assert!(executable_file(&path));
    assert!(!executable_file(dir.path()));
    Ok(())
}
fn request(audio: bool) -> Request {
    Request {
        project: Project::demo(),
        clip: Some(0),
        beat: 1.,
        audio,
        prompt: "Listen".into(),
        conversation: Some((7, 0)),
        ..Default::default()
    }
}
fn choice(model: &str, effort: Option<&str>) -> Connected {
    let gemini = model.starts_with("gemini");
    let identity = if gemini {
        ""
    } else {
        "ChatGPT · identity unavailable"
    };
    Connected {
        identity: identity.into(),
        model: model.into(),
        effort: effort.map(Into::into),
        audio: true,
        ..Default::default()
    }
}
/// Opens a scripted client the way a message does.
fn session(case: &str) -> Result<Session> {
    let rpc = fixture(case)?;
    if case.starts_with("google") {
        google::open(rpc, false, || true)
    } else {
        codex::open(rpc, false)
    }
}
fn turn(
    session: &mut Session,
    r: Request,
    expected: Option<&Connected>,
    options: Options,
) -> Result<Output> {
    match session.catalog["hears"].is_null() {
        true => codex::turn(session, r, expected, options),
        false => google::turn(session, r, expected, options, || true),
    }
}
fn run(case: &str) -> Result<Output> {
    let mut session = session(case)?;
    let expected = match case {
        "google-select" => Some(choice("gemini-test", Some("high"))),
        "effort" => Some(choice("mock", Some("high"))),
        "no-audio" => Some(choice("plain", None)),
        _ if case.starts_with("google") => Some(choice("gemini-test", None)),
        _ => None,
    };
    let mut r = request(case != "text");
    if matches!(case, "codex" | "google") {
        use crate::producer::attachments::File;
        r.attachments = vec![
            File::new("verse.txt".into(), b"verse".to_vec())?,
            File::new(
                "reference.png".into(),
                include_bytes!("../skin/wordmark.png").to_vec(),
            )?,
            File::new(
                "guitar.wav".into(),
                include_bytes!("../producer/sample_catalog/guitar-e3.wav").to_vec(),
            )?,
        ];
    }
    let output = turn(&mut session, r, expected.as_ref(), Options::default())?;
    let rpc = &session.rpc;
    // Both harnesses show the message inside the reply, never its JSON or the reasoning.
    let status = lock(&rpc.shared.progress);
    assert_eq!(status.display().1.as_deref(), Some("Listening test"));
    let activity = status.activity();
    assert_eq!(activity.stage, "Checking response");
    assert!(activity.events >= 4 && activity.output_chars > 0);
    Ok(output)
}
#[test]
fn rejects_changed_google_model_before_prompting() {
    let err = run("google-model-change")
        .err()
        .expect("model switch must stop before prompt");
    assert!(err.to_string().contains("model changed"), "{err}");
}
#[test]
fn both_harnesses_deliver_editable_audio_and_text_proposals() -> Result<()> {
    for case in ["google", "google-select", "codex", "effort", "text"] {
        let Output::Reply(p) = run(case)? else {
            bail!("Missing reply")
        };
        assert_eq!(p.project.bpm, 111.);
        assert_eq!(p.changes.len(), 1);
    }
    Ok(())
}
#[test]
fn claude_proposes_edits_without_sending_audio() -> Result<()> {
    use crate::producer::attachments::File;
    let mut session = Session::new(
        fixture("claude")?,
        (Provider::Claude, false),
        "",
        tools::Server::open()?,
        Value::Null,
    );
    assert!(
        session
            .turn(request(true), None, Options::default())
            .is_err()
    );
    let mut r = request(false);
    r.attachments = vec![
        File::new(
            "clip.wav".into(),
            include_bytes!("../producer/sample_catalog/guitar-e3.wav").to_vec(),
        )?,
        File::new(
            "score.png".into(),
            include_bytes!("../skin/wordmark.png").to_vec(),
        )?,
    ];
    let Output::Reply(p) = session.turn(
        r,
        None,
        Options {
            listen: true,
            ..Default::default()
        },
    )?
    else {
        bail!("Missing reply")
    };
    assert_eq!(p.project.bpm, 111.);
    Ok(())
}
#[test]
fn rejects_key_accounts_and_unadvertised_audio() {
    assert!(run("key").err().unwrap().to_string().contains("ChatGPT"));
    assert!(
        run("no-audio")
            .err()
            .unwrap()
            .to_string()
            .contains("no audio")
    );
}
#[test]
fn codex_reports_every_page_of_models_and_rejects_stale_choices() -> Result<()> {
    let mut c = codex::connect(&mut fixture("codex")?, false)?;
    assert_eq!(
        c.models,
        [("mock".to_string(), true), ("plain".to_string(), false)]
    );
    assert_eq!(c.available_efforts(), ["low", "high"]);
    assert!(c.effort.is_none());
    c.effort = Some("high".into());
    assert!(c.select_model("mock") && c.effort.is_some());
    assert!(!c.select_model("missing") && c.model == "mock");
    assert!(c.select_model("plain") && c.effort.is_none() && !c.audio);
    assert!(c.available_efforts().is_empty());
    // Someone else signed in to the client since the last message.
    c.identity = "someone else".into();
    let changed = codex::turn(
        &mut session("codex")?,
        request(false),
        Some(&c),
        Options::default(),
    );
    assert!(
        changed
            .err()
            .unwrap()
            .to_string()
            .contains("account changed")
    );
    for (model, effort, reason) in [
        ("mock", Some("extreme"), "effort is unavailable"),
        ("plain", Some("high"), "effort is unavailable"),
        ("retired", None, "model is unavailable"),
    ] {
        let stale = Connected {
            efforts: vec![(model.into(), vec!["extreme".into(), "high".into()])],
            ..choice(model, effort)
        };
        let err = turn(
            &mut session("codex")?,
            request(false),
            Some(&stale),
            Options::default(),
        )
        .err()
        .unwrap();
        assert!(err.to_string().contains(reason), "{err}");
    }
    Ok(())
}
#[test]
fn google_lists_gemini_models_with_their_own_efforts() -> Result<()> {
    for (case, interactive) in [("google-connect", true), ("google-resume", false)] {
        let c = google::connect(&mut fixture(case)?, interactive, || true)?;
        assert_eq!(c.model, "gemini-test");
        let ids: Vec<_> = c.models.iter().map(|(id, _)| id.as_str()).collect();
        assert_eq!(ids, ["gemini-different", "gemini-test", "gemini-plain"]);
        assert_eq!(c.available_efforts(), ["low", "high"]);
        assert!(c.efforts.iter().all(|(id, _)| id != "gemini-plain"));
    }
    Ok(())
}
#[test]
fn resume_reports_signed_out_without_starting_a_login() -> Result<()> {
    // The scripted client panics on `authenticate` here, and `account/login/start` would
    // sign the "login" case in.
    let signed_out =
        |r: Result<Connected>| matches!(resumed(r.map(Output::Connected)), Ok(Output::SignedOut));
    assert!(signed_out(codex::connect(&mut fixture("login")?, false)));
    assert!(signed_out(codex::connect(&mut fixture("key")?, false)));
    let google = |case: &str, saved| google::connect(&mut fixture(case)?, false, move || saved);
    assert!(signed_out(google("google-signed-out", true)));
    assert!(signed_out(google("google-resume", false)));
    assert!(google::open(fixture("google")?, false, || false).is_err());
    assert!(resumed(Err(anyhow::anyhow!("Provider timed out"))).is_err());
    Ok(())
}
#[test]
fn google_resume_requires_a_recorded_personal_login() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (state, settings) = (
        dir.path().join("cache/acp-auth-state.json"),
        dir.path().join("settings.json"),
    );
    fs::create_dir_all(state.parent().unwrap())?;
    assert!(!google::personal_login(dir.path()));
    fs::write(&state, r#"{"methodId":"gemini-api-key"}"#)?;
    assert!(!google::personal_login(dir.path()));
    fs::write(&state, r#"{"methodId":"oauth-personal"}"#)?;
    assert!(google::personal_login(dir.path()));
    for (text, allowed) in [
        (r#"{"auth":{"type":"oauth-personal"}}"#, true),
        (r#"{"theme":"dark"}"#, true),
        (r#"{"auth":{"type":"gemini-api-key"}}"#, false),
        (r#"{"modelProvider":"gateway"}"#, false),
        ("not json", false),
    ] {
        fs::write(&settings, text)?;
        assert_eq!(google::personal_login(dir.path()), allowed, "{text}");
    }
    Ok(())
}

#[path = "tests/progress.rs"]
mod progress_tests;
/// Plays the client's side of a request: read, edit, correct a mistake, listen, finish.
fn use_tools(case: &str, vibe: &mut tools::tests::Peer, cancel: &AtomicBool) -> String {
    let text = |v: &Value| v["content"][0]["text"].as_str().unwrap().to_string();
    let r = vibe.tool("inspect", json!({"queries":[{"get":"lyrics"}]}));
    assert_eq!(r["isError"], false, "{r}");
    if case.contains("stall") {
        let end = Instant::now() + Duration::from_secs(60);
        while !cancel.load(SeqCst) && Instant::now() < end {
            thread::sleep(Duration::from_millis(20));
        }
        return String::new();
    }
    if case.contains("malformed") {
        return "{broken".into();
    }
    if case.contains("json") {
        return json!({"message":"Done","edits":[{"op":"cue","text":"Intro","start":0.5,"lyric":false}],"actions":[{"action":"seek","beat":1}]}).to_string();
    }
    let r = vibe.tool(
        "edit",
        json!({"edits":[{"op":"tempo","bpm":100},{"op":"mix","track":99,"pan":0}]}),
    );
    assert_eq!(r["isError"], true);
    assert!(text(&r).contains("edit[1]") && text(&r).contains("Nothing in this call"));
    let edits = json!([{"op":"cue","text":"Intro","start":0.5,"lyric":false}]);
    // A client may also send the array as a string.
    let r = vibe.tool("edit", json!({"edits":edits.to_string()}));
    assert_eq!(r["isError"], false, "{r}");
    if case.contains("listen") {
        let r = vibe.tool(
            "inspect",
            json!({"queries":[{"get":"listen","from":0,"to":0.1,"stems":false}]}),
        );
        if case.starts_with("google") {
            assert!(r["content"][1].is_null() && text(&r).contains("next message"));
        } else {
            assert_eq!(r["content"][1]["type"], "audio");
        }
    }
    assert_eq!(vibe.tool("shell", json!({}))["isError"], true);
    let note = json!({"about":"song","name":"plan","text":"Check verse"});
    assert_eq!(vibe.tool("remember", note)["isError"], false);
    vibe.tool("act", json!({"actions":[{"action":"seek","beat":1}]}));
    let waits = case == "google-tools-listen";
    if waits { "Listening" } else { "Done" }.into()
}
fn with_tools(session: &mut Session) -> Result<Output> {
    let options = Options {
        listen: true,
        ..Default::default()
    };
    turn(session, request(false), None, options)
}
#[test]
fn both_clients_edit_and_listen_through_vibes_tools() -> Result<()> {
    for case in ["tools-listen", "google-tools-listen", "tools-json"] {
        let mut session = session(case)?;
        let Output::Reply(p) = with_tools(&mut session)? else {
            panic!()
        };
        assert_eq!(p.project.bpm, Project::demo().bpm);
        assert_eq!(p.message, "Done", "{case}");
        assert_eq!(p.actions.len(), 1);
        assert_eq!(p.changes.len(), 1);
        let shown = lock(&session.rpc.shared.draft).take();
        assert!(case == "tools-json" || shown.unwrap() == p.project);
        let log = session.rpc.shared.log.snapshot(false);
        assert!(log.iter().any(|r| r.label == "Reading the verse"), "{case}");
    }
    let error = with_tools(&mut session("tools-malformed")?).err().unwrap();
    assert!(error.to_string().contains("invalid proposal"), "{error}");
    Ok(())
}
#[test]
fn stopping_a_request_ends_its_tools() -> Result<()> {
    let mut session = session("tools-stall")?;
    let shared = session.rpc.shared.clone();
    let worker = thread::spawn(move || with_tools(&mut session));
    wait_until(|| !shared.log.snapshot(false).is_empty());
    let stopped = Instant::now();
    shared.cancel.store(true, SeqCst);
    let error = worker.join().unwrap().err().unwrap();
    assert!(error.to_string().contains("Cancelled"), "{error}");
    assert!(stopped.elapsed() < Duration::from_secs(15));
    Ok(())
}
#[test]
fn google_steering_keeps_one_draft_and_replaces_partial_output() -> Result<()> {
    let mut session = session("google-steer")?;
    let shared = session.rpc.shared.clone();
    let worker = thread::spawn(move || with_tools(&mut session));
    wait_until(|| lock(&shared.draft).is_some());
    let mut focus = crate::producer::MessageFocus::default();
    focus.focus.range = Some((8., 36.));
    {
        let mut steering = lock(&shared.steering);
        assert!(steering.add("Brighter", focus.clone()));
        assert!(steering.add("Only the chorus", focus));
    }
    let Output::Reply(p) = worker.join().unwrap()? else {
        panic!()
    };
    assert_eq!(p.project.bpm, 104.);
    assert_eq!(p.message, "Adjusted");
    assert!(lock(&shared.steering).close().is_empty());
    Ok(())
}
#[test]
fn a_message_can_join_the_reply_in_progress() -> Result<()> {
    let mut session = session("steer")?;
    let shared = session.rpc.shared.clone();
    let worker = thread::spawn(move || with_tools(&mut session));
    wait_until(|| lock(&shared.steering).open());
    let mut focus = crate::producer::MessageFocus::default();
    focus.focus.range = Some((8., 36.));
    focus.label = "Bars 3–10 · Bass".into();
    assert!(lock(&shared.steering).add("Brighter", focus.clone()));
    assert!(lock(&shared.steering).add("Late", focus));
    let Output::Reply(p) = worker.join().unwrap()? else {
        panic!()
    };
    assert_eq!(p.message, "Brighter");
    assert_eq!(
        lock(&shared.steering).updates(),
        [
            ("Brighter".into(), "Steered", "Bars 3–10 · Bass".into()),
            (
                "Late".into(),
                "Too late for this turn",
                "Bars 3–10 · Bass".into()
            )
        ]
    );
    let left = lock(&shared.steering).close();
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].1.focus.range, Some((8., 36.)));
    assert_eq!(left[0].0, "Late");
    assert!(!lock(&shared.steering).add("Later", Default::default()));
    Ok(())
}
#[test]
fn a_kept_session_continues_only_its_own_conversation() -> Result<()> {
    let kind = (Provider::OpenAI, false);
    let mut held = session("follow")?;
    for turns in 0..2 {
        let mut r = request(false);
        r.conversation = Some((7, turns));
        assert!(held.fits(kind, r.conversation));
        // Another thread, or this one from an earlier reply, needs a new session.
        assert_eq!(held.fits(kind, Some((8, turns))), turns == 0);
        assert!(!held.fits((Provider::Google, false), r.conversation));
        let job = Arc::new(Shared::default());
        assert!(held.serve(job.clone()));
        let Output::Reply(p) = turn(&mut held, r, None, Options::default())? else {
            panic!()
        };
        assert_eq!(p.message, (turns + 1).to_string());
        // The reply can arrive before the thread that wrote the request says so.
        wait_until(|| job.submitted.load(SeqCst));
    }
    Ok(())
}

#[test]
fn local_server_discovers_models_streams_a_tool_and_returns_a_proposal() -> Result<()> {
    use std::net::TcpListener;
    let listener = TcpListener::bind(("127.0.0.1", 0))?;
    let setup = Setup {
        port: Some(listener.local_addr()?.port()),
        ..Default::default()
    };
    // Preparing a song can outlast a fixed accept timeout on a busy test runner.
    // Shut the server down when the client leaves, including on failure.
    let (client_alive, closed) = std::sync::mpsc::channel::<()>();
    let server = thread::spawn(move || -> Result<()> {
        listener.set_nonblocking(true)?;
        for step in 0..4 {
            let mut socket = loop {
                match listener.accept() {
                    Ok((s, _)) => break s,
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        if !matches!(
                            closed.recv_timeout(Duration::from_millis(3)),
                            Err(std::sync::mpsc::RecvTimeoutError::Timeout)
                        ) {
                            bail!("Client stopped before request {step}");
                        }
                    }
                    Err(e) => return Err(e.into()),
                }
            };
            let mut reader = BufReader::new(&socket);
            let mut request_line = String::new();
            reader.read_line(&mut request_line)?;
            let mut length = 0;
            loop {
                let mut header = String::new();
                ensure!(reader.read_line(&mut header)? > 0, "missing headers");
                if header.trim().is_empty() {
                    break;
                }
                if let Some(n) = header.to_lowercase().strip_prefix("content-length:") {
                    length = n.trim().parse()?;
                }
            }
            let body = if step < 2 {
                assert!(request_line.starts_with("GET /api/tags "));
                json!({"models":[{"name":"local"},{"name":"local"},{"name":"x:cloud"},{"name":"other","remote_host":"example"}]}).to_string()
            } else {
                assert!(request_line.starts_with("POST /v1/chat/completions "));
                let mut bytes = vec![0; length];
                reader.read_exact(&mut bytes)?;
                let request: Value = serde_json::from_slice(&bytes)?;
                assert_eq!(request["model"], "local");
                assert_eq!(request["stream"], true);
                assert!(
                    request["tools"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .any(|t| t["function"]["name"] == "edit")
                );
                let events = if step == 2 {
                    let part = |call: Value| json!({"choices":[{"delta":{"tool_calls":[call]}}]});
                    vec![
                        part(
                            json!({"index":0,"id":"a","type":"function","function":{"name":"edit","arguments":"{\"edits\":["}}),
                        ),
                        part(
                            json!({"index":0,"function":{"arguments":"{\"op\":\"tempo\",\"bpm\":111}]}"}}),
                        ),
                    ]
                } else {
                    let answer = request["messages"].as_array().unwrap().last().unwrap();
                    assert_eq!(answer["role"], "tool");
                    assert_eq!(answer["tool_call_id"], "a");
                    vec![json!({"choices":[{"delta":{"content":"Done"},"finish_reason":"stop"}]})]
                };
                events
                    .into_iter()
                    .map(|v| format!("data: {v}\n\n"))
                    .collect::<String>()
                    + "data: [DONE]\n\n"
            };
            write!(
                socket,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            )?;
        }
        Ok(())
    });
    let shared = Arc::<Shared>::default();
    let p = Provider::Ollama;
    let c = local::connect(p, &setup, &shared)?;
    assert_eq!(c.models, vec![("local".to_string(), false)]);
    assert!(!shared.submitted.load(SeqCst));
    let Output::Reply(proposal) = local::send(p, shared, request(false), &c, Options::default())?
    else {
        panic!()
    };
    drop(client_alive);
    server.join().unwrap()?;
    assert_eq!(proposal.project.bpm, 111.);
    Ok(())
}

#[test]
fn provider_profiles_accept_only_unique_slots_and_absolute_custom_executables() -> Result<()> {
    for (index, p) in Provider::ALL.into_iter().enumerate() {
        assert_eq!(index, p.slot());
        assert_eq!(p, serde_json::from_value(serde_json::to_value(p)?)?);
        if p.preset().is_some() {
            assert!(p.external() && !p.custom());
            assert!(!p.install().is_empty());
        }
    }
    assert!(serde_json::from_value::<Provider>(json!({"Custom":8})).is_err());
    let p = Provider::Custom(0);
    let mut setup = Setup {
        executable: "my agent".into(),
        ..Default::default()
    };
    assert!(setup.validate(p).is_err());
    setup.executable = std::env::current_exe()?.display().to_string();
    setup.validate(p)?;
    setup.arguments = "--stdio\n".repeat(33);
    assert!(setup.validate(p).is_err());
    Ok(())
}
