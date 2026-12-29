//! Extend a song by whole sections, using its own form, layers and turnarounds.
use super::{
    harmony::{Scale, carry, chords},
    *,
};
use crate::model::{Automation, AutomationTarget, ObjectId};
use anyhow::ensure;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    Intro,
    Verse,
    Pre,
    Chorus,
    Break,
    Outro,
}

struct Section {
    kind: Kind,
    /// The marker's own words, so a song that says Hook keeps saying Hook.
    text: String,
    start: f32,
    end: f32,
}

/// Copying is exact. The other treatments change which layers play and how hard.
#[derive(Clone, Copy, PartialEq)]
enum Treatment {
    Copy,
    Verse,
    Turn,
    Lift,
    Strip,
    Fade,
}

const MAX_SECTION_BARS: usize = 16;

fn kind(text: &str) -> Option<Kind> {
    let name = bare(text).to_lowercase();
    let name = name.trim_end_matches(|c: char| c.is_ascii_digit() || c == ' ');
    Some(match name {
        "intro" => Kind::Intro,
        "verse" => Kind::Verse,
        "pre" | "prechorus" | "pre-chorus" | "pre chorus" | "build" | "lift" => Kind::Pre,
        "chorus" | "hook" | "drop" | "refrain" => Kind::Chorus,
        "bridge" | "break" | "breakdown" | "middle 8" | "middle eight" | "middle" => Kind::Break,
        "outro" | "ending" | "coda" => Kind::Outro,
        _ => return None,
    })
}

fn bare(text: &str) -> &str {
    text.lines()
        .next()
        .unwrap_or("")
        .trim_matches(|c: char| c.is_whitespace() || "[]():".contains(c))
}

fn markers(p: &Project) -> Vec<Section> {
    let mut out: Vec<_> = p
        .cues
        .iter()
        .filter(|q| !q.lyric)
        .filter_map(|q| {
            Some(Section {
                kind: kind(&q.text)?,
                text: q.text.trim().to_owned(),
                start: q.start,
                end: MAX_BEATS,
            })
        })
        .collect();
    out.sort_by(|a, b| a.start.total_cmp(&b.start));
    for i in 1..out.len() {
        out[i - 1].end = out[i].start;
    }
    out
}

/// What usually comes next, given the sections so far.
fn next(form: &[Section]) -> Vec<Kind> {
    let count = |k| form.iter().filter(|s| s.kind == k).count();
    match form.last().map(|s| s.kind) {
        None | Some(Kind::Outro) => vec![],
        Some(Kind::Intro) => vec![Kind::Verse, Kind::Chorus],
        Some(Kind::Verse) if count(Kind::Pre) > 0 => vec![Kind::Pre, Kind::Chorus],
        Some(Kind::Verse) => vec![Kind::Chorus, Kind::Break],
        Some(Kind::Pre) => vec![Kind::Chorus],
        Some(Kind::Break) => vec![Kind::Chorus, Kind::Verse],
        Some(Kind::Chorus) if count(Kind::Chorus) < 2 => vec![Kind::Verse, Kind::Break],
        Some(Kind::Chorus) if count(Kind::Break) == 0 => vec![Kind::Break, Kind::Outro],
        Some(Kind::Chorus) => vec![Kind::Outro, Kind::Verse],
    }
}

/// Name the next section the way this song names its others.
fn label(form: &[Section], kind: Kind) -> String {
    let same: Vec<_> = form.iter().filter(|s| s.kind == kind).collect();
    let bracket = form.last().is_some_and(|s| s.text.starts_with('['));
    let name = match same.last() {
        Some(s) => {
            let word = bare(&s.text);
            let stem = word.trim_end_matches(|c: char| c.is_ascii_digit());
            match word[stem.len()..].parse::<u32>() {
                Ok(n) => format!("{stem}{}", n.saturating_add(1)),
                Err(_) => word.to_owned(),
            }
        }
        None => match kind {
            Kind::Intro => "Intro",
            Kind::Verse => "Verse",
            Kind::Pre => "Pre-chorus",
            Kind::Chorus => "Chorus",
            Kind::Break => "Bridge",
            Kind::Outro => "Outro",
        }
        .to_owned(),
    };
    if bracket { format!("[{name}]") } else { name }
}

