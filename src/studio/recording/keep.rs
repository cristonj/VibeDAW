//! What was played on a keyboard without Record. It stays for a while, so an
//! idea that nobody recorded can still be kept.
use super::{midi_input::Performance, *};
use anyhow::{Context as _, ensure};
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    time::Instant,
};

/// The most messages to remember. The oldest make room.
const ROOM: usize = 1 << 15;
/// While the song is stopped, a silence this long begins another performance.
const PAUSE: Duration = Duration::from_secs(4);
/// A note this many beats before the loop comes round is meant for its start.
const PICKUP: f32 = 0.125;
/// The audible place is an estimate, and can step back this many beats.
const JITTER: f32 = 0.1;
/// This many notes are worth a word about how to keep them.
const WORTH: usize = 8;
const NOTHING: &str = "Play a MIDI keyboard first. Vibe remembers what you play.";

type Round = Option<(f32, f32)>;
/// Where the song was, how often its loop had come round, and that loop.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Spot {
    beat: f32,
    turn: u32,
    round: Round,
}
#[derive(Clone, Copy)]
struct Played {
    at: Instant,
    message: [u8; 3],
    /// The track it sounded on.
    track: u64,
    /// Another number each time the song starts, stops or is moved.
    run: u32,
    /// None while the song was stopped.
    spot: Option<Spot>,
}
impl Played {
    fn strikes(&self) -> bool {
        self.message[0] >> 4 == 9 && self.message[2] > 0
    }
    fn lifts(&self) -> bool {
        self.message[0] >> 4 == 8 || self.message[0] >> 4 == 9 && self.message[2] == 0
    }
    fn key(&self) -> (u8, u8) {
        (self.message[0] & 15, self.message[1])
    }
    /// A pedal, wheel or pressure, and whether it is away from its rest.
    fn control(&self) -> Option<((u8, u8), bool)> {
        let [status, a, b] = self.message;
        Some(match status >> 4 {
            11 => ((status, a), b != if a == 11 { 127 } else { 0 }),
            13 => ((status, 0), a != 0),
            14 => ((status, 0), (a, b) != (0, 64)),
            _ => return None,
        })
    }
}
#[derive(Default)]
pub(super) struct Recent {
    /// The open song it was played over.
    song: u64,
    run: u32,
    /// Where the song is while it plays.
    now: Option<Spot>,
    /// The run of the last strike, and how far the song got in it.
    struck: Option<u32>,
    reach: Option<Spot>,
    played: VecDeque<Played>,
}
/// One performance, ready to go into the song.
#[derive(Debug)]
struct Kept {
    track: u64,
    /// Times are beats of the song that played, or else seconds from the first note.
    along: bool,
    round: Round,
    messages: Vec<(f64, [u8; 3])>,
    end: f64,
}
impl Recent {
    pub(super) fn any(&self) -> bool {
        self.played.iter().any(Played::strikes)
    }
    /// The beat that can be heard in this frame, and the range that repeats.
    fn follow(&mut self, now: Option<(f32, Round)>) {
        let turn = match (self.now, now) {
            (None, None) => return,
            (Some(last), Some((beat, round))) if last.round == round => {
                let came_round = round.is_some_and(|(a, b)| {
                    let near = ((b - a) / 2.).min(2.);
                    last.beat > b - near && beat < a + near
                });
                if beat >= last.beat - JITTER {
                    Some(last.turn)
                } else {
                    came_round.then_some(last.turn + 1)
                }
            }
            _ => None,
        };
        if turn.is_none() {
            self.run += 1;
        }
        let turn = turn.unwrap_or(0);
        self.now = now.map(|(beat, round)| Spot { beat, turn, round });
        self.mark();
    }
    /// The playing song goes on from another place, and so does what is played.
    fn moved(&mut self) {
        if self.now.take().is_some() {
            self.run += 1;
        }
    }
    fn mark(&mut self) {
        if self.struck == Some(self.run) {
            self.reach = self.now;
        }
    }
    fn hear(&mut self, (at, message): plugged::Touched, track: u64, beat: Option<f32>) {
        let spot = self.now.zip(beat).map(|(now, mut beat)| {
            let mut turn = now.turn;
            if let Some((a, b)) = now.round {
                if beat < a && turn > 0 {
                    // It is read after the loop came round, but was played before.
                    (beat, turn) = (beat + b - a, turn - 1);
                } else if beat >= b {
                    (beat, turn) = (beat + a - b, turn + 1);
                }
            }
            let round = now.round;
            Spot { beat, turn, round }
        });
        if self.played.len() == ROOM {
            self.played.pop_front();
        }
        let run = self.run;
        let played = Played {
            at,
            message,
            track,
            run,
            spot,
        };
        if played.strikes() {
            self.struck = Some(run);
            self.mark();
        }
        self.played.push_back(played);
    }
    /// The last performance. With the song playing it is all that was played since
    /// Play, or one time through a loop. Otherwise it began after a silence.
    fn last(&self, now: Instant) -> Option<Kept> {
        let all: Vec<_> = self.played.iter().copied().collect();
        let struck = all.iter().rposition(Played::strikes)?;
        let last = all[struck];
        let other = |p: &Played| (p.run, p.track) != (last.run, last.track);
        let from = all[..struck].iter().rposition(other).map_or(0, |n| n + 1);
        let to = all[struck..].iter().position(other);
        let to = to.map_or(all.len(), |n| struck + n);
        let along = self.reach.filter(|_| last.spot.is_some());
        let (mut out, open_end) = match along {
            Some(reach) => pass(&all, from..to, last, reach),
            None => {
                let from = from + after_silence(&all[from..=struck]);
                let first = from + all[from..=struck].iter().position(Played::strikes)?;
                let since = |t: Instant| t.saturating_duration_since(all[first].at).as_secs_f64();
                let out: Vec<_> = (first..to).map(|n| (n, since(all[n].at))).collect();
                // A key that never came up must not sound for minutes.
                let quiet = since(all[to - 1].at + PAUSE);
                (out, since(now).min(quiet))
            }
        };
        let first = out.iter().position(|&(n, _)| all[n].strikes())?;
        out.drain(..first);
        // A pedal or wheel that was held already takes part from the first note.
        let (index, start) = out[0];
        let mut state = BTreeMap::new();
        for p in all[..index].iter().filter(|p| p.track == last.track) {
            if let Some((id, away)) = p.control() {
                state.insert(id, (away, p.message));
            }
        }
        let state = state.into_values().filter(|s| s.0).map(|s| s.1);
        let mut messages: Vec<_> = state.map(|message| (start, message)).collect();
        let mut held: BTreeSet<_> = (messages.iter())
            .filter(|(_, m)| m[0] >> 4 == 11 && m[1] == 64 && m[2] >= 64)
            .map(|(_, m)| ((m[0] & 15, 64), true))
            .collect();
        // It is over once every key and pedal is up after the last strike.
        let strike = out.iter().rposition(|&(n, _)| all[n].strikes())?;
        let mut end = start;
        for (at, &(n, time)) in out.iter().enumerate() {
            let p = &all[n];
            let pedal = p.message[0] >> 4 == 11 && p.message[1] == 64;
            let id = (p.key(), pedal);
            if p.strikes() || pedal && p.message[2] >= 64 {
                held.insert(id);
            } else if p.lifts() || pedal {
                held.remove(&id);
            }
            messages.push((time, p.message));
            end = f64::max(end, time);
            if at >= strike && held.is_empty() {
                break;
            }
        }
        if !held.is_empty() {
            end = end.max(open_end);
        }
        Some(Kept {
            track: last.track,
            along: along.is_some(),
            round: last.spot.and_then(|s| s.round),
            messages,
            end,
        })
    }
}
/// Where the last stretch without a long silence begins.
fn after_silence(played: &[Played]) -> usize {
    let mut from = 0;
    let mut held = BTreeSet::new();
    for (n, p) in played.iter().enumerate() {
        let quiet = n > 0 && p.at.saturating_duration_since(played[n - 1].at) > PAUSE;
        if quiet && held.is_empty() {
            from = n;
        }
        if p.strikes() {
            held.insert(p.key());
        } else if p.lifts() {
            held.remove(&p.key());
        }
    }
    from
}
/// One time through the loop, as places in `all` with their beats, and where its
/// held notes end. Without a loop there is only one.
fn pass(
    all: &[Played],
    range: std::ops::Range<usize>,
    last: Played,
    reach: Spot,
) -> (Vec<(usize, f64)>, f64) {
    let (a, b) = last.spot.and_then(|s| s.round).unwrap_or((0., MAX_BEATS));
    let spots = || {
        let range = range.clone();
        range.filter_map(move |n| Some((n, all[n], all[n].spot?)))
    };
    let turn = |s: Spot| {
        let early = s.round.is_some() && b - s.beat <= PICKUP && reach.turn > s.turn;
        s.turn + u32::from(early)
    };
    let count = |k: u32| {
        spots()
            .filter(|(_, p, s)| p.strikes() && turn(*s) == k)
            .count()
    };
    // The loop came round, and little was played before Keep. The time before is
    // the one that was meant.
    let mut k = last.spot.map_or(0, turn);
    if k > 0 && reach.turn <= k && count(k) < count(k - 1) {
        k -= 1;
    }
    let mut out = vec![];
    // How far the start of each sounding key was moved.
    let mut held = BTreeMap::new();
    for (n, p, s) in spots() {
        let mut beat = s.beat;
        if p.strikes() {
            if turn(s) != k {
                continue;
            }
            let start = if s.turn < k { a } else { beat };
            held.insert(p.key(), start - beat);
            beat = start;
        } else if p.lifts() {
            let Some(by) = held.remove(&p.key()) else {
                continue;
            };
            match s.turn.cmp(&k) {
                std::cmp::Ordering::Less => beat += by,
                std::cmp::Ordering::Equal => {}
                std::cmp::Ordering::Greater => beat = b,
            }
        } else if s.turn != k {
            continue;
        }
        out.push((n, f64::from(beat)));
    }
    let end = if reach.turn > k { b } else { reach.beat };
    (out, end.into())
}

