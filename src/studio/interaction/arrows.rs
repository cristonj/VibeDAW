//! Editing the song with the arrow keys alone.
use super::*;
use crate::editor::Snap;
use std::collections::BTreeSet;

#[test]
fn arrows_move_resize_and_walk_through_clips() {
    let mut h = Harness::new(1440., 1.);
    h.studio.project = Project::demo();
    h.studio.snap = Snap::BAR;
    h.studio.set_clips(BTreeSet::from([(1, 0)]), Some((1, 0)));
    h.studio.picked = Picked::Clip;
    h.tick(vec![]);
    let shape = |h: &Harness| {
        let c = h.studio.selected().unwrap();
        (h.studio.track, c.start, c.length)
    };
    let (track, start, length) = shape(&h);
    h.press(Key::ArrowRight, Modifiers::NONE);
    assert_eq!(shape(&h), (track, start + 4., length));
    h.press(Key::ArrowLeft, Modifiers::NONE);
    h.press(Key::ArrowLeft, Modifiers::SHIFT);
    assert_eq!(shape(&h), (track, start, length - 4.));
    // The clip never gets shorter than one step or leaves the song.
    for _ in 0..3 {
        h.press(Key::ArrowLeft, Modifiers::SHIFT);
    }
    assert_eq!(shape(&h).2, 4.);
    // One that is already shorter than a step stays as it is.
    let (t, c) = (h.studio.track, h.studio.clip.unwrap());
    h.studio.project.tracks[t].clips[c].length = 1.;
    h.press(Key::ArrowLeft, Modifiers::SHIFT);
    assert_eq!(shape(&h).2, 1.);
    h.studio.project.tracks[t].clips[c].length = 4.;
    for _ in 0..9 {
        h.press(Key::ArrowLeft, Modifiers::NONE);
    }
    assert_eq!(shape(&h).1, 0.);
    h.press(Key::ArrowUp, Modifiers::NONE);
    assert_eq!(shape(&h).0, 0);
    h.press(Key::ArrowDown, Modifiers::ALT);
    assert_eq!(shape(&h).0, 1);
    let before = shape(&h).1;
    h.press(Key::ArrowRight, Modifiers::ALT);
    assert!(shape(&h).1 > before);
}

#[test]
fn arrows_walk_through_notes_and_change_their_length() {
    let mut h = Harness::new(1440., 1.);
    let mut c = Clip::new("Line", 0., 8.);
    for (pitch, start) in [(60, 0.), (64, 0.), (67, 2.)] {
        c.add(pitch, start, 1., 0.8);
    }
    h.studio.project.tracks[0].clips = vec![c].into();
    h.studio.select(0, Some(0));
    h.studio.dock = Dock::Editor;
    h.studio.snap = Snap::ALL[3].0;
    h.studio.note = Some(0);
    h.studio.notes_selected = BTreeSet::from([0]);
    h.tick(vec![]);
    let note = |h: &Harness| h.studio.selected().unwrap().notes[h.studio.note.unwrap()];
    h.press(Key::ArrowRight, Modifiers::ALT);
    assert_eq!(note(&h).pitch, 64);
    h.press(Key::ArrowRight, Modifiers::ALT);
    assert_eq!(note(&h).pitch, 67);
    h.press(Key::ArrowRight, Modifiers::ALT);
    assert_eq!(note(&h).pitch, 67);
    h.press(Key::ArrowRight, Modifiers::SHIFT);
    assert_eq!((note(&h).start, note(&h).duration), (2., 2.));
    h.press(Key::ArrowDown, Modifiers::ALT);
    assert_eq!(note(&h).pitch, 64);
}

#[test]
fn arrows_walk_along_an_automation_lane_and_move_a_point() {
    use crate::model::{AutomationPoint as Point, AutomationTarget as Target};
    let mut h = Harness::new(1440., 1.);
    let points = [(0., -12.), (4., -6.), (8., -12.)].map(|(beat, value)| Point {
        beat,
        value,
        ..Default::default()
    });
    h.studio.open_automation(0, Target::Volume);
    h.studio.project.tracks[0]
        .automation
        .lane_mut(Target::Volume)
        .points = points.to_vec().into();
    h.studio.snap = Snap::ALL[3].0;
    h.studio.beat = 0.;
    h.tick(vec![]);
    let at = |h: &Harness| {
        let t = &h.studio.project.tracks[0];
        t.automation.lane(Target::Volume).unwrap().points[1]
    };
    h.press(Key::ArrowRight, Modifiers::NONE);
    h.press(Key::ArrowRight, Modifiers::ALT);
    h.press(Key::ArrowRight, Modifiers::NONE);
    assert_eq!(at(&h).beat, 5.);
    h.press(Key::ArrowUp, Modifiers::NONE);
    assert!(at(&h).value > -6.);
}
