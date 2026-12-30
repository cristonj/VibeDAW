use super::*;

/// Tests that use the one client and pairing of this process take turns.
fn turn() -> std::sync::MutexGuard<'static, ()> {
    static TURN: std::sync::Mutex<()> = std::sync::Mutex::new(());
    TURN.lock().unwrap_or_else(|e| e.into_inner())
}
fn call(dir: &Path, req: Value) -> Value {
    let dir = CString::new(dir.to_str().unwrap()).unwrap();
    let body = CString::new(req.to_string()).unwrap();
    unsafe {
        let ptr = vibe_call(dir.as_ptr(), body.as_ptr());
        let reply = serde_json::from_slice(CStr::from_ptr(ptr).to_bytes()).unwrap();
        vibe_free(ptr);
        reply
    }
}
/// A phone that was paired before, without anything to reach.
fn phone(dir: &Path) -> Device {
    let device = Device {
        key: [3; 32],
        host: SecretKey::from_bytes(&[7; 32]).public(),
    };
    let bytes = serde_json::to_vec(&device).unwrap();
    save(&dir.join("connect.json"), &bytes).unwrap();
    device
}
fn item(revision: &str) -> Value {
    json!({"id":"ab","name":"Low Tide","revision":revision,"bpm":92.5,"updatedAt":1_766_000_000_000_u64})
}
fn sound(reply: &Value) -> Vec<u8> {
    fs::read(reply["path"].as_str().expect("a mix")).unwrap()
}
fn files(folder: &Path) -> usize {
    fs::read_dir(folder).unwrap().count()
}

#[test]
fn only_reads_are_retried_after_a_drop() {
    for op in [
        "list",
        "song",
        "usage",
        "rack",
        "speech.status",
        "producer.thread",
    ] {
        assert!(safe_to_retry(op));
    }
    for op in [
        "pair",
        "song.edit",
        "song.new",
        "producer.answer",
        "unknown",
    ] {
        assert!(!safe_to_retry(op));
    }
}

#[test]
fn codes() {
    let host = SecretKey::from_bytes(&[7; 32]).public();
    let raw = [host.as_bytes().as_slice(), &[8; 16]].concat();
    assert_eq!(
        parse(&format!(" vibe1-{} ", B64.encode(raw))).unwrap(),
        (host, B64.encode([8; 16]))
    );
    for bad in [
        "",
        "vibe1-xxx",
        &format!("vibe2-{}", "a".repeat(64)),
        &format!("vibe1-{}", "!".repeat(64)),
    ] {
        assert!(parse(bad).is_err())
    }
}

#[test]
fn previews() {
    let tmp = tempfile::tempdir().unwrap();
    let render = |id: &str, rev: &str| {
        preview(
            tmp.path(),
            &json!({"id":id}),
            json!({"revision":rev,"audio":"UklGRg=="}),
        )
    };
    let old = render("aa", "01").unwrap();
    let other = render("ab", "01").unwrap();
    let new = render("aa", "02").unwrap();
    assert!(new.get("audio").is_none());
    assert_eq!(fs::read(new["path"].as_str().unwrap()).unwrap(), b"RIFF");
    assert!(!Path::new(old["path"].as_str().unwrap()).exists());
    assert!(Path::new(other["path"].as_str().unwrap()).exists());
    assert!(render("../", "03").is_err());
    let snippet = || {
        preview(
            tmp.path(),
            &json!({"id":"aa","type":"snippet"}),
            json!({"revision":"02","audio":"QQ=="}),
        )
        .unwrap()
    };
    // Real 48 kHz stereo FLAC decodes to a local WAV for reliable iOS AVPlayer + tap metering.
    let flac_b64 = "ZkxhQ4AAACISABIAAAAAAEpYC7gC8AAAAAAAAAAAAAAAAAAAAAAAAAAA//hqiAAXSUwAAACmAUwB8gKVAzYD1eYpC6UqjJMwmRXu2OCtwGWFxiYmxqbnJwdHZ2cnpyenIAAAAJWC";
    let flac = preview(
        tmp.path(),
        &json!({"id":"ab"}),
        json!({"revision":"02","format":"flac","audio":flac_b64}),
    )
    .unwrap();
    assert_eq!(flac["format"], "wav");
    let wav_path = flac["path"].as_str().unwrap();
    assert!(wav_path.ends_with(".wav"));
    let wav = fs::read(wav_path).unwrap();
    assert_eq!(&wav[0..4], b"RIFF");
    assert_eq!(&wav[8..12], b"WAVE");
    assert_eq!(&wav[36..40], b"data");
    assert!(wav.len() > 44);
    assert!(!Path::new(other["path"].as_str().unwrap()).exists());
    let a = snippet();
    let b = snippet();
    assert_ne!(a["path"], b["path"]);
    assert_eq!(fs::read(a["path"].as_str().unwrap()).unwrap(), b"A");
    assert_eq!(fs::read(new["path"].as_str().unwrap()).unwrap(), b"RIFF");

    let folder = tmp.path().join("previews");
    for id in ["ac", "ad", "ae", "af"] {
        render(id, "01").unwrap();
    }
    let keep = folder.join("aa-02.wav");
    trim_previews(&folder, &keep, false, 1).unwrap();
    assert!(keep.exists() && Path::new(a["path"].as_str().unwrap()).exists());
    assert_eq!(fs::read_dir(folder).unwrap().count(), 6); // Four mixes and two snippets.
}