impl Kept {
    /// Puts it in a clip of its own, and says which one. Notes that are already
    /// there stay as they are.
    fn place(&self, p: &mut Project, playhead: f32) -> Result<(usize, usize, String)> {
        let mut i = (p.tracks.iter())
            .position(|t| t.id.0 == self.track)
            .filter(|&i| audio::instrument(p, i).is_some())
            .context("The track you played is gone or frozen.")?;
        let clock = p.clock();
        let from = clock.seconds(playhead.into());
        let beat = |t: f64| (if self.along { t } else { clock.beat(from + t) }) as f32;
        let first = beat(self.messages[0].0);
        ensure!(
            first < MAX_BEATS - 0.01,
            "There is no room after the playhead."
        );
        let last = beat(self.end).clamp(first + 0.01, MAX_BEATS);
        // Whole bars or the whole loop repeat easily, as far as there is room.
        let bar = p.meter.bar_start(p.meter.bar_at(first));
        let end = p.meter.bar_end(p.meter.bar_before(last));
        let (mut a, mut b) = match self.round {
            Some((a, b)) if a <= first && last <= b => (a, b),
            _ if self.along => (bar, end),
            _ => (first, end),
        };
        for c in &p.tracks[i].clips {
            if c.end() <= first {
                a = a.max(c.end());
            }
            if c.start >= last {
                b = b.min(c.start);
            }
        }
        let name = p.tracks[i].name.clone();
        let mut clips = p.tracks[i].clips.iter();
        let room = clips.all(|c| c.end() <= a || c.start >= b);
        // The performance has its own feel, and swing would move notes in it. A
        // track that is in use keeps its swing.
        let t = &p.tracks[i];
        let swings = t.swing.unwrap_or(p.swing) > 0.;
        let unused = t.swing.is_none() && t.clips.iter().all(|c| c.notes.is_empty());
        if !room || swings && !unused {
            crate::edit::duplicate_tracks(p, &[i], false)?;
            i = p.tracks.len() - 1;
            p.tracks[i].name = next_name(p, &name);
        }
        if swings {
            p.tracks[i].swing = Some(0.);
        }
        let mut take = Performance::default();
        for (t, message) in &self.messages {
            take.feed(message, (beat(*t) - a).max(0.), None);
        }
        take.finish(last - a);
        let kept = format!(
            "Kept {} on {}{}",
            units::count(take.notes.len(), "note"),
            p.tracks[i].name,
            if swings { ", without swing" } else { "" }
        );
        let j = take
            .commit(&mut p.tracks[i], a, b, false)
            .context("There is no room after the playhead.")?;
        p.validate()?;
        let status = if room {
            kept
        } else {
            format!("No room on {name} there. {kept}")
        };
        Ok((i, j, status))
    }
}

