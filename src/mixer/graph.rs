use super::*;
use crate::model::*;
use std::f64::consts::TAU;

/// Prepare each filter once per graph, then evaluate the whole chain at
/// each frequency. Double precision matters for narrow bands near DC.
fn response(fx: &ChannelFx) -> impl Fn(f32) -> f32 + use<> {
    let rate = f64::from(crate::audio::EXPORT_RATE);
    let filters: Vec<_> = fx
        .eq
        .iter()
        .copied()
        .chain(fx.high_pass.map(Band::high_pass))
        .map(|b| {
            let w = TAU * (f64::from(b.freq) / rate).min(0.49);
            crate::dsp::signal::Filter::from(b.kind).biquad(
                w,
                f64::from(b.q),
                10f64.powf(f64::from(b.gain_db) / 40.),
            )
        })
        .collect();
    move |hz| {
        let (s, c) = (TAU * f64::from(hz) / rate).sin_cos();
        let power = |x: f64, y: f64, z: f64| ((x + z) * c + y).powi(2) + ((x - z) * s).powi(2);
        let ratio: f64 = filters
            .iter()
            .map(|&[b0, b1, b2, a0, a1, a2]| (power(b0, b1, b2) / power(a0, a1, a2)).max(1e-12))
            .product();
        (10. * ratio.log10()) as f32
    }
}
pub(super) fn eq(ui: &mut Ui, fx: &mut ChannelFx, live: Option<&crate::dsp::live::Live>) {
    let (r, hit) =
        ui.allocate_exact_size(vec2(ui.available_width(), 162.), Sense::click_and_drag());
    let p = ui.painter_at(r);
    p.rect_filled(r, 5., BASE);
    let x = |hz: f32| r.left() + r.width() * (hz / 20.).log10() / 3.;
    let y = |db: f32| r.center().y - db * r.height() / 48.;
    let freq = |v: f32| 20. * 1000f32.powf(v);
    if let Some(live) = live {
        let curve = live.curve();
        let mut fill = Mesh::default();
        let mut top = Vec::with_capacity(curve.len());
        for (i, db) in curve.iter().enumerate() {
            let at = pos2(
                r.left() + r.width() * i as f32 / (curve.len() - 1) as f32,
                r.bottom() - r.height() * ((*db + 90.) / 90.).clamp(0., 1.),
            );
            let k = fill.vertices.len() as u32;
            fill.colored_vertex(at, MINT.gamma_multiply(0.30));
            fill.colored_vertex(pos2(at.x, r.bottom()), MINT.gamma_multiply(0.06));
            if k > 0 {
                fill.add_triangle(k - 2, k - 1, k);
                fill.add_triangle(k, k - 1, k + 1);
            }
            top.push(at);
        }
        p.add(fill);
        p.add(Shape::line(
            top,
            Stroke::new(1_f32, MINT.gamma_multiply(0.55)),
        ));
    }
    for (hz, name) in [
        (50., "50"),
        (100., "100"),
        (500., "500"),
        (1000., "1k"),
        (5000., "5k"),
        (10000., "10k"),
    ] {
        line(&p, pos2(x(hz), r.top()), pos2(x(hz), r.bottom()), RAISED);
        text(
            &p,
            pos2(x(hz) + 3., r.bottom() - 4.),
            Align2::LEFT_BOTTOM,
            name,
            10.,
            DIM,
        );
    }
    for db in [-12., 0., 12.] {
        line(&p, pos2(r.left(), y(db)), pos2(r.right(), y(db)), RAISED);
        text(
            &p,
            pos2(r.left() + 4., y(db) - 2.),
            Align2::LEFT_BOTTOM,
            if db == 0. {
                "0".into()
            } else {
                format!("{db:+}")
            },
            10.,
            DIM,
        );
    }
    if live.is_none() {
        let label = p.layout_no_wrap(
            "Press Play to see the spectrum".into(),
            FontId::proportional(12.),
            DIM,
        );
        let rect = Align2::CENTER_TOP.anchor_size(r.center_top() + vec2(0., 10.), label.size());
        p.rect_filled(rect.expand2(vec2(4., 1.)), 2., BASE);
        p.galley(rect.min, label, DIM);
    }
    // A filter without gain keeps its number on the 0 dB line.
    let node = |b: &Band| {
        pos2(
            x(b.freq),
            y(if b.kind.uses_gain() { b.gain_db } else { 0. }),
        )
    };
    let near = |fx: &ChannelFx, pos: Pos2| fx.eq.iter().rposition(|b| node(b).distance(pos) < 12.);
    let key = hit.id.with("band");
    if let Some(pos) = hit.interact_pointer_pos() {
        let selected = near(fx, pos);
        if hit.drag_started() || hit.secondary_clicked() || hit.clicked() {
            let pick = near(fx, ui.input(|i| i.pointer.press_origin()).unwrap_or(pos));
            ui.data_mut(|d| d.insert_temp(key, pick));
        }
        let f = freq(((pos.x - r.left()) / r.width()).clamp(0., 1.));
        let gain = ((r.center().y - pos.y) * 48. / r.height()).clamp(-24., 24.);
        if hit.double_clicked() && selected.is_none() && fx.eq.len() < MAX_BANDS {
            fx.eq.push(Band {
                freq: f,
                gain_db: gain,
                q: 0.71,
                kind: BandKind::Peak,
            });
        }
        if hit.dragged()
            && let Some(i) = ui.data(|d| d.get_temp::<Option<usize>>(key)).flatten()
            && let Some(b) = fx.eq.get_mut(i)
        {
            b.freq = f;
            if b.kind.uses_gain() {
                b.gain_db = gain;
            } else {
                b.q = (b.q * (-hit.drag_delta().y * 0.02).exp()).clamp(0.1, 18.);
            }
        }
    }
    let mut probe = None;
    if let Some(pos) = hit.hover_pos() {
        let target = if hit.dragged() {
            ui.data(|d| d.get_temp::<Option<usize>>(key)).flatten()
        } else {
            near(fx, pos)
        };
        if let Some(b) = target.and_then(|i| fx.eq.get_mut(i)) {
            let delta = ui.input_mut(|i| std::mem::take(&mut i.smooth_scroll_delta.y));
            b.q = (b.q * (delta * 0.008).exp()).clamp(0.1, 18.);
            let gain = if b.kind.uses_gain() {
                format!("    {}", units::signed_db(b.gain_db))
            } else {
                String::new()
            };
            let name = b.kind.display_name();
            hit.clone()
                .on_hover_text(format!("{name}    {:.0} Hz{gain}    Q {:.2}", b.freq, b.q));
        } else if !hit.dragged() {
            probe = Some(pos);
        }
    }
    let gain_at = response(fx);
    let curve = (0..=400)
        .map(|n| {
            let t = n as f32 / 400.;
            pos2(lerp(r.x_range(), t), y(gain_at(freq(t))))
        })
        .collect();
    p.add(Shape::line(curve, Stroke::new(2_f32, MINT)));
    if let Some(pos) = probe {
        let hz = freq(((pos.x - r.left()) / r.width()).clamp(0., 1.));
        let gain = gain_at(hz);
        p.circle_filled(
            pos2(pos.x, y(gain).clamp(r.top() + 3., r.bottom() - 3.)),
            3.,
            FG,
        );
        hit.clone()
            .on_hover_text_at_pointer(format!("{hz:.0} Hz    {}", units::signed_db(gain)));
    }
    for (i, b) in fx.eq.iter().enumerate() {
        p.circle_filled(node(b), 8., MINT);
        text(
            &p,
            node(b),
            Align2::CENTER_CENTER,
            (i + 1).to_string(),
            11.,
            BASE,
        );
    }
    hit.context_menu(|ui| {
        if let Some(i) = ui.data(|d| d.get_temp::<Option<usize>>(key)).flatten()
            && let Some(b) = fx.eq.get_mut(i)
        {
            for kind in [
                BandKind::Peak,
                BandKind::LowShelf,
                BandKind::HighShelf,
                BandKind::HighPass,
                BandKind::LowPass,
                BandKind::Notch,
            ] {
                if ui
                    .ink_selectable_value(&mut b.kind, kind, kind.display_name())
                    .clicked()
                {
                    ui.close();
                }
            }
            if menu_item(ui, "Reset band", None) {
                b.gain_db = 0.;
                b.q = 0.71;
                b.kind = BandKind::Peak;
            }
            if menu_item(ui, "Remove band", None) {
                fx.eq.remove(i);
            }
        } else if menu_item(ui, "Reset EQ", None) {
            fx.eq.clear();
        }
    });
}
pub(super) fn transfer(ui: &mut Ui, g: &Compressor) {
    let (r, _) = ui.allocate_exact_size(vec2(116., 96.), Sense::hover());
    let p = ui.painter_at(r);
    p.rect_filled(r, 4., BASE);
    line(&p, r.left_bottom(), r.right_top(), RAISED);
    let points = (0..=160)
        .map(|n| {
            let input = n as f32 / 2. - 80.;
            let reduction = g.reduction_db(input);
            let out = input
                + 20. * (1. + g.mix * (10f32.powf((g.makeup_db - reduction) / 20.) - 1.)).log10();
            pos2(
                r.right() + r.width() * input / 80.,
                r.top() - r.height() * out / 80.,
            )
        })
        .collect();
    p.add(Shape::line(points, Stroke::new(2_f32, MINT)));
}
#[test]
fn peak_response_matches_gain() {
    let b = Band {
        kind: BandKind::Peak,
        freq: 80.,
        gain_db: 9.,
        q: 3.,
    };
    let mut fx = ChannelFx {
        eq: vec![b],
        ..Default::default()
    };
    assert!((response(&fx)(80.) - 9.).abs() < 0.001);
    fx.high_pass = Some(80.);
    fx.eq.push(b);
    // Both peaks and the high-pass cutoff contribute to the readout.
    assert!((response(&fx)(80.) - (18. + 20. * 0.707_f32.log10())).abs() < 0.001);
}
#[test]
fn dragging_a_notch_changes_its_width_and_keeps_its_gain() {
    let ctx = Context::default();
    let mut fx = ChannelFx {
        eq: vec![Band {
            kind: BandKind::Notch,
            freq: 632.45,
            gain_db: 9.,
            q: 1.,
        }],
        ..Default::default()
    };
    // 632 Hz is the middle of the graph, and 0 dB is its middle row.
    let from = pos2(200., 81.);
    use crate::studio::testkit::{left, window};
    for events in [
        vec![Event::PointerMoved(from)],
        vec![left(from, true)],
        vec![Event::PointerMoved(from - vec2(0., 30.))],
        vec![Event::PointerMoved(from - vec2(0., 40.))],
        vec![left(from - vec2(0., 40.), false)],
    ] {
        let raw = window(vec2(400., 300.), 1., events);
        let _ = ctx.run(raw, |ctx| {
            CentralPanel::default()
                .frame(Frame::NONE)
                .show(ctx, |ui| eq(ui, &mut fx, None));
        });
    }
    assert_eq!(fx.eq[0].gain_db, 9.);
    assert!(fx.eq[0].q > 1.5, "{}", fx.eq[0].q);
}
