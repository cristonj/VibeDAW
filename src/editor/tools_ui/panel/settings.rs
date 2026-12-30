use super::*;

fn amount(ui: &mut Ui, name: &str, v: &mut f32, usual: f32) {
    slide(ui, name, v, 0.0..=1., usual, 100., "%");
}

fn integer(ui: &mut Ui, name: &str, value: &mut u8, min: u8, max: u8, usual: u8) {
    let mut v = f32::from(*value);
    let range = f32::from(min)..=f32::from(max);
    ui.add_enabled_ui(min < max, |ui| {
        crate::skin::parameters::whole(ui, name, &mut v, range, f32::from(usual.clamp(min, max)));
    });
    *value = v.round() as u8;
}

fn time(ui: &mut Ui, name: &str, v: &mut f32) {
    row(ui, name, |ui| {
        menu::step_menu(ui, v);
        ui.add(number_key(
            DragValue::new(v)
                .range(1. / 64. ..=16.)
                .speed(0.01)
                .max_decimals(4)
                .suffix(" beats"),
        ));
    });
}

fn transpose(ui: &mut Ui, n: &mut i16, degrees: &mut bool) {
    row(ui, "Interval", |ui| {
        ui.add(number_key(DragValue::new(n).range(-48..=48).speed(0.1)));
        segments(ui, degrees, &[(false, "Semitones"), (true, "Degrees")]);
    });
}

pub(in crate::editor) fn rhythm_controls(ui: &mut Ui, r: &mut Rhythm) {
    integer(ui, "Steps", &mut r.steps, 1, 32, 8);
    r.hits = r.hits.min(r.steps);
    r.rotate = r.rotate.min(r.steps - 1);
    integer(ui, "Hits", &mut r.hits, 1, r.steps, 3);
    integer(ui, "Rotate", &mut r.rotate, 0, r.steps - 1, 0);
    pattern(ui, *r);
}

fn pattern(ui: &mut Ui, r: Rhythm) {
    let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), 17.), Sense::hover());
    let size = area.width() / f32::from(r.steps);
    for i in 0..r.steps {
        let x = area.left() + f32::from(i) * size;
        let cell = Rect::from_min_size(pos2(x, area.top()), vec2(size, area.height()))
            .shrink2(vec2(1.5, 1.));
        ui.painter()
            .rect_filled(cell, 2., if r.hit(usize::from(i)) { MINT } else { RAISED });
    }
}

