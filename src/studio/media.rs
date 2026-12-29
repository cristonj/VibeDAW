//! The OS owns the transport buttons. Only the UI thread touches the song.
use super::{Context, Studio, ViewportCommand, projects::listen::Command};
use playwire::{Event, MediaControls, PlaybackState, PlayerConfig, Track};
use std::{
    sync::mpsc::{self, Receiver},
    time::{Duration, Instant},
};

pub(super) struct Session {
    tab: u64,
    events: Receiver<Event>,
    controls: Option<MediaControls>,
    last: Option<(Instant, bool, f64, Option<u64>)>,
}

impl Session {
    fn open(tab: u64, ctx: Context, _frame: &eframe::Frame) -> Self {
        let config = PlayerConfig::new("Vibe").desktop_entry("org.vibedaw.Vibe");
        #[cfg(windows)]
        let config = {
            use raw_window_handle::{HasWindowHandle, RawWindowHandle};
            match _frame.window_handle().map(|h| h.as_raw()) {
                Ok(RawWindowHandle::Win32(w)) => config.hwnd(w.hwnd.get() as u64),
                _ => config,
            }
        };
        let (send, events) = mpsc::channel();
        // Headless machines and some Linux sessions have no media service.
        // Try once per play session, never from the audio callback.
        let controls = MediaControls::new(config, move |event| {
            if send.send(event).is_ok() {
                ctx.request_repaint();
            }
        })
        .map_err(|e| eprintln!("System media controls unavailable: {e}"))
        .ok();
        Self {
            tab,
            events,
            controls,
            last: None,
        }
    }
}

impl Studio {
    /// An edit can change the length, the displayed title or the tempo at a
    /// paused playhead. Invalidate once per edit, not on every idle frame.
    pub(super) fn invalidate_media(&mut self) {
        if let Some(media) = &mut self.media {
            media.last = None;
        }
    }

    fn allow_media(&self) -> bool {
        !self.recording.open
            && self.section.is_none()
            && self.ghost.listen_origin.is_none()
            && !self.closing
            && self.pending.is_none()
            && !self.file_job.as_ref().is_some_and(|j| j.reading)
    }

    pub(super) fn media_commands(&mut self, ctx: &Context) {
        // A queued button press belongs to the tab that published the session.
        while let Some(media) = &self.media
            && media.tab == self.tab()
            && self.allow_media()
            && let Ok(event) = media.events.try_recv()
        {
            self.transport_event(ctx, event);
        }
    }

    fn transport_event(&mut self, ctx: &Context, event: Event) {
        if let Some(now) = self.projects.listening.now() {
            let cmd = match event {
                Event::Next => Command::Step(1),
                Event::Previous => Command::Step(-1),
                Event::Pause => Command::Pause(true),
                Event::Play => Command::Pause(false),
                Event::PlayPause => Command::Pause(now.playing),
                Event::Stop => Command::Stop,
                Event::SeekTo(at) => Command::Seek(at.as_secs_f64()),
                Event::SeekBy(seconds) if seconds.is_finite() => Command::Seek(now.at + seconds),
                Event::Raise => return ctx.send_viewport_cmd(ViewportCommand::Focus),
                _ => return,
            };
            return self.projects.listening.request(cmd);
        }
        let song = self.compared_song();
        let clock = song.clock();
        let now = clock.seconds(self.beat.into());
        // The studio never switches documents in response to a headset button.
        let at = match event {
            Event::Next => now + 15.,
            Event::Previous => now - 15.,
            Event::SeekBy(seconds) if seconds.is_finite() => now + seconds,
            Event::SeekTo(at) => at.as_secs_f64(),
            Event::Play if !self.playing => return self.play(),
            Event::Pause if self.playing => return self.play(),
            Event::PlayPause => return self.play(),
            Event::Stop => return self.stop(),
            Event::Raise => return ctx.send_viewport_cmd(ViewportCommand::Focus),
            _ => return,
        };
        let end = song.beats();
        self.seek(clock.beat(at.clamp(0., clock.seconds(end.into()))) as f32);
    }

    pub(super) fn publish_playback(&mut self, ctx: &Context, frame: &eframe::Frame) {
        let queue = self.projects.listening.now();
        if self.media.is_none() && !self.playing && queue.is_none() {
            return;
        }
        let tab = self.tab();
        if cfg!(test)
            || self.capture.is_some()
            || !self.allow_media()
            || self.media.as_ref().is_some_and(|m| m.tab != tab)
        {
            self.media = None;
            return;
        }
        let session = self
            .media
            .get_or_insert_with(|| Session::open(tab, ctx.clone(), frame));
        if session.controls.is_none() {
            return;
        }
        // The OS interpolates while playing. Publish pauses and jumps immediately,
        // without walking every clip on every frame.
        let playing = queue.as_ref().map_or(self.playing, |n| n.playing);
        let cursor = queue.as_ref().map_or(self.beat as f64, |n| n.at);
        let item = queue.as_ref().map(|n| n.id);
        if let Some((then, running, last, previous)) = session.last
            && playing == running
            && item == previous
            && (if playing {
                then.elapsed() < Duration::from_millis(500) && (last - cursor).abs() < 4.
            } else {
                last == cursor
            })
        {
            return;
        }
        session.last = Some((Instant::now(), playing, cursor, item));
        let (title, position, end) = if let Some(n) = queue {
            (n.name, n.at, n.end)
        } else {
            let song = self.compared_song();
            let clock = song.clock();
            (
                song.name.as_str(),
                clock.seconds(self.beat.into()),
                clock.seconds(song.beats().into()),
            )
        };
        let state = PlaybackState {
            track: Some(Track {
                id: item.map_or_else(|| tab.to_string(), |id| format!("playlist-{id}")),
                title: if title.trim().is_empty() {
                    "Untitled"
                } else {
                    title
                }
                .into(),
                artists: vec!["Vibe".into()],
                ..Default::default()
            }),
            playing,
            position: Duration::from_secs_f64(position.clamp(0., end)),
            duration: Some(Duration::from_secs_f64(end)),
            volume: 1.,
            ..Default::default()
        };
        if let Some(session) = &mut self.media
            && let Some(controls) = &mut session.controls
            && let Err(e) = controls.set_state(&state)
        {
            eprintln!("System media controls disconnected: {e}");
            session.controls = None;
        }
    }
}

#[test]
fn remote_seeks_use_seconds_and_never_leave_the_song() {
    use super::testkit;
    let ctx = Context::default();
    let mut s = testkit::studio(&ctx);
    let tab = s.tab();
    s.transport_event(&ctx, Event::SeekTo(Duration::from_secs(1)));
    s.transport_event(&ctx, Event::Next);
    let clock = s.project.clock();
    let end = s.project.beats();
    assert!((clock.seconds(s.beat.into()) - clock.seconds(end.into()).min(16.)).abs() < 1e-4);
    s.transport_event(&ctx, Event::SeekBy(-2.));
    s.transport_event(&ctx, Event::Previous);
    assert_eq!(s.beat, 0.);
    s.transport_event(&ctx, Event::SeekTo(Duration::MAX));
    assert!((s.beat - end).abs() < 1e-4);
    assert_eq!(s.tab(), tab);
}
