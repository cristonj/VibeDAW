//! Local, reusable settings. Never put clip IDs or project paths in a preset.
use super::*;
use anyhow::{Context as _, Result, ensure};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, io::Write, path::PathBuf};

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

#[derive(Default)]
pub(crate) struct Library {
    path: Option<PathBuf>,
    saved: Saved,
    pub(super) error: Option<String>,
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

    fn open(path: PathBuf) -> Self {
        match Self::read(&path) {
            Ok(saved) => Self {
                path: Some(path),
                saved,
                error: None,
            },
            Err(_) => Self {
                error: Some("Could not read note-chains.json. Saving is off.".into()),
                ..Default::default()
            },
        }
    }

    fn change(&mut self, f: impl FnOnce(&mut Saved)) -> Result<()> {
        if let Some(reason) = &self.error {
            anyhow::bail!("{reason}");
        }
        let mut next = self.saved.clone();
        f(&mut next);
        if self.saved == next {
            return Ok(());
        }
        next.check()?;
        if let Some(path) = &self.path {
            ensure!(
                Self::read(path)? == self.saved,
                "Note chains changed elsewhere. Reopen Vibe before saving."
            );
            let data = serde_json::to_vec(&next)?;
            ensure!(data.len() as u64 <= LIMIT, "The note chain library is full");
            std::fs::create_dir_all(path.parent().context("Missing settings folder")?)?;
            crate::files::atomic(path, |file| Ok(file.write_all(&data)?))?;
        }
        self.saved = next;
        Ok(())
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
    let mut again = Library::open(path.clone());
    assert_eq!(again.chains()["Live keys"], chain);
    assert_eq!(again.last(), chain);
    assert_eq!(again.previous(Tool::Scale(1.)), Tool::Scale(1.2));
    assert_eq!(again.previous(Tool::Length(1.)), Tool::Length(2.));
    assert!(again.save("bad", &vec![Tool::Glue.into(); 9]).is_err());
    again.delete("Live keys")?;
    assert!(Library::open(path.clone()).chains().is_empty());
    assert!(bank.save("stale", &chain).is_err());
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