/// Offer the bars after `at`. A scope limits the result to the tracks being
/// arranged. Without one, every track that has material can take part.
pub fn sections(p: &Project, at: f32, until: Option<f32>, scope: Option<u64>) -> Vec<Suggestion> {
    if !(0.0..MAX_BEATS).contains(&at) {
        return vec![];
    }
    let bar = p.meter.bar_at(at);
    let at = p.meter.bar_start(bar);
    let mut form = markers(p);
    let limit = form
        .iter()
        .map(|s| s.start)
        .find(|&s| s > at)
        .unwrap_or(MAX_BEATS)
        .min(until.unwrap_or(MAX_BEATS));
    form.retain(|s| s.start <= at);
    let content = p
        .tracks
        .iter()
        .enumerate()
        .filter(|(i, t)| included(scope, *i, t))
        .flat_map(|(_, t)| &t.clips)
        .filter(|c| c.start < at && !c.muted)
        .map(|c| c.start)
        .reduce(f32::min);
    let Some(content) = content else {
        return vec![];
    };
    if let Some(last) = form.last_mut() {
        last.end = last.end.min(at.max(last.start));
    }
    let mut out = vec![];
    let mut offer = |title: String, from: f32, to: f32, how: Treatment, marker: Option<String>| {
        let clips = stage(p, from, to, at, limit, scope, how);
        if clips.is_empty() {
            return;
        }
        let cues = marker
            .filter(|_| {
                scope.is_none()
                    && p.cues.len() < 4096
                    && !p.cues.iter().any(|q| !q.lyric && q.start == at)
            })
            .map(|text| Cue::new(at, text, false))
            .into_iter()
            .collect();
        out.push(Suggestion {
            title,
            clips,
            cues,
            ..Default::default()
        });
    };

    let begun = form.last().filter(|s| s.start < at);
    // An earlier section of the same kind shows how this unfinished one ends.
    if let Some(s) = begun
        && let Some(old) = form[..form.len() - 1]
            .iter()
            .rev()
            .find(|o| o.kind == s.kind)
        && old.end - old.start > at - s.start
    {
        let title = format!("Finish {}", bare(&s.text));
        offer(
            title,
            old.start + at - s.start,
            old.end,
            Treatment::Copy,
            None,
        );
    }
    let marked = form.last().is_some_and(|s| s.start == at);
    let done = &form[..form.len() - usize::from(marked)];
    let previous = done.last().map(|s| (s.start, s.end)).or_else(|| {
        // Without markers, look back over the last four or eight bars.
        let bars = bar - p.meter.bar_at(content);
        let back = [8, 4, 2, 1].into_iter().find(|&n| n <= bars)?;
        Some((p.meter.bar_start(bar - back), at))
    });
    let Some((from, to)) = previous else {
        return finish(out);
    };
    let kinds = if marked {
        vec![form[form.len() - 1].kind]
    } else {
        next(done)
    };
    if scope.is_some() {
        let bars = p.meter.bar_before(to) + 1 - p.meter.bar_at(from);
        offer(
            format!("Repeat {bars} bars"),
            from,
            to,
            Treatment::Copy,
            None,
        );
    }
    for kind in kinds {
        let name = if marked {
            form[form.len() - 1].text.clone()
        } else {
            label(done, kind)
        };
        let old = done
            .iter()
            .rev()
            .find(|s| s.kind == kind && s.end > s.start);
        let (a, b, how) = match (old, kind) {
            (Some(s), Kind::Chorus | Kind::Verse | Kind::Pre) => (s.start, s.end, Treatment::Turn),
            (Some(s), _) => (s.start, s.end, Treatment::Copy),
            (None, Kind::Chorus | Kind::Verse | Kind::Pre) => (from, to, Treatment::Lift),
            (None, Kind::Break | Kind::Intro) => (from, to, Treatment::Strip),
            (None, Kind::Outro) => (from, to, Treatment::Fade),
        };
        offer(bare(&name).to_owned(), a, b, how, Some(name));
    }
    if scope.is_none() {
        let name = done.last().map(|s| (label(done, s.kind), s.text.clone()));
        let title = match &name {
            Some((_, old)) => format!("Repeat {}", bare(old)),
            None => format!(
                "Repeat {} bars",
                p.meter.bar_before(to) + 1 - p.meter.bar_at(from)
            ),
        };
        offer(title, from, to, Treatment::Copy, name.map(|n| n.0));
        if done.is_empty() {
            offer("Lift".into(), from, to, Treatment::Lift, None);
            offer("Breakdown".into(), from, to, Treatment::Strip, None);
        }
    }
    finish(out)
}

