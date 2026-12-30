//! Local, reusable settings. Never put clip IDs or project paths in a preset.
use super::*;
use anyhow::{Context as _, Result, ensure};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    io::Write,
    path::PathBuf,
    sync::{Arc, mpsc},
    thread,
};

const LIMIT: u64 = 4 * 1024 * 1024;
pub(super) const NAME: usize = 40;

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Saved {
    version: u8,
    chains: BTreeMap<String, Vec<Step>>,
    last: Vec<Step>,
    settings: Vec<Tool>,
}

impl Default for Saved {
    fn default() -> Self {
        Self {
            version: 1,
            chains: BTreeMap::new(),
            last: vec![],
            settings: vec![],
        }
    }
}

impl Saved {
    fn check(&self) -> Result<()> {
        ensure!(self.version == 1, "Unknown note chain format");
        ensure!(self.chains.len() <= 128, "Keep up to 128 note chains");
        for (name, steps) in &self.chains {
            ensure!(
                !name.is_empty()
                    && name == name.trim()
                    && name.chars().count() <= NAME
                    && !name.contains(char::is_control),
                "Choose a shorter name"
            );
            ensure!(
                (1..=MAX_STEPS).contains(&steps.len()),
                "Choose one to eight steps"
            );
        }
        ensure!(
            self.last.len() <= MAX_STEPS && self.settings.len() <= 64,
            "Too many steps"
        );
        for step in self.chains.values().flatten().chain(&self.last) {
            step.tool.check()?;
        }
        for tool in &self.settings {
            tool.check()?;
        }
        Ok(())
    }
}

/// One writer orders changes across tabs and finishes pending saves on exit.
/// Hold the inter-process lock across the stale-file check and atomic replace.
struct Writer {
    send: Option<mpsc::Sender<Arc<Saved>>>,
    reply: mpsc::Receiver<Result<Arc<Saved>>>,
    confirmed: Arc<Saved>,
    join: Option<thread::JoinHandle<()>>,
    pending: usize,
}

impl Writer {
    fn start(path: PathBuf, mut previous: Arc<Saved>) -> Self {
        let (tx, rx) = mpsc::channel::<Arc<Saved>>();
        let (answer, reply) = mpsc::channel();
        let confirmed = previous.clone();
        let join = thread::spawn(move || {
            while let Ok(next) = rx.recv() {
                if let Err(e) = Self::write(&path, &previous, &next) {
                    // All later snapshots were derived from this failed change.
                    let _ = answer.send(Err(e));
                    break;
                }
                previous = next;
                let _ = answer.send(Ok(previous.clone()));
            }
        });
        Self {
            send: Some(tx),
            reply,
            confirmed,
            join: Some(join),
            pending: 0,
        }
    }

    fn write(path: &std::path::Path, previous: &Saved, next: &Saved) -> Result<()> {
        std::fs::create_dir_all(path.parent().context("Missing settings folder")?)?;
        let lock = std::fs::File::options()
            .write(true)
            .create(true)
            .truncate(false)
            .open(path.with_extension("lock"))?;
        lock.try_lock()
            .context("Note chains are in use by another window")?;
        ensure!(
            Library::read(path)? == *previous,
            "Note chains changed elsewhere. Reopen Vibe before saving."
        );
        let data = serde_json::to_vec(next)?;
        ensure!(data.len() as u64 <= LIMIT, "The note chain library is full");
        crate::files::atomic(path, |file| Ok(file.write_all(&data)?))
    }
}
impl Drop for Writer {
    fn drop(&mut self) {
        self.send.take();
        if let Some(worker) = self.join.take() {
            let _ = worker.join();
        }
    }
}

#[derive(Default)]
pub(crate) struct Library {
    writer: Option<Writer>,
    saved: Arc<Saved>,
    pub(super) error: Option<String>,
    pub(super) draft: Option<Recipe>,
}

impl Library {
    pub fn load() -> Self {
        if cfg!(test) || std::env::var_os("VIBE_SCREENSHOT").is_some() {
            return Self::default();
        }
        match std::env::home_dir() {
            Some(home) => Self::open(home.join(".vibe/note-chains.json")),
            None => Self {
                error: Some("Home folder unavailable".into()),
                ..Default::default()
            },
        }
    }