impl Studio {
    /// The seconds of the song that can be heard now, and the range that repeats.
    fn audible(&self, clock: &Clock) -> (f64, Round) {
        let sounding = self
            .player
            .as_ref()
            .and_then(audio::Player::audible_position);
        let (beat, since) = sounding.unwrap_or((self.beat, 0.));
        let round = self.repeated().filter(|(_, end)| beat < *end);
        (clock.seconds(beat.into()) + since, round)
    }
    /// Remembers what was played since the last frame.
    pub(in crate::studio) fn remember_played(&mut self) {
        let fresh = !self.plugged.fresh.is_empty();
        if !fresh && self.recording.recent.played.is_empty() {
            return;
        }
        let song = self.tab();
        if self.recording.recent.song != song || self.recording.midi.running() {
            self.recording.recent = Recent {
                song,
                ..Default::default()
            };
        }
        if self.recording.running() {
            return;
        }
        let clock = self.project.clock();
        let now = self.playing.then(|| self.audible(&clock));
        let heard = now.map(|(at, round)| (clock.beat(at) as f32, round));
        let track = (fresh && self.plays_notes()).then(|| self.project.tracks[self.track].id.0);
        let recent = &mut self.recording.recent;
        recent.follow(heard);
        let Some(track) = track else { return };
        for &(time, message) in &self.plugged.fresh {
            // A knob that moves the mixer plays nothing.
            let knob = (message[0] & 15, message[1]);
            let mut links = self.project.controllers.iter();
            if message[0] >> 4 == 11 && links.any(|l| (l.channel, l.number) == knob) {
                continue;
            }
            // A key belongs to the beat that could be heard when it went down.
            let beat = now.map(|(at, _)| {
                let at = at - time.elapsed().as_secs_f64();
                clock.beat(at.max(0.)) as f32
            });
            recent.hear((time, message), track, beat);
        }
        let struck = || recent.played.iter().filter(|p| p.strikes()).count();
        if !self.recording.told && struck() >= WORTH {
            self.recording.told = true;
            let keys = self.key_hint(crate::studio::shortcuts::Command::KeepPlayed);
            if !keys.is_empty() {
                self.status = format!("{keys} keeps what you just played");
            }
        }
    }
    /// Ends a performance where the playing song jumps to another place.
    pub(in crate::studio) fn split_played(&mut self) {
        self.recording.recent.moved();
    }
    /// What was played over the song in front.
    fn played(&self) -> Option<&Recent> {
        let recent = &self.recording.recent;
        (recent.song == self.tab() && recent.any()).then_some(recent)
    }
    /// Why there is nothing to keep, if so.
    pub(in crate::studio) fn nothing_played(&self) -> Option<&'static str> {
        self.played().is_none().then_some(NOTHING)
    }
    /// Puts the last performance into the song, as if Record had been on.
    pub(in crate::studio) fn keep_played(&mut self) {
        let Some(kept) = self.played().and_then(|r| r.last(Instant::now())) else {
            self.status = NOTHING.into();
            return;
        };
        let mut p = self.project.clone();
        match kept.place(&mut p, self.beat) {
            Ok((i, j, status)) => {
                self.history.finish();
                self.project = p;
                // Pressing it again must not add the same notes twice.
                self.recording.recent.played.clear();
                self.select(i, Some(j));
                self.dock = Dock::Editor;
                self.status = self.undo_note(&status);
            }
            Err(e) => self.status = e.to_string(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOOP: Round = Some((4., 8.));
    fn on(pitch: u8) -> [u8; 3] {
        [144, pitch, 90]
    }
    fn off(pitch: u8) -> [u8; 3] {
        [128, pitch, 0]
    }
    fn strikes(kept: &Kept) -> Vec<(f64, u8)> {
        let on = kept.messages.iter().filter(|(_, m)| m[0] == 144);
        on.map(|(t, m)| (*t, m[1])).collect()
    }
    /// Plays these over a song that goes on to each beat.
    fn play(r: &mut Recent, round: Round, notes: &[(f32, [u8; 3])]) {
        for &(beat, message) in notes {
            r.follow(Some((beat, round)));
            r.hear((Instant::now(), message), 1, Some(beat));
        }
    }

    #[test]
    fn without_the_song_it_begins_after_a_silence_with_the_pedal_that_is_down() {
        let mut r = Recent::default();
        let start = Instant::now();
        let mut hear = |ms, message| {
            r.hear((start + Duration::from_millis(ms), message), 1, None);
        };
        hear(0, on(60));
        hear(500, off(60));
        hear(9_900, [176, 64, 127]);
        hear(10_000, on(64));
        // A long note is not a silence.
        hear(16_000, off(64));
        hear(17_000, on(67));
        hear(17_500, off(67));
        hear(18_000, [176, 64, 0]);
        // It is over by now.
        hear(19_000, [176, 1, 50]);
        let kept = r.last(start + Duration::from_secs(60)).unwrap();
        assert!(!kept.along);
        assert_eq!(kept.messages[0], (0., [176, 64, 127]));
        assert_eq!(strikes(&kept), [(0., 64), (7., 67)]);
        assert_eq!((kept.messages.len(), kept.end), (6, 8.));
    }

    #[test]
    fn a_loop_keeps_one_time_through() {
        let mut r = Recent::default();
        let first = [
            (4., on(60)),
            (4.5, off(60)),
            (5., on(62)),
            (5.5, off(62)),
            (6., on(64)),
            (6.5, off(64)),
        ];
        play(&mut r, LOOP, &first);
        // The next downbeat comes a touch early. Little of that time is played yet.
        play(&mut r, LOOP, &[(7.95, on(65)), (4.4, off(65))]);
        play(&mut r, LOOP, &[(5., on(67)), (5.5, off(67))]);
        let kept = r.last(Instant::now()).unwrap();
        assert_eq!(strikes(&kept), [(4., 60), (5., 62), (6., 64)]);
        assert_eq!((kept.along, kept.round), (true, LOOP));
        // Now there is as much, and the early note is on the downbeat.
        play(&mut r, LOOP, &[(6., on(69)), (6.5, off(69))]);
        let second = [(4., 65), (5., 67), (6., 69)];
        assert_eq!(strikes(&r.last(Instant::now()).unwrap()), second);
        // A stray note after it changes nothing.
        r.follow(Some((7.9, LOOP)));
        play(&mut r, LOOP, &[(4.2, on(60))]);
        assert_eq!(strikes(&r.last(Instant::now()).unwrap()), second);
        // A full time through counts, even with fewer notes.
        r.follow(Some((7.9, LOOP)));
        r.follow(Some((4.1, LOOP)));
        let kept = r.last(Instant::now()).unwrap();
        assert_eq!(
            (strikes(&kept), kept.end),
            (vec![(f64::from(4.2_f32), 60)], 8.)
        );
    }

    #[test]
    fn moving_or_stopping_the_song_ends_a_performance() {
        let mut r = Recent::default();
        play(&mut r, None, &[(20., on(60)), (21., off(60)), (2., on(62))]);
        r.follow(Some((3.5, None)));
        r.follow(None);
        r.hear((Instant::now(), off(62)), 1, None);
        let kept = r.last(Instant::now()).unwrap();
        // The key came up after the song stopped, so the note ends there.
        assert_eq!((strikes(&kept), kept.end), (vec![(2., 62)], 3.5));
    }

    fn studio() -> (Studio, Context) {
        let ctx = Context::default();
        let mut s = testkit::studio(&ctx);
        let mut t = Track::new("Keys", Sound::Keys);
        let mut c = Clip::new("Verse", 0., 4.);
        c.add(72, 0., 1., 1.);
        t.clips.push(c);
        s.reset(
            Project {
                bpm: 120.,
                repeat: false,
                tracks: vec![t],
                ..Default::default()
            },
            None,
        );
        s.select(0, None);
        (s, ctx)
    }
    /// Two notes of one beat each at 120 BPM.
    fn noodle(s: &mut Studio) {
        let start = Instant::now();
        let messages = [on(60), off(60), on(64), off(64)].into_iter().enumerate();
        s.plugged.fresh = messages
            .map(|(n, m)| (start + Duration::from_millis(500 * n as u64), m))
            .collect();
        s.remember_played();
        s.plugged.fresh.clear();
    }

    #[test]
    fn it_lands_at_the_playhead_and_one_undo_takes_it_away() -> Result<()> {
        let (mut s, ctx) = studio();
        let before = s.project.clone();
        let frame = |s: &mut Studio, events| {
            testkit::run(s, &ctx, testkit::window(vec2(1000., 680.), 1., events));
        };
        frame(&mut s, vec![]);
        s.seek(5.);
        noodle(&mut s);
        let keys = testkit::key_event(Key::R, true, Modifiers::SHIFT);
        frame(&mut s, vec![keys]);
        let c = s.selected().unwrap();
        assert_eq!((s.track, c.start, c.end()), (0, 5., 8.));
        let notes: Vec<_> = c.notes.iter().map(|n| (n.pitch, n.start)).collect();
        assert_eq!(notes, [(60, 0.), (64, 2.)]);
        assert!(c.notes.iter().all(|n| (n.duration - 1.).abs() < 1e-3));
        // The same notes never go in twice.
        let kept = s.project.clone();
        s.keep_played();
        assert!(s.project == kept);
        s.perform(Action::Undo)?;
        assert!(s.project == before && !s.history.can_undo());
        Ok(())
    }

    #[test]
    fn notes_that_are_there_stay_and_another_song_starts_empty() {
        let (mut s, _) = studio();
        let verse = s.project.tracks[0].clone();
        s.seek(1.);
        noodle(&mut s);
        s.keep_played();
        assert!(s.project.tracks[0] == verse);
        assert_eq!((s.track, s.project.tracks[1].name.as_str()), (1, "Keys 2"));
        assert_eq!(s.project.tracks[1].clips[0].start, 1.);
        assert!(
            s.status
                .starts_with("No room on Keys there. Kept 2 notes on Keys 2")
        );
        noodle(&mut s);
        assert!(s.nothing_played().is_none());
        // Even before the next frame, it does not go into another tab.
        s.open_project(Project::default(), None);
        assert!(s.nothing_played().is_some());
        s.keep_played();
        assert!(s.project == Project::default());
        s.remember_played();
        s.switch_project(0);
        assert!(s.nothing_played().is_some());
    }

    #[test]
    fn a_jump_ahead_keeps_the_phrase_before_it_and_the_next_one_apart() {
        let (mut s, _) = studio();
        let hear = |s: &mut Studio, beat, message| {
            s.beat = beat;
            s.plugged.fresh = vec![(Instant::now(), message)];
            s.remember_played();
            s.plugged.fresh.clear();
        };
        s.playing = true;
        hear(&mut s, 5., on(60));
        hear(&mut s, 6., off(60));
        s.seek(200.);
        s.remember_played();
        // What was just played can still be kept, where it was played.
        let phrase = s.recording.recent.last(Instant::now()).unwrap();
        let [(start, 60)] = strikes(&phrase)[..] else {
            panic!("{phrase:?}");
        };
        assert!((start - 5.).abs() < 0.1 && (phrase.end - 6.).abs() < 0.1);
        hear(&mut s, 201., on(62));
        hear(&mut s, 202., off(62));
        s.keep_played();
        let c = s.selected().unwrap();
        assert_eq!((c.start, c.end(), c.notes.len()), (200., 204., 1));
        // While the song is stopped, moving the playhead ends nothing.
        let mut r = Recent::default();
        for pitch in [60, 62] {
            r.hear((Instant::now(), on(pitch)), 1, None);
            r.hear((Instant::now(), off(pitch)), 1, None);
            r.moved();
        }
        assert_eq!(strikes(&r.last(Instant::now()).unwrap()).len(), 2);
    }

    #[test]
    fn swing_is_not_added_to_what_was_played() {
        let (mut s, _) = studio();
        s.project.swing = 0.5;
        s.project.tracks.push(Track::new("Bass", Sound::Bass));
        s.seek(8.);
        // A track with music keeps its swing, so this goes beside it.
        let keys = s.project.tracks[0].clone();
        noodle(&mut s);
        s.keep_played();
        let kept = &s.project.tracks[2];
        assert!(s.project.tracks[0] == keys && s.track == 2);
        assert_eq!((kept.name.as_str(), kept.swing), ("Keys 2", Some(0.)));
        assert!(s.status.contains("on Keys 2, without swing"));
        // More of it goes on the same track.
        s.seek(16.);
        noodle(&mut s);
        s.keep_played();
        assert_eq!((s.track, s.project.tracks.len()), (2, 3));
        // An unused track needs no other.
        s.select(1, None);
        noodle(&mut s);
        s.keep_played();
        assert_eq!((s.track, s.project.tracks.len()), (1, 3));
        assert_eq!(s.project.tracks[1].swing, Some(0.));
        assert_eq!(s.project.swing, 0.5);
    }

    #[test]
    fn with_the_song_it_stays_on_the_beat_and_on_its_track() {
        let (mut s, _) = studio();
        let bass = Track::new("Bass", Sound::Bass);
        s.project.tracks.push(bass);
        s.playing = true;
        for (beat, message) in [(5., on(60)), (6.5, off(60))] {
            s.beat = beat;
            s.plugged.fresh = vec![(Instant::now(), message)];
            s.remember_played();
        }
        s.select(1, None);
        s.keep_played();
        let c = s.selected().unwrap();
        assert_eq!((s.track, c.start, c.end()), (0, 4., 8.));
        let n = &c.notes[0];
        assert!((n.start - 1.).abs() < 0.1 && (n.duration - 1.5).abs() < 0.1);
    }
}