pub(super) fn settings(ui: &mut Ui, t: &mut Tool, song: &Project) {
    match t {
        Tool::Rhythm(r, gate) => {
            rhythm_controls(ui, r);
            slide(ui, "Gate", gate, 0.05..=1., 0.75, 100., "%");
            label(ui, "Divide each note into steps and spread hits evenly.");
        }
        Tool::Accent {
            every,
            offset,
            gain,
        } => {
            integer(ui, "Every", every, 1, 32, 4);
            *offset = (*offset).min(*every - 1);
            integer(ui, "Offset", offset, 0, *every - 1, 0);
            pattern(
                ui,
                Rhythm {
                    steps: *every,
                    hits: 1,
                    rotate: *offset,
                },
            );
            slide(ui, "Velocity", gain, 0.0..=2., 1.3, 100., "%");
            label(ui, "Count simultaneous notes as one attack.");
        }
        Tool::Echo {
            repeats,
            spacing,
            decay,
        } => {
            integer(ui, "Repeats", repeats, 1, 16, 2);
            time(ui, "Spacing", spacing);
            slide(ui, "Velocity", decay, 0.01..=1., 0.6, 100., "%");
            label(
                ui,
                "Each repeat takes a share of the previous velocity. Echoes stop at the clip edge.",
            );
        }
        Tool::Harmonize {
            interval: n,
            degrees,
            level,
        } => {
            // Use contiguous drag positions for -24..-1 and +1..+24. Zero
            // would stop audition, and flipping its sign on every frame jitters.
            row(ui, "Interval", |ui| {
                let mut pos = *n - i16::from(*n > 0);
                let signed = |p: i16| p + i16::from(p >= 0);
                let key = DragValue::new(&mut pos)
                    .range(-24..=23)
                    .speed(0.1)
                    .custom_formatter(move |v, _| signed(v.round() as i16).to_string())
                    .custom_parser(|s| {
                        let n = s.trim().parse::<i16>().ok()?;
                        (n != 0).then(|| f64::from(n - i16::from(n > 0)))
                    });
                ui.add(number_key(key));
                *n = signed(pos);
                segments(ui, degrees, &[(false, "Semitones"), (true, "Degrees")]);
            });
            slide(ui, "New voice", level, 0.01..=1., 0.7, 100., "%");
            label(
                ui,
                "Add a voice above or below. Two degrees up gives a third in the key at each note.",
            );
        }
        Tool::Quantize {
            grid,
            strength,
            ends,
            swing,
        } => {
            time(ui, "Grid", grid);
            amount(ui, "Strength", strength, 1.);
            amount(ui, "Swing", swing, 0.);
            tick(ui, ends, "Quantize ends");
        }
        Tool::Groove(g, strength) => {
            ui.add(Label::new(&g.name).truncate())
                .on_hover_text(&g.name);
            if !song.grooves.is_empty() {
                ui.ink_menu_button("Choose song groove", |ui| {
                    ScrollArea::vertical().max_height(200.).show(ui, |ui| {
                        for choice in &song.grooves {
                            if ui.ink_button(&choice.name).clicked() {
                                *g = choice.clone();
                                ui.close();
                            }
                        }
                    });
                });
            }
            amount(ui, "Strength", strength, 1.);
            label(ui, "The timing and dynamics travel with the saved chain.");
        }
        Tool::Scale(v) => slide(ui, "Scale", v, 0.0..=2., 1., 100., "%"),
        Tool::Ramp(a, b) => {
            amount(ui, "Start", a, 0.4);
            amount(ui, "End", b, 1.);
        }
        Tool::Compress(a, b) => {
            amount(ui, "Threshold", a, 0.4);
            slide(ui, "Ratio", b, 1.0..=12., 2., 1., " to 1");
        }
        Tool::Length(v) => slide(ui, "Scale", v, 0.01..=4., 1., 100., "%"),
        Tool::Fixed(v) => time(ui, "Length", v),
        Tool::Transpose(n, degrees) => transpose(ui, n, degrees),
        Tool::Humanize {
            beats,
            velocity,
            seed,
        } => {
            slide(ui, "Timing ±", beats, 0.0..=0.25, 0.02, 1., " beats");
            amount(ui, "Velocity ±", velocity, 0.08);
            row(ui, "Seed", |ui| {
                ui.add(number_key(DragValue::new(seed)));
                if ui.ink_button("Next seed").clicked() {
                    *seed = seed.wrapping_add(1);
                }
            });
            label(ui, "The same seed repeats the same variation.");
        }
        Tool::Strum(v) => {
            slide(ui, "Spacing", v, -0.25..=0.25, 0.04, 1., " beats");
            label(ui, "Negative spacing starts with the highest note.");
        }
        Tool::Arpeggiate(direction, rate) => {
            row(ui, "Direction", |ui| {
                segments(
                    ui,
                    direction,
                    &[
                        (Direction::Up, "Up"),
                        (Direction::Down, "Down"),
                        (Direction::UpDown, "Up-down"),
                    ],
                );
            });
            time(ui, "Step", rate);
        }
        Tool::Chop(parts) => integer(ui, "Steps", parts, 2, 32, 2),
        Tool::Legato => label(
            ui,
            "Hold each note until the next attack or the end of the clip.",
        ),
        Tool::Short => label(ui, "Halve each note’s duration."),
        Tool::Snap => label(
            ui,
            "Move pitches to the closest note in the key at each attack.",
        ),
        Tool::Glue => label(ui, "Join touching notes of the same pitch."),
        Tool::Reverse => label(ui, "Reverse the timing of the selected notes."),
        Tool::Invert => label(ui, "Mirror pitches between the lowest and highest notes."),
    }
}
