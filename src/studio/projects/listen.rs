//! Listening uses the studio's output device but never opens a document.
//! Playlists hold paths to saved projects. Only explicit Connect pins are shared.
use super::*;

mod view;
use std::{
    fs,
    sync::atomic::{AtomicBool, Ordering::Relaxed},
};

#[derive(Default, Serialize, Deserialize)]
struct Playlist {
    name: String,
    songs: Vec<PathBuf>,
}

#[derive(Default, Serialize, Deserialize)]
struct Shelf {
    #[serde(default)]
    lists: Vec<Playlist>,
    #[serde(default)]
    pins: Vec<PathBuf>,
    #[serde(default)]
    matched: bool,
}

fn read(home: &Path) -> Result<Shelf> {
    let file = home.join(".vibe/listening.json");
    if !file.try_exists()? {
        return Ok(Shelf::default());
    }
    Ok(serde_json::from_slice(&files::read_limited(
        &file,
        8 << 20,
    )?)?)
}

pub(in crate::studio) fn pins(home: &Path) -> Vec<PathBuf> {
    read(home).unwrap_or_default().pins
}

impl Shelf {
    fn save(&self, home: &Path) -> Result<()> {
        let dir = home.join(".vibe");
        fs::create_dir_all(&dir)?;
        let data = serde_json::to_vec(self)?;
        ensure!(data.len() <= 8 << 20, "The playlists are too large to save");
        files::atomic(&dir.join("listening.json"), |f| {
            use std::io::Write;
            Ok(f.write_all(&data)?)
        })
    }
}

pub(in crate::studio) enum Command {
    Play(usize),
    Pause(bool),
    Seek(f64),
    Step(isize),
    Stop,
}

struct Loading {
    cancel: Arc<AtomicBool>,
    ready: Receiver<Result<Project>>,
}
impl Drop for Loading {
    fn drop(&mut self) {
        self.cancel.store(true, Relaxed);
    }
}

fn load(path: &Path, matched: bool, cancel: &AtomicBool) -> Result<Project> {
    let (mut song, _) = files::load(path)?;
    song.repeat = false;
    // Unmatched songs start as soon as the file opens, even for long sessions.
    if !matched {
        return Ok(song);
    }
    let duration = song.clock().seconds(song.beats().into());
    ensure!(
        duration <= 15. * 60.,
        "For songs over 15 minutes, turn off Match loudness"
    );
    let rate = audio::EXPORT_RATE;
    let mut frames = audio::render_mix(&song, song.beats(), 15. * 60., &|| cancel.load(Relaxed))?;
    ensure!(!cancel.load(Relaxed), "Cancelled");
    audio::match_loudness(&mut frames, rate);
    let mut track = Track::new("Mix", Sound::Audio);
    let mut clip = Clip::new("Mix", 0., frames.len() as f32 / rate as f32);
    clip.sample = Some(0);
    track.clips.push(clip);
    // The samples already went through all inserts and the master bus.
    track.frozen = Some(Frozen {
        sample: 0,
        spans: vec![FrozenSpan {
            sample: 0,
            start: 0,
        }],
    });
    track.volume_db = 10. * std::f32::consts::LOG10_2;
    Ok(Project {
        name: song.name,
        bpm: 60.,
        repeat: false,
        samples: vec![files::Sample::sparse(frames, rate)],
        tracks: vec![track],
        ..Default::default()
    })
}

#[derive(Default)]
struct Playing {
    list: usize,
    index: usize,
    song: Option<Project>,
    loading: Option<Loading>,
    playing: bool,
    at: f64,
    end: f64,
    generation: u32,
    matched: bool,
}

#[derive(Default)]
pub(in crate::studio) struct Listening {
    home: Option<PathBuf>,
    shelf: Shelf,
    // The queue and named playlists can be browsed without interrupting one another.
    selected: usize,
    now: Option<Playing>,
    pending: Option<Command>,
    naming: Option<(bool, String, Vec<PathBuf>)>,
    notice: String,
}

pub(in crate::studio) struct Now<'a> {
    pub id: u64,
    pub name: &'a str,
    pub at: f64,
    pub end: f64,
    pub playing: bool,
}

impl Listening {
    pub(super) fn new(capture: bool) -> Self {
        let mut s = Self::default();
        if !capture
            && !cfg!(test)
            && let Some(home) = std::env::home_dir()
        {
            match read(&home) {
                Ok(shelf) => {
                    s.home = Some(home);
                    s.shelf = shelf;
                }
                Err(e) => {
                    s.notice = format!("Playlists could not be read. Changes are temporary. {e}")
                }
            }
        }
        if s.shelf.lists.is_empty() {
            s.shelf.lists.push(Playlist {
                name: "Queue".into(),
                ..Default::default()
            });
        }
        s
    }

    fn save(&mut self) {
        if let Some(home) = &self.home
            && let Err(e) = self.shelf.save(home)
        {
            self.notice = format!("Could not save playlists. {e}");
        }
    }

