use super::*;
/// A cheap copy-on-write clipboard for use within one project.
#[derive(Clone)]
pub struct Section {
    song: Project,
    tracks: Vec<usize>,
    a: f32,
    b: f32,
}
/// Capture an interval. An empty track selection means all tracks.
pub fn copy_section(p: &Project, ids: &[usize], a: f32, b: f32) -> Result<Section> {
    range(a, b)?;
    Ok(Section {
        song: p.clone(),
        tracks: tracks(p, ids)?,
        a,
        b,
    })
}
/// Capture and remove an interval.
pub fn cut_section(
    p: &mut Project,
    ids: &[usize],
    a: f32,
    b: f32,
    ripple: bool,
) -> Result<Section> {
    let s = copy_section(p, ids, a, b)?;
    delete_section(p, ids, a, b, ripple)?;
    Ok(s)
}
fn splice(
    p: &mut Project,
    ids: &[usize],
    a: f32,
    b: f32,
    width: f32,
    src: Option<&Section>,
) -> Result<String> {
    let v = tracks(p, ids)?;
    let delta = a + width - b;
    if let Some(s) = src {
        ensure!(
            s.tracks.len() == v.len(),
            "Select as many destination tracks as copied tracks"
        );
    }
    let map = |x: f32| {
        if x < a {
            Some(x)
        } else if x >= b {
            Some(x + delta)
        } else {
            None
        }
    };
    for (n, &i) in v.iter().enumerate() {
        let mut out = vec![];
        let t = &p.tracks[i];
        let automation = splice_lanes(
            t,
            a,
            b,
            width,
            src.map(|s| (s, &s.song.tracks[s.tracks[n]].automation)),
        );
        for c in &t.clips {
            for mut x in clips::parts(p, c, &[a, b])? {
                if let Some(start) = map(x.start) {
                    x.start = start;
                    out.push(x)
                }
            }
        }
        if let Some(s) = src {
            let from = &s.song.tracks[s.tracks[n]];
            for c in &from.clips {
                if c.start < s.b && c.end() > s.a {
                    let mut x = clips::piece(&s.song, c, c.start.max(s.a), c.end().min(s.b))?;
                    x.start = a + (x.start - s.a);
                    // A cut may have been followed by sample-pool compaction.
                    // Resolve the original recordings by identity before validating the paste.
                    let mut remap = |index: &mut usize| {
                        let sample = &s.song.samples[*index];
                        *index = p
                            .samples
                            .iter()
                            .position(|other| std::sync::Arc::ptr_eq(other, sample))
                            .unwrap_or_else(|| {
                                p.samples.push(sample.clone());
                                p.samples.len() - 1
                            });
                    };
                    if let Some(index) = &mut x.sample {
                        remap(index)
                    }
                    for take in &mut x.takes {
                        remap(&mut take.sample)
                    }
                    x.id = ObjectId::new();
                    out.push(x)
                }
            }
        }
        out.sort_by(|x, y| x.start.total_cmp(&y.start));
        p.tracks[i].clips = out.into();
        p.tracks[i].automation = automation;
    }
    if v.len() == p.tracks.len() {
        p.master_automation = splice_lanes(
            &p.master_track(),
            a,
            b,
            width,
            src.map(|s| (s, &s.song.master_automation)),
        );
        let mut tempo = vec![];
        tempo_part(&mut tempo, p.bpm, p, 0., a, 0.);
        if let Some(s) = src {
            tempo_part(&mut tempo, p.bpm, &s.song, s.a, s.b, a);
        }
        tempo_part(&mut tempo, p.bpm, p, b, f32::INFINITY, a + width);
        p.tempo = tempo.into();
        let resume_key = p.key_at(b).to_owned();
        let before = p.meter.signature_at(a);
        let after = p.meter.signature_at(b);
        let mut meters: Vec<_> = p
            .meter
            .changes()
            .iter()
            .filter_map(|m| map(m.start).map(|x| (x, m.signature)))
            .collect();
        if width > 0. {
            meters.push((a, src.map_or(before, |s| s.song.meter.signature_at(s.a))))
        }
        if a + width < MAX_BEATS {
            meters.push((a + width, after))
        }
        macro_rules! timeline {
            ($list:ident,$field:ident,$refresh:expr) => {
                p.$list.retain_mut(|q| {
                    if let Some(y) = map(q.$field) {
                        q.$field = y;
                        true
                    } else {
                        false
                    }
                });
                if let Some(s) = src {
                    for q in s
                        .song
                        .$list
                        .iter()
                        .filter(|q| (s.a..s.b).contains(&q.$field))
                    {
                        let mut x = (*q).clone();
                        x.$field = a + (q.$field - s.a);
                        ($refresh)(&mut x);
                        p.$list.push(x);
                    }
                }
                p.$list.sort_by(|x, y| x.$field.total_cmp(&y.$field));
            };
        }
        timeline!(cues, start, |c: &mut Cue| c.id = ObjectId::new());
        timeline!(keys, beat, |_: &mut KeyChange| {});
        // A section can start halfway through a key or tempo region. Carry
        // that state across the splice as well as the explicit changes.
        if let Some(s) = src {
            restore_key(p, a, s.song.key_at(s.a));
        }
        if a + width < MAX_BEATS && (src.is_some() || b > a) {
            restore_key(p, a + width, &resume_key);
        }
        if let Some(s) = src {
            meters.extend(
                s.song
                    .meter
                    .changes()
                    .iter()
                    .filter(|m| m.start > s.a && m.start < s.b)
                    .map(|m| (a + (m.start - s.a), m.signature)),
            )
        }
        meters.sort_by(|x, y| x.0.total_cmp(&y.0));
        meters.dedup_by(|x, y| x.0 == y.0);
        meters.dedup_by(|x, y| x.1 == y.1);
        p.meter = MeterMap::from_starts(meters)
            .context("Align section boundaries to complete bars across meter changes")?;
        if delta != 0. {
            let shift = |x| map(x).unwrap_or(a);
            p.loop_start = shift(p.loop_start);
            p.loop_end = shift(p.loop_end).max(p.loop_start + 0.25);
        }
    }
    done(p, "Edited section", a)
}
fn restore_key(p: &mut Project, at: f32, key: &str) {
    if p.key_at(at) != key && !p.keys.iter().any(|x| x.beat == at) {
        let i = p.keys.partition_point(|x| x.beat < at);
        p.keys.insert(
            i,
            KeyChange {
                beat: at,
                key: key.into(),
            },
        );
    }
}
/// Overwrite an interval or insert a copy before existing material.
pub fn paste_section(
    p: &mut Project,
    ids: &[usize],
    at: f32,
    s: &Section,
    ripple: bool,
) -> Result<String> {
    let width = s.b - s.a;
    range(at, at + width)?;
    splice(
        p,
        ids,
        at,
        if ripple { at } else { at + width },
        width,
        Some(s),
    )
}
/// Clear a range and optionally close the gap.
pub fn delete_section(
    p: &mut Project,
    ids: &[usize],
    a: f32,
    b: f32,
    ripple: bool,
) -> Result<String> {
    range(a, b)?;
    splice(p, ids, a, b, if ripple { 0. } else { b - a }, None)
}
/// Repeat the selected range immediately after itself.
pub fn duplicate_section(
    p: &mut Project,
    ids: &[usize],
    a: f32,
    b: f32,
    ripple: bool,
) -> Result<String> {
    let s = copy_section(p, ids, a, b)?;
    paste_section(p, ids, b, &s, ripple)
}
/// Insert positive or remove negative counts of whole bars.
pub fn ripple_bars(p: &mut Project, bar: u32, count: i32) -> Result<String> {
    ensure!(
        (1..=p.meter.bar_before(MAX_BEATS)).contains(&bar)
            && count != 0
            && count.unsigned_abs() <= 16384,
        "Choose an existing bar and a nonzero bar count"
    );
    let a = p.meter.bar_start(bar);
    if count < 0 {
        delete_section(
            p,
            &[],
            a,
            p.meter.bar_start(bar + count.unsigned_abs()),
            true,
        )
    } else {
        let width = p.meter.signature_at(a).length() * count as f32;
        range(a, a + width)?;
        splice(p, &[], a, a, width, None)
    }
}

