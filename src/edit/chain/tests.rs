use super::*;

fn song() -> Project {
    let mut p = Project {
        key: "C major".into(),
        ..Default::default()
    };
    let mut clip = Clip::new("Phrase", 0., 4.);
    clip.add(60, 0., 1., 0.8);
    clip.add(60, 2., 1., 0.6);
    clip.add(67, 0., 1., 0.3);
    clip.notes[1].color = 4;
    clip.notes[1].expression.pan = 0.3;
    let mut track = Track::new("Piano", Sound::Keys);
    track.clips.push(clip);
    p.tracks.push(track);
    p
}

#[test]
fn frozen_tracks_and_linked_prints_cannot_be_edited() -> Result<()> {
    let mut p = song();
    let mut copy = p.tracks[0].clone();
    copy.id = ObjectId::new();
    copy.clips[0].id = ObjectId::new();
    p.tracks.push(copy);
    link(&mut p, &[(0, 0), (1, 0)])?;
    p.tracks[1].frozen = Some(Frozen::single(0));
    for i in 0..=1 {
        let e = run(&p, &[(i, 0)], None, &[Tool::Short.into()])
            .err()
            .unwrap();
        assert!(format!("{e:#}").contains("Unfreeze Piano first"));
    }
    Ok(())
}

#[test]
fn harmonies_follow_each_key_and_preserve_the_rest() -> Result<()> {
    let mut p = song();
    p.keys.push(KeyChange {
        beat: 1.,
        key: "C minor".into(),
    });
    let steps = [
        Tool::Harmonize {
            interval: 2,
            degrees: true,
            level: 0.5,
        }
        .into(),
        Tool::Accent {
            every: 2,
            offset: 1,
            gain: 2.,
        }
        .into(),
        Step {
            tool: Tool::Invert,
            enabled: false,
        },
    ];
    let out = run(&p, &[(0, 0)], Some(&[0, 1]), &steps)?;
    let c = &out.song.tracks[0].clips[0];
    assert_eq!(
        c.notes.iter().map(|n| n.pitch).collect::<Vec<_>>(),
        [60, 64, 60, 63, 67]
    );
    assert_eq!(out.selected, Some(vec![0, 1, 2, 3]));
    assert_eq!(c.notes[3].color, 4);
    assert_eq!(
        c.notes[3].expression,
        p.tracks[0].clips[0].notes[1].expression
    );
    assert_eq!(c.notes[3].velocity, 0.6);
    assert_eq!(c.notes[2].velocity, 1.);
    assert_eq!(c.notes[4], p.tracks[0].clips[0].notes[2]);
    Ok(())
}

#[test]
fn order_matters_and_seeded_drafts_match() -> Result<()> {
    let p = song();
    let mut steps = [
        Tool::Chop(2).into(),
        Tool::Accent {
            every: 2,
            offset: 1,
            gain: 0.5,
        }
        .into(),
        Tool::Humanize {
            beats: 0.03,
            velocity: 0.05,
            seed: 17,
        }
        .into(),
    ];
    let preview = |steps: &[Step]| run(&p, &[(0, 0)], Some(&[0, 2]), steps).unwrap().song;
    let first = preview(&steps);
    assert_eq!(first, preview(&steps));
    steps.swap(0, 1);
    assert_ne!(first, preview(&steps));
    assert_eq!(
        first.tracks[0].clips[0].notes[4],
        p.tracks[0].clips[0].notes[1]
    );
    let fixed = run(&p, &[(0, 0)], Some(&[1]), &[Tool::Scale(0.5).into()])?;
    assert_eq!(fixed.selected, Some(vec![1]));
    assert_eq!(fixed.song.tracks[0].clips[0].notes[1].velocity, 0.3);
    assert_eq!(
        fixed.song.tracks[0].clips[0].notes[0],
        p.tracks[0].clips[0].notes[0]
    );
    Ok(())
}

#[test]
fn new_voices_yield_to_existing_attacks_and_do_not_overlap_repeats() -> Result<()> {
    let p = song();
    let harmony = Tool::Harmonize {
        interval: 7,
        degrees: false,
        level: 0.5,
    };
    let voiced = run(&p, &[(0, 0)], None, &[harmony.into()])?;
    let first_fifths: Vec<_> = voiced.song.tracks[0].clips[0]
        .notes
        .iter()
        .filter(|n| n.start == 0. && n.pitch == 67)
        .collect();
    assert_eq!(first_fifths, [&p.tracks[0].clips[0].notes[2]]);
    let echo = Tool::Echo {
        repeats: 8,
        spacing: 0.5,
        decay: 0.5,
    };
    let repeated = run(&p, &[(0, 0)], None, &[echo.into()])?;
    let line: Vec<_> = repeated.song.tracks[0].clips[0]
        .notes
        .iter()
        .filter(|n| n.pitch == 60)
        .collect();
    assert_eq!(line.len(), 8);
    assert!(
        line.windows(2)
            .all(|ab| ab[0].start + ab[0].duration <= ab[1].start)
    );
    assert_eq!(line[4].velocity, 0.6);
    Ok(())
}