/// Mixer curves are monotone between points. Check both edges and any
/// interior peaks, excluding a jump right at the next section's downbeat.
fn volume_up(lanes: &Automation, base: f32, from: f32, to: f32) -> bool {
    let Some(lane) = lanes
        .active()
        .find(|l| l.target == AutomationTarget::Volume)
    else {
        return base > -60.;
    };
    let first = lane.points.partition_point(|q| q.beat <= from);
    lane.at(from) > -60.
        || lane.at(to.next_down()) > -60.
        || lane.points[first..]
            .iter()
            .take_while(|q| q.beat < to)
            .any(|q| q.value > -60.)
}

/// Build a complete form after the last written bar. Unlike a continuation,
/// this uses only the chosen loop, even when other tracks enter later.
pub fn song_from_loop(p: &Project, from: f32, to: f32) -> anyhow::Result<Suggestion> {
    let meter = &p.meter;
    ensure!(
        (0.0..to).contains(&from) && to <= MAX_BEATS,
        "Choose a loop inside the song."
    );
    let first = meter.bar_at(from);
    let bars = meter.bar_before(to) + 1 - first;
    ensure!(
        meter.bar_start(first) == from && meter.bar_start(first + bars) == to,
        "Select whole bars to build a song from this loop."
    );
    let solo = p.tracks.iter().any(|t| t.solo && !t.disabled);
    let live_solo = |t: &Track| t.solo && !t.disabled && !t.mute;
    ensure!(
        !solo || p.tracks.iter().any(live_solo),
        "All soloed tracks are muted. Unmute one or turn off Solo."
    );
    // A soloed bus can make its inputs audible even without their own Solo.
    let direct_solo = solo && !p.tracks.iter().any(|t| t.bus && live_solo(t));
    let mut source = vec![];
    for (i, t) in p.tracks.iter().enumerate() {
        if !included(None, i, t) || t.frozen.is_some() {
            continue;
        }
        for c in &t.clips {
            if !c.muted && c.start < to && c.end() > from {
                let mut part = crate::edit::clips::piece(p, c, c.start.max(from), c.end().min(to))?;
                if part.sample.is_some() || !part.notes.is_empty() {
                    part.link = None;
                    part.group = None;
                    source.push((i, part));
                }
            }
        }
    }
    ensure!(
        !source.is_empty(),
        "Choose bars with music on an active, unfrozen track."
    );
    let mut form = markers(p);
    let written = p
        .cues
        .iter()
        .map(|c| c.end().unwrap_or(c.start))
        .fold(to.max(p.beats()), f32::max);
    let start = meter.bar_before(written) + 1;
    let mut song = Suggestion {
        title: "Song from loop".into(),
        ..Default::default()
    };
    let plan = [
        (Kind::Verse, Treatment::Verse),
        (Kind::Chorus, Treatment::Copy),
        (Kind::Break, Treatment::Strip),
        (Kind::Chorus, Treatment::Lift),
        (Kind::Outro, Treatment::Fade),
    ];
    let clock = p.clock();
    for (index, (kind, how)) in plan.into_iter().enumerate() {
        let target = start + index as u32 * bars;
        let at = meter.bar_start(target);
        let end = meter.bar_start(target + bars);
        ensure!(
            end <= MAX_BEATS,
            "Choose a shorter loop to leave room for five sections."
        );
        ensure!(
            (0..bars).all(|n| {
                meter.signature_at(meter.bar_start(first + n))
                    == meter.signature_at(meter.bar_start(target + n))
            }),
            "Choose a loop that matches the meter at bar {target}."
        );
        if !volume_up(&p.master_automation, p.master_db, at, end) {
            let fix = if p.master_automation.active().next().is_some() {
                "Adjust or bypass the master volume automation."
            } else {
                "Raise the master fader."
            };
            anyhow::bail!("Master is silent at bar {target}. {fix}");
        }
        let mut layer = source.clone();
        for (_, c) in &mut layer {
            c.id = ObjectId::new();
            c.start = at + (c.start - from);
        }
        treat(p, &mut layer, at, end, bars, how);
        ensure!(
            !layer.is_empty(),
            "Choose a loop with music earlier in the last section."
        );
        let enabled = |i: usize| !direct_solo || p.tracks[i].solo;
        ensure!(
            layer.iter().any(|(i, _)| enabled(*i)),
            "Solo silences the new section at bar {target}. Turn off Solo and try again."
        );
        for (_, c) in &mut layer {
            if c.sample.is_some() {
                let db = match kind {
                    Kind::Verse => -2.,
                    Kind::Break => -5.,
                    Kind::Outro => -3.,
                    _ => 0.,
                };
                c.gain_db = (c.gain_db + db).max(-60.);
                if kind == Kind::Outro && c.end() == end {
                    c.fade_out = c
                        .fade_out
                        .max(clock.span(c.start.into(), end.into()) as f32 * 0.75);
                }
            }
        }
        ensure!(
            layer.iter().any(|(i, c)| {
                let t = &p.tracks[*i];
                enabled(*i)
                    && (c.sample.is_none() || c.gain_db > -60.)
                    && volume_up(&t.automation, t.volume_db, c.start, c.end())
            }),
            "The new section at bar {target} is silent. Check track volume, fades and clip gain."
        );
        song.clips.extend(layer);
        if !p.cues.iter().any(|q| !q.lyric && q.start == at) {
            let text = label(&form, kind);
            song.cues.push(Cue::new(at, text.clone(), false));
            form.push(Section {
                kind,
                text,
                start: at,
                end,
            });
        }
    }
    // Do not offer a preview that Tab cannot commit at a project limit.
    let mut draft = p.clone();
    for (i, c) in &song.clips {
        draft.tracks[*i].clips.push(c.clone());
    }
    draft.cues.extend(song.cues.iter().cloned());
    draft.validate()?;
    Ok(song)
}

