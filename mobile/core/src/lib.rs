use anyhow::{Context, Result, ensure};
#[cfg(test)]
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use iroh::{Endpoint, EndpointId, SecretKey, endpoint::Connection, endpoint::presets};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    ffi::{CStr, CString, c_char},
    fs,
    io::{BufWriter, Cursor, ErrorKind, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    sync::{
        Arc, OnceLock,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};
use tokio::{runtime::Runtime, sync::Mutex, time::timeout};

#[path = "../../../shared/connect.rs"]
mod wire;
#[cfg(test)]
use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64;
mod saved;
use wire::{ALPN, LIMIT, OFFLINE, parse};
static RT: OnceLock<Runtime> = OnceLock::new();
static CLIENT: Mutex<Option<Client>> = Mutex::const_new(None);
static SESSION: Mutex<Option<(EndpointId, Connection)>> = Mutex::const_new(None);
type Progress = Arc<AtomicUsize>;
static DOWNLOADS: std::sync::LazyLock<std::sync::Mutex<std::collections::HashMap<u64, Progress>>> =
    std::sync::LazyLock::new(Default::default);
/// Pairing and unlinking replace the device file. Requests only read it.
static IDENTITY: tokio::sync::RwLock<()> = tokio::sync::RwLock::const_new(());
/// The pairing a folder belongs to. iOS locks the device file with the phone, and
/// songs that are already here must still play.
static PAIRED: std::sync::Mutex<Option<(PathBuf, String)>> = std::sync::Mutex::new(None);
/// One mix is written, and older ones removed, at a time.
static PREVIEWS: std::sync::Mutex<()> = std::sync::Mutex::new(());
/// Auditions share the song revision with the mix, so they are named apart.
const SNIPPET: &str = "snippet-";
#[cfg(test)]
static DIRECT: OnceLock<iroh::EndpointAddr> = OnceLock::new();

#[derive(Serialize, Deserialize)]
struct Device {
    key: [u8; 32],
    host: EndpointId,
}

impl Device {
    fn read(dir: &Path) -> Result<Option<Self>> {
        match fs::read(dir.join("connect.json")) {
            Ok(bytes) => {
                let device: Self = serde_json::from_slice(&bytes)?;
                device.remember(dir);
                Ok(Some(device))
            }
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e.into()),
        }
    }
    fn id(&self) -> String {
        SecretKey::from_bytes(&self.key).public().to_string()
    }
    fn remember(&self, dir: &Path) {
        *PAIRED.lock().unwrap_or_else(|e| e.into_inner()) = Some((dir.into(), self.id()));
    }
    /// Where this pairing keeps sound. It opens while the phone is locked.
    fn playback(dir: &Path) -> Result<PathBuf> {
        let known = PAIRED.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let id = match known {
            Some((root, id)) if root == dir => id,
            _ => Self::read(dir)?
                .context("Pair with a computer first.")?
                .id(),
        };
        Ok(dir.join("Playback").join(id))
    }
    /// Removes the songs and mixes of this pairing.
    fn forget(&self, dir: &Path) {
        let _ = fs::remove_dir_all(dir.join(self.id()));
        let _ = fs::remove_dir_all(dir.join("Playback").join(self.id()));
    }
}

#[derive(Clone)]
struct Client {
    root: PathBuf,
    host: EndpointId,
    ep: Endpoint,
    multiplex: Arc<std::sync::atomic::AtomicBool>,
}

impl Client {
    async fn open(dir: &Path, device: &Device) -> Result<Self> {
        let key = SecretKey::from_bytes(&device.key);
        let mut builder = Endpoint::builder(presets::N0).secret_key(key);
        if let Ok(url) = std::env::var("VIBE_RELAY_URL") {
            builder = builder.relay_mode(iroh::RelayMode::Custom(
                url.parse::<iroh::RelayUrl>()?.into(),
            ));
        }
        #[cfg(test)]
        if DIRECT.get().is_some() {
            builder = builder
                .relay_mode(iroh::RelayMode::Disabled)
                .clear_address_lookup();
        }
        Ok(Self {
            root: dir.into(),
            host: device.host,
            multiplex: Default::default(),
            ep: builder.bind().await.context(OFFLINE)?,
        })
    }

