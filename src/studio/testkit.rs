//! Synthetic input, and finding what a frame drew. Shared by every test that
//! runs the studio or one of its panels.

use super::*;
use epaint::{ClippedShape, TextShape};

/// A studio over the demo song, as it opens with nothing saved.
pub(crate) fn studio(ctx: &Context) -> Studio {
    Studio::new(&eframe::CreationContext::_new_kittest(ctx.clone()))
}
/// One frame of a window this large, on a display with this scale.
pub(crate) fn window(size: Vec2, scale: f32, events: Vec<Event>) -> RawInput {
    let mut raw = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
        events,
        ..Default::default()
    };
    raw.viewports
        .get_mut(&ViewportId::ROOT)
        .unwrap()
        .native_pixels_per_point = Some(scale);
    raw
}
/// Runs a whole studio frame.
pub(crate) fn run(s: &mut Studio, ctx: &Context, raw: RawInput) -> FullOutput {
    let mut frame = eframe::Frame::_new_kittest();
    ctx.run(raw, |ctx| eframe::App::update(s, ctx, &mut frame))
}
/// Waits for the file that is being read or written.
pub(crate) fn finish_files(s: &mut Studio, ctx: &Context) {
    let timeout = std::time::Instant::now() + Duration::from_secs(10);
    while s.file_job.is_some() {
        s.poll_files(ctx);
        assert!(std::time::Instant::now() < timeout);
        std::thread::yield_now();
    }
}

pub(crate) fn key_event(key: Key, pressed: bool, modifiers: Modifiers) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers,
    }
}
/// A key going down, with no others held.
pub(crate) fn key_down(key: Key) -> Event {
    key_event(key, true, Modifiers::NONE)
}
pub(crate) fn mouse(
    pos: Pos2,
    button: PointerButton,
    pressed: bool,
    modifiers: Modifiers,
) -> Event {
    Event::PointerButton {
        pos,
        button,
        pressed,
        modifiers,
    }
}
/// The left button, with no keys held.
pub(crate) fn left(pos: Pos2, pressed: bool) -> Event {
    mouse(pos, PointerButton::Primary, pressed, Modifiers::NONE)
}
/// The two frames of a click.
pub(crate) fn click(pos: Pos2) -> [Vec<Event>; 2] {
    [true, false].map(|pressed| vec![Event::PointerMoved(pos), left(pos, pressed)])
}
pub(crate) fn wheel(by: f32, modifiers: Modifiers) -> Event {
    Event::MouseWheel {
        unit: MouseWheelUnit::Point,
        delta: vec2(0., by),
        modifiers,
    }
}

/// Finds text in a frame by its exact words, in the order it was drawn.
pub(crate) trait Drawn {
    fn shapes(&self) -> &[ClippedShape];

    fn texts<'a>(
        &'a self,
        words: &'a str,
    ) -> impl DoubleEndedIterator<Item = (&'a ClippedShape, &'a TextShape)> {
        self.shapes().iter().filter_map(move |s| match &s.shape {
            Shape::Text(t) if t.galley.text() == words => Some((s, t)),
            _ => None,
        })
    }
    fn shows(&self, words: &str) -> bool {
        self.texts(words).next().is_some()
    }
    /// Where the letters themselves are, in every place that shows this text.
    fn inks(&self, words: &str) -> Vec<Rect> {
        self.texts(words)
            .map(|(_, t)| t.galley.mesh_bounds.translate(t.pos.to_vec2()))
            .collect()
    }
    /// The first of them.
    fn ink(&self, words: &str) -> Rect {
        let first = self.inks(words).into_iter().next();
        first.unwrap_or_else(|| panic!("No visible {words:?}"))
    }
    /// The middle of the capitals, the line that a row shares.
    fn caps(&self, words: &str) -> f32 {
        let first = self.texts(words).next();
        cap_center(first.unwrap_or_else(|| panic!("No visible {words:?}")).1)
    }
    /// The centre of every place that shows this text.
    fn spots(&self, words: &str) -> Vec<Pos2> {
        self.inks(words).iter().map(Rect::center).collect()
    }
    /// The place with the smallest value of `by`, such as the highest one.
    fn spot(&self, words: &str, by: impl Fn(Pos2) -> f32) -> Pos2 {
        let all = self.spots(words).into_iter();
        all.min_by(|&a, &b| by(a).total_cmp(&by(b)))
            .unwrap_or_else(|| panic!("No visible {words:?}"))
    }
}
impl Drawn for FullOutput {
    fn shapes(&self) -> &[ClippedShape] {
        &self.shapes
    }
}
