use super::*;
use crate::audio;

fn studio() -> (Studio, Context) {
    let ctx = Context::default();
    let mut s = Studio::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    let mut keys = Track::new("Keys", Sound::Keys);
    let mut c = Clip::new("Chord", 0., 2.);
    c.add(60, 0., 1., 0.8);
    keys.clips.push(c);
    let mut vocals = Track::new("Vocals", Sound::Audio);
    let mut c = Clip::new("Take", 0., 2.);
    c.sample = Some(0);
    vocals.clips.push(c);
    // One click for the repair to find.
    let sound = |n: usize| {
        if n == 20_000 {
            0.95
        } else {
            (n as f32 * 0.05).sin() * 0.3
        }
    };
    let frames = (0..48_000).map(|n| [sound(n); 2]);
    s.project = Project {
        tracks: vec![keys, vocals],
        samples: vec![Sample::from_frames(frames.collect(), 48_000).unwrap()],
        ..Default::default()
    };
    (s, ctx)
}
fn drain(s: &mut Studio, ctx: &Context) {
    let _ = ctx.run(RawInput::default(), |ctx| {
        while s.edits.borrow().busy() {
            poll(ctx, s);
            std::thread::yield_now();
        }
    });
}
fn freeze(s: &Studio) {
    let id = s.project.tracks[0].channel_id();
    start(
        s,
        "Freezing track",
        Reads::Dry(id),
        again(freeze),
        |p, _| {
            let frames = audio::render_track(p, 0, &|| false)?;
            edit::freeze(p, 0, frames)
        },
    );
}
fn repair(s: &Studio) {
    let ids = find(
        s,
        &[s.project
            .tracks
            .iter()
            .find(|t| t.name == "Vocals")
            .unwrap()
            .clips[0]
            .id
            .0],
    );
    jobs::run(s, ids, Tool::Clicks(0.7));
}

#[test]
fn unrelated_edits_and_the_finished_work_both_stay() {
    let (mut s, ctx) = studio();
    freeze(&s);
    s.project.tracks[0].volume_db = -7.;
    s.project.tracks[0].name = "Piano".into();
    drain(&mut s, &ctx);
    let t = &s.project.tracks[0];
    assert!(t.frozen.is_some(), "{:?} {}", s.failure, s.status);
    assert_eq!((t.volume_db, t.name.as_str()), (-7., "Piano"));

    let (mut s, ctx) = studio();
    let old = s.project.samples[0].clone();
    repair(&s);
    // The clip is on another row when the work is done.
    s.project.tracks.swap(0, 1);
    s.project.tracks[1].pan = 0.5;
    drain(&mut s, &ctx);
    let i = s.project.tracks[0].clips[0].sample.unwrap();
    assert!(!Arc::ptr_eq(&s.project.samples[i], &old), "{:?}", s.failure);
    assert_eq!(s.project.tracks[1].pan, 0.5);
    s.project.validate().unwrap();
}
#[test]
fn work_made_from_older_notes_waits_for_an_answer() {
    let (mut s, ctx) = studio();
    freeze(&s);
    s.project.tracks[0].clips[0].notes[0].pitch = 64;
    drain(&mut s, &ctx);
    assert!(s.project.tracks[0].frozen.is_none());
    let h = s.edits.borrow_mut().held.take().unwrap();
    assert!(!h.clash);
    // "Run again" freezes the notes as they are now.
    h.edit.again.unwrap()(&s);
    drain(&mut s, &ctx);
    assert!(s.project.tracks[0].frozen.is_some());
    assert_eq!(s.project.tracks[0].clips[0].notes[0].pitch, 64);
}
#[test]
fn a_song_that_became_too_full_is_left_alone() {
    let (mut s, ctx) = studio();
    let ids = vec![(0, 0)];
    jobs::render(&s, ids, true);
    while s.project.tracks.len() < MAX_TRACKS {
        s.project.tracks.push(Track::new("More", Sound::Keys));
    }
    s.project.identify(b"test", false);
    let now = s.project.clone();
    drain(&mut s, &ctx);
    assert!(s.failure.is_some());
    assert!(s.project == now);
}
#[test]
fn a_second_job_names_the_first_and_cancel_changes_nothing() {
    let (mut s, ctx) = studio();
    let (go, ready) = std::sync::mpsc::channel::<()>();
    start(
        &s,
        "Freezing track",
        Reads::Nothing,
        None,
        move |p, progress| {
            ready.recv()?;
            progress.check()?;
            p.tracks.clear();
            Ok("Done".into())
        },
    );
    repair(&s);
    let _ = ctx.run(RawInput::default(), |ctx| poll(ctx, &mut s));
    assert!(s.status.starts_with("Freezing track is still running"));
    s.edits
        .borrow()
        .job
        .as_ref()
        .unwrap()
        .work
        .progress
        .cancel();
    go.send(()).unwrap();
    let before = s.project.clone();
    drain(&mut s, &ctx);
    assert!(s.project == before);
}
#[test]
fn only_what_is_heard_makes_work_stale() {
    let (s, _) = studio();
    let p = &s.project;
    let id = p.tracks[1].id.0;
    let clip = p.tracks[1].clips[0].id.0;
    let mix = Reads::Mix(vec![id], None);
    let mut now = p.clone();
    now.tracks[1].solo = true;
    now.tracks[1].tint = Some([1, 2, 3]);
    now.tracks[0].clips[0].notes[0].pitch = 72;
    for reads in [&mix, &Reads::Dry(id), &Reads::Clips(vec![clip])] {
        assert!(reads.same(p, &now));
    }
    now.tracks[1].volume_db = -3.;
    assert!(!mix.same(p, &now));
    assert!(Reads::Dry(id).same(p, &now));
    now.tracks[1].clips[0].start = 1.;
    assert!(Reads::Sources(vec![clip]).same(p, &now));
    assert!(!Reads::Clips(vec![clip]).same(p, &now));
    now.tracks[1].clips.pop();
    assert!(!Reads::Sources(vec![clip]).same(p, &now));
}

