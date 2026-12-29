import type { AudioPlaylist, AudioSource } from "expo-audio";
import type { Item } from "./state";

export type Repeat = "off" | "all" | "one";
type List = Pick<
  AudioPlaylist,
  | "currentIndex"
  | "currentTime"
  | "duration"
  | "playing"
  | "isLoaded"
  | "isBuffering"
  | "loop"
  | "add"
  | "remove"
  | "clear"
  | "play"
  | "pause"
  | "next"
  | "previous"
  | "seekTo"
>;
/** A place in the native list: a song of the queue, or the silence before it.
 * `retried` marks a file that was fetched again after it wouldn't play. */
type Place = {
  kind: "song" | "wait";
  at: number;
  /** Passed over on advance, absent for a direct selection. */
  missed?: string[];
  retried?: boolean;
};
type Slot = Place | { kind: "next" } | { kind: "previous" };
type Options = {
  list: List;
  /** Ten seconds of it. */
  silence: () => AudioSource;
  load: (item: Item, refresh: boolean) => Promise<AudioSource>;
  /** Before anything sounds: quiet the editor, take the audio session. */
  ready: () => Promise<void>;
  /** Puts a song on the lock screen, or takes it off. */
  show: (item?: Item, note?: string) => void;
  changed: () => void;
};
/** Songs kept loaded after the one that plays. */
const AHEAD = 2;
const WINDOW = 32;
const LOADING = "Loading…";

/** Plays a queue through the native list, which the lock screen's buttons move
 * along by themselves. A silence at either end catches Previous and Next
 * even in repeat-one, where iOS won't wrap. The silence keeps iOS from
 * suspending the app until the song loads. */
