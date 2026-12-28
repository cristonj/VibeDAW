//! The song key picker.

use super::*;

#[test]
fn the_key_is_chosen_typed_or_detected() {
    let mut h = Harness::new(1440., 1.);
    h.tick(vec![]);
    h.click("F minor");
    h.tick(vec![]);
    h.click("Dorian");
    assert_eq!(h.studio.project.key, "F dorian");
    h.tick(vec![]);
    h.click("Bb");
    assert_eq!(h.studio.project.key, "Bb dorian", "stays open");
    let out = h.tick(vec![]);
    let root = out.ink("Dorian").left_top();
    let typed = pos2(root.x + 60., out.ink("C#").top() - 30.);
    h.click_at(typed);
    h.press(Key::A, Modifiers::COMMAND);
    h.write("Hijaz");
    let out = h.tick(vec![]);
    out.ink("Not recognized. Try F# minor or D dorian.");
    assert_eq!(h.studio.project.key, "Bb dorian", "keeps the last real key");
    h.press(Key::A, Modifiers::COMMAND);
    h.write("g min.");
    h.tick(vec![]);
    assert_eq!(h.studio.project.key, "g min.");
    let c = &mut h.studio.project.tracks[0].clips[0];
    c.notes.clear();
    c.length = 16.;
    for (i, n) in [67, 71, 74, 72, 76, 79, 74, 78, 81, 79, 74, 71, 69, 67, 67]
        .into_iter()
        .enumerate()
    {
        c.add(n, i as f32, 1., 0.8);
    }
    h.studio.project.tracks.truncate(1);
    h.studio.project.tracks[0].clips.truncate(1);
    h.tick(vec![]);
    h.click("Detect from notes");
    h.tick(vec![]);
    h.click("Use G major");
    assert_eq!(h.studio.project.key, "G major");
    h.studio.perform(Action::Undo).unwrap();
    assert_eq!(h.studio.project.key, "g min.");
}

#[test]
fn an_old_key_vibe_cannot_read_is_kept_and_pointed_out() {
    let mut h = Harness::new(1440., 1.);
    h.studio.project.key = "Hijaz".into();
    let out = h.settle(2);
    out.ink("Hijaz");
    h.click("Hijaz");
    let out = h.tick(vec![]);
    out.ink("Not recognized. Try F# minor or D dorian.");
    assert_eq!(h.studio.project.key, "Hijaz");
}