fn included(scope: Option<u64>, i: usize, t: &Track) -> bool {
    !t.mute && !t.disabled && !t.bus && scope.is_none_or(|s| i < 64 && s >> i & 1 == 1)
}

/// Lay a treated copy of one range at another bar, only where tracks are free.
fn stage(
    p: &Project,
    from: f32,
    to: f32,
    at: f32,
    limit: f32,
    scope: Option<u64>,
    how: Treatment,
) -> Vec<(usize, Clip)> {
    let meter = &p.meter;
    let first = meter.bar_at(from);
    let bars = ((meter.bar_before(to) + 1).saturating_sub(first) as usize).min(MAX_SECTION_BARS);
    let target = meter.bar_at(at);
    let same = (0..bars as u32).all(|i| {
        meter.signature_at(meter.bar_start(first + i))
            == meter.signature_at(meter.bar_start(target + i))
    });
    if to <= from || bars == 0 || !same {
        return vec![];
    }
    let to = to.min(meter.bar_end(first + bars as u32 - 1));
    let end = (at + to - from).min(limit).min(MAX_BEATS);
    let mut out: Vec<(usize, Clip)> = vec![];
    for (i, t) in p.tracks.iter().enumerate() {
        if !included(scope, i, t) {
            continue;
        }
        let mut layer = copy(t, from, to, at);
        if layer.is_empty() && how == Treatment::Lift {
            layer = borrow(p, t, from, to, at);
        }
        for mut c in layer {
            if t.clips
                .iter()
                .any(|o| o.start <= c.start && o.end() > c.start)
            {
                continue;
            }
            let room = t
                .clips
                .iter()
                .map(|o| o.start)
                .filter(|&s| s > c.start)
                .fold(end, f32::min);
            if room - c.start < 1. {
                continue;
            }
            let length = room - c.start;
            crop(&mut c, length);
            out.push((i, c));
        }
    }
    treat(p, &mut out, at, end, bars as u32, how);
    out
}

