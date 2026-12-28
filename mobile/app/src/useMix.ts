import React, {
  useCallback,
  useEffect,
  useReducer,
  useRef,
  useState,
} from "react";
import { Platform } from "react-native";
import { useAudioPlayer, useAudioPlayerStatus } from "expo-audio";
import { call, demo } from "./connect";
import { passage, type Song } from "./state";
import { loopSpan, loopStep, type Loop } from "./loop";
import { audioMode, audioSource } from "./audio";
import { explain } from "./ui";

let transferId = Date.now();

export function useMix(
  song: Song,
  verified: boolean,
  loop: boolean,
  range?: Loop,
) {
  const player = useAudioPlayer(null, { updateInterval: 50 });
  const state = useAudioPlayerStatus(player);
  const excerpt = useAudioPlayer(null, { updateInterval: 50 });
  const short = useAudioPlayerStatus(excerpt);
  const [passageError, setPassageError] = useState("");
  const [error, fail] = useState(""),
    [retry, set] = useState(0);
  const duration = song.duration;
  const playable =
    duration > 0 &&
    (song.lyrics.length > 0 || song.tracks.some((t) => t.clips.length));
  const [loading, wait] = useState(false);
  const lastRetry = useRef(0);
  const [received, progress] = useState(0);
  const [mix, loaded] = useState<Pick<Song, "id" | "revision">>(),
    // A new mix reports its start until the first seek is done.
    [landed, land] = useState(false);
  // The status is a moment behind and still describes the mix just replaced.
  const currentMix = mix?.id === song.id && mix.revision === song.revision;
  const ready = currentMix && player.isLoaded && !loading;

  const [start, offset] = useState<number>();
  const [pending, mark] = useState(false);
  // The last known place, also before either audio source has loaded.
  const position = useRef(0);
  const [, redraw] = useReducer((n: number) => n + 1, 0);
  const move = useCallback((at: number) => {
    position.current = at;
    redraw();
  }, []);
  const token = useRef(0);
  const wantsPlay = useRef(false);
  const starting = useRef(pending);
  starting.current = pending;
  const inPassage = start !== undefined;
  // A new revision is on its way and the mix before it is still playing.
  const swapping =
    !ready && !inPassage && state.playing && mix?.id === song.id && !currentMix;
  const following = inPassage || swapping || (ready && landed);
  const time = inPassage
    ? Math.min(duration, start + (short.currentTime || 0))
    : following
      ? state.currentTime || 0
      : position.current;
  const playing = inPassage ? short.playing : state.playing;
  const pause = useCallback(() => {
    ++token.current;
    wantsPlay.current = false;
    mark(false);
    player.pause();
    excerpt.pause();
  }, [player, excerpt]);
  const span = React.useMemo(
    () => (loop && range && duration ? loopSpan(song, range) : undefined),
    [loop, range, song, duration],
  );
  useEffect(() => {
    // A range goes back on its own, so the player only repeats a whole song.
    player.loop = loop && !span;
  }, [loop, span, player]);
  const lastSongId = useRef(song.id);
  useEffect(() => {
    if (following) position.current = time;
  }, [time, following]);
  // Only pause and reset when switching to a different song. When the same song
  // gets a new revision (e.g. a fader move), keep playing the current mix until
  // the refreshed mix finishes downloading and hot-swaps in seamlessly.
  useEffect(() => {
    if (lastSongId.current === song.id) return;
    lastSongId.current = song.id;
    pause();
    setPassageError("");
    offset(undefined);
    move(0);
    loaded(undefined);
  }, [song.id, pause, move]);
  // Expose Now Playing controls on the iOS Lock Screen & Control Center.
  const activePlayer = inPassage ? excerpt : player;
  // A paused song keeps its controls, but a different song or a playlist
  // must take ownership. The old player may already have been released.
  useEffect(
    () => () => {
      if (Platform.OS !== "web") {
        try {
          activePlayer.clearLockScreenControls();
        } catch {}
      }
    },
    [activePlayer, song.id],
  );
  useEffect(() => {
    if (Platform.OS === "web") return;
    if (!playing || !song.id) return;
    try {
      activePlayer.setActiveForLockScreen(
        true,
        {
          title: song.name || "Untitled",
          artist: `Vibe · ${Math.round(song.bpm)} BPM`,
        },
        {
          showSeekForward: true,
          showSeekBackward: true,
        },
      );
    } catch {}
  }, [playing, activePlayer, song.id, song.name, song.bpm]);
  useEffect(() => {
    if (!playable) pause();
    const forced = retry !== lastRetry.current;
    // An undo can bring back the loaded mix while a newer one is on its way.
    if (currentMix && !forced) fail("");
    if (!verified || !playable || (currentMix && !forced)) return wait(false);
    lastRetry.current = retry;
    let active = true,
      current = true;
    const transfer = ++transferId;
    progress(0);
    let timer: ReturnType<typeof setTimeout>;
    async function update() {
      const result = await call<{ bytes: number }>({
        type: "core.progress",
        transfer,
      }).catch(() => null);
      if (!active) return;
      if (result?.bytes) progress(result.bytes);
      timer = setTimeout(update, 400);
    }
    if (!demo) timer = setTimeout(update, 400);
    wait(true);
    fail("");
    call<{ path: string | number }>({
      type: "preview",
      transfer,
      refresh: forced,
      id: song.id,
      revision: song.revision,
    })
      .then(({ path }) => {
        if (!active) return;
        // The lock screen, headphones or a call can pause without asking here.
        if (!starting.current && player.paused && excerpt.paused)
          wantsPlay.current = false;
        // Left playing, the player would start the new mix from the top. The
        // handoff below resumes it in place.
        player.pause();
        player.replace(audioSource(path));
        land(false);
        loaded({ id: song.id, revision: song.revision });
      })
      .catch((e) => {
        if (active) fail(explain(e));
      })
      .finally(() => {
        active = false;
        clearTimeout(timer);
        if (current) wait(false);
      });
    return () => {
      active = current = false;
      clearTimeout(timer);
    };
  }, [verified, song.id, song.revision, retry, player, playable, pause]);

  // Keep the short player alive until the full file has loaded. A later seek,
  // stop or navigation invalidates both the snippet request and its handoff.
  useEffect(() => {
    if (!ready || player.playing) return;
    setPassageError("");
    let active = true;
    const request = ++token.current;
    const at = Math.min(
      duration,
      start === undefined ? position.current : start + excerpt.currentTime,
    );
    excerpt.pause();
    offset(undefined);
    move(at);
    mark(false);
    player
      .seekTo(at, 0, 0)
      .then(() => {
        if (active && request === token.current && wantsPlay.current)
          player.play();
      })
      .catch((e) => {
        if (active && request === token.current) fail(explain(e));
      })
      .finally(() => {
        if (active) land(true);
      });
    return () => {
      active = false;
    };
    // Only switch on the transition to ready, never on playback ticks.
  }, [ready, player, excerpt]);
  async function playFrom(at: number) {
    const request = ++token.current;
    wantsPlay.current = true;
    setPassageError("");
    mark(true);
    try {
      await audioMode();
      if (request !== token.current) return;
      if (ready) {
        if (Math.abs(player.currentTime - at) > 0.05 || at === 0)
          await player.seekTo(at, 0, 0);
        if (request === token.current) player.play();
      } else if (
        start !== undefined &&
        Math.abs(start + excerpt.currentTime - at) < 0.1 &&
        excerpt.currentTime < excerpt.duration - 0.05
      ) {
        // Paused inside this passage.
        offset(start);
        excerpt.play();
      } else {
        const range = passage(at, duration);
        const result = await call<{ path: string | number }>({
          type: "snippet",
          id: song.id,
          revision: song.revision,
          version: "current",
          track: null,
          ...range,
        });
        if (request !== token.current) return;
        excerpt.replace(audioSource(result.path));
        offset(range.from);
        excerpt.play();
      }
    } catch (e) {
      if (request === token.current) {
        wantsPlay.current = false;
        setPassageError(explain(e));
      }
    } finally {
      if (request === token.current) mark(false);
    }
  }
  useEffect(() => {
    if (ready && state.didJustFinish) {
      // A range that ends with the song can get here before its timer.
      if (span && wantsPlay.current) void playFrom(span.from);
      else if (!loop) wantsPlay.current = false;
    }
    if (
      !ready &&
      start !== undefined &&
      short.didJustFinish &&
      wantsPlay.current
    ) {
      const end = Math.min(duration, start + short.duration);
      offset(undefined);
      move(end);
      if (end < duration - 0.05 || loop) void playFrom(end);
      else wantsPlay.current = false;
    }
  }, [state.didJustFinish, short.didJustFinish, ready, start, loop]);
  function seek(t: number) {
    const at = Math.max(0, Math.min(duration, t));
    move(at);
    if (ready) {
      player.seekTo(at, 0, 0).catch((e) => fail(explain(e)));
      return;
    }
    const resume = wantsPlay.current;
    pause();
    offset(undefined);
    if (resume) void playFrom(at);
  }
  const again = useRef(seek);
  again.current = seek;
  useEffect(() => {
    if (!span || !playing) return;
    const { back, wait } = loopStep(time, span);
    if (back) return again.current(span.from);
    if (wait === undefined) return;
    // The player reports about twenty times a second. Aim for the bar line.
    const timer = setTimeout(() => again.current(span.from), wait);
    return () => clearTimeout(timer);
  }, [span, playing, time]);
  function toggle() {
    if (playing || pending) return pause();
    if (!playable || !verified) return;
    // A seek in the same press shows in `time` only later.
    const at = position.current;
    const past = span && at >= span.to - 0.05;
    void playFrom(past ? span.from : passage(at, duration).from);
  }
  return {
    player: inPassage ? excerpt : player,
    start: start ?? 0,
    playing,
    time,
    playable,
    seek,
    toggle,
    pause,
    pending,
    loading,
    received,
    error: passageError || error,
    retryMix: () => (passageError ? toggle() : set((n) => n + 1)),
  };
}