    fn read(path: &std::path::Path) -> Result<Saved> {
        if !path.try_exists()? {
            return Ok(Saved::default());
        }
        let data: Saved = serde_json::from_slice(&crate::files::read_limited(path, LIMIT)?)?;
        data.check()?;
        Ok(data)
    }

    pub(crate) fn open(path: PathBuf) -> Self {
        match Self::read(&path) {
            Ok(saved) => {
                let saved = Arc::new(saved);
                Self {
                    writer: Some(Writer::start(path, saved.clone())),
                    saved,
                    ..Default::default()
                }
            }
            Err(_) => Self {
                error: Some("Could not read note-chains.json. Saving is off.".into()),
                ..Default::default()
            },
        }
    }

    pub(super) fn saving(&self) -> bool {
        self.writer.as_ref().is_some_and(|w| w.pending > 0)
    }

    pub(super) fn poll(&mut self) -> Option<String> {
        let writer = self.writer.as_mut()?;
        while writer.pending > 0 {
            let result = match writer.reply.try_recv() {
                Ok(result) => result,
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => {
                    writer.pending = 1;
                    Err(anyhow::anyhow!("Note chain writer stopped"))
                }
            };
            writer.pending -= 1;
            match result {
                Ok(saved) => writer.confirmed = saved,
                Err(e) => {
                    self.saved = writer.confirmed.clone();
                    writer.pending = 0;
                    let reason = format!("Could not save note chains. {e}");
                    self.error = Some(reason.clone());
                    return Some(reason);
                }
            }
        }
        None
    }

    #[cfg(test)]
    fn flush(&mut self) -> Result<()> {
        let limit = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while self.saving() {
            if let Some(e) = self.poll() {
                anyhow::bail!("{e}");
            }
            ensure!(std::time::Instant::now() < limit, "Save timed out");
            thread::yield_now();
        }
        Ok(())
    }

    fn change(&mut self, f: impl FnOnce(&mut Saved)) -> Result<()> {
        if let Some(reason) = &self.error {
            anyhow::bail!("{reason}");
        }
        let mut next = self.saved.clone();
        f(Arc::make_mut(&mut next));
        if self.saved == next {
            return Ok(());
        }
        next.check()?;
        if let Some(writer) = &mut self.writer {
            writer
                .send
                .as_ref()
                .context("Writer closed")?
                .send(next.clone())
                .map_err(|_| anyhow::anyhow!("Note chain writer stopped"))?;
            writer.pending += 1;
        }
        self.saved = next;
        Ok(())
    }

    pub(in crate::editor) fn rack_rhythm(&self) -> Rhythm {
        let Tool::Rhythm(r, _) = self.previous(rhythm()) else {
            unreachable!()
        };
        r
    }

    // The rack borrows the cycle, leaving articulation and Last note chain alone.
    pub(in crate::editor) fn remember_rhythm(&mut self, r: Rhythm) -> Result<()> {
        let Tool::Rhythm(_, gate) = self.previous(rhythm()) else {
            unreachable!()
        };
        self.change(|saved| {
            saved.settings.retain(|t| !matches!(t, Tool::Rhythm(..)));
            saved.settings.push(Tool::Rhythm(r, gate));
        })
    }

    pub(in crate::editor) fn cycles(&self) -> impl Iterator<Item = (String, Rhythm)> + '_ {
        self.chains().iter().flat_map(|(name, steps)| {
            steps
                .iter()
                .enumerate()
                .filter_map(move |(i, step)| match step.tool {
                    Tool::Rhythm(r, _) if step.enabled => {
                        Some((format!("{name} · step {}", i + 1), r))
                    }
                    _ => None,
                })
        })
    }

    pub(super) fn remember(&mut self, steps: &[Step]) -> Result<()> {
        self.change(|saved| {
            saved.last = steps.to_vec();
            for s in steps.iter().filter(|s| s.enabled) {
                if matches!(s.tool, Tool::Groove(..)) {
                    continue;
                }
                saved.settings.retain(|t| t.name() != s.tool.name());
                saved.settings.push(s.tool.clone());
            }
        })
    }

    pub(super) fn previous(&self, tool: Tool) -> Tool {
        self.saved
            .settings
            .iter()
            .find(|t| t.name() == tool.name())
            .cloned()
            .unwrap_or(tool)
    }

    pub(super) fn save(&mut self, name: &str, steps: &[Step]) -> Result<()> {
        self.change(|saved| {
            saved.chains.insert(name.trim().into(), steps.to_vec());
        })
    }

    pub(super) fn delete(&mut self, name: &str) -> Result<()> {
        self.change(|saved| {
            saved.chains.remove(name);
        })
    }

    pub(super) fn chains(&self) -> &BTreeMap<String, Vec<Step>> {
        &self.saved.chains
    }

    pub(super) fn last(&self) -> &[Step] {
        &self.saved.last
    }
}