fn treat(p: &Project, out: &mut Vec<(usize, Clip)>, at: f32, end: f32, bars: u32, how: Treatment) {
    let meter = &p.meter;
    let target = meter.bar_at(at);
    let sound = |i: usize| p.tracks[i].sound;
    match how {
        Treatment::Copy => {}
        Treatment::Verse => {
            // Start with the rhythm section. With only melodic or recorded
            // layers, introduce one part before the chorus brings in the rest.
            let rhythm = |i| matches!(sound(i), Sound::Drums | Sound::Bass);
            if out.iter().any(|(i, _)| rhythm(*i)) {
                out.retain(|(i, _)| rhythm(*i));
            } else if let Some(&(first, _)) = out.first() {
                out.retain(|(i, _)| *i == first);
            }
            for n in out.iter_mut().flat_map(|(_, c)| &mut c.notes) {
                n.velocity *= 0.92;
            }
        }
        Treatment::Turn | Treatment::Lift => {
            for (i, c) in out.iter_mut() {
                if how == Treatment::Lift {
                    for n in &mut c.notes {
                        n.velocity = (n.velocity * 1.1).min(1.);
                    }
                }
                if sound(*i) == Sound::Drums && (c.end() - end).abs() < 0.001 {
                    turnaround(p, c);
                }
            }
        }
        Treatment::Strip => {
            let rhythm = |s| matches!(s, Sound::Drums | Sound::Bass);
            // Dropping the rhythm only works when something else carries on.
            if out.iter().any(|(i, _)| !rhythm(sound(*i))) {
                out.retain(|(i, _)| !rhythm(sound(*i)));
            }
            for n in out.iter_mut().flat_map(|(_, c)| &mut c.notes) {
                n.velocity *= 0.85;
            }
        }
        Treatment::Fade => {
            let lead = |s| matches!(s, Sound::Lead | Sound::Bell);
            if out.iter().any(|(i, _)| !lead(sound(*i))) {
                out.retain(|(i, _)| !lead(sound(*i)));
            }
            let half = meter.bar_start(target + bars.div_ceil(2));
            out.retain(|(i, c)| sound(*i) != Sound::Drums || c.start < half);
            for (i, c) in out.iter_mut() {
                if sound(*i) == Sound::Drums && c.end() > half {
                    let length = half - c.start;
                    crop(c, length);
                }
                for n in &mut c.notes {
                    let progress = (c.start + n.start - at) / (end - at);
                    n.velocity *= 1. - 0.5 * progress.clamp(0., 1.);
                }
            }
        }
    }
    out.retain(|(_, c)| c.sample.is_some() || !c.notes.is_empty());
}

/// Move the material inside a range. Clip edges outside it are cut off.
fn copy(t: &Track, from: f32, to: f32, at: f32) -> Vec<Clip> {
    let mut out = vec![];
    for src in t
        .clips
        .iter()
        .filter(|c| !c.muted && c.start < to && c.end() > from)
    {
        let head = (from - src.start).max(0.);
        // Audio keeps its own start. Cutting into it needs the clip editor.
        if head > 0. && (src.sample.is_some() || src.loop_region.is_some()) {
            continue;
        }
        let mut c = src.clone();
        c.id = ObjectId::new();
        c.link = None;
        c.group = None;
        c.start = at + src.start + head - from;
        c.length -= head;
        if head > 0. {
            c.notes.retain(|n| n.start >= head);
            for n in &mut c.notes {
                n.start -= head;
            }
            c.controls.retain(|x| x.beat >= head);
            for x in &mut c.controls {
                x.beat -= head;
            }
        }
        crop(&mut c, at + to - from - (at + src.start + head - from));
        out.push(c);
    }
    out
}

fn crop(c: &mut Clip, length: f32) {
    if length >= c.length {
        return;
    }
    c.length = length;
    c.notes.retain(|n| n.start < length - MIN_NOTE_BEATS);
    for n in &mut c.notes {
        n.duration = n.duration.min(length - n.start);
    }
    if !c.controls.is_empty() {
        c.controls.retain(|x| x.beat <= length);
    }
}

