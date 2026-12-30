//! Piano roll edits that can be auditioned, saved and run in sequence.
use super::*;
use serde::{Deserialize, Serialize};
use tools::{Direction, Edit};

#[cfg(test)]
mod tests;

pub(crate) const MAX_STEPS: usize = 8;

/// Evenly distribute hits over one cycle, starting on the first step before rotation.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Rhythm {
    pub steps: u8,
    pub hits: u8,
    pub rotate: u8,
}
impl Default for Rhythm {
    fn default() -> Self {
        Self {
            steps: 8,
            hits: 3,
            rotate: 0,
        }
    }
}
impl Rhythm {
    pub fn every(steps: u8) -> Self {
        Self {
            steps,
            hits: 1,
            rotate: 0,
        }
    }

    pub fn check(self) -> Result<()> {
        ensure!(
            (1..=32).contains(&self.steps)
                && (1..=self.steps).contains(&self.hits)
                && self.rotate < self.steps,
            "Choose 1–32 steps, one hit or more and a rotation within the cycle"
        );
        Ok(())
    }
    pub fn hit(self, index: usize) -> bool {
        let (steps, hits) = (usize::from(self.steps), usize::from(self.hits));
        let phase = (index % steps + steps - usize::from(self.rotate)) % steps;
        phase * hits % steps < hits
    }
}

/// No project, track or selection identifiers. A groove travels with its settings.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) enum Tool {
    Rhythm(Rhythm, f32),
    Accent {
        every: u8,
        offset: u8,
        gain: f32,
    },
    Echo {
        repeats: u8,
        spacing: f32,
        decay: f32,
    },
    Harmonize {
        interval: i16,
        degrees: bool,
        level: f32,
    },
    Quantize {
        grid: f32,
        strength: f32,
        ends: bool,
        swing: f32,
    },
    Groove(Groove, f32),
    Scale(f32),
    Ramp(f32, f32),
    Compress(f32, f32),
    Length(f32),
    Fixed(f32),
    Legato,
    Short,
    Transpose(i16, bool),
    Snap,
    Humanize {
        beats: f32,
        velocity: f32,
        seed: u32,
    },
    Strum(f32),
    Arpeggiate(Direction, f32),
    Chop(u8),
    Glue,
    Reverse,
    Invert,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Step {
    pub tool: Tool,
    pub enabled: bool,
}
impl From<Tool> for Step {
    fn from(tool: Tool) -> Self {
        Self {
            tool,
            enabled: true,
        }
    }
}