#[test]
fn a_cached_mix_is_only_used_for_what_it_is() {
    let _turn = turn();
    let tmp = tempfile::tempdir().unwrap();
    let playback = tmp.path().join("Playback").join(phone(tmp.path()).id());
    let ask = |rev: &str, listening: bool, matched: bool| json!({"type":"preview","id":"ab","revision":rev,"listening":listening,"matchLoudness":matched});
    let render = |req: &Value, matched: Option<bool>| {
        let reply =
            json!({"revision":req["revision"],"audio":"UklGRg==","loudnessMatched":matched});
        let reply = preview(&playback, req, reply).unwrap();
        PathBuf::from(reply["path"].as_str().unwrap())
    };
    let found = |req: &Value| ready(tmp.path(), req).unwrap();
    let (editor, full) = (ask("01", false, false), ask("01", true, false));
    let matched = ask("01", true, true);
    // An older computer answers a request for matched loudness with a plain mix.
    let plain = render(&matched, None);
    assert!(found(&matched).is_none() && found(&editor).is_none());
    let reply = found(&full).unwrap();
    assert_eq!(reply["path"], json!(plain));
    assert!(reply.get("loudnessMatched").is_none());
    // Each kind has a file of its own, and only a newer one of its kind replaces it.
    let level = render(&matched, Some(true));
    let exact = render(&editor, None);
    assert_eq!(found(&matched).unwrap()["loudnessMatched"], true);
    assert_eq!(found(&editor).unwrap()["path"], json!(exact));
    let newer = render(&ask("02", false, false), None);
    assert!(plain.exists() && level.exists() && newer.exists() && !exact.exists());
    // Asking again after a playback error goes to the computer.
    let mut again = full.clone();
    again["refresh"] = json!(true);
    assert!(found(&again).is_none());
}

#[test]
fn saved_songs_play_in_airplane_mode_while_the_phone_is_locked() {
    let _turn = turn();
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let playback = dir.join("Playback").join(phone(dir).id());
    let folder = playback.join("saved");
    let store = |revision: &str, reply: Value| {
        saved::store(&folder, saved::Item::read(&item(revision)).unwrap(), &reply)
    };
    let downloads = || call(dir, json!({"type":"core.downloads"}))["items"].clone();
    let play = |revision: &str| {
        call(
            dir,
            json!({"type":"preview","id":"ab","revision":revision,"listening":true,"offline":true,"matchLoudness":true,"refresh":true}),
        )
    };
    assert_eq!(downloads(), json!([]));
    assert_eq!(play("01")["message"], "This song is not downloaded.");
    store(
        "01",
        json!({"revision":"01","loudnessMatched":true,"audio":"UklGRg=="}),
    )
    .unwrap();
    // iOS locks the device file with the phone.
    let (open, locked) = (dir.join("connect.json"), dir.join("locked"));
    fs::rename(&open, &locked).unwrap();
    let mut first = item("01");
    first["offline"] = json!(true);
    first["matchLoudness"] = json!(true);
    first["bytes"] = json!(4);
    assert_eq!(downloads(), json!([first]));
    let mix = play("01");
    assert_eq!(
        (sound(&mix), &mix["loudnessMatched"]),
        (b"RIFF".to_vec(), &json!(true))
    );
    // Only the version that was saved, and never another one instead.
    assert_eq!(play("02")["type"], "error");
    // A failed update leaves it as it was.
    for bad in [
        json!({"revision":"03","audio":"UklGRg=="}),
        json!({"revision":"02"}),
        json!({"revision":"02","audio":"UklG!"}),
        json!({"revision":"02","format":"flac","audio":"UklGRg=="}),
    ] {
        assert!(store("02", bad).is_err());
        assert_eq!((downloads(), files(&folder)), (json!([first]), 2));
    }
    assert_eq!(play("01"), mix);
    // The cache of recent mixes can go at any time.
    let reply = json!({"revision":"01","audio":"UklGRg=="});
    preview(&playback, &json!({"id":"ab","listening":true}), reply).unwrap();
    fs::remove_dir_all(playback.join("previews")).unwrap();
    assert_eq!(sound(&play("01")), b"RIFF");
    // An update takes its place. This one is from a computer that cannot match loudness.
    store("02", json!({"revision":"02","audio":"UklGRg=="})).unwrap();
    let mix = play("02");
    assert!(mix.get("loudnessMatched").is_none());
    assert_eq!(downloads()[0]["matchLoudness"], false);
    assert_eq!(
        (play("01")["type"].as_str(), files(&folder)),
        (Some("error"), 2)
    );
    // A mix that is not whole does not count.
    fs::write(mix["path"].as_str().unwrap(), b"RI").unwrap();
    assert_eq!(
        (downloads(), &play("02")["type"]),
        (json!([]), &json!("error"))
    );
    let remove = |id: &str| call(dir, json!({"type":"core.remove","id":id}))["type"].clone();
    assert_eq!((remove("../ab"), files(&folder)), (json!("error"), 2));
    assert_eq!((remove("ab"), files(&folder)), (json!("result"), 0));
    assert_eq!(remove("ab"), "result");
    // None of this needed the network.
    assert!(CLIENT.blocking_lock().is_none());
    store("02", json!({"revision":"02","audio":"UklGRg=="})).unwrap();
    fs::rename(locked, open).unwrap();
    assert_eq!(call(dir, json!({"type":"core.unlink"}))["type"], "result");
    assert!(!playback.exists());
    assert_eq!(play("02")["message"], "Pair with a computer first.");
}