    // Reuse the already paired endpoint for playback while iOS protects the
    // device file. Keep writes, status and new sessions tied to that file.
    async fn get(dir: &Path, op: &str) -> Result<Self> {
        let mut current = CLIENT.lock().await;
        let live = current.as_ref().filter(|c| c.root == dir);
        if matches!(op, "song" | "preview")
            && let Some(c) = live
        {
            return Ok(c.clone());
        }
        let device = Device::read(dir)?.context("Pair with a computer first.")?;
        if let Some(c) = live
            && c.host == device.host
            && c.ep.id() == SecretKey::from_bytes(&device.key).public()
        {
            return Ok(c.clone());
        }
        let client = Self::open(dir, &device).await?;
        *current = Some(client.clone());
        Ok(client)
    }
    fn playback(&self) -> PathBuf {
        self.root.join("Playback").join(self.ep.id().to_string())
    }
}

fn safe_to_retry(op: &str) -> bool {
    matches!(
        op,
        "song"
            | "list"
            | "score"
            | "preview"
            | "snippet"
            | "usage"
            | "rack"
            | "speech.status"
            | "producer.thread"
            | "producer.threads"
            | "producer.options"
    )
}

// A suspended app can return with a dead path and a still-open connection.
// Let outstanding transfers finish, but dial afresh on the next request.
async fn resume() {
    SESSION.lock().await.take();
    let client = CLIENT.lock().await.clone();
    if let Some(client) = client {
        client.ep.network_change().await;
    }
}

async fn remote(client: &Client, body: &[u8], progress: Option<&Progress>) -> Result<Value> {
    ensure!(body.len() <= LIMIT, "Request too large.");
    let ep = &client.ep;
    let addr = iroh::EndpointAddr::from(client.host);
    #[cfg(test)]
    let addr = DIRECT.get().cloned().unwrap_or(addr);
    // Older hosts serve one request per connection. Only pool after a host opts in.
    let previous = SESSION
        .lock()
        .await
        .as_ref()
        .filter(|(id, c)| *id == ep.id() && c.remote_id() == client.host)
        .map(|(_, c)| c.clone());
    if let Some(conn) = previous.filter(|c| c.close_reason().is_none()) {
        #[derive(serde::Deserialize)]
        struct Request<'a> {
            r#type: &'a str,
        }
        let op = serde_json::from_slice::<Request>(body)?.r#type;
        let mut started = false;
        let exchange =
            wire::exchange_tracking(&conn, body, progress.map(AsRef::as_ref), &mut started);
        let reply = if safe_to_retry(op) && !matches!(op, "preview" | "score" | "snippet") {
            timeout(wire::CONNECT_TIMEOUT, exchange)
                .await
                .unwrap_or_else(|_| Err(anyhow::anyhow!(OFFLINE)))
        } else {
            exchange.await
        };
        match reply {
            Ok(reply) => return Ok(reply),
            Err(e) => {
                // Never replay a write. The host might have received it before the drop.
                let mut session = SESSION.lock().await;
                if session
                    .as_ref()
                    .is_some_and(|(_, c)| c.stable_id() == conn.stable_id())
                {
                    session.take();
                }
                if started && !safe_to_retry(op) {
                    return Err(e);
                }
            }
        }
    }
    let conn = timeout(wire::CONNECT_TIMEOUT, ep.connect(addr, ALPN))
        .await
        .context(OFFLINE)?
        .context(OFFLINE)?;
    let reply = wire::exchange(&conn, body, progress.map(AsRef::as_ref)).await?;
    if reply.get("items").is_some() || reply.get("multiplex").is_some() {
        client
            .multiplex
            .store(reply["multiplex"] == true, Ordering::Relaxed);
    }
    if client.multiplex.load(Ordering::Relaxed) {
        *SESSION.lock().await = Some((ep.id(), conn));
    } else {
        conn.close(0u32.into(), b"done");
    }
    Ok(reply)
}

fn save(path: &Path, bytes: &[u8]) -> Result<()> {
    let mut tmp = tempfile::NamedTempFile::new_in(path.parent().context("Invalid path")?)?;
    tmp.write_all(bytes)?;
    tmp.persist(path)?;
    Ok(())
}