/// Bring in a layer that rests here, following this section's chords.
fn borrow(p: &Project, t: &Track, from: f32, to: f32, at: f32) -> Vec<Clip> {
    if matches!(t.sound, Sound::Audio) {
        return vec![];
    }
    let meter = &p.meter;
    let first = meter.bar_at(from);
    let bars = meter.bar_before(to) + 1 - first;
    let last = meter.bar_before(at).max(1);
    let Some(source) = (1..=last)
        .rev()
        .step_by(bars.min(4) as usize)
        .filter(|b| b + bars - 1 <= last)
        .find(|&b| {
            let (a, z) = (meter.bar_start(b), meter.bar_end(b + bars - 1));
            z - a == to - from
                && t.clips
                    .iter()
                    .any(|c| !c.muted && c.start < z && c.end() > a)
        })
    else {
        return vec![];
    };
    let start = meter.bar_start(source);
    let mut out = copy(t, start, start + to - from, at);
    if t.sound != Sound::Drums {
        let known = chords(p, last as usize, None);
        let chord = |b: u32| known.get(b as usize - 1).copied().flatten();
        for c in &mut out {
            let origin = c.start - at;
            for n in &mut c.notes {
                let bar = meter.bar_at(start + origin + n.start) - source;
                if let (Some(a), Some(b)) = (chord(source + bar), chord(first + bar)) {
                    let key = Scale::parse(p.key_at(from));
                    n.pitch = carry(n.pitch, a, b, key);
                }
            }
        }
    }
    out
}

