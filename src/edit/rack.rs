//! A step sequencer over every instrument at once. Steps are ordinary notes in
//! ordinary clips, so the piano roll and the arrangement show the same music.
use super::*;

/// One line of the rack: a drum of a kit, or one pitch of an instrument.
#[derive(Clone, Debug, PartialEq)]
pub struct RackRow {
    pub track: usize,
    pub pitch: u8,
    pub name: String,
}

/// Lines for every track that plays notes. A kit gets a line for each drum it
/// uses. An instrument gets its most played pitch, unless `chosen` names one.
pub fn rack_rows(p: &Project, chosen: impl Fn(u64) -> Option<u8>) -> Vec<RackRow> {
    let mut rows = vec![];
    for (track, t) in p.tracks.iter().enumerate() {
        if t.bus || t.sound == Sound::Audio {
            continue;
        }
        let mut uses = [0_u32; 128];
        for n in t.clips.iter().flat_map(|c| &c.notes) {
            uses[usize::from(n.pitch)] += 1;
        }
        if t.sound != Sound::Drums {
            let common = (0..128_u8)
                .filter(|&n| uses[usize::from(n)] > 0)
                .max_by_key(|&n| uses[usize::from(n)]);
            let pitch = chosen(t.id.0).or(common).unwrap_or(60);
            rows.push(RackRow {
                track,
                pitch,
                name: pitch_name_in(pitch, p.key_at(0.)),
            });
            continue;
        }
        if uses.iter().all(|&n| n == 0) {
            for pitch in [36, 38, 42] {
                uses[pitch] = 1;
            }
        }
        // The usual drums first, in the order the step grid shows them.
        let mut kit = Clip::new("", 0., 1.);
        for (pitch, _) in uses.iter().enumerate().filter(|(_, n)| **n > 0) {
            kit.add(pitch as u8, 0., 0.1, 1.);
        }
        for (pitch, name) in drum_rows(&kit) {
            if uses[usize::from(pitch)] > 0 {
                rows.push(RackRow { track, pitch, name });
            }
        }
    }
    rows
}

/// The clip that holds a step, and where the step starts inside it.
pub(super) fn holder(t: &Track, beat: f32) -> Option<(usize, f32)> {
    let i = t
        .clips
        .iter()
        .position(|c| beat >= c.start - 1e-4 && beat < c.end() - 1e-4)?;
    Some((i, (beat - t.clips[i].start).max(0.)))
}

/// The loudest note of a pitch that starts within a step.
pub fn rack_step(t: &Track, pitch: u8, beat: f32, step: f32) -> Option<f32> {
    let (i, at) = holder(t, beat)?;
    let hits = t.clips[i]
        .notes
        .iter()
        .filter(|n| n.pitch == pitch && n.start >= at - 1e-3 && n.start < at + step - 1e-3);
    hits.map(|n| n.velocity).max_by(f32::total_cmp)
}

/// Set or clear one step. A bar without a clip gets one. Returns the clip it
/// landed in, or None when there was nothing to clear.
pub fn set_rack_step(
    p: &mut Project,
    (i, pitch): (usize, u8),
    beat: f32,
    step: f32,
    velocity: Option<f32>,
) -> Result<Option<usize>> {
    if let Some((j, _)) = holder(track(p, i)?, beat) {
        links::editable_notes(p, &[(i, j)])?;
    }
    write_step(p, (i, pitch), beat, step, velocity)
}

// Batch fills validate linked destinations once for the entire row.
fn write_step(
    p: &mut Project,
    (i, pitch): (usize, u8),
    beat: f32,
    step: f32,
    velocity: Option<f32>,
) -> Result<Option<usize>> {
    ensure!(
        pitch < 128 && (0. ..MAX_BEATS).contains(&beat) && step >= MIN_NOTE_BEATS,
        "Choose a step inside the song"
    );
    let bar = p.meter.bar_at(beat);
    let (from, to) = (p.meter.bar_start(bar), p.meter.bar_end(bar).min(MAX_BEATS));
    track(p, i)?;
    let t = &mut p.tracks[i];
    ensure!(t.frozen.is_none(), "Unfreeze {} first", t.name);
    ensure!(
        !t.bus && t.sound != Sound::Audio,
        "Steps need an instrument or drum track"
    );
    let (j, at) = match (holder(t, beat), velocity) {
        (Some(found), _) => found,
        (None, None) => return Ok(None),
        (None, Some(_)) => {
            // Take the free part of the bar between its neighbors.
            let start = t
                .clips
                .iter()
                .map(Clip::end)
                .filter(|&end| end <= beat + 1e-4)
                .fold(from, f32::max);
            let end = t
                .clips
                .iter()
                .map(|c| c.start)
                .filter(|&start| start > beat)
                .fold(to, f32::min);
            t.clips.push(Clip::new("Pattern", start, end - start));
            (t.clips.len() - 1, (beat - start).max(0.))
        }
    };
    let c = &mut t.clips[j];
    let here = |n: &Note| n.pitch == pitch && n.start >= at - 1e-3 && n.start < at + step - 1e-3;
    match velocity {
        None => {
            if !c.notes.iter().any(here) {
                return Ok(None);
            }
            c.notes.retain(|n| !here(n));
        }
        Some(velocity) => {
            let velocity = velocity.clamp(0., 1.);
            if c.notes.iter().any(here) {
                for n in c.notes.iter_mut().filter(|n| here(n)) {
                    n.velocity = velocity;
                }
            } else {
                let length = step.min(c.length - at).max(MIN_NOTE_BEATS);
                c.add(pitch, at, length, velocity);
            }
        }
    }
    Ok(Some(j))
}

