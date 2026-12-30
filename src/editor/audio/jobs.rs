use super::{
    work::{Reads, again, find, refuse, start, start_then, uids},
    *,
};
use crate::{
    dsp::{analysis, repair, tune},
    files::Sample,
    studio::{HeardAs, heard_notes},
    work::Progress,
};
use anyhow::{Context as _, Result, ensure};
use std::collections::BTreeMap;

/// The song with only these clips, and the beats they span.
fn excerpt(p: &Project, ids: &[edit::ClipId]) -> (Project, f32, f32) {
    let mut mix = p.clone();
    let (mut a, mut b) = (MAX_BEATS, 0_f32);
    for &(i, j) in ids {
        let c = &p.tracks[i].clips[j];
        a = a.min(c.start);
        b = b.max(c.end());
    }
    for (i, t) in mix.tracks.iter_mut().enumerate() {
        let mut j = 0;
        t.clips.retain(|_| {
            j += 1;
            ids.contains(&(i, j - 1))
        });
    }
    (mix, a, b)
}
/// Frames between two beats of the song.
fn length(p: &Project, a: f32, b: f32) -> f64 {
    p.clock().span(a.into(), b.into()) * f64::from(crate::audio::EXPORT_RATE)
}
pub(crate) fn render(s: &Studio, ids: Vec<edit::ClipId>, bounce: bool) {
    if ids.is_empty() {
        return;
    }
    let clips = uids(s, &ids);
    let mut tracks: Vec<_> = ids
        .iter()
        .map(|id| s.project.tracks[id.0].channel_id())
        .collect();
    tracks.sort_unstable();
    tracks.dedup();
    let label = if bounce {
        "Bouncing clips"
    } else {
        "Consolidating clips"
    };
    let reads = Reads::Mix(tracks, Some(clips.clone()));
    let again = again(move |s| render(s, find(s, &clips), bounce));
    start(s, label, reads, again, move |p, progress| {
        if !bounce {
            // One render per track keeps every part on a channel of its own.
            let mut by_track = BTreeMap::<usize, Vec<edit::ClipId>>::new();
            for &id in &ids {
                by_track.entry(id.0).or_default().push(id);
            }
            let count = by_track.len();
            let mut done = String::new();
            for (n, (i, ids)) in by_track.into_iter().enumerate() {
                let step = |n: usize| 0.95 * n as f64 / count as f64;
                let (mix, a, b) = excerpt(p, &ids);
                let part = progress.part(step(n), step(n + 1));
                let stop = part.frames(length(p, a, b));
                let frames = crate::audio::render_range(&mix, a, b, Some(&[i]), false, &stop)?;
                done = edit::consolidate(p, &ids, frames)?;
            }
            return Ok(if count == 1 {
                done
            } else {
                format!("Consolidated clips on {count} tracks")
            });
        }
        let mut tracks: Vec<_> = ids.iter().map(|id| id.0).collect();
        tracks.sort_unstable();
        tracks.dedup();
        let (mix, a, b) = excerpt(p, &ids);
        let stop = progress.part(0., 0.95).frames(length(p, a, b));
        let frames = crate::audio::render_range(&mix, a, b, Some(&tracks), false, &stop)?;
        edit::bounce(p, &tracks, "Bounce", a, frames)
    });
}
/// Writes what is sung in these clips as timed lyrics.
pub(crate) fn lyrics(s: &Studio, ids: Vec<edit::ClipId>) {
    if ids.is_empty() {
        return;
    }
    let clips = uids(s, &ids);
    let reads = Reads::Clips(clips.clone());
    let again = again(move |s| lyrics(s, find(s, &clips)));
    start(s, "Writing lyrics", reads, again, move |p, progress| {
        let cancel = &|| progress.stopped();
        let mut tracks: Vec<_> = ids.iter().map(|id| id.0).collect();
        tracks.sort_unstable();
        tracks.dedup();
        let (mut mix, a, b) = excerpt(p, &ids);
        // Words are clearest without effects or a fader pulled down.
        for &i in &tracks {
            let t = &mut mix.tracks[i];
            let mut dry = Track::new(&t.name, t.sound);
            dry.id = t.id;
            dry.clips = std::mem::take(&mut t.clips);
            for c in &mut dry.clips {
                c.muted = false;
            }
            *t = dry;
        }
        let frames = crate::audio::render_range(&mix, a, b, Some(&tracks), false, cancel)?;
        let words = crate::speech::sung_words(&frames, 48000, cancel, &|stage| {
            use crate::speech::Stage::*;
            match stage {
                Downloading(x) => {
                    progress.stage(&format!(
                        "Downloading the speech model · {}, once",
                        crate::speech::DOWNLOAD
                    ));
                    progress.set(x.into());
                }
                Listening(x) => {
                    progress.stage("");
                    progress.set(f64::from(x) * 0.95);
                }
            }
        })?;
        edit::lyrics::heard(p, &words, f64::from(a))
    });
}
fn recorded(p: &Project, ids: &[edit::ClipId]) -> Vec<edit::ClipId> {
    let sound = |&(i, j): &edit::ClipId| p.tracks[i].clips[j].sample.is_some();
    ids.iter().copied().filter(sound).collect()
}
/// A frozen track would play its print alongside new notes or stems even after muting the source.
pub(super) fn frozen(p: &Project, ids: &[edit::ClipId]) -> Option<String> {
    let mut tracks = recorded(p, ids).into_iter().map(|(i, _)| &p.tracks[i]);
    let t = tracks.find(|t| t.frozen.is_some())?;
    Some(format!("Unfreeze {} first", t.name))
}
/// Writes what is played in these recordings as notes that can be edited.
pub(super) fn notes(s: &Studio, ids: &[edit::ClipId], kind: HeardAs) {
    let ids = recorded(&s.project, ids);
    if ids.is_empty() {
        return;
    }
    if let Some(reason) = frozen(&s.project, &ids) {
        return refuse(s, reason);
    }
    let clips = uids(s, &ids);
    let reads = Reads::Clips(clips.clone());
    let again = again(move |s| notes(s, &find(s, &clips), kind));
    let first = ObjectId::new();
    start_then(
        s,
        "Writing notes",
        reads,
        again,
        Some(first),
        move |p, progress| write_notes(p, &ids, kind, first, progress),
    );
}
/// Gives each track's recordings one new track of notes, and mutes them so that
/// nothing sounds twice. The first clip of notes is called `first`.
fn write_notes(
    p: &mut Project,
    ids: &[edit::ClipId],
    kind: HeardAs,
    first: ObjectId,
    progress: &Progress,
) -> Result<String> {
    let mut parts = BTreeMap::<usize, Vec<Clip>>::new();
    let (mut count, mut unclear) = (0, vec![]);
    let several = ids.len() > 1;
    for (n, &(i, j)) in ids.iter().enumerate() {
        progress.set((n as f64 + 0.05) / ids.len() as f64);
        let c = &p.tracks[i].clips[j];
        let stop = || progress.stopped();
        let heard = heard_notes(p, c, kind, &stop).context("Cancelled")?;
        if heard.is_empty() {
            unclear.push(c.name.clone());
            continue;
        }
        let mut out = Clip::new(&c.name, c.start, c.length);
        if count == 0 {
            out.id = first;
        }
        out.tint = c.tint;
        count += heard.len();
        out.notes = heard.into();
        parts.entry(i).or_default().push(out);
        p.tracks[i].clips[j].muted = true;
    }
    let unclear = match &*unclear {
        [] => String::new(),
        [name] => format!("Vibe heard no clear notes in {name}."),
        more => format!("Vibe heard no clear notes in {} clips.", more.len()),
    };
    ensure!(
        count > 0,
        "{unclear} Noise and full mixes are hard to write down."
    );
    let sound = match kind {
        HeardAs::Notes => Sound::Keys,
        HeardAs::Guitar => Sound::Pluck,
        HeardAs::Hits => Sound::Drums,
    };
    for (i, clips) in parts {
        let from = &p.tracks[i];
        let name = format!("{} notes", from.name);
        // A name can be as long as the file allows, with no room for more.
        let fits = name.len() <= 256;
        let mut t = Track::new(if fits { &name } else { sound.name() }, sound);
        t.solo = from.solo;
        // The recording has its own feel. The song's swing would add to it.
        t.swing = (p.swing > 0.).then_some(0.);
        t.clips = clips.into();
        p.tracks.push(t);
    }
    let mut done = format!(
        "Wrote {} and muted the recording{}",
        units::count(count, "note"),
        if several { "s" } else { "" }
    );
    if !unclear.is_empty() {
        done = format!("{done}   ·   {unclear}");
    }
    Ok(done)
}
/// Strengths run from 0 to 1.
#[derive(Clone, PartialEq)]
pub(super) enum Tool {
    Noise(f32),
    Clicks(f32),
    Clip,
    /// The frequency of the mains, or whichever is louder.
    Hum(Option<u32>),
    Ess(f32),
    /// Decibels.
    Breath(f32),
    Tune(tune::Tuning),
    Stems,
    /// Follow the recording of the clip with this ID.
    Align(u64),
    Detect,
    /// Targets in dB and LUFS.
    Peak(f32),
    Lufs(f32),
    /// Gaps below this level in dB and longer than this in seconds.
    Strip(f32, f32),
    /// Beats, then a strength.
    Quantize(f32, f32),
}
impl Tool {
    pub fn title(&self) -> &'static str {
        match self {
            Self::Noise(_) => "Reduce Noise",
            Self::Clicks(_) => "Remove Clicks",
            Self::Clip => "Repair Clipping",
            Self::Hum(_) => "Remove Hum",
            Self::Ess(_) => "De-ess",
            Self::Breath(_) => "Quiet Breaths",
            Self::Tune(_) => "Tune Vocal",
            Self::Stems => "Split into Stems",
            Self::Align(_) => "Align to Recording",
            Self::Detect => "Detect Key and Tempo",
            Self::Peak(_) | Self::Lufs(_) => "Normalize",
            Self::Strip(..) => "Strip Silence",
            Self::Quantize(..) => "Quantize Attacks",
        }
    }
    /// The same tool with its usual settings.
    pub fn usual(&self) -> Self {
        match self {
            Self::Noise(_) => Self::Noise(0.7),
            Self::Clicks(_) => Self::Clicks(0.7),
            Self::Hum(_) => Self::Hum(None),
            Self::Ess(_) => Self::Ess(0.65),
            Self::Breath(_) => Self::Breath(12.),
            Self::Tune(_) => Self::Tune(tune::Tuning {
                strength: 0.68,
                glide_ms: 70.,
                ..Default::default()
            }),
            Self::Peak(_) => Self::Peak(-1.),
            Self::Lufs(_) => Self::Lufs(-14.),
            Self::Strip(..) => Self::Strip(-45., 0.18),
            Self::Quantize(..) => Self::Quantize(0.25, 1.),
            other => other.clone(),
        }
    }
    /// Takes something out that can be heard on its own.
    pub fn removes(&self) -> bool {
        matches!(
            self,
            Self::Noise(_) | Self::Clicks(_) | Self::Hum(_) | Self::Ess(_) | Self::Breath(_)
        )
    }
}
/// What the result depends on. Some edits also need to know where the clips
/// are and how loud they play.
pub(super) fn reads(tool: &Tool, mut clips: Vec<u64>) -> Reads {
    use Tool::*;
    if let Align(guide) = tool {
        clips.push(*guide);
    }
    match tool {
        Peak(_) | Lufs(_) | Strip(..) | Quantize(..) | Stems => Reads::Clips(clips),
        _ => Reads::Sources(clips),
    }
}
pub(super) fn run(s: &Studio, ids: Vec<edit::ClipId>, tool: Tool) {
    if ids.is_empty() {
        return;
    }
    if matches!(tool, Tool::Stems)
        && let Some(reason) = frozen(&s.project, &ids)
    {
        return refuse(s, reason);
    }
    let clips = uids(s, &ids);
    let reads = reads(&tool, clips.clone());
    let same = tool.clone();
    let again = again(move |s| run(s, find(s, &clips), same.clone()));
    start(s, tool.title(), reads, again, move |p, progress| {
        process(p, &ids, &tool, progress)
    });
}
/// Changes these clips, and says what was done.
pub(super) fn process(
    p: &mut Project,
    ids: &[edit::ClipId],
    tool: &Tool,
    progress: &Progress,
) -> Result<String> {
    use Tool::*;
    let cancel = &|| progress.stopped();
    match *tool {
        Peak(target) => return edit::normalize(p, ids, target, false),
        Lufs(target) => return edit::normalize(p, ids, target, true),
        Strip(db, gap) => return edit::strip_silence(p, ids, db, gap, 0.025, 0.005),
        Quantize(grid, amount) => {
            return edit::quantize_audio(p, ids, ids[0], grid, amount, p.swing);
        }
        _ => {}
    }
    let mut reports = vec![];
    for (n, &(i, j)) in ids.iter().enumerate() {
        ensure!(!cancel(), "Cancelled");
        let part = progress.part(
            n as f64 / ids.len() as f64,
            (n + 1) as f64 / ids.len() as f64,
        );
        part.set(0.05);
        let c = p.tracks[i].clips[j].clone();
        let sample = p.samples[c.sample.context("Select only audio clips")?].clone();
        let f = &sample.frames;
        let r = sample.rate;
        let frames = match tool {
            Noise(x) => {
                repair::denoise(f, r, None, *x, cancel).context("Noise reduction stopped")?
            }
            Clicks(x) => repair::declick(f, r, *x),
            Clip => repair::declip(f),
            Hum(hz) => repair::dehum(f, r, hz.map(|hz| hz as f32)),
            Ess(x) => repair::deess(f, r, *x),
            Breath(db) => repair::debreath(f, r, *db),
            Tune(t) => tune::tune(f, r, t, cancel).context("Tuning stopped")?,
            Detect => {
                let key = analysis::key(f, r).map_or_else(|| "Unclear key".into(), |x| x.0);
                let bpm = analysis::tempo(f, r, None)
                    .map_or_else(|| "unclear tempo".into(), |x| format!("{:.1} BPM", x.bpm));
                reports.push(format!("{} · {key} · {bpm}", c.name));
                continue;
            }
            Stems => {
                let parts = crate::stems::split(f, r, cancel, &|stage| {
                    use crate::stems::Stage::*;
                    match stage {
                        Downloading(x) => {
                            progress.stage("Downloading the stem separator");
                            progress.set(x.into());
                        }
                        Splitting(x) => {
                            progress.stage("");
                            part.set(f64::from(x) * 0.9);
                        }
                    }
                })?;
                edit::print::store_stems(p, (i, j), parts, cancel, |name| {
                    Track::new(name, Sound::Audio)
                })?;
                continue;
            }
            Align(guide) => {
                let guide = p
                    .tracks
                    .iter()
                    .flat_map(|t| &t.clips)
                    .find(|c| c.id.0 == *guide)
                    .and_then(|c| c.sample)
                    .context("The guide is gone")?;
                let guide = &p.samples[guide];
                let map = analysis::align(f, r, &guide.frames, guide.rate, cancel);
                ensure!(map.len() >= 2, "No matching attacks");
                let map: Vec<_> = map
                    .into_iter()
                    .map(|(src, dst)| (dst as f64, src as f64))
                    .collect();
                crate::dsp::stretch::render(
                    f,
                    r,
                    &map,
                    sample.seconds() as f64,
                    0.,
                    None,
                    StretchMode::Voice,
                    cancel,
                )
                .context("Alignment stopped")?
            }
            _ => unreachable!(),
        };
        ensure!(!cancel(), "Cancelled");
        part.set(0.8);
        let index = p.samples.len();
        p.samples.push(Sample::from_frames(frames, r)?);
        edit::replace_audio(p, &[(i, j)], index)?;
        edit::set_offset(p, &[(i, j)], false, c.offset)?;
        edit::set_loop_region(p, &[(i, j)], false, c.loop_region)?;
        edit::set_treatment(p, &[(i, j)], false, c.time)?;
    }
    Ok(if reports.is_empty() {
        format!("Processed {} recording(s)", ids.len())
    } else {
        reports.join(" · ")
    })
}