#[test]
fn selected_notes_respect_unselected_voices_and_boundaries() -> Result<()> {
    let p = song();
    let apply = |tool: Tool| run(&p, &[(0, 0)], Some(&[0]), &[tool.into()]);
    let harmony = apply(Tool::Harmonize {
        interval: 7,
        degrees: false,
        level: 0.5,
    })?;
    assert_eq!(harmony.song, p);
    assert_eq!(harmony.selected, Some(vec![0]));
    let echo = apply(Tool::Echo {
        repeats: 8,
        spacing: 0.5,
        decay: 0.5,
    })?;
    let notes = &echo.song.tracks[0].clips[0].notes;
    assert_eq!(echo.selected, Some(vec![0, 1, 2, 3]));
    assert!(notes[..4].iter().all(|n| n.start + n.duration <= 2.));
    assert_eq!(&notes[4..], &p.tracks[0].clips[0].notes[1..]);
    Ok(())
}

#[test]
fn echo_stops_at_the_edge_and_a_late_error_keeps_the_source() -> Result<()> {
    let p = song();
    let before = p.clone();
    let echo = Step::from(Tool::Echo {
        repeats: 8,
        spacing: 0.75,
        decay: 0.5,
    });
    let out = run(&p, &[(0, 0)], Some(&[1]), std::slice::from_ref(&echo))?;
    let notes = &out.song.tracks[0].clips[0].notes;
    assert_eq!(out.selected, Some(vec![0, 1, 2]));
    assert_eq!(
        (notes[2].start, notes[2].duration, notes[2].velocity),
        (3.5, 0.5, 0.15)
    );
    let e = run(
        &p,
        &[(0, 0)],
        None,
        &[
            echo,
            Tool::Transpose(48, false).into(),
            Tool::Transpose(24, false).into(),
        ],
    )
    .err()
    .unwrap();
    assert!(format!("{e:#}").contains("Step 3 · Transpose"));
    assert_eq!(before, p);
    assert!(run(&p, &[(0, 0)], Some(&[8]), &[Tool::Reverse.into()]).is_err());
    assert!(
        run(
            &p,
            &[(0, 0)],
            None,
            &[Step {
                tool: Tool::Snap,
                enabled: false
            }]
        )
        .is_err()
    );
    Ok(())
}

#[test]
fn rhythm_matches_rack_and_rotation_in_odd_cycles() -> Result<()> {
    for steps in 1..=32 {
        for hits in 1..=steps {
            for rotate in 0..steps {
                let r = Rhythm {
                    steps,
                    hits,
                    rotate,
                };
                r.check()?;
                assert!(r.hit(usize::from(rotate)));
                assert_eq!(
                    (0..steps).filter(|&i| r.hit(usize::from(i))).count(),
                    usize::from(hits)
                );
            }
        }
    }
    let mut p = song();
    let r = Rhythm {
        rotate: 1,
        ..Default::default()
    };
    let step = Tool::Rhythm(r, 0.75).into();
    let out = run(&p, &[(0, 0)], Some(&[0]), &[step])?;
    let notes = &out.song.tracks[0].clips[0].notes;
    assert_eq!(
        [notes[0].start, notes[1].start, notes[2].start],
        [0.125, 0.5, 0.875]
    );
    assert_eq!(notes[0].duration, 0.09375);
    fill_rack_row(&mut p, (0, 42), 0.0..1., 0.125, Some(r), 0.5)?;
    for n in &notes[..3] {
        assert_eq!(rack_step(&p.tracks[0], 42, n.start, 0.125), Some(0.5));
    }
    assert!(Tool::Rhythm(Rhythm { steps: 0, ..r }, 1.).check().is_err());
    assert!(
        Tool::Accent {
            every: 0,
            offset: 0,
            gain: 1.
        }
        .check()
        .is_err()
    );
    Ok(())
}

#[test]
fn linked_copies_count_toward_the_note_limit_and_change_once() -> Result<()> {
    let mut p = song();
    let mut other = p.tracks[0].clips[0].clone();
    other.id = ObjectId::new();
    other.start = 4.;
    p.tracks[0].clips.push(other);
    link(&mut p, &[(0, 0), (0, 1)])?;
    let step = Tool::Chop(2).into();
    let one = run(&p, &[(0, 0)], None, std::slice::from_ref(&step))?;
    let both = run(&p, &[(0, 0), (0, 1)], None, &[step])?;
    assert_eq!(one.song, both.song);
    assert_eq!(one.song.tracks[0].clips[1].notes.len(), 6);
    for c in &mut p.tracks[0].clips {
        c.notes = vec![Note::new(60, 0., 1., 0.8); 2000].into();
    }
    let result = run(&p, &[(0, 0)], None, &[Tool::Chop(32).into()]);
    assert!(result.err().unwrap().to_string().contains("note limit"));
    Ok(())
}

#[test]
fn a_groove_snapshot_survives_a_different_song() -> Result<()> {
    let mut p = song();
    p.tracks[0].clips[0].notes[1].start = 2.0625;
    extract_groove(&mut p, (0, 0), "Band", 0.25)?;
    let groove = Tool::Groove(p.grooves[0].clone(), 1.).into();
    let target = song();
    let draft = run(&target, &[(0, 0)], None, &[groove])?;
    assert_eq!(draft.song.tracks[0].clips[0].notes[1].start, 2.0625);
    assert!(draft.song.grooves.is_empty());
    Ok(())
}