/// Replace one row with a repeating rhythm, or clear it with None.
pub fn fill_rack_row(
    p: &mut Project,
    row: (usize, u8),
    range: std::ops::Range<f32>,
    step: f32,
    rhythm: Option<chain::Rhythm>,
    velocity: f32,
) -> Result<String> {
    if let Some(r) = rhythm {
        r.check()?;
    }
    ensure!(step >= 1. / 64., "Choose a longer step");
    ensure!(
        range.start >= 0. && range.start < range.end && range.end <= MAX_BEATS,
        "Choose a row inside the song"
    );
    let steps = ((range.end - range.start) / step - 1e-3).ceil().max(0.) as usize;
    let t = track(p, row.0)?;
    let mut ids: Vec<_> = (0..steps)
        .filter_map(|k| holder(t, range.start + k as f32 * step))
        .map(|(j, _)| (row.0, j))
        .collect();
    ids.dedup();
    links::editable_notes(p, &ids)?;
    let mut draft = p.clone();
    for k in 0..steps {
        let beat = range.start + k as f32 * step;
        let hit = rhythm.is_some_and(|r| r.hit(k));
        write_step(&mut draft, row, beat, step, None)?;
        if hit {
            write_step(&mut draft, row, beat, step, Some(velocity))?;
        }
    }
    // Subtracting the clip start gives the same triplet slightly different
    // local times in different bars. Only tolerate this on the filled row.
    // sync_links then copies one exact result to every linked instance.
    links::check_linked_notes(&draft, &ids, |a, b| {
        a == b
            || (a.pitch == row.1
                && (a.start - b.start).abs() < racks::NEAR
                && (a.duration - b.duration).abs() < racks::NEAR
                && *a
                    == Note {
                        start: a.start,
                        duration: a.duration,
                        ..*b
                    })
    })?;
    sync_links(p, &mut draft);
    draft.validate()?;
    *p = draft;
    Ok(match rhythm {
        None => "Cleared the row".into(),
        Some(r) => format!("Filled {} hits per {} steps", r.hits, r.steps),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn linked_triplets_keep_the_same_local_timing_in_every_bar() -> Result<()> {
        for start in [0., 1000., 4000.] {
            for steps in [6usize, 12, 24] {
                let step = 4. / steps as f32;
                let mut p = Project::default();
                let mut t = Track::new("Kit", Sound::Drums);
                for bar in 0..2 {
                    t.clips.push(Clip::new("Bar", start + bar as f32 * 4., 4.));
                }
                p.tracks.push(t);
                link(&mut p, &[(0, 0), (0, 1)])?;
                let fill = |p: &mut Project, n| {
                    fill_rack_row(
                        p,
                        (0, 42),
                        start..start + 8.,
                        step,
                        Some(chain::Rhythm::every(n)),
                        0.7,
                    )
                };
                for n in [1, 2, 4] {
                    if !steps.is_multiple_of(usize::from(n)) {
                        continue;
                    }
                    fill(&mut p, n)?;
                    let clips = &p.tracks[0].clips;
                    assert_eq!(clips[0].notes.len(), steps / usize::from(n));
                    assert_eq!(clips[0].notes, clips[1].notes);
                }
                let before = p.clone();
                assert!(fill(&mut p, 5).unwrap_err().to_string().contains("unlink"));
                assert_eq!(p, before);
            }
        }
        Ok(())
    }

    #[test]
    fn a_rack_fill_must_fit_every_linked_copy() -> Result<()> {
        let mut p = Project::default();
        let mut t = Track::new("Kit", Sound::Drums);
        t.clips.push(Clip::new("Bar", 0., 4.));
        t.clips.push(Clip::new("Bar", 4., 4.));
        p.tracks.push(t);
        link(&mut p, &[(0, 0), (0, 1)])?;
        let fill = |p: &mut Project, n| {
            fill_rack_row(
                p,
                (0, 42),
                0.0..8.,
                0.25,
                Some(chain::Rhythm::every(n)),
                0.7,
            )
        };
        let before = p.clone();
        assert!(fill(&mut p, 3).unwrap_err().to_string().contains("unlink"));
        assert_eq!(p, before);
        fill(&mut p, 4)?;
        assert_eq!(p.tracks[0].clips[0].notes.len(), 4);
        assert_eq!(p.tracks[0].clips[0].notes, p.tracks[0].clips[1].notes);
        let mut frozen = Track::new("Frozen", Sound::Drums);
        frozen.clips.push(Clip::new("Copy", 0., 4.));
        p.tracks.push(frozen);
        link(&mut p, &[(0, 0), (1, 0)])?;
        p.tracks[1].frozen = Some(Frozen::single(0));
        let before = p.clone();
        assert!(
            fill(&mut p, 2)
                .unwrap_err()
                .to_string()
                .contains("Unfreeze Frozen")
        );
        assert!(set_rack_step(&mut p, (0, 42), 0., 0.25, None).is_err());
        assert_eq!(p, before);
        Ok(())
    }

    #[test]
    fn steps_are_notes_in_clips_across_tracks() {
        let mut p = Project::default();
        p.tracks.push(Track::new("Kit", Sound::Drums));
        p.tracks.push(Track::new("Bass", Sound::Bass));
        p.tracks.push(Track::new("Voice", Sound::Audio));
        let names = |p: &Project| -> Vec<_> {
            rack_rows(p, |_| None)
                .into_iter()
                .map(|r| (r.track, r.name))
                .collect()
        };
        assert_eq!(
            names(&p),
            [
                (0, "Kick".into()),
                (0, "Snare".into()),
                (0, "Hat".into()),
                (1, "C4".into())
            ]
        );
        assert_eq!(
            set_rack_step(&mut p, (0, 36), 5., 0.25, None).unwrap(),
            None
        );
        assert!(p.tracks[0].clips.is_empty(), "clearing makes no clip");
        set_rack_step(&mut p, (0, 36), 5., 0.25, Some(0.8)).unwrap();
        let c = &p.tracks[0].clips[0];
        assert_eq!((c.start, c.length, c.notes[0].start), (4., 4., 1.));
        assert_eq!(rack_step(&p.tracks[0], 36, 5., 0.25), Some(0.8));
        assert_eq!(rack_step(&p.tracks[0], 36, 5.25, 0.25), None);
        assert_eq!(rack_step(&p.tracks[0], 38, 5., 0.25), None);
        set_rack_step(&mut p, (0, 36), 5., 0.25, Some(0.3)).unwrap();
        assert_eq!(p.tracks[0].clips[0].notes.len(), 1, "a step holds one hit");
        set_rack_step(&mut p, (0, 36), 5., 0.25, None).unwrap();
        assert!(p.tracks[0].clips[0].notes.is_empty());
        assert!(set_rack_step(&mut p, (2, 36), 5., 0.25, Some(1.)).is_err());
        p.validate().unwrap();
    }

    #[test]
    fn a_new_clip_fits_between_its_neighbors() {
        let mut p = Project::default();
        let mut t = Track::new("Bass", Sound::Bass);
        t.clips.push(Clip::new("a", 0., 1.));
        t.clips.push(Clip::new("b", 3., 3.));
        p.tracks.push(t);
        let row = (0, 40);
        assert_eq!(
            set_rack_step(&mut p, row, 2., 0.25, Some(1.)).unwrap(),
            Some(2)
        );
        let c = &p.tracks[0].clips[2];
        assert_eq!((c.start, c.end(), c.notes[0].start), (1., 3., 1.));
        fill_rack_row(
            &mut p,
            row,
            0.0..8.,
            0.25,
            Some(chain::Rhythm::every(4)),
            0.7,
        )
        .unwrap();
        p.validate().unwrap();
        let hits: Vec<_> = (0..32)
            .filter(|&k| rack_step(&p.tracks[0], 40, k as f32 * 0.25, 0.25).is_some())
            .collect();
        assert_eq!(hits, [0, 4, 8, 12, 16, 20, 24, 28]);
        fill_rack_row(&mut p, row, 0.0..8., 0.25, None, 0.7).unwrap();
        assert!(p.tracks[0].clips.iter().all(|c| c.notes.is_empty()));
    }
}