    fn add(&mut self, list: usize, path: &Path) -> usize {
        let songs = &mut self.shelf.lists[list].songs;
        if let Some(i) = songs.iter().position(|p| p == path) {
            return i;
        }
        songs.push(path.to_owned());
        songs.len() - 1
    }

    fn remove(&mut self, list: usize, index: usize) {
        self.shelf.lists[list].songs.remove(index);
        if let Some(now) = &mut self.now
            && now.list == list
        {
            if index == now.index {
                self.pending = Some(Command::Stop);
            } else if index < now.index {
                now.index -= 1;
            }
        }
    }

    fn swap(&mut self, a: usize, b: usize) {
        self.shelf.lists[self.selected].songs.swap(a, b);
        if let Some(now) = &mut self.now
            && now.list == self.selected
        {
            if now.index == a {
                now.index = b;
            } else if now.index == b {
                now.index = a;
            }
        }
    }

    pub(in crate::studio) fn now(&self) -> Option<Now<'_>> {
        let n = self.now.as_ref()?;
        let path = self.shelf.lists.get(n.list)?.songs.get(n.index)?;
        let name = n
            .song
            .as_ref()
            .map(|p| p.name.as_str())
            .filter(|s| !s.trim().is_empty())
            .or_else(|| path.file_stem()?.to_str())
            .unwrap_or("Untitled");
        Some(Now {
            id: Id::new((path, n.song.is_some())).value(),
            name,
            at: n.at,
            end: n.end,
            playing: n.playing,
        })
    }

    pub(in crate::studio) fn request(&mut self, cmd: Command) {
        self.pending = Some(cmd);
    }

    pub(in crate::studio) fn clear(&mut self) {
        self.pending = None;
        self.now = None;
    }

    fn start(&mut self, ctx: &Context, player: &audio::Player, list: usize, index: usize) {
        let Some(path) = self.shelf.lists[list].songs.get(index).cloned() else {
            self.now = None;
            return;
        };
        let matched = self.shelf.matched;
        let ctx = ctx.clone();
        let (tx, ready) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let abort = cancel.clone();
        std::thread::spawn(move || {
            // A burst of Next presses should never decode several big songs at once.
            static RENDER: std::sync::Mutex<()> = std::sync::Mutex::new(());
            let _one = RENDER.lock().unwrap_or_else(|e| e.into_inner());
            if abort.load(Relaxed) {
                return;
            }
            let result = load(&path, matched, &abort);
            if tx.send(result).is_ok() {
                ctx.request_repaint();
            }
        });
        self.now = Some(Playing {
            list,
            index,
            playing: true,
            loading: Some(Loading { cancel, ready }),
            generation: player.transport_generation(),
            matched,
            ..Default::default()
        });
    }

    fn tick(&mut self, ctx: &Context, player: &audio::Player) {
        if self
            .now
            .as_ref()
            .is_some_and(|n| n.generation != player.transport_generation())
        {
            self.now = None;
        }
        let command = self.pending.take();
        if let Some(Command::Play(index)) = command {
            self.notice.clear();
            player.update(&Project::default(), 0., false);
            self.start(ctx, player, self.selected, index);
            return;
        }
        let Some(n) = &mut self.now else { return };
        let mut restart = false;
        if let Some(cmd) = command {
            match cmd {
                Command::Play(_) => unreachable!(),
                Command::Step(by) => {
                    let index = n.index.saturating_add_signed(by);
                    let list = n.list;
                    player.update(&Project::default(), 0., false);
                    self.start(ctx, player, list, index);
                    return;
                }
                Command::Stop => {
                    player.update(&Project::default(), 0., false);
                    self.now = None;
                    return;
                }
                Command::Pause(pause) => {
                    restart = n.playing == pause;
                    n.playing = !pause;
                }
                Command::Seek(at) => {
                    n.at = at.clamp(0., n.end);
                    restart = n.playing;
                }
            }
        }
        if let Some(task) = &n.loading {
            let result = match task.ready.try_recv() {
                Ok(result) => result,
                Err(mpsc::TryRecvError::Empty) => return,
                Err(mpsc::TryRecvError::Disconnected) => Err(anyhow::anyhow!("Loading stopped")),
            };
            n.loading = None;
            match result {
                Ok(song) => {
                    n.end = if n.matched {
                        song.tracks[0].clips[0].length as f64
                    } else {
                        audio::listening_seconds(&song)
                    };
                    n.song = Some(song);
                    restart = true;
                }
                Err(e) => {
                    let (list, index) = (n.list, n.index);
                    let title = self.shelf.lists[list].songs[index]
                        .file_stem()
                        .unwrap_or_default()
                        .to_string_lossy();
                    self.notice = format!("Skipped {title} · {e}");
                    self.start(ctx, player, list, index + 1);
                    return;
                }
            }
        }
        let Some(song) = &n.song else { return };
        if restart {
            player.click(0., 0.);
            let clock = song.clock();
            let beat = clock.beat(n.at) as f32;
            if n.playing {
                player.start_song(song.clone(), beat, true, n.matched.then_some(n.end as f32));
            } else {
                player.update(song, beat, false);
            }
            n.generation = player.transport_generation();
        }
        if n.playing {
            let (beat, ended, _) = player.status();
            let (beat, elapsed) = player.audible_position().unwrap_or((beat, 0.));
            n.at = (song.clock().seconds(beat.into()) + elapsed).min(n.end);
            if ended {
                let (list, next) = (n.list, n.index + 1);
                self.start(ctx, player, list, next);
            } else {
                ctx.request_repaint_after(Duration::from_millis(60));
            }
        }
    }
}

