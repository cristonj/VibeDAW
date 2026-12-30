use super::*;

#[test]
fn selected_chain_previews_applies_once_and_undo_restores_linked_notes() {
    let mut h = Harness::piano_roll([60, 64, 67]);
    h.size = vec2(800., 620.);
    h.scale = 1.25;
    h.studio.show_producer = false;
    crate::edit::link(&mut h.studio.project, &[(0, 0), (0, 1)]).unwrap();
    h.studio.note = Some(0);
    h.studio.notes_selected.extend([0, 1]);
    let before = h.studio.project.clone();
    h.settle(3);
    h.click("Tools");
    h.click("Rhythm");
    let panel = h.settle(3);
    for name in [
        "Note chain",
        "Add step",
        "Save",
        "Cancel",
        "Apply",
        "Before",
        "After",
        "2 → 6 notes",
    ] {
        assert!(
            Rect::from_min_size(Pos2::ZERO, h.size).contains_rect(panel.ink(name)),
            "{name}"
        );
    }
    h.click("Add step");
    h.settle(2);
    h.click("Accent cycle");
    let out = h.settle(2);
    assert!(out.shows("2   Accent cycle"));
    assert_eq!(before, h.studio.project);
    h.click("Before");
    assert!(h.studio.note_preview().is_none());
    h.click("After");
    let draft = h.studio.note_preview().unwrap();
    h.click("Apply");
    assert!(h.studio.note_chain.is_none());
    assert_eq!(h.studio.project, draft);
    let notes = &h.studio.selected().unwrap().notes;
    assert_eq!(notes.len(), 7);
    assert_eq!(notes[6], before.tracks[0].clips[0].notes[2]);
    assert_eq!(*notes, h.studio.project.tracks[0].clips[1].notes);
    assert_eq!(h.studio.notes_selected.len(), 6);
    h.studio.perform(Action::Undo).unwrap();
    assert_eq!(h.studio.project, before);
    assert!(!h.studio.history.can_undo());
}

#[test]
fn drum_tools_and_palette_use_a_cancellable_draft() {
    let mut h = Harness::drum_edit(false);
    h.size = vec2(800., 620.);
    h.scale = 1.25;
    h.settle(3);
    let before = h.studio.project.clone();
    let menu = h.click("Tools");
    assert!(menu.shows("Rhythm") && !menu.shows("Harmonize"));
    h.click("Note echo");
    h.settle(3);
    assert!(h.studio.note_chain.is_some());
    h.click("Cancel");
    assert!(h.studio.note_chain.is_none());
    h.studio.palette.open = true;
    h.settle(3);
    h.write("loose pocket");
    h.settle(2);
    h.key(Key::Enter);
    let out = h.settle(3);
    assert!(out.shows("1   Quantize") && out.shows("2   Humanize"));
    h.key(Key::Escape);
    assert!(h.studio.note_chain.is_none());
    assert_eq!(h.studio.project, before);
}

#[test]
fn a_background_change_cannot_be_overwritten_by_a_preview() {
    let mut h = Harness::piano_roll([60, 64, 67]);
    h.click("Tools");
    h.click("Harmonize");
    h.settle(2);
    assert!(h.studio.note_preview().is_some());
    h.studio.selected_mut().unwrap().notes[1].pitch = 62;
    h.settle(2);
    assert!(h.studio.note_chain.is_none());
    assert_eq!(h.pitches(), [60, 62, 67]);
}