fn valid(s: &str) -> bool {
    !s.is_empty() && s.len() <= 64 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

fn wav_header(channels: u16, sample_rate: u32, data_bytes: u32) -> [u8; 44] {
    let block_align = channels * 2;
    let byte_rate = sample_rate * u32::from(block_align);
    let mut h = [0u8; 44];
    h[0..4].copy_from_slice(b"RIFF");
    h[4..8].copy_from_slice(&(36u32.saturating_add(data_bytes)).to_le_bytes());
    h[8..12].copy_from_slice(b"WAVE");
    h[12..16].copy_from_slice(b"fmt ");
    h[16..20].copy_from_slice(&16u32.to_le_bytes());
    h[20..22].copy_from_slice(&1u16.to_le_bytes());
    h[22..24].copy_from_slice(&channels.to_le_bytes());
    h[24..28].copy_from_slice(&sample_rate.to_le_bytes());
    h[28..32].copy_from_slice(&byte_rate.to_le_bytes());
    h[32..34].copy_from_slice(&block_align.to_le_bytes());
    h[34..36].copy_from_slice(&16u16.to_le_bytes());
    h[36..40].copy_from_slice(b"data");
    h[40..44].copy_from_slice(&data_bytes.to_le_bytes());
    h
}

/// Decodes a FLAC preview into a local 16-bit PCM WAV so iOS AVPlayer and
/// MTAudioProcessingTap (metering) always play reliably while keeping transfers small.
fn flac_to_wav(flac: Vec<u8>, out: &mut fs::File) -> Result<()> {
    use symphonia::core::{
        audio::SampleBuffer, codecs::DecoderOptions, errors::Error as SymphoniaError,
        formats::FormatOptions, io::MediaSourceStream, meta::MetadataOptions, probe::Hint,
    };
    let mss = MediaSourceStream::new(Box::new(Cursor::new(flac)), Default::default());
    let mut hint = Hint::new();
    hint.with_extension("flac");
    let mut probed = symphonia::default::get_probe().format(
        &hint,
        mss,
        &FormatOptions::default(),
        &MetadataOptions::default(),
    )?;
    let track = probed
        .format
        .default_track()
        .context("FLAC preview has no audio track")?;
    let track_id = track.id;
    let params = track.codec_params.clone();
    let sample_rate = params.sample_rate.unwrap_or(48_000);
    let mut channels = params.channels.map_or(2u16, |c| c.count() as u16);
    let mut decoder = symphonia::default::get_codecs().make(&params, &DecoderOptions::default())?;
    out.write_all(&[0u8; 44])?;
    let mut writer = BufWriter::new(&mut *out);
    let mut sample_buf: Option<SampleBuffer<i16>> = None;
    let mut data_bytes: u32 = 0;
    loop {
        let packet = match probed.format.next_packet() {
            Ok(p) => p,
            Err(SymphoniaError::IoError(e)) if e.kind() == ErrorKind::UnexpectedEof => break,
            Err(e) => return Err(e.into()),
        };
        if packet.track_id() != track_id {
            continue;
        }
        let decoded = decoder.decode(&packet)?;
        let spec = *decoded.spec();
        channels = spec.channels.count() as u16;
        let capacity = decoded.capacity() as u64;
        let buf = sample_buf.get_or_insert_with(|| SampleBuffer::<i16>::new(capacity, spec));
        if buf.capacity() < decoded.frames() * spec.channels.count() {
            *buf = SampleBuffer::<i16>::new(capacity, spec);
        }
        buf.copy_interleaved_ref(decoded);
        for &sample in buf.samples() {
            writer.write_all(&sample.to_le_bytes())?;
            data_bytes = data_bytes.saturating_add(2);
        }
    }
    writer.flush()?;
    drop(writer);
    ensure!(data_bytes > 0, "FLAC preview decoded no audio");
    out.seek(SeekFrom::Start(0))?;
    out.write_all(&wav_header(channels, sample_rate, data_bytes))?;
    out.flush()?;
    Ok(())
}

fn writing() -> std::sync::MutexGuard<'static, ()> {
    PREVIEWS.lock().unwrap_or_else(|e| e.into_inner())
}
/// Decodes a reply straight into its file. A long mix can be hundreds of MB.
fn write_audio(reply: &Value, out: &mut fs::File) -> Result<()> {
    let audio = reply["audio"]
        .as_str()
        .context("The computer sent no audio.")?;
    let mut source = base64::read::DecoderReader::new(audio.as_bytes(), &STANDARD);
    match reply["format"].as_str().unwrap_or("wav") {
        "flac" => {
            let mut flac = Vec::new();
            source.read_to_end(&mut flac)?;
            flac_to_wav(flac, out)
        }
        "wav" => {
            std::io::copy(&mut source, out)?;
            Ok(())
        }
        _ => anyhow::bail!("Unsupported preview format."),
    }
}
/// The editor's mix ends exactly where it loops. Listening has the release of the
/// last notes, as it is or at matched loudness. Each is a file of its own.
fn mix_name(id: &str, rev: &str, listening: bool, matched: bool) -> String {
    let kind = match (listening, matched) {
        (false, _) => "",
        (true, false) => "-full",
        (true, true) => "-matched",
    };
    format!("{id}-{rev}{kind}.wav")
}
/// The song and kind of a cached mix.
fn mix_parts(name: &str) -> Option<(&str, &str)> {
    let stem = name
        .strip_suffix(".wav")
        .or_else(|| name.strip_suffix(".flac"))?;
    let (id, rest) = stem.split_once('-')?;
    let (rev, kind) = rest.split_once('-').unwrap_or((rest, ""));
    (valid(id) && valid(rev) && matches!(kind, "" | "full" | "matched")).then_some((id, kind))
}
/// A mix that is already on the phone. A saved one never needs the computer.
fn ready(dir: &Path, req: &Value) -> Result<Option<Value>> {
    let id = req["id"].as_str().unwrap_or_default();
    let rev = req["revision"].as_str().unwrap_or_default();
    let playback = Device::playback(dir)?;
    let (path, matched) = if req["offline"] == true {
        let (item, path) =
            saved::find(&playback.join("saved"), id).context("This song is not downloaded.")?;
        ensure!(
            item.revision == rev,
            "This download was replaced by another version."
        );
        (path, item.match_loudness)
    } else {
        let listening = req["listening"] == true;
        let matched = listening && req["matchLoudness"] == true;
        let name = mix_name(id, rev, listening, matched);
        let path = playback.join("previews").join(name);
        if req["refresh"] == true || !valid(id) || !valid(rev) || !path.is_file() {
            return Ok(None);
        }
        let _guard = writing();
        let Ok(cached) = fs::File::open(&path) else {
            return Ok(None);
        };
        let _ = cached.set_modified(std::time::SystemTime::now());
        (path, matched)
    };
    let mut reply = json!({"type":"result","path":path,"revision":rev,"format":"wav"});
    if matched {
        reply["loudnessMatched"] = json!(true);
    }
    Ok(Some(reply))
}