impl Studio {
    pub(in crate::studio) fn listen_tick(&mut self, ctx: &Context) {
        if self.capture.is_some() {
            return;
        }
        let queue = &mut self.projects.listening;
        if queue.now.is_none() && queue.pending.is_none() {
            return;
        }
        if self.recording.open || self.closing || self.pending.is_some() || self.workspace.switched
        {
            if queue.now.is_some()
                && !self.playing
                && !self.recording.open
                && let Some(p) = &self.player
            {
                p.update(&self.project, self.beat, false);
            }
            queue.clear();
            self.media = None;
            return;
        }
        if self.playing && !matches!(queue.pending, Some(Command::Play(_))) {
            queue.clear();
            return;
        }
        if matches!(queue.pending, Some(Command::Play(_))) {
            self.stop_browser();
            if self.section.is_some() || self.ghost.listen_origin.is_some() {
                self.stop();
            } else {
                self.producer.listening.stop_pending();
                self.playing = false;
                self.meters.stop();
                self.media = None;
            }
            self.open_player();
        }
        let queue = &mut self.projects.listening;
        if let Some(p) = self.player.as_ref().filter(|p| !p.status().2) {
            queue.tick(ctx, p);
        } else {
            if self.player.take().is_some() {
                self.error = Some("Audio device disconnected. Press Play to reconnect.".into());
            }
            queue.clear();
        }
        if queue.now.is_none() && !self.playing {
            self.media = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::studio::testkit::*;

    #[test]
    fn reordering_and_removing_entries_never_retarget_playback() {
        let mut s = Listening::new(true);
        for name in ["Dawn", "Day", "Dusk"] {
            s.add(0, Path::new(name));
        }
        s.now = Some(Playing {
            index: 1,
            ..Default::default()
        });
        s.swap(1, 2);
        s.remove(0, 0);
        assert_eq!(s.now().unwrap().name, "Day");
        s.remove(0, 1);
        assert!(matches!(s.pending, Some(Command::Stop)));
    }

    #[test]
    fn private_lists_survive_restart_and_only_explicit_pins_reach_connect() -> Result<()> {
        let home = tempfile::tempdir()?;
        let song = home.path().join("Album").join("Song.vibe");
        let private = home.path().join("Practice.vibe");
        let shelf = Shelf {
            lists: vec![Playlist {
                name: "Driving".into(),
                songs: vec![private.clone(), song.clone()],
            }],
            pins: vec![song.clone()],
            matched: true,
        };
        shelf.save(home.path())?;
        let recovered = read(home.path())?;
        assert!(recovered.matched);
        assert_eq!(recovered.lists[0].songs, [private, song.clone()]);
        assert_eq!(pins(home.path()), [song]);
        Ok(())
    }

    #[test]
    fn playlist_window_fits_and_keeps_the_editor_intact() {
        let ctx = Context::default();
        let mut s = studio(&ctx);
        let before = s.project.clone();
        s.projects.example_playlist();
        let path = std::env::temp_dir().join("Driving.vibe");
        s.projects.listening.add(1, &path);
        s.projects.listening.now.as_mut().unwrap().index = 0;
        let mut tick = || {
            ctx.run(window(vec2(800., 620.), 1.25, vec![]), |ctx| {
                s.project_window(ctx)
            })
        };
        let _ = tick();
        let _ = tick();
        let out = tick();
        for label in [
            "Add songs…",
            "New playlist",
            "Play all",
            "Match loudness",
            "Resume",
            "Driving",
        ] {
            assert!(out.shows(label), "{label}");
            assert!(out.ink(label).right() <= 800.);
        }
        assert_eq!(s.project, before);
    }

    #[test]
    fn listening_preserves_source_and_disables_only_the_copy_of_the_loop() -> Result<()> {
        let home = tempfile::tempdir()?;
        let file = home.path().join("Mix.vibe");
        let song = Project {
            repeat: true,
            ..Default::default()
        };
        files::save(&song, &file)?;
        let cancel = AtomicBool::new(false);
        assert!(!load(&file, false, &cancel)?.repeat);
        let matched = load(&file, true, &cancel)?;
        assert!(!matched.repeat);
        assert!(matched.tracks[0].frozen.is_some());
        assert_eq!(files::load(&file)?.0, song);
        Ok(())
    }
}
