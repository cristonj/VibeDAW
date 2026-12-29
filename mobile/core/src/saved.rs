//! Songs kept on the phone until someone removes them. Each is one mix and a card
//! that describes it. The cache of recent mixes beside them can be emptied any time.
use super::*;
use serde_json::Number;

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Item {
    id: String,
    name: String,
    pub(super) revision: String,
    bpm: Number,
    updated_at: Number,
    #[serde(default)]
    offline: bool,
    #[serde(default)]
    pub(super) match_loudness: bool,
    #[serde(default)]
    bytes: u64,
}
impl Item {
    pub(super) fn read(item: &Value) -> Result<Self> {
        let item: Self = serde_json::from_value(item.clone()).context("Invalid song")?;
        ensure!(
            valid(&item.id) && valid(&item.revision) && item.name.len() <= 256,
            "Invalid song"
        );
        Ok(item)
    }
    /// What to ask the computer for: this exact version, to the end of its last sound.
    pub(super) fn request(&self, req: &Value) -> Value {
        json!({
            "type": "preview",
            "id": self.id,
            "revision": self.revision,
            "listening": true,
            "matchLoudness": req["matchLoudness"] == true,
            "accept": req["accept"],
        })
    }
}
/// `file` is only a name, because iOS can move the app's folder in an update.
#[derive(Serialize, Deserialize)]
struct Card {
    file: String,
    item: Item,
}

fn card(folder: &Path, id: &str) -> PathBuf {
    folder.join(format!("{id}.json"))
}
/// A saved song and its mix, if both are whole.
pub(super) fn find(folder: &Path, id: &str) -> Option<(Item, PathBuf)> {
    if !valid(id) {
        return None;
    }
    let Card { file, item } = serde_json::from_slice(&fs::read(card(folder, id)).ok()?).ok()?;
    let path = folder.join(file);
    let whole = item.id == id
        && path.parent() == Some(folder)
        && fs::metadata(&path).ok()?.len() == item.bytes;
    whole.then_some((item, path))
}
pub(super) fn list(folder: &Path) -> Result<Vec<Item>> {
    let files = match fs::read_dir(folder) {
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(vec![]),
        files => files?,
    };
    let mut items = vec![];
    for file in files {
        let name = file?.file_name();
        let id = name.to_str().and_then(|name| name.strip_suffix(".json"));
        items.extend(id.and_then(|id| find(folder, id)).map(|(item, _)| item));
    }
    items.sort_by_cached_key(|item| item.name.to_lowercase());
    Ok(items)
}
/// Puts a download in place of the song's older one, which stays whole until the
/// new card is written.
pub(super) fn store(folder: &Path, mut item: Item, reply: &Value) -> Result<Item> {
    ensure!(
        reply["revision"] == item.revision,
        "The song changed. Refresh the project list."
    );
    fs::create_dir_all(folder)?;
    let _write = writing();
    let mut mix = tempfile::Builder::new()
        .prefix(&format!("{}-", item.id))
        .suffix(".wav")
        .tempfile_in(folder)?;
    write_audio(reply, mix.as_file_mut())?;
    mix.as_file().sync_all()?;
    item.offline = true;
    // An older computer sends the mix as it is.
    item.match_loudness = reply["loudnessMatched"] == true;
    item.bytes = mix.as_file().metadata()?.len();
    let mix = mix.into_temp_path();
    let file = mix.file_name().and_then(|name| name.to_str());
    let file = file.context("Invalid path")?.to_owned();
    let new = Card { file, item };
    save(&card(folder, &new.item.id), &serde_json::to_vec(&new)?)?;
    mix.keep()?;
    clear(folder, &new.item.id, &new.file);
    Ok(new.item)
}
pub(super) fn remove(folder: &Path, id: &str) -> Result<()> {
    ensure!(valid(id), "Invalid song id");
    let _write = writing();
    match fs::remove_file(card(folder, id)) {
        Err(e) if e.kind() == ErrorKind::NotFound => {}
        done => done?,
    }
    clear(folder, id, "");
    Ok(())
}
/// Removes a song's other mixes, and what an interrupted download left behind.
fn clear(folder: &Path, id: &str, keep: &str) {
    let prefix = format!("{id}-");
    for file in fs::read_dir(folder).into_iter().flatten().flatten() {
        let name = file.file_name();
        let name = name.to_string_lossy();
        if name.starts_with(&prefix) && name != keep {
            let _ = fs::remove_file(file.path());
        }
    }
}