impl Tool {
    pub fn name(&self) -> &'static str {
        use Tool::*;
        match self {
            Rhythm(..) => "Rhythm",
            Accent { .. } => "Accent cycle",
            Echo { .. } => "Note echo",
            Harmonize { .. } => "Harmonize",
            Quantize { .. } => "Quantize",
            Groove(..) => "Groove",
            Scale(_) => "Scale velocity",
            Ramp(..) => "Velocity ramp",
            Compress(..) => "Compress velocity",
            Length(_) => "Scale length",
            Fixed(_) => "Fixed length",
            Legato => "Legato",
            Short => "Staccato",
            Transpose(..) => "Transpose",
            Snap => "Snap to project key",
            Humanize { .. } => "Humanize",
            Strum(_) => "Strum",
            Arpeggiate(..) => "Arpeggiate",
            Chop(_) => "Chop",
            Glue => "Glue",
            Reverse => "Flip time",
            Invert => "Invert pitch",
        }
    }
    pub fn melodic(&self) -> bool {
        matches!(
            self,
            Self::Harmonize { .. }
                | Self::Transpose(..)
                | Self::Snap
                | Self::Invert
                | Self::Strum(_)
                | Self::Arpeggiate(..)
        )
    }
    pub fn check(&self) -> Result<()> {
        use Tool::*;
        let unit = |v| (0.0..=1.).contains(&v);
        let grid = |v| (1. / 64. ..=16.).contains(&v);
        let valid = match *self {
            Rhythm(r, gate) => r.check().is_ok() && (0.05..=1.).contains(&gate),
            Accent {
                every,
                offset,
                gain,
            } => (1..=32).contains(&every) && offset < every && (0.0..=2.).contains(&gain),
            Echo {
                repeats,
                spacing,
                decay,
            } => (1..=16).contains(&repeats) && grid(spacing) && (0.01..=1.).contains(&decay),
            Harmonize {
                interval, level, ..
            } => (-24..=24).contains(&interval) && interval != 0 && (0.01..=1.).contains(&level),
            Quantize {
                grid: g,
                strength,
                swing,
                ..
            } => grid(g) && unit(strength) && unit(swing),
            Groove(ref g, s) => g.valid() && unit(s),
            Scale(v) => (0.0..=2.).contains(&v),
            Ramp(a, b) => unit(a) && unit(b),
            Compress(t, r) => unit(t) && (1.0..=12.).contains(&r),
            Length(v) => (0.01..=4.).contains(&v),
            Fixed(v) | Arpeggiate(_, v) => grid(v),
            Transpose(n, _) => (-48..=48).contains(&n),
            Humanize {
                beats, velocity, ..
            } => (0.0..=0.25).contains(&beats) && unit(velocity),
            Strum(v) => (-0.25..=0.25).contains(&v),
            Chop(n) => (2..=32).contains(&n),
            Legato | Short | Snap | Glue | Reverse | Invert => true,
        };
        ensure!(valid, "Invalid {} settings", self.name());
        Ok(())
    }

    /// Called on a draft. Each step consumes the complete output of the previous one.
    pub fn apply(&self, p: &mut Project, ids: &[ClipId]) -> Result<String> {
        use Tool::*;
        self.check()?;
        let mut links = std::collections::HashSet::new();
        for &id in ids {
            let track = track(p, id.0)?;
            ensure!(track.frozen.is_none(), "Unfreeze {} first", track.name);
            ensure!(
                !self.melodic() || track.sound != Sound::Drums,
                "Choose a melodic clip for {}",
                self.name()
            );
            if let Some(link) = clip(p, id)?.link {
                links.insert(link);
            }
        }
        if !links.is_empty() {
            for track in p.tracks.iter().filter(|t| t.frozen.is_some()) {
                ensure!(
                    !track
                        .clips
                        .iter()
                        .any(|c| c.link.is_some_and(|id| links.contains(&id))),
                    "Unfreeze {} first",
                    track.name
                );
            }
        }
        let label = match *self {
            Accent {
                every,
                offset,
                gain,
            } => midi::notes(p, ids, "Accented notes", |c| {
                let mut ordered: Vec<_> = c.notes.iter_mut().collect();
                ordered.sort_by(|a, b| a.start.total_cmp(&b.start));
                for (i, chord) in ordered.chunk_by_mut(|a, b| a.start == b.start).enumerate() {
                    if i % usize::from(every) == usize::from(offset) {
                        for n in chord {
                            n.velocity = (n.velocity * gain).min(1.);
                        }
                    }
                }
                Ok(())
            }),
            Rhythm(..) | Echo { .. } | Harmonize { .. } => self.generate(p, ids),
            Quantize {
                grid,
                strength,
                ends: false,
                swing: 0.,
            } => piano_edit(
                p,
                ids,
                Edit::Quantize {
                    grid,
                    percent: (strength * 100.).round() as u8,
                },
            ),
            Quantize {
                grid,
                strength,
                ends,
                swing,
            } => quantize(p, ids, grid, strength, ends, swing),
            Groove(ref g, s) => midi::groove_data(p, ids, g, s),
            Scale(v) => velocity(p, ids, Velocity::Scale(v)),
            Ramp(a, b) => velocity(p, ids, Velocity::Ramp(a, b)),
            Compress(threshold, ratio) => velocity(p, ids, Velocity::Compress { threshold, ratio }),
            Length(v) => note_length(p, ids, midi::Length::Scale(v)),
            Fixed(v) => note_length(p, ids, midi::Length::Fixed(v)),
            Legato => note_length(p, ids, midi::Length::Legato),
            Short => note_length(p, ids, midi::Length::Staccato),
            Transpose(n, d) => transpose(p, ids, n, d),
            Snap => {
                let source = p.clone();
                midi::notes(p, ids, "Snapped to key", |c| {
                    for n in &mut c.notes {
                        let mask = tools::scale(source.key_at(c.start + n.start))
                            .context("Set a song key first")?;
                        n.pitch = (0..128u8)
                            .filter(|k| mask[*k as usize % 12])
                            .min_by_key(|k| k.abs_diff(n.pitch))
                            .unwrap_or(n.pitch);
                    }
                    Ok(())
                })
            }
            Humanize {
                beats,
                velocity,
                seed,
            } => humanize(p, ids, beats, velocity, seed),
            Strum(spacing) => piano_edit(p, ids, Edit::Strum { spacing }),
            Arpeggiate(direction, rate) => piano_edit(p, ids, Edit::Arpeggiate { direction, rate }),
            Chop(n) => piano_edit(p, ids, Edit::Chop(n)),
            Glue => piano_edit(p, ids, Edit::Glue),
            Reverse => reverse_notes(p, ids),
            Invert => invert(p, ids),
        }?;
        // Cue propagates links after the whole batch. Detect conflicting requests
        // here, before either caller can overwrite one result with another.
        if !links.is_empty() {
            let mut intended = std::collections::HashMap::new();
            for &id in ids {
                let c = clip(p, id)?;
                if let Some(link) = c.link
                    && let Some(notes) = intended.insert(link, &c.notes)
                {
                    ensure!(
                        *notes == c.notes,
                        "Linked copies need different notes here. Select one copy or unlink them first."
                    );
                }
            }
        }
        Ok(label)
    }

    fn generate(&self, p: &mut Project, ids: &[ClipId]) -> Result<String> {
        let source = p.clone();
        let mut total = 0;
        midi::notes(p, ids, self.name(), |c| {
            // A second MIDI note-on at the same pitch can be cut short by the
            // first note-off. Give existing attacks priority over new voices.
            let mut voices = std::collections::HashSet::new();
            let mut attacks = std::collections::HashMap::<u8, Vec<f32>>::new();
            if matches!(self, Self::Harmonize { .. }) {
                voices.extend(c.notes.iter().map(|n| (n.pitch, n.start.to_bits())));
            } else if matches!(self, Self::Echo { .. }) {
                for n in &c.notes {
                    attacks.entry(n.pitch).or_default().push(n.start);
                }
                for times in attacks.values_mut() {
                    times.sort_by(f32::total_cmp);
                }
            }
            let mut out = Vec::new();
            let mut emit = |note: Note| -> Result<()> {
                total += 1;
                ensure!(total <= 100_000, "Too many notes");
                out.push(note);
                Ok(())
            };
            for &n in &c.notes {
                match *self {
                    Self::Rhythm(r, gate) => {
                        let step = n.duration.min(c.length - n.start) / f32::from(r.steps);
                        let duration = step * gate;
                        ensure!(
                            duration >= MIN_NOTE_BEATS,
                            "Use fewer steps or longer notes"
                        );
                        for k in 0..r.steps {
                            if r.hit(usize::from(k)) {
                                emit(Note {
                                    start: n.start + f32::from(k) * step,
                                    duration,
                                    ..n
                                })?;
                            }
                        }
                    }
                    Self::Echo {
                        repeats,
                        spacing,
                        decay,
                    } => {
                        let times = &attacks[&n.pitch];
                        let next = times.partition_point(|&at| at <= n.start);
                        let end = times.get(next).copied().unwrap_or(c.length).min(c.length);
                        let mut current = n;
                        for k in 1..=repeats {
                            let start = n.start + f32::from(k) * spacing;
                            let duration = n.duration.min(end - start);
                            if duration < MIN_NOTE_BEATS {
                                break;
                            }
                            current.duration = current.duration.min(start - current.start);
                            emit(current)?;
                            current = Note {
                                start,
                                duration,
                                velocity: current.velocity * decay,
                                ..n
                            };
                        }
                        emit(current)?;
                    }
                    Self::Harmonize {
                        interval,
                        degrees,
                        level,
                    } => {
                        let pitch = midi::shifted(&source, c.start, &n, interval, degrees)?;
                        emit(n)?;
                        if voices.insert((pitch, n.start.to_bits())) {
                            emit(Note {
                                pitch,
                                velocity: n.velocity * level,
                                ..n
                            })?;
                        }
                    }
                    _ => unreachable!(),
                }
            }
            c.notes = out.into();
            Ok(())
        })
    }
}