fn preview(dir: &Path, req: &Value, mut reply: Value) -> Result<Value> {
    if reply["audio"].is_string() {
        let id = req["id"].as_str().context("Missing song id")?;
        let rev = reply["revision"].as_str().context("Missing revision")?;
        ensure!(valid(id) && valid(rev), "Invalid preview name");
        let _write = writing();
        let folder = dir.join("previews");
        fs::create_dir_all(&folder)?;
        let mut tmp = tempfile::NamedTempFile::new_in(&folder)?;
        write_audio(&reply, tmp.as_file_mut())?;
        // A snippet shares the song revision with the mix and every other
        // audition. Give each render a fresh URL so players can't reuse A for B.
        let snippet = req["type"] == "snippet";
        let path = if snippet {
            tempfile::Builder::new()
                .prefix(SNIPPET)
                .suffix(".wav")
                .tempfile_in(&folder)?
                .into_temp_path()
                .keep()?
        } else {
            // An older computer sends the mix as it is, whatever was asked for.
            let matched = reply["loudnessMatched"] == true;
            folder.join(mix_name(id, rev, req["listening"] == true, matched))
        };
        tmp.persist(&path)?;
        // A successful transfer is usable even if an older file is locked.
        let _ = trim_previews(&folder, &path, snippet, 512 * 1024 * 1024);
        reply["format"] = json!("wav");
        reply["path"] = json!(path);
        reply.as_object_mut().unwrap().remove("audio");
    }
    Ok(reply)
}