#[test]
fn rack_and_roll_share_the_cycle_but_keep_the_gate_and_last_chain() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("chains.json");
    let mut bank = Library::open(path.clone());
    let r = Rhythm {
        steps: 11,
        hits: 5,
        rotate: 2,
    };
    let steps = [Tool::Short.into(), Tool::Rhythm(r, 0.4).into()];
    bank.remember(&steps)?;
    bank.save("Pulse", &steps)?;
    assert_eq!(bank.rack_rhythm(), r);
    assert_eq!(bank.cycles().next(), Some(("Pulse · step 2".into(), r)));
    let rotated = Rhythm { rotate: 3, ..r };
    bank.remember_rhythm(rotated)?;
    drop(bank);
    let again = Library::open(path);
    assert_eq!(again.previous(rhythm()), Tool::Rhythm(rotated, 0.4));
    assert_eq!(again.last(), steps);
    assert_eq!(again.rack_rhythm(), rotated);
    Ok(())
}

#[test]
fn a_busy_library_discards_the_entire_unconfirmed_queue() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("chains.json");
    let mut bank = Library::open(path.clone());
    let lock = std::fs::File::create(path.with_extension("lock"))?;
    lock.try_lock()?;
    let chain = [rhythm().into()];
    bank.save("First", &chain)?;
    // The worker may already have stopped by the time the next change arrives.
    let _ = bank.save("Second", &chain);
    assert!(bank.flush().is_err());
    assert!(!bank.saving());
    assert!(bank.chains().is_empty() && bank.cycles().next().is_none());
    drop(lock);
    drop(bank);
    assert!(!path.exists());
    Ok(())
}

#[test]
fn presets_reopen_with_their_own_groove_and_independent_values() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("chains.json");
    let mut bank = Library::open(path.clone());
    let groove = Groove {
        name: "Live".into(),
        grid: 0.25,
        steps: vec![(0.02, 0.7)],
    };
    let chain = vec![
        Tool::Groove(groove, 0.6).into(),
        Tool::Scale(1.2).into(),
        Tool::Length(2.).into(),
        Step {
            tool: Tool::Glue,
            enabled: false,
        },
    ];
    bank.remember(&chain)?;
    bank.save("  Live keys ", &chain)?;
    bank.flush()?;
    let mut again = Library::open(path.clone());
    assert_eq!(again.chains()["Live keys"], chain);
    assert_eq!(again.last(), chain);
    assert_eq!(again.previous(Tool::Scale(1.)), Tool::Scale(1.2));
    assert_eq!(again.previous(Tool::Length(1.)), Tool::Length(2.));
    assert!(again.save("bad", &vec![Tool::Glue.into(); 9]).is_err());
    again.delete("Live keys")?;
    again.flush()?;
    assert!(Library::open(path.clone()).chains().is_empty());
    bank.save("stale", &chain)?;
    assert!(bank.flush().is_err());
    assert!(!bank.chains().contains_key("stale"));
    assert_eq!(bank.chains()["Live keys"], chain);
    assert!(Library::open(path.clone()).chains().is_empty());
    for invalid in [
        b"broken".as_slice(),
        br#"{"version":2,"chains":{},"last":[],"settings":[]}"#,
    ] {
        std::fs::write(&path, invalid)?;
        let mut broken = Library::open(path.clone());
        assert!(broken.remember(&chain).is_err());
        assert_eq!(std::fs::read(&path)?, invalid);
    }
    Ok(())
}
