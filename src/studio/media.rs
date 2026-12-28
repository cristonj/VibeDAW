//! The OS owns the transport buttons. Only the UI thread touches the song.
use super::{Context, Studio, ViewportCommand};
use playwire::{Event, MediaControls, PlaybackState, PlayerConfig, Track};
use std::{
    sync::mpsc::{self, Receiver},
    time::{Duration, Instant},
};

pub(super) struct Session {
    tab: u64,
    events: Receiver<Event>,
    controls: Option<MediaControls>,
    last: Option<(Instant, bool, f32)>,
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
        if self.media.is_none() && !self.playing {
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
        if let Some((then, playing, beat)) = session.last
            && playing == self.playing
            && (if playing {
                then.elapsed() < Duration::from_millis(500) && (beat - self.beat).abs() < 4.
            } else {
                beat == self.beat
            })
        {
            return;
        }
        session.last = Some((Instant::now(), self.playing, self.beat));
        let song = self.compared_song();
        let clock = song.clock();
        let end = clock.seconds(song.beats().into());
        let state = PlaybackState {
            track: Some(Track {
                id: tab.to_string(),
                title: if song.name.trim().is_empty() {
                    "Untitled".into()
                } else {
                    song.name.clone()
                },
                artists: vec!["Vibe".into()],
                ..Default::default()
            }),
            playing: self.playing,
            position: Duration::from_secs_f64(clock.seconds(self.beat.into()).clamp(0., end)),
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