/// A tempo marker's ramp belongs to the interval *before* it. Close a
/// crossing ramp on the left and pin its new origin on the right.
fn tempo_part(out: &mut Vec<TempoChange>, opening: f32, p: &Project, from: f32, to: f32, at: f32) {
    if from >= to {
        return;
    }
    let clock = p.clock();
    let bpm = clock.bpm_at(from.into()) as f32;
    let first = p.tempo.partition_point(|t| t.beat <= from);
    let next = &p.tempo[first..];
    let (last, current) = out.last().map_or((0., opening), |t| (t.beat, t.bpm));
    let marked = first > 0 && p.tempo[first - 1].beat == from;
    let mut push = |change: TempoChange| {
        // A jump straight out of a ramp needs two distinct positions. Moving
        // the same seam later can round both positions to one beat again.
        if let Some(prev) = out.last_mut()
            && prev.beat == change.beat
        {
            prev.beat = change.beat.next_down();
            if out.len() >= 2 && out[out.len() - 2].beat >= change.beat.next_down() {
                out.pop();
            }
        }
        out.push(change);
    };
    if current != bpm || (last != at && (marked || next.first().is_some_and(|t| t.ramp))) {
        push(TempoChange {
            beat: at,
            bpm,
            ramp: false,
        });
    }
    for &t in next {
        if t.beat >= to {
            if t.ramp {
                push(TempoChange {
                    beat: at + (to - from),
                    bpm: clock.bpm_at(to.into()) as f32,
                    ramp: true,
                });
            }
            break;
        }
        push(TempoChange {
            beat: at + (t.beat - from),
            ..t
        });
    }
}