/// Keep the most recent song and its neighbours even if they alone exceed
/// the byte budget. A playlist must not leave a WAV for every song on disk.
fn trim_previews(folder: &Path, keep: &Path, snippet: bool, limit: u64) -> Result<()> {
    let newest = keep.file_name().and_then(|name| name.to_str());
    let newest = newest.and_then(mix_parts);
    let mut files = Vec::new();
    for entry in fs::read_dir(folder)?.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if !entry.file_type()?.is_file() {
            continue;
        }
        if snippet {
            if !name.starts_with(SNIPPET) || !name.ends_with(".wav") {
                continue;
            }
        } else {
            let parts = mix_parts(&name);
            if parts.is_none() {
                continue;
            }
            // The editor must not take away the version a playlist is playing.
            if parts == newest && entry.path() != keep {
                let _ = fs::remove_file(entry.path());
                continue;
            }
        }
        let meta = entry.metadata()?;
        files.push((
            entry.path() == keep,
            meta.modified()?,
            entry.path(),
            meta.len(),
        ));
    }
    files.sort_unstable();
    let mut used = 0u64;
    for (i, (_, _, file, size)) in files.into_iter().rev().enumerate() {
        used = used.saturating_add(size);
        if i >= 4 && (snippet || used > limit) {
            let _ = fs::remove_file(file);
        }
    }
    Ok(())
}

/// Asks the computer, and counts what arrives for core.progress.
async fn fetch(client: &Client, body: &[u8], req: &Value) -> Result<Value> {
    let transfer = req["transfer"].as_u64().map(Transfer);
    let count = transfer.as_ref().map(|t| {
        let count = Progress::default();
        DOWNLOADS.lock().unwrap().insert(t.0, count.clone());
        count
    });
    remote(client, body, count.as_ref()).await
}
/// Holds the pairing an answer came from while it is stored.
async fn same_pairing(
    dir: &Path,
    client: &Client,
) -> Result<tokio::sync::RwLockReadGuard<'static, ()>> {
    let identity = IDENTITY.read().await;
    ensure!(
        CLIENT
            .lock()
            .await
            .as_ref()
            .is_some_and(|c| c.ep.id() == client.ep.id() && c.root == dir && c.host == client.host),
        "This pairing has changed."
    );
    Ok(identity)
}

struct Transfer(u64);
impl Drop for Transfer {
    fn drop(&mut self) {
        DOWNLOADS.lock().unwrap().remove(&self.0);
    }
}