export function listening({
  list,
  silence,
  load,
  ready,
  show,
  changed,
}: Options) {
  let queue: Item[] = [],
    index = 0,
    slots: Slot[] = [],
    place = 0,
    repeat: Repeat = "off",
    error = "",
    loading = false,
    // Whether it should play, and whether it has since it was last asked to.
    wants = false,
    heard = false,
    // It was going to play a song that wouldn't load, and has stopped by now.
    halted = false,
    stopped = false,
    run = 0,
    opened = 0,
    filler: object | undefined,
    watch: ReturnType<typeof setTimeout> | undefined;
  const coming = new Map<string, Promise<AudioSource>>();

  const key = (item: Item, refresh = false) =>
    JSON.stringify([
      item.id,
      item.revision,
      !!item.offline,
      !!item.matchLoudness,
      refresh,
    ]);
  /** Skipping to a song that is already on its way joins that download. */
  function fetch(item: Item, refresh = false) {
    const id = key(item, refresh);
    const known = coming.get(id);
    if (known) return known;
    const mix = load(item, refresh).finally(() => coming.delete(id));
    coming.set(id, mix);
    return mix;
  }
  function step(from: number, by: number) {
    const at = from + by;
    if (at >= 0 && at < queue.length) return at;
    return repeat === "off" ? undefined : (at + queue.length) % queue.length;
  }
  const first = () => slots[1] as Place;
  const last = () => slots[slots.length - 2] as Place;
  const mode = () => (repeat === "one" ? "single" : "all");
  // A browser doesn't call a song loaded that it fetched ahead of time.
  const loaded = () => list.isLoaded || list.currentTime > 0;
  function readIntent() {
    if (list.playing) heard = wants = true;
    // The lock screen, headphones or a call can pause without asking here.
    else if (heard && loaded() && !list.isBuffering) heard = wants = false;
  }

  function start(slot: Place, source = silence()) {
    clearTimeout(watch);
    // A browser reports each change at once. They mean nothing until the end.
    slots = [];
    list.clear();
    for (const each of [silence(), source, silence()]) list.add(each);
    list.next();
    list.loop = mode();
    slots = [{ kind: "previous" }, slot, { kind: "next" }];
    place = 1;
    heard = halted = stopped = false;
    if (wants) {
      list.play();
      heard = list.playing;
    }
    if (slot.kind === "song") check(slot);
  }
  /** Fetches a song again when its file is gone. A newer mix replaces it. */
  function check(slot: Place) {
    clearTimeout(watch);
    watch = setTimeout(() => {
      if (slots[place] !== slot || !wants || loaded()) return;
      if (!slot.retried) return void open(slot.at, true, slot.missed);
      if (skip(slot.at, slot.missed)) return;
      start({ kind: "wait", at: slot.at });
      stop("Couldn’t play " + queue[slot.at].name + ".");
    }, 3000);
  }
  function stop(message: string) {
    error = message;
    halted = wants;
    loading = wants = heard = stopped = false;
    list.pause();
    show(queue[index], "Couldn’t load");
    changed();
  }
  const skipped = (names?: string[]) =>
    names?.length ? "Skipped " + names.join(", ") + ". Couldn’t load." : "";
  // A direct selection stays put. On advance, try at most three songs and
  // never circle a broken queue, even when only native playback fails.
  const limit = () => Math.min(3, queue.length);
  function skip(at: number, missed?: string[]) {
    const next = step(at, 1);
    if (!wants || !missed || next === undefined || missed.length + 1 >= limit())
      return false;
    void open(next, false, [...missed, queue[at].name]);
    return true;
  }
  async function open(at: number, retried = false, missed?: string[]) {
    const token = ++run,
      item = queue[at],
      hurried = Date.now() - opened < 500 && !coming.has(key(item, retried));
    opened = Date.now();
    filler = undefined;
    index = at;
    error = "";
    loading = true;
    start({ kind: "wait", at });
    show(item, LOADING);
    changed();
    try {
      // Skipping along shouldn't download every song on the way.
      if (hurried) await new Promise((done) => setTimeout(done, 300));
      if (token !== run) return;
      const source = await fetch(item, retried);
      if (token !== run) return;
      // A native command can arrive before its status event.
      if (list.currentIndex !== place) return sync();
      readIntent();
      loading = false;
      error = skipped(missed);
      start({ kind: "song", at, retried, missed }, source);
      show(item);
      changed();
      void fill();
    } catch (e) {
      if (token !== run) return;
      if (list.currentIndex !== place) return sync();
      readIntent();
      if (skip(at, missed)) return;
      stop(e instanceof Error ? e.message : String(e));
    }
  }
  /** Loads the next songs, one at a time. One that won't load is passed over
   * so it can't end the music, and gets another try when it comes up again. */
  async function fill() {
    if (filler || first()?.kind !== "song") return;
    const mine = (filler = {});
    let from = last().at,
      missed: string[] = [];
    // Removing a past item restarts the current song on iOS. At the window
    // boundary Next opens a fresh list. Repeat-all can run for hours.
    while (
      slots.length - 2 < WINDOW &&
      slots.length - 2 - place < AHEAD &&
      missed.length < limit()
    ) {
      const at = step(from, 1);
      if (at === undefined) break;
      from = at;
      try {
        const source = await fetch(queue[at]);
        if (mine !== filler) return;
        // Add before removing, so there is always something left to land on.
        const end = slots.length - 1;
        for (const each of [source, silence()]) list.add(each);
        list.remove(end);
        slots.splice(end, 0, { kind: "song", at, missed });
        missed = [];
      } catch {
        if (mine !== filler) return;
        missed.push(queue[at].name);
      }
    }
    filler = undefined;
  }
  function move(from: number, by: number) {
    // Skipping past a song that wouldn't load carries on playing.
    wants ||= halted;
    const at = step(from, by);
    if (at !== undefined) return void open(at, false, by > 0 ? [] : undefined);
    // Past the end it stops, ready to play again from the first song.
    if (by > 0) wants = false;
    void open(by > 0 ? 0 : from);
  }
  /** Follows the native list. It reads the list itself, because the status that
   * comes with the event can still describe the list before the last change. */
  function sync() {
    const now = list.currentIndex,
      slot = slots[now];
    if (!slot) return;
    readIntent();
    if (slot.kind === "next") return move(last().at, 1);
    if (slot.kind === "previous") return move(first().at, -1);
    if (slot.kind === "wait") {
      if (error) {
        // Play on the lock screen tries again.
        if (!list.playing) stopped = true;
        else if (stopped) return void open(slot.at);
      } else if (list.currentTime > 4) void list.seekTo(0);
    } else if (now !== place) {
      place = now;
      index = slot.at;
      error = skipped(slot.missed);
      show(queue[index]);
      check(slot);
      void fill();
    }
    changed();
  }
  function close() {
    if (!queue.length) return;
    ++run;
    clearTimeout(watch);
    filler = undefined;
    queue = [];
    slots = [];
    index = 0;
    error = "";
    loading = wants = heard = halted = false;
    list.clear();
    show();
    changed();
  }
  return {
    sync,
    close,
    async play(items: Item[], at = 0) {
      if (!items.length) return close();
      const token = ++run;
      clearTimeout(watch);
      filler = undefined;
      queue = [...items];
      index = Math.max(0, Math.min(items.length - 1, at));
      slots = [];
      error = "";
      loading = wants = true;
      opened = 0;
      list.clear();
      changed();
      await ready();
      if (token === run) void open(index);
    },
    async toggle() {
      if (!queue.length) return;
      heard = false;
      wants = !wants;
      if (!wants) list.pause();
      changed();
      if (!wants) return;
      const token = run;
      await ready();
      if (token !== run || !wants || !slots.length) return;
      if (first().kind === "wait" && !loading) return void open(index);
      show(queue[index], loading ? LOADING : undefined);
      list.play();
      heard = list.playing;
      const slot = slots[place];
      if (slot.kind === "song") check(slot);
    },
    next() {
      if (!slots.length) return;
      list.next();
      sync();
    },
    previous() {
      if (!slots.length) return;
      if (slots[place].kind === "song" && list.currentTime > 3)
        return void list.seekTo(0);
      list.previous();
      sync();
    },
    seek(seconds: number) {
      if (slots[place]?.kind === "song")
        void list.seekTo(Math.max(0, Math.min(list.duration, seconds)));
    },
    setRepeat(next: Repeat) {
      repeat = next;
      sync();
      if (slots.length) {
        list.loop = mode();
        // What comes after this song may be different now.
        for (let i = slots.length - 2; i > place; i--) {
          list.remove(i);
          slots.splice(i, 1);
        }
        filler = undefined;
        void fill();
      }
      changed();
    },
    view() {
      const song = slots[place]?.kind === "song";
      return {
        current: queue.length ? queue[index] : null,
        queue,
        index,
        repeat,
        /** Also while a song that is about to play loads. */
        playing: wants,
        loading,
        time: (song && list.currentTime) || 0,
        duration: (song && list.duration) || 0,
        error,
      };
    },
  };
}