/// Splice envelopes, including portions of curves with no written points.
/// An empty insertion holds the left edge until the old envelope resumes.
fn splice_lanes(
    track: &Track,
    a: f32,
    b: f32,
    width: f32,
    src: Option<(&Section, &Automation)>,
) -> Automation {
    let mut result = track.automation.clone();
    if let Some((_, lanes)) = src {
        for l in lanes.lanes() {
            if result.lane(l.target).is_none() {
                let new = result.lane_mut(l.target);
                new.bypass = l.bypass;
                new.points
                    .push(AutomationPoint::new(0., l.target.base(track)));
            }
        }
    }
    let targets: Vec<_> = result.lanes().map(|l| l.target).collect();
    for target in targets {
        let lane = result.lane_mut(target);
        let source = src.and_then(|(s, lanes)| lanes.lane(target).map(|l| (s, l)));
        if source.is_none() {
            if lane.points.last().is_some_and(|q| q.beat < a) {
                continue;
            }
            if lane.points[0].beat >= b {
                let first = lane.points[0].beat;
                let mut points = vec![];
                lane_part(
                    &mut points,
                    lane,
                    first,
                    f32::INFINITY,
                    a + width + (first - b),
                );
                lane.points = points.into();
                continue;
            }
        }
        let mut points = Vec::new();
        lane_part(&mut points, lane, 0., a, 0.);
        if let Some((s, from)) = source {
            lane_part(&mut points, from, s.a, s.b, a);
        }
        lane_part(&mut points, lane, b, f32::INFINITY, a + width);
        lane.points = points.into();
    }
    result
}

fn lane_part(out: &mut Vec<AutomationPoint>, lane: &AutomationLane, from: f32, to: f32, at: f32) {
    if from >= to {
        return;
    }
    let points = &lane.points;
    let mut i = points.partition_point(|p| p.beat <= from);
    let mut start = from;
    let mut push = |beat: f32, value: f32, curve: Curve| {
        let beat = at + (beat - from);
        if let Some(prev) = out.last_mut()
            && prev.beat == beat
        {
            if prev.value != value {
                // Keep a discontinuity at the seam without pulling the sweep
                // on its left toward the first value on the right.
                prev.beat = beat.next_down();
                prev.curve = Curve::Hold;
                if out.len() >= 2 && out[out.len() - 2].beat >= beat.next_down() {
                    out.pop();
                }
            } else {
                out.pop();
            }
        }
        out.push(AutomationPoint { beat, value, curve });
    };
    loop {
        let Some(right) = points.get(i) else {
            let last = points[i - 1];
            push(
                start,
                last.value,
                if to.is_infinite() {
                    last.curve
                } else {
                    Curve::Hold
                },
            );
            break;
        };
        let end = to.min(right.beat);
        if i == 0 {
            push(start, right.value, Curve::Hold);
        } else {
            let left = points[i - 1];
            let cut = start != left.beat || end != right.beat;
            if !cut || matches!(left.curve, Curve::Linear | Curve::Hold) {
                push(start, lane.at(start), left.curve);
            } else {
                // A fragment of an ease curve generally isn't the same ease
                // curve. Approximate only the cut span in the knob's own units.
                let n = (128. * (end - start) / (right.beat - left.beat)).ceil() as u32;
                for j in 0..n {
                    let x = start + (end - start) * (j as f32 / n as f32);
                    push(x, lane.at(x), Curve::Linear);
                }
            }
            if end == to && left.curve != Curve::Hold {
                push(end, lane.at(end), Curve::Hold);
            }
        }
        if end == to {
            break;
        }
        start = end;
        i += 1;
    }
}

#[test]
fn cut_audio_survives_pool_compaction() -> Result<()> {
    let mut p = Project::default();
    let sample = Sample::from_frames(vec![[0.1; 2]; 4800], 48000)?;
    p.samples.push(sample.clone());
    let mut t = Track::new("Take", Sound::Audio);
    let mut c = Clip::new("Take", 0., 1.);
    c.sample = Some(0);
    t.clips.push(c);
    p.tracks.push(t);
    let data = cut_section(&mut p, &[], 0., 4., false)?;
    crate::files::compact(&mut p);
    assert!(p.samples.is_empty());
    paste_section(&mut p, &[], 4., &data, false)?;
    assert!(std::sync::Arc::ptr_eq(&p.samples[0], &sample));
    p.validate()
}
#[cfg(test)]
mod tests {
    use super::*;