async fn handle(dir: &Path, body: &[u8]) -> Result<Value> {
    let req: Value = serde_json::from_slice(body)?;
    let path = dir.join("connect.json");
    let ok = json!({"type":"result"});
    match req["type"].as_str() {
        Some("core.resume") => {
            resume().await;
            Ok(ok)
        }
        Some("core.progress") => {
            let token = req["transfer"].as_u64().context("Missing transfer")?;
            let active = DOWNLOADS.lock().unwrap();
            Ok(
                json!({"type":"result","bytes":active.get(&token).map(|c|c.load(Ordering::Relaxed)).unwrap_or(0)}),
            )
        }
        Some("core.unlink") => {
            let _identity = IDENTITY.write().await;
            let paired = Device::read(dir).ok().flatten();
            if let Err(e) = fs::remove_file(path)
                && e.kind() != ErrorKind::NotFound
            {
                return Err(e.into());
            }
            if let Some(device) = paired {
                device.forget(dir);
            }
            *PAIRED.lock().unwrap_or_else(|e| e.into_inner()) = None;
            if let Some((_, session)) = SESSION.lock().await.take() {
                session.close(0u32.into(), b"unlinked");
            }
            *CLIENT.lock().await = None;
            Ok(ok)
        }
        Some("core.pair") => {
            let _identity = IDENTITY.write().await;
            let (host, ticket) = parse(req["code"].as_str().unwrap_or_default())?;
            let mut key = [0; 32];
            getrandom::fill(&mut key).map_err(|e| anyhow::anyhow!("{e}"))?;
            let device = Device { key, host };
            fs::create_dir_all(dir)?;
            let pair = serde_json::to_vec(&json!({"type":"pair","ticket":ticket}))?;
            let paired = Client::open(dir, &device).await?;
            let reply = remote(&paired, &pair, None).await?;
            if reply["type"] == "error" {
                return Ok(reply);
            }
            ensure!(reply["type"] == "result", "Invalid pairing response.");
            let old = Device::read(dir).ok().flatten();
            save(&path, &serde_json::to_vec(&device)?)?;
            device.remember(dir);
            // Nothing could open what an older pairing left.
            if let Some(old) = old {
                old.forget(dir);
            }
            *CLIENT.lock().await = Some(paired);
            Ok(ok)
        }
        Some("core.status" | "core.cachedSong") => {
            let _identity = IDENTITY.read().await;
            let device = Device::read(dir)?;
            if req["type"] == "core.status" {
                return Ok(
                    json!({"type":"result","paired":device.is_some(),"host":device.map(|d|d.host)}),
                );
            }
            let device = device.context("Pair with a computer first.")?;
            let id = req["id"].as_str().unwrap_or_default();
            ensure!(valid(id), "Invalid song id");
            let song = fs::read(dir.join(device.id()).join(format!("{id}.json")))
                .ok()
                .and_then(|data| serde_json::from_slice::<Value>(&data).ok());
            Ok(json!({"type":"result","song":song}))
        }
        Some("core.downloads") => {
            let _identity = IDENTITY.read().await;
            let items = saved::list(&Device::playback(dir)?.join("saved"))?;
            Ok(json!({"type":"result","items":items}))
        }
        Some("core.remove") => {
            let _identity = IDENTITY.read().await;
            let id = req["id"].as_str().unwrap_or_default();
            saved::remove(&Device::playback(dir)?.join("saved"), id)?;
            Ok(ok)
        }
        Some("core.keep") => {
            let item = saved::Item::read(&req["item"])?;
            let identity = IDENTITY.read().await;
            let client = Client::get(dir, "preview").await?;
            drop(identity);
            let ask = serde_json::to_vec(&item.request(&req))?;
            let reply = fetch(&client, &ask, &req).await?;
            if reply["type"] == "error" {
                return Ok(reply);
            }
            let _identity = same_pairing(dir, &client).await?;
            let item = saved::store(&client.playback().join("saved"), item, &reply)?;
            Ok(json!({"type":"result","item":item}))
        }
        _ => {
            let op = req["type"].as_str().unwrap_or_default();
            let id = req["id"].as_str().unwrap_or_default();
            let identity = IDENTITY.read().await;
            if op == "preview"
                && let Some(reply) = ready(dir, &req)?
            {
                return Ok(reply);
            }
            let client = Client::get(dir, op).await?;
            drop(identity);
            let reply = fetch(&client, body, &req).await?;
            if !matches!(op, "song" | "song.edit" | "preview" | "snippet") {
                return Ok(reply);
            }
            let _identity = same_pairing(dir, &client).await?;
            if matches!(op, "song" | "song.edit") && valid(id) && reply["song"]["id"] == id {
                if op == "song"
                    && req["knownRevision"].is_string()
                    && req["knownRevision"] == reply["song"]["revision"]
                {
                    return Ok(json!({"type":"result","unchanged":true}));
                }
                // Cache failure must not turn an applied edit into an apparent failure.
                let folder = dir.join(client.ep.id().to_string());
                let summary = folder.join(format!("{id}.json"));
                if fs::create_dir_all(&folder).is_ok() {
                    let _ = save(&summary, &serde_json::to_vec(&reply["song"])?);
                }
            }
            preview(&client.playback(), &req, reply)
        }
    }
}

/// # Safety
/// Both arguments must point to valid NUL-terminated UTF-8 strings for the call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vibe_call(dir: *const c_char, request_json: *const c_char) -> *mut c_char {
    let response = std::panic::catch_unwind(|| -> Result<Value> {
        ensure!(
            !dir.is_null() && !request_json.is_null(),
            "Missing argument"
        );
        let dir = Path::new(unsafe { CStr::from_ptr(dir) }.to_str()?);
        let body = unsafe { CStr::from_ptr(request_json) }.to_bytes();
        let rt = RT.get_or_init(|| {
            tokio::runtime::Builder::new_multi_thread()
                .enable_all()
                .worker_threads(2)
                .build()
                .expect("runtime")
        });
        rt.block_on(async {
            timeout(Duration::from_secs(120), handle(dir, body))
                .await
                .context(OFFLINE)?
        })
    })
    .unwrap_or_else(|_| Err(anyhow::anyhow!("Vibe Connect failed.")))
    .unwrap_or_else(|e| json!({"type":"error","message":e.to_string()}));
    CString::new(response.to_string())
        .expect("JSON escapes NUL")
        .into_raw()
}

/// # Safety
/// Pass a pointer returned by vibe_call exactly once, or null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vibe_free(ptr: *mut c_char) {
    if !ptr.is_null() {
        drop(unsafe { CString::from_raw(ptr) });
    }
}
#[cfg(test)]
mod tests;
