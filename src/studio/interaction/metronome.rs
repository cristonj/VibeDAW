//! The metronome key and its shortcut.

use super::*;

#[test]
fn the_metronome_key_fits_and_toggles_at_every_width() {
    for (width, scale) in [
        (800., 1.),
        (904., 1.25),
        (990., 1.5),
        (1160., 1.),
        (1440., 2.),
    ] {
        let mut h = Harness::new(width, scale);
        h.tick(vec![]);
        h.key(Key::K);
        assert!(h.studio.metronome.on, "{width}");
        let out = h.tick(vec![]);
        let clock = out.ink("1.1.1");
        let file = out.ink("File");
        let tempo = out.ink("96.0");
        assert!(file.right() < clock.left(), "{width}");
        assert!(clock.right() < tempo.left() || clock.bottom() < tempo.top());
        h.key(Key::K);
        assert!(!h.studio.metronome.on);
    }
}