    fn sweep() -> Project {
        let mut p = Project {
            bpm: 60.,
            ..Default::default()
        };
        p.tracks.push(Track::new("Keys", Sound::Keys));
        p.tempo.push(TempoChange {
            beat: 16.,
            bpm: 120.,
            ramp: true,
        });
        for i in [0, MASTER] {
            let lane = p.lanes_mut(i).unwrap().lane_mut(AutomationTarget::Volume);
            lane.points = vec![
                AutomationPoint::new(0., -16.),
                AutomationPoint::new(16., 0.),
            ]
            .into();
        }
        p
    }

    fn matches_source(p: &Project, pairs: &[(f32, f32)]) {
        let clock = p.clock();
        for &(beat, original) in pairs {
            let bpm = clock.bpm_at(beat.into());
            assert!(
                (bpm - f64::from(60. + 3.75 * original)).abs() < 1e-4,
                "{beat}: {bpm}"
            );
            for i in [0, MASTER] {
                let db = p
                    .lanes(i)
                    .unwrap()
                    .read(AutomationTarget::Volume, beat)
                    .unwrap();
                assert!((db - (original - 16.)).abs() < 1e-4, "{beat}: {db}");
            }
        }
    }

    #[test]
    fn duplicate_inside_sweeps_keeps_both_passes_and_the_release() -> Result<()> {
        let mut p = sweep();
        duplicate_section(&mut p, &[], 4., 8., true)?;
        matches_source(
            &p,
            &[
                (2., 2.),
                (6., 6.),
                (8., 4.),
                (10., 6.),
                (12., 8.),
                (16., 12.),
                (20., 16.),
            ],
        );
        let clock = p.clock();
        assert!((clock.span(4., 8.) - clock.span(8., 12.)).abs() < 1e-5);
        // Moving the jump to a beat with less f32 precision must stay valid.
        ripple_bars(&mut p, 1, 2)?;
        matches_source(
            &p,
            &[(14., 6.), (16., 4.), (18., 6.), (20., 8.), (24., 12.)],
        );
        Ok(())
    }

    #[test]
    fn insert_delete_and_overwrite_preserve_the_outside_of_ramps() -> Result<()> {
        let mut p = sweep();
        ripple_bars(&mut p, 3, 1)?;
        matches_source(&p, &[(4., 4.), (8., 8.), (10., 8.), (12., 8.), (16., 12.)]);
        ripple_bars(&mut p, 3, -1)?;
        matches_source(&p, &[(4., 4.), (8., 8.), (12., 12.)]);
        let mut p = sweep();
        let part = copy_section(&p, &[], 8., 12.)?;
        paste_section(&mut p, &[], 4., &part, false)?;
        matches_source(&p, &[(2., 2.), (4., 8.), (6., 10.), (8., 8.), (10., 10.)]);
        let mut p = sweep();
        delete_section(&mut p, &[], 4., 8., true)?;
        matches_source(&p, &[(2., 2.), (4., 8.), (8., 12.), (12., 16.)]);
        Ok(())
    }

    #[test]
    fn partial_track_copy_preserves_curved_filters_and_steps_without_moving_the_master()
    -> Result<()> {
        let mut p = sweep();
        p.tracks.push(Track::new("Bass", Sound::Bass));
        let target = AutomationTarget::Cutoff;
        let lane = p.tracks[0].automation.lane_mut(target);
        lane.points = vec![
            AutomationPoint {
                beat: 0.,
                value: 80.,
                curve: Curve::Smooth,
            },
            AutomationPoint {
                beat: 8.,
                value: 16000.,
                curve: Curve::Hold,
            },
            AutomationPoint::new(12., 40.),
        ]
        .into();
        let before = p.clone();
        duplicate_section(&mut p, &[0], 4., 12., true)?;
        assert_eq!(p.master_automation, before.master_automation);
        assert_eq!(p.tempo, before.tempo);
        for (at, old) in [
            (1.3, 1.3),
            (11., 11.),
            (12., 4.),
            (14.15, 6.15),
            (19., 11.),
            (20., 12.),
        ] {
            let value = |p: &Project, beat| p.tracks[0].automation.read(target, beat).unwrap();
            assert!((value(&p, at) / value(&before, old) - 1.).abs() < 0.001);
        }
        Ok(())
    }
}