/// Add a fill to the last bar unless the source already turned around there.
fn turnaround(p: &Project, c: &mut Clip) {
    let last = p.meter.bar_before(c.end());
    let first = p.meter.bar_at(c.start);
    let start = p.meter.bar_start(last);
    if last <= first || c.end() != p.meter.bar_end(last) {
        return;
    }
    let mut t = Track::new("", Sound::Drums);
    t.clips.push(c.clone());
    let bars = by_bar(p, &t, last as usize);
    let i = last as usize - 1;
    if bars[i].is_empty() || alike(&bars[i], &bars[i - 1], true) < 0.9 {
        return;
    }
    let mut made = bars[i].clone();
    let width = p.meter.bar_end(last) - start;
    if !groove::fill(
        &mut made,
        &bars[..i],
        i,
        width,
        p.meter.signature_at(start).unit(),
    ) {
        return;
    }
    let offset = start - c.start;
    c.notes.retain(|n| n.start < offset - 1e-3);
    for mut n in made {
        n.start += offset;
        n.duration = n.duration.min(c.length - n.start);
        if n.start >= 0. && n.duration >= MIN_NOTE_BEATS {
            c.notes.push(n);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn apply(p: &mut Project, s: &Suggestion) {
        for (i, c) in &s.clips {
            p.tracks[*i].clips.push(c.clone());
        }
        p.cues.extend(s.cues.iter().cloned());
        p.validate().unwrap();
    }

    #[test]
    fn loop_song_checks_each_section_and_respects_bypass_and_fade_ins() {
        use crate::model::{AutomationPoint, Curve};
        let mut p = Project::demo();
        let volume = AutomationTarget::Volume;
        let hold = |beat, value| AutomationPoint {
            beat,
            value,
            curve: Curve::Hold,
        };
        let lane = p.master_automation.lane_mut(volume);
        // The second new section is silent until the next downbeat.
        lane.points = vec![hold(32., 0.), hold(40., -60.), hold(48., 0.)].into();
        let make = |p: &Project| song_from_loop(p, 8., 16.);
        assert!(make(&p).unwrap_err().to_string().contains("bar 11"));
        p.master_automation.lane_mut(volume).bypass = true;
        assert!(make(&p).is_ok());
        let lane = p.master_automation.lane_mut(volume);
        lane.bypass = false;
        lane.points[1].curve = Curve::Linear;
        lane.points.insert(2, hold(44., -3.));
        lane.points.insert(3, hold(46., -60.));
        assert!(make(&p).is_ok());
    }

    #[test]
    fn loop_song_flags_muted_solos_and_faded_verse_tracks() {
        let mut p = Project::demo();
        p.tracks[0].solo = true;
        p.tracks[0].mute = true;
        let make = |p: &Project| song_from_loop(p, 8., 16.).unwrap_err().to_string();
        assert!(make(&p).contains("muted"));
        p.tracks[0].mute = false;
        assert!(make(&p).contains("Solo"));
        p.tracks[0].solo = false;
        for i in [1, 2] {
            p.tracks[i]
                .automation
                .lane_mut(AutomationTarget::Volume)
                .points
                .push(crate::model::AutomationPoint::new(32., -60.));
        }
        assert!(make(&p).contains("track volume"));
    }

    #[test]
    fn loop_song_keeps_later_music_and_reuses_the_songs_marker_names() {
        let mut p = Project::demo();
        p.cues.push(Cue::new(32., "Verse 2", false));
        let before = p.clone();
        let s = song_from_loop(&p, 8., 16.).unwrap();
        assert_eq!(
            s.cues.iter().map(|q| q.text.as_str()).collect::<Vec<_>>(),
            ["Hook", "Break", "Hook", "Outro"]
        );
        assert!(
            s.clips
                .iter()
                .all(|(_, c)| c.start >= 32. && c.end() <= 72.)
        );
        let tracks = |at: f32| {
            s.clips
                .iter()
                .filter(|(_, c)| c.start >= at && c.start < at + 8.)
                .map(|(i, _)| *i)
                .collect::<Vec<_>>()
        };
        assert_ne!(tracks(32.), tracks(48.));
        assert!(tracks(40.).len() > tracks(32.).len());
        assert_eq!(tracks(40.), tracks(56.));
        apply(&mut p, &s);
        assert_eq!(&p.cues[..before.cues.len()], &before.cues[..]);
        for (old, new) in before.tracks.iter().zip(&p.tracks) {
            assert_eq!(&new.clips[..old.clips.len()], &old.clips[..]);
            for c in &new.clips[old.clips.len()..] {
                assert!(old.clips.iter().all(|o| o.id.0 != c.id.0));
                assert!(c.link.is_none() && c.group.is_none());
            }
        }
    }

    #[test]
    fn loop_song_takes_the_correct_audio_offset_and_fades_the_last_return() {
        let mut p = Project {
            bpm: 120.,
            ..Default::default()
        };
        let sample = crate::files::Sample::from_frames(vec![[0.1; 2]; 192000], 48000).unwrap();
        p.samples.push(sample);
        let mut track = Track::new("Vocal", Sound::Audio);
        let mut c = Clip::new("Take", 0., 8.);
        c.sample = Some(0);
        track.clips.push(c);
        p.tracks.push(track);
        let song = song_from_loop(&p, 4., 8.).unwrap();
        assert_eq!(song.clips.len(), 5);
        assert!(
            song.clips
                .iter()
                .all(|(_, c)| c.offset == 2. && c.sample == Some(0))
        );
        assert!(song.clips[0].1.gain_db < song.clips[1].1.gain_db);
        assert!(song.clips[4].1.fade_out > 0.);
        apply(&mut p, &song);
        assert_eq!(p.tracks[0].clips[0].offset, 0.);
        assert_eq!(p.samples.len(), 1);
    }

    #[test]
    fn loop_song_uses_real_bars_and_keeps_the_slice_of_a_held_note() {
        let mut p = Project::default();
        p.set_meter(1, Some(crate::model::Signature::new(7, 8)))
            .unwrap();
        let mut track = Track::new("Pad", Sound::Pad);
        let mut c = Clip::new("Held", 0., 7.);
        c.add(60, 1., 6., 0.8);
        track.clips.push(c);
        p.tracks.push(track);
        let s = song_from_loop(&p, 3.5, 7.).unwrap();
        assert_eq!(s.bars(&p), 5);
        for (index, (_, c)) in s.clips.iter().enumerate() {
            assert_eq!(c.start, 7. + 3.5 * index as f32);
            assert_eq!(c.notes[0].start, 0.);
            assert_eq!(c.notes[0].duration, 3.5);
        }
        assert!(song_from_loop(&p, 1., 7.).is_err());
        assert!(song_from_loop(&p, 7., 10.5).is_err());
        p.set_meter(5, Some(crate::model::Signature::new(4, 4)))
            .unwrap();
        assert!(song_from_loop(&p, 3.5, 7.).is_err());
    }

    #[test]
    fn next_section_spans_tracks_and_carries_its_marker() {
        let mut p = Project::demo();
        let ideas = sections(&p, 32., None, None);
        let verse = &ideas[0];
        assert_eq!(verse.title, "Verse");
        assert_eq!(verse.cues[0].text, "Verse");
        assert_eq!(verse.bars(&p), 2);
        let tracks: std::collections::BTreeSet<_> = verse.clips.iter().map(|(i, _)| *i).collect();
        assert!(tracks.len() >= 4, "{tracks:?}");
        assert!(
            verse
                .clips
                .iter()
                .all(|(_, c)| c.start >= 32. && c.end() <= 40.)
        );
        assert!(ideas.len() >= 3);
        let before = p.tracks.clone();
        apply(&mut p, verse);
        for (old, new) in before.iter().zip(&p.tracks) {
            assert_eq!(old.clips[..], new.clips[..old.clips.len()]);
        }
        // The song now ends later, so the same bars are taken.
        assert!(sections(&p, 32., None, None).iter().all(|s| {
            s.clips
                .iter()
                .all(|(i, c)| p.tracks[*i].fits(c.start, c.length, None))
        }));
    }

    #[test]
    fn scope_repeats_only_the_tracks_being_arranged() {
        let p = Project::demo();
        let ideas = sections(&p, 32., None, Some(0b100));
        assert!(!ideas.is_empty());
        for s in &ideas {
            assert!(s.cues.is_empty());
            assert!(s.clips.iter().all(|(i, _)| *i == 2));
        }
    }

    #[test]
    fn unfinished_section_takes_its_ending_from_the_first_one() {
        let mut p = Project::demo();
        p.cues.push(Cue::new(32., "Verse 2", false));
        let mut c = p.tracks[0].clips[1].clone();
        c.id = ObjectId::new();
        c.start = 32.;
        c.length = 4.;
        c.notes.retain(|n| n.start < 4.);
        p.tracks[0].clips.push(c);
        let ideas = sections(&p, 36., None, None);
        assert_eq!(ideas[0].title, "Finish Verse 2");
        assert!(
            ideas[0]
                .clips
                .iter()
                .all(|(_, c)| c.start == 36. && c.length == 4.)
        );
        apply(&mut p, &ideas[0]);
    }

    #[test]
    fn stripped_and_fading_sections_change_the_layers() {
        let mut p = Project::demo();
        p.cues.clear();
        let ideas = sections(&p, 32., None, None);
        assert_eq!(ideas[0].title, "Repeat 8 bars");
        let strip = ideas.iter().find(|s| s.title == "Breakdown").unwrap();
        assert!(strip.clips.iter().all(|(i, _)| ![1, 2].contains(i)));
        for (at, name) in [
            (0., "Verse"),
            (8., "Chorus"),
            (16., "Bridge"),
            (24., "Chorus"),
        ] {
            p.cues.push(Cue::new(at, name, false));
        }
        let ideas = sections(&p, 32., None, None);
        assert_eq!(ideas[0].cues[0].text, "Outro");
        let quiet = ideas[0].clips.iter().find(|(i, _)| *i == 0).unwrap();
        assert!(quiet.1.notes.last().unwrap().velocity < 0.5);
        apply(&mut p, &ideas[0].clone());
    }

    #[test]
    fn empty_songs_and_meter_mismatches_stay_quiet() {
        assert!(sections(&Project::default(), 0., None, None).is_empty());
        let mut p = Project::demo();
        assert!(sections(&p, -1., None, None).is_empty());
        p.set_meter(9, Some(crate::model::Signature::new(7, 8)))
            .unwrap();
        assert!(sections(&p, 32., None, None).is_empty());
    }
}