#[test]
fn a_saved_song_is_named_by_ids_and_never_by_a_path() {
    for (key, value) in [
        ("id", json!("../ab")),
        ("id", json!("")),
        ("revision", json!("12/34")),
        ("name", json!("a".repeat(257))),
        ("name", Value::Null),
        ("bpm", json!("fast")),
    ] {
        let mut bad = item("01");
        bad[key] = value;
        assert!(saved::Item::read(&bad).is_err(), "{bad}");
    }
    // A card that points outside its folder is ignored.
    let tmp = tempfile::tempdir().unwrap();
    let folder = tmp.path().join("saved");
    fs::create_dir(&folder).unwrap();
    fs::write(tmp.path().join("secret.wav"), b"RIFF").unwrap();
    let mut other = item("01");
    other["bytes"] = json!(4);
    let card = json!({"file":"../secret.wav","item":other});
    fs::write(folder.join("ab.json"), card.to_string()).unwrap();
    assert!(saved::find(&folder, "ab").is_none());
    assert!(saved::list(&folder).unwrap().is_empty());
}

#[test]
fn local_ffi() {
    let _turn = turn();
    let tmp = tempfile::tempdir().unwrap();
    let call = |req: Value| call(tmp.path(), req);
    let rt = Runtime::new().unwrap();
    let host = rt.block_on(async {
        Endpoint::builder(presets::N0)
            .relay_mode(iroh::RelayMode::Disabled)
            .clear_address_lookup()
            .alpns(vec![ALPN.to_vec()])
            .bind()
            .await
            .unwrap()
    });
    DIRECT.set(host.addr()).unwrap();
    let id = host.id();
    let code = format!(
        "vibe1-{}",
        B64.encode([id.as_bytes().as_slice(), &[9; 16]].concat())
    );
    let server = rt.spawn(async move {
        let mut peer = None;
        // Hold the replies alive until the caller receives them. Waiting for a
        // peer that already dropped its endpoint can cost a full idle timeout.
        let mut connections = Vec::new();
        let mut kept = Vec::new();
        for (request, reply) in [
            (
                json!({"type":"pair","ticket":B64.encode([9;16])}),
                json!({"type":"result"}),
            ),
            (
                json!({"type":"list"}),
                json!({"type":"result","items":[],"multiplex":true}),
            ),
        ] {
            let conn = host.accept().await.unwrap().await.unwrap();
            assert_eq!(*peer.get_or_insert(conn.remote_id()), conn.remote_id());
            let (mut tx, mut rx) = conn.accept_bi().await.unwrap();
            assert_eq!(
                serde_json::from_slice::<Value>(&rx.read_to_end(512).await.unwrap()).unwrap(),
                request
            );
            tx.write_all(reply.to_string().as_bytes()).await.unwrap();
            tx.finish().unwrap();
            if request["type"] == "list" {
                let song = r#"{"type":"result","song":{"id":"ab","revision":"12"}}"#;
                for (op, reply) in [
                    ("song", song),
                    ("song", song),
                    (
                        "preview",
                        r#"{"type":"result","revision":"12","audio":"UklGRg=="}"#,
                    ),
                    (
                        "preview",
                        r#"{"type":"result","revision":"12","loudnessMatched":true,"audio":"UklGRg=="}"#,
                    ),
                    (
                        "preview",
                        r#"{"type":"error","message":"The song changed. Refresh the project list."}"#,
                    ),
                ] {
                    let (mut tx, mut rx) = conn.accept_bi().await.unwrap();
                    let req: Value =
                        serde_json::from_slice(&rx.read_to_end(512).await.unwrap()).unwrap();
                    assert_eq!(req["type"], op);
                    if req["listening"] == true {
                        kept.push(req);
                    }
                    tx.write_all(reply.as_bytes()).await.unwrap();
                    tx.finish().unwrap();
                }
            }
            connections.push(conn);
        }
        (host, connections, kept)
    });
    // Nothing could play what an older pairing saved, so a new one removes it.
    let old = tmp.path().join("Playback").join(phone(tmp.path()).id());
    fs::create_dir_all(old.join("saved")).unwrap();
    assert_eq!(
        call(json!({"type":"core.pair","code":code})),
        json!({"type":"result"})
    );
    assert!(!old.exists());
    assert_eq!(call(json!({"type":"core.status"}))["host"], id.to_string());
    assert_eq!(
        call(json!({"type":"list"})),
        json!({"type":"result","items":[],"multiplex":true})
    );
    let song = call(json!({"type":"song","id":"ab"}));
    assert_eq!(song["song"]["revision"], "12");
    assert_eq!(call(json!({"type":"core.cachedSong","id":"ab"})), song);
    assert_eq!(
        call(json!({"type":"song","id":"ab","knownRevision":"12"}))["unchanged"],
        true
    );
    assert!(call(json!({"type":"core.cachedSong","id":"../ab"}))["message"].is_string());
    // The saved pairing can become inaccessible between tracks on iPhone.
    let saved = tmp.path().join("connect.json");
    let locked = tmp.path().join("locked");
    fs::rename(&saved, &locked).unwrap();
    let req = json!({"type":"preview","id":"ab","revision":"12"});
    let mix = call(req.clone());
    assert_eq!(fs::read(mix["path"].as_str().unwrap()).unwrap(), b"RIFF");
    assert_eq!(call(req.clone())["path"], mix["path"]);
    assert_eq!(call(json!({"type":"song.edit"}))["type"], "error");
    // Downloads go on too, and one that fails leaves the copy that is here.
    let keep = |revision: &str| {
        call(
            json!({"type":"core.keep","item":item(revision),"matchLoudness":true,"accept":["flac","wav"]}),
        )
    };
    let first = keep("12")["item"].clone();
    assert_eq!(
        (&first["offline"], &first["matchLoudness"], &first["bytes"]),
        (&json!(true), &json!(true), &json!(4))
    );
    let changed = keep("13");
    assert_eq!(changed["type"], "error");
    assert!(
        changed["message"]
            .as_str()
            .unwrap()
            .contains("song changed")
    );
    assert_eq!(
        call(json!({"type":"core.downloads"}))["items"],
        json!([first])
    );
    fs::rename(locked, saved).unwrap();
    assert!(rt.block_on(SESSION.lock()).is_some());
    assert_eq!(call(json!({"type":"core.resume"}))["type"], "result");
    assert!(rt.block_on(SESSION.lock()).is_none());
    // An answer that arrives after unlinking belongs to nobody.
    let client = rt.block_on(Client::get(tmp.path(), "preview")).unwrap();
    assert!(rt.block_on(same_pairing(tmp.path(), &client)).is_ok());
    assert_eq!(call(json!({"type":"core.unlink"}))["type"], "result");
    assert!(rt.block_on(same_pairing(tmp.path(), &client)).is_err());
    assert_eq!(call(req)["type"], "error");
    let (_host, _connections, kept) = rt.block_on(server).unwrap();
    let asked = |revision: &str| json!({"type":"preview","id":"ab","revision":revision,"listening":true,"matchLoudness":true,"accept":["flac","wav"]});
    assert_eq!(kept, [asked("12"), asked("13")]);
    fs::remove_dir(tmp.path().join("Playback")).unwrap(); // empty, like the initial Swift setup
    assert_eq!(fs::read_dir(tmp.path()).unwrap().count(), 0);
    assert_eq!(
        call(json!({"type":"list"}))["message"],
        "Pair with a computer first."
    );
}