#[derive(Clone)]
pub(crate) struct Draft {
    pub song: Project,
    /// Indices of the result when the input was a selection of individual notes.
    pub selected: Option<Vec<usize>>,
}

impl Draft {
    pub fn picked(&self, i: usize) -> bool {
        self.selected
            .as_ref()
            .is_some_and(|indices| indices.binary_search(&i).is_ok())
    }
}

/// Keep unselected notes completely out of the chain, including after splits,
/// then put them back exactly once. Never install a partially successful edit.
pub(crate) fn run(
    source: &Project,
    ids: &[ClipId],
    selection: Option<&[usize]>,
    steps: &[Step],
) -> Result<Draft> {
    ensure!(
        steps.len() <= MAX_STEPS && steps.iter().any(|s| s.enabled),
        "Enable at least one step"
    );
    let mut song = source.clone();
    if let Some(indices) = selection {
        ensure!(
            ids.len() == 1 && !indices.is_empty() && indices.windows(2).all(|w| w[0] < w[1]),
            "Select notes in one clip"
        );
        let (i, j) = ids[0];
        let c = clip(source, (i, j))?;
        let chosen: Option<Vec<_>> = indices.iter().map(|&k| c.notes.get(k).copied()).collect();
        song.tracks[i].clips[j].notes = chosen.context("Note selection changed")?.into();
    }
    for (i, step) in steps.iter().enumerate().filter(|(_, s)| s.enabled) {
        step.tool
            .apply(&mut song, ids)
            .with_context(|| format!("Step {} · {}", i + 1, step.tool.name()))?;
    }
    let selected = selection.map(|indices| {
        let (i, j) = ids[0];
        let out = &mut song.tracks[i].clips[j].notes;
        let mut original = source.tracks[i].clips[j].notes.clone();
        if out.len() == indices.len() {
            for (&k, &n) in indices.iter().zip(out.iter()) {
                original[k] = n;
            }
            *out = original;
            indices.to_vec()
        } else {
            let result: Vec<_> = (0..out.len()).collect();
            let mut rest = indices.iter().copied().peekable();
            for (k, &n) in original.iter().enumerate() {
                if rest.next_if_eq(&k).is_none() {
                    out.push(n);
                }
            }
            result
        }
    });
    // Include the cost of linked copies in the preview and the note limit.
    sync_links(source, &mut song);
    song.validate()?;
    Ok(Draft { song, selected })
}
