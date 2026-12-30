//! Matching parameter rows for audio and MIDI tools.
use super::*;

pub(crate) fn row(ui: &mut Ui, name: &str, add: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(vec2(84., 28.), Sense::hover());
        let at = r.left_center();
        text(ui.painter(), at, Align2::LEFT_CENTER, name, 13., DIM);
        ui.spacing_mut().item_spacing.x = 4.;
        add(ui)
    });
}
/// A slider and the number it stands for, which can be typed. `by` turns the
/// value into that number.
pub(crate) fn slide(
    ui: &mut Ui,
    name: &str,
    x: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    usual: f32,
    by: f32,
    unit: &str,
) {
    slider(ui, name, x, range, usual, Some((by, unit)));
}

pub(crate) fn whole(
    ui: &mut Ui,
    name: &str,
    x: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    usual: f32,
) {
    slider(ui, name, x, range, usual, None);
}

fn slider(
    ui: &mut Ui,
    name: &str,
    x: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    usual: f32,
    display: Option<(f32, &str)>,
) {
    let (by, unit) = display.unwrap_or((1., ""));
    row(ui, name, |ui| {
        let (low, high) = (*range.start(), *range.end());
        let part = |v: f32| (v - low) / (high - low).max(f32::EPSILON);
        let wide = ui.available_width() - 90.;
        let (r, hit) = ui.allocate_exact_size(vec2(wide, 28.), Sense::click_and_drag());
        let lane = r.shrink2(vec2(9., 0.));
        value_menu(&hit, x, range.clone(), usual);
        let old = part(*x);
        let new = travel(&hit, old, lane.left(), lane.width(), false, part(usual));
        if new != old
            && display.is_none()
            && hit.has_focus()
            && ui.input(|i| i.key_pressed(Key::ArrowLeft) || i.key_pressed(Key::ArrowRight))
        {
            *x = (*x + (new - old).signum()).clamp(low, high);
        } else if new != old {
            // Settings sit on whole steps of what is shown.
            let step = if display.is_none() || (high - low) * by > 10. {
                1.
            } else {
                0.01
            };
            let value = (low + (high - low) * new) * by;
            *x = ((value / step).round() * step / by).clamp(low, high);
        }
        let lit = hit.hovered() || hit.dragged();
        slider_thumb(ui.painter(), lane, part(*x), MINT, lit, false);
        hit.widget_info(|| WidgetInfo::slider(ui.is_enabled(), f64::from(*x * by), name));
        ui.spacing_mut().interact_size.x = 82.;
        let mut value = *x * by;
        let key = DragValue::new(&mut value).range(low * by..=high * by);
        if ui
            .add(number_key(
                key.speed(if display.is_none() {
                    0.2
                } else {
                    ((high - low) * by / 150.).clamp(0.01, 1.)
                })
                .max_decimals(if display.is_none() { 0 } else { 2 })
                .suffix(unit),
            ))
            .changed()
        {
            *x = value / by;
        }
    });
}