/// Four notes at 120 BPM, recorded, without the first beat of the recording.
fn melody() -> (Studio, Context) {
    let (mut s, ctx) = studio();
    let mut keys = Track::new("Take", Sound::Keys);
    let mut c = Clip::new("Take", 0., 6.);
    for (n, pitch) in [60, 64, 67, 72].into_iter().enumerate() {
        c.add(pitch, n as f32, 0.9, 0.8);
    }
    keys.clips.push(c);
    let mut song = Project {
        bpm: 120.,
        tracks: vec![keys],
        ..Default::default()
    };
    let frames = audio::render_range(&song, 0., 6., None, false, &|| false).unwrap();
    let mut guitar = Track::new("Guitar", Sound::Audio);
    let mut c = Clip::new("Riff", 4., 4.);
    (c.sample, c.offset) = (Some(0), 0.5);
    guitar.clips.push(c);
    song.tracks = vec![guitar];
    song.samples = vec![Sample::from_frames(frames, 48_000).unwrap()];
    song.swing = 0.5;
    s.project = song;
    s.select(0, Some(0));
    (s, ctx)
}
#[test]
fn a_recording_becomes_notes_where_it_was_heard() {
    use crate::studio::{Action, HeardAs, testkit};
    let (mut s, ctx) = melody();
    let before = s.project.clone();
    let frame = |s: &mut Studio| {
        testkit::run(s, &ctx, testkit::window(vec2(1000., 680.), 1., vec![]));
    };
    frame(&mut s);
    jobs::notes(&s, &[(0, 0)], HeardAs::Notes);
    while s.edits.borrow().busy() {
        frame(&mut s);
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert_eq!(s.failure, None);
    let [old, new] = &s.project.tracks[..] else {
        panic!("one new track");
    };
    // The recording is as it was, and only its notes sound.
    assert!(old.clips[0].muted && !new.clips[0].muted);
    assert!(Arc::ptr_eq(&s.project.samples[0], &before.samples[0]));
    assert_eq!(
        (new.name.as_str(), new.sound),
        ("Guitar notes", Sound::Keys)
    );
    let c = &new.clips[0];
    assert_eq!((c.start, c.length), (4., 4.));
    let there = |&(pitch, start): &(u8, f32)| {
        let mut notes = c.notes.iter();
        notes.any(|n| n.pitch == pitch && (n.start - start).abs() < 0.15)
    };
    let played = [(64, 0.), (67, 1.), (72, 2.)];
    let found = played.iter().filter(|&n| there(n)).count();
    assert!(found >= 2, "{:?}", c.notes);
    // The song's swing is already in the playing.
    assert_eq!(new.swing, Some(0.));
    assert_eq!((s.track, s.clip), (1, Some(0)));
    s.queue(Action::Undo);
    frame(&mut s);
    frame(&mut s);
    assert!(s.project == before);
    // A selection made meanwhile stays.
    s.select(0, None);
    jobs::notes(&s, &[(0, 0)], HeardAs::Notes);
    s.select(0, Some(0));
    drain(&mut s, &ctx);
    assert_eq!((s.project.tracks.len(), s.track), (2, 0));
}
#[test]
fn a_recording_without_clear_notes_is_left_alone() {
    let (mut s, ctx) = studio();
    s.project.samples = vec![Sample::from_frames(vec![[0.; 2]; 48_000], 48_000).unwrap()];
    let before = s.project.clone();
    // The MIDI clip beside it has nothing to hear.
    let guitar = crate::studio::HeardAs::Guitar;
    jobs::notes(&s, &[(0, 0), (1, 0)], guitar);
    drain(&mut s, &ctx);
    let why = s.failure.clone().unwrap();
    assert!(why.contains("no clear notes in Take"), "{why}");
    assert!(s.project == before);
}
#[test]
fn a_recording_on_a_frozen_track_does_not_become_notes_that_sound_twice() {
    let (mut s, ctx) = melody();
    let kind = crate::studio::HeardAs::Notes;
    let live = s.project.clone();
    let mut print = live.clone();
    edit::freeze(&mut print, 0, vec![[0.1; 2]; 48_000]).unwrap();
    s.project = print.clone();
    jobs::notes(&s, &[(0, 0)], kind);
    assert!(!s.edits.borrow().busy());
    let _ = ctx.run(RawInput::default(), |ctx| poll(ctx, &mut s));
    assert_eq!(s.status, "Unfreeze Guitar first");
    jobs::run(&s, vec![(0, 0)], jobs::Tool::Stems);
    assert!(!s.edits.borrow().busy());
    let _ = ctx.run(RawInput::default(), |ctx| poll(ctx, &mut s));
    assert_eq!(s.status, "Unfreeze Guitar first");
    // The same when the track is frozen while the work runs.
    s.project = live;
    jobs::notes(&s, &[(0, 0)], kind);
    s.project = print.clone();
    drain(&mut s, &ctx);
    let why = s.failure.clone().unwrap();
    assert!(why.ends_with("Unfreeze Guitar first"), "{why}");
    assert!(s.project == print);
    // It cannot be used anyway.
    assert!(s.edits.borrow().held.as_ref().unwrap().clash);
}
