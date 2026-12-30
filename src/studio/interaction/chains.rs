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
        "Note Chain",
        "Add Step",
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
    h.click("Add Step");
    h.settle(2);
    h.click("Accent Cycle");
    let out = h.settle(2);
    assert!(out.shows("2   Accent Cycle"));
    assert_eq!(before, h.studio.project);
    h.click("Before");
    assert!(h.studio.note_preview().is_none());
    h.click("After");
    let draft = h.studio.note_preview().unwrap();
    h.click("Apply");
    assert!(h.studio.note_chain.is_none());
    assert_eq!(h.studio.project, draft.song);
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
fn a_lower_harmony_can_be_typed_across_unison() {
    let mut h = Harness::piano_roll([60, 64, 67]);
    h.click("Tools");
    h.click("Harmonize");
    let interval = *h.settle(3).spots("7").last().unwrap();
    h.click_at(interval);
    h.settle(2);
    h.write("-1");
    h.key(Key::Enter);
    assert!(h.settle(2).shows("-1"));
    h.click("Apply");
    assert_eq!(h.pitches(), [60, 59, 64, 63, 67, 66]);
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
    h.click("Note Echo");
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
    h.studio.palette.open = true;
    h.settle(3);
    h.write("Resume Draft");
    h.key(Key::Enter);
    assert!(h.settle(3).shows("1   Harmonize"));
    h.key(Key::Escape);
    assert!(h.studio.note_chain.is_none());
    assert_eq!(h.pitches(), [60, 62, 67]);
}

#[test]
fn unrelated_mix_edits_survive_a_chain_and_draft_selection_follows_the_results() {
    let mut h = Harness::piano_roll([60, 64, 67]);
    h.studio.note = Some(2);
    h.studio.notes_selected.insert(2);
    h.click("Tools");
    h.click("Chop");
    h.settle(3);
    h.click("Add Step");
    h.settle(2);
    h.click("Accent Cycle");
    h.studio.project.tracks[1].volume_db = -17.;
    assert!(h.settle(2).shows("2   Accent Cycle"));
    let preview = h.studio.note_preview().unwrap();
    assert!(preview.picked(0) && preview.picked(1) && !preview.picked(2));
    assert_eq!(h.studio.note, Some(2));
    h.click("Apply");
    assert_eq!(h.studio.project.tracks[1].volume_db, -17.);
    assert_eq!(h.studio.project, preview.song);
    assert_eq!(h.studio.notes_selected, [0, 1].into_iter().collect());
}

#[test]
fn a_named_preset_and_an_example_can_coexist_without_renaming_last_chain() {
    let mut h = Harness::piano_roll([60, 64, 67]);
    h.click("Tools");
    h.click("Chop");
    h.settle(3);
    h.click("Name This Chain");
    h.write("Three in Eight");
    assert!(h.settle(2).shows("Three in Eight"));
    let save = *h.settle(2).spots("Save").last().unwrap();
    h.click_at(save);
    let saved = h.settle(2);
    assert!(
        saved.shows("Saved Three in Eight"),
        "save at {save:?}, {:?}",
        h.studio
            .note_actions()
            .iter()
            .map(|(s, _)| s)
            .collect::<Vec<_>>()
    );
    h.click("Apply");
    h.click("Tools");
    h.click("Accent Cycle");
    h.settle(3);
    h.click("Presets");
    let menu = h.settle(3);
    assert!(menu.shows("Saved") && menu.shows("Examples"));
    h.click("Last Note Chain");
    let out = h.settle(3);
    assert!(out.shows("1   Chop") && out.shows("Name This Chain"));
    h.click("On");
    h.click("Name This Chain");
    h.write("Bypassed");
    let save = *h.settle(2).spots("Save").last().unwrap();
    h.click_at(save);
    assert!(h.settle(2).shows("Saved Bypassed"));
    h.click("Cancel");
    let choices = h.studio.note_actions();
    for label in [
        "Three in Eight (saved)",
        "Three in Eight (example)",
        "Bypassed (saved)",
    ] {
        assert!(choices.iter().any(|(s, _)| s == label), "{label}");
    }
}

#[test]
fn loading_an_example_keeps_the_edited_chain_available() {
    let mut h = Harness::piano_roll([60, 64, 67]);
    h.click("Tools");
    h.click("Chop");
    h.settle(3);
    h.click("Add Step");
    h.settle(2);
    h.click("Accent Cycle");
    h.click("Presets");
    h.settle(2);
    h.click("Loose Pocket");
    assert!(h.settle(2).shows("2   Humanize"));
    h.click("Presets");
    h.settle(2);
    h.click("Resume Draft");
    let restored = h.settle(2);
    assert!(restored.shows("1   Chop") && restored.shows("2   Accent Cycle"));
}

#[test]
fn a_broken_preset_file_still_shows_why_a_chain_cannot_apply() {
    let mut h = Harness::piano_roll([60, 64, 67]);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("note-chains.json");
    std::fs::write(&path, b"broken").unwrap();
    h.studio.note_presets = crate::editor::tools_ui::Library::open(path);
    let t = &mut h.studio.project.tracks[0];
    let warning = format!("Step 1 · Chop: Unfreeze {} first", t.name);
    t.frozen = Some(Frozen::single(0));
    h.click("Tools");
    h.click("Chop");
    let out = h.settle(3);
    assert!(out.shows("Could not read note-chains.json. Saving is off."));
    assert!(out.shows(&warning), "{warning}");
}

#[test]
fn bypass_clears_the_preview_and_keeps_each_step_configured() {
    let mut h = Harness::piano_roll([60, 64, 67]);
    h.click("Tools");
    h.click("Chop");
    let out = h.settle(3);
    assert!(out.shows("3 → 6 notes"));
    let original = h.studio.project.clone();
    h.click("On");
    h.settle(2);
    assert!(h.studio.note_preview().is_none());
    h.click("Apply");
    assert_eq!(h.studio.project, original);
    h.click("Off");
    assert!(h.settle(2).shows("3 → 6 notes"));
    h.click("Cancel");
    assert_eq!(h.studio.project, original);
}
