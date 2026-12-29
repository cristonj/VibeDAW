import test from "node:test";
import assert from "node:assert/strict";
import { listening } from "../src/listening.ts";

const QUIET = { uri: "silence" };
const songs = (names) =>
  [...names].map((name) => ({ id: name, name, revision: "r", bpm: 120 }));

/** Moves the way expo-audio's ios/AudioPlaylist.swift does, whether the app or
 * the lock screen asks. */
class NativeList {
  sources = [];
  item = undefined;
  seen = 0;
  playing = false;
  isBuffering = false;
  currentTime = 0;
  duration = 100;
  loop = "none";
  gone = new Set();
  corrupt = new Set();
  get currentIndex() {
    const at = this.sources.indexOf(this.item);
    if (at >= 0) return at;
    return Math.min(this.seen, Math.max(0, this.sources.length - 1));
  }
  get isLoaded() {
    return !!this.item && !this.gone.has(this.uri) && !this.corrupt.has(this.uri);
  }
  get uri() {
    return this.item?.uri;
  }
  to(index) {
    this.item = this.sources[index];
    this.seen = index;
    this.currentTime = 0;
    this.emit?.();
  }
  add(source) {
    // Every entry is its own, also when the address repeats.
    this.sources.push({ ...source });
    if (this.sources.length === 1) this.to(0);
  }
  remove(index) {
    const now = this.currentIndex;
    this.sources.splice(index, 1);
    if (index === now) this.to(Math.min(now, this.sources.length - 1));
    else if (index < now) this.to(now - 1);
  }
  clear() {
    this.sources = [];
    this.item = undefined;
    this.playing = false;
    this.seen = this.currentTime = 0;
  }
  play() {
    this.playing = true;
    this.emit?.();
  }
  pause() {
    this.playing = false;
    this.emit?.();
  }
  next() {
    const now = this.currentIndex;
    if (now < this.sources.length - 1) this.to(now + 1);
    else if (this.loop === "all") this.to(0);
  }
  previous() {
    const now = this.currentIndex;
    if (now > 0) this.to(now - 1);
    else if (this.loop === "all") this.to(this.sources.length - 1);
  }
  async seekTo(seconds) {
    this.currentTime = seconds;
    this.emit?.();
  }
  /** The song plays to its end. */
  finish() {
    if (this.loop === "single") this.currentTime = 0;
    else this.next();
  }
}
function setup(t, { broken = [], slow = false } = {}) {
  t.mock.timers.enable({ apis: ["setTimeout", "Date"], now: 1e6 });
  const list = new NativeList(),
    asked = [],
    waiting = [],
    shown = [];
  const down = new Set(broken);
  const player = listening({
    list,
    silence: () => QUIET,
    load: async (item, refresh) => {
      asked.push(item.name + (refresh ? "!" : ""));
      if (slow) await new Promise((done) => waiting.push(done));
      if (refresh) list.gone.delete(item.name);
      if (down.has(item.name)) throw Error("No " + item.name);
      return { uri: item.name };
    },
    ready: async () => {},
    show: (item, note) => shown.push(item && item.name + (note ? "…" : "")),
    changed() {},
  });
  // Events reach the app later, when the list may already have moved on.
  list.emit = () => queueMicrotask(player.sync);
  const settle = async () => {
    for (let i = 0; i < 60; i++) await null;
  };
  return {
    list,
    asked,
    shown,
    player,
    down,
    settle,
    now: () => player.view().current?.name,
    async arrive() {
      waiting.shift()();
      await settle();
    },
    async pass(ms) {
      t.mock.timers.tick(ms);
      await settle();
    },
    /** Plays for a second, so the next press isn't a hurried one. */
    async start(names, at) {
      void player.play(songs(names), at);
      await settle();
      await this.pass(1000);
    },
  };
}

test("a long queue loads two songs ahead, in order", async (t) => {
  const app = setup(t),
    { list, asked, player, settle, now, shown } = app;
  await app.start("abcdefgh");
  assert.equal(list.uri, "a");
  assert.ok(list.playing);
  assert.deepEqual(asked, ["a", "b", "c"]);
  list.finish();
  await settle();
  assert.equal(list.uri, "b");
  assert.equal(now(), "b");
  assert.equal(shown.at(-1), "b");
  assert.deepEqual(asked, ["a", "b", "c", "d"]);
  assert.ok(player.view().playing);
});
test("the lock screen skips past what has loaded, both ways", async (t) => {
  const app = setup(t, { slow: true }),
    { list, asked, player, settle, now, arrive, shown } = app;
  await app.start("abcde", 2);
  assert.equal(list.uri, "silence");
  assert.equal(player.view().loading, true);
  await arrive();
  assert.equal(list.uri, "c");
  // Nothing before or after it has loaded.
  list.previous();
  await settle();
  assert.equal(now(), "b");
  assert.equal(shown.at(-1), "b…");
  assert.equal(list.uri, "silence");
  assert.ok(list.playing, "silence keeps the app awake");
  await arrive(); // d, on its way before the press
  await arrive();
  assert.equal(list.uri, "b");
  assert.ok(list.playing);
  // c is on its way again. Pressing Next joins that download.
  await app.pass(1000);
  asked.length = 0;
  list.next();
  await settle();
  assert.equal(now(), "c");
  await arrive();
  assert.equal(list.uri, "c");
  assert.deepEqual(asked, ["d"]);
});
test("a song that won't load is passed over, or can be skipped", async (t) => {
  const app = setup(t, { broken: ["b", "d"] }),
    { list, player, settle, now, down } = app;
  await app.start("abcd");
  list.finish();
  await settle();
  assert.equal(now(), "c");
  assert.match(player.view().error, /Skipped b/);
  await app.start("bc");
  assert.equal(now(), "b");
  assert.equal(player.view().error, "No b");
  assert.equal(player.view().playing, false);
  assert.equal(list.playing, false);
  list.next();
  await settle();
  assert.equal(list.uri, "c");
  assert.ok(list.playing, "skipping it carries on playing");
  await app.start("b");
  down.clear();
  list.play(); // from the lock screen
  await settle();
  assert.equal(list.uri, "b");
  assert.equal(player.view().error, "");
});
test("offline, a queue stays where it is", async (t) => {
  const app = setup(t, { broken: [..."abcdefgh"] }),
    { asked, now, player } = app;
  await app.start("abcdefgh", 3);
  assert.deepEqual(asked, ["d"]);
  assert.equal(now(), "d");
  assert.equal(player.view().loading, false);
});
test("a late song never replaces a newer choice", async (t) => {
  const app = setup(t, { slow: true }),
    { list, player, settle, now, arrive } = app;
  await app.start("ab");
  void player.play(songs("xy"));
  await settle();
  await arrive();
  assert.equal(list.uri, "silence");
  await arrive();
  assert.equal(list.uri, "x");
  player.close();
  await arrive();
  assert.equal(now(), undefined);
  assert.equal(list.sources.length, 0);
});
test("skipping quickly downloads only where it lands", async (t) => {
  const app = setup(t, { slow: true }),
    { list, asked, player, settle, pass } = app;
  await app.start("abcdefgh");
  for (let i = 0; i < 4; i++) {
    player.next();
    await settle();
  }
  await pass(300);
  assert.deepEqual(asked, ["a", "b", "e"]);
  assert.equal(list.uri, "silence");
});
test("a pause while loading, or on the lock screen, holds", async (t) => {
  const app = setup(t, { slow: true }),
    { list, player, settle, arrive } = app;
  await app.start("abc");
  list.pause();
  await settle();
  assert.equal(player.view().playing, false);
  await arrive();
  assert.equal(list.uri, "a");
  assert.equal(list.playing, false);
  void player.toggle();
  await settle();
  assert.ok(list.playing && player.view().playing);
  list.currentTime = 40;
  list.pause();
  await settle();
  assert.equal(player.view().playing, false);
  player.previous();
  assert.equal(list.currentTime, 0);
  assert.equal(list.uri, "a");
});
test("the end stops at the first song, repeating goes on", async (t) => {
  const app = setup(t),
    { list, player, settle, now, asked } = app;
  await app.start("ab", 1);
  list.finish();
  await settle();
  assert.equal(now(), "a");
  assert.equal(list.uri, "a");
  assert.equal(list.playing, false);
  player.setRepeat("all");
  await app.start("ab", 1);
  list.finish();
  await settle();
  assert.equal(list.uri, "a");
  assert.ok(list.playing);
  player.setRepeat("one");
  await settle();
  assert.equal(list.loop, "single");
  list.finish();
  await settle();
  assert.equal(now(), "a");
  // Off again: b follows, then nothing does.
  asked.length = 0;
  player.setRepeat("off");
  await settle();
  assert.deepEqual(asked, ["b"]);
  assert.deepEqual(
    list.sources.map((source) => source.uri),
    ["silence", "b", "a", "b", "silence"],
  );
});
test("repeat one repeats on finish but allows Lock Screen Previous and Next", async (t) => {
  const app = setup(t),
    { list, player, settle, pass } = app;
  player.setRepeat("one");
  await app.start("abc", 1);
  list.previous();
  await settle();
  assert.equal(list.uri, "a");
  list.finish();
  await settle();
  assert.equal(list.uri, "a");
  await pass(1000);
  list.previous();
  await settle();
  assert.equal(list.uri, "c");
  list.next();
  await settle();
  assert.equal(list.uri, "a");
  player.previous();
  await settle();
  assert.equal(list.uri, "c");
});
test("a Lock Screen pause can beat its status event to the next mix", async (t) => {
  const app = setup(t, { slow: true }),
    { list, player, settle, arrive } = app;
  await app.start("ab");
  await arrive();
  list.next();
  await settle();
  list.emit = undefined;
  list.pause();
  await arrive();
  assert.equal(list.uri, "b");
  assert.equal(list.playing, false);
  assert.equal(player.view().playing, false);
});
test("only coalesce requests for the same source and loudness", async (t) => {
  const app = setup(t, { slow: true }),
    { asked, list, player, settle, arrive } = app;
  await app.start("a");
  const [item] = songs("a");
  for (const offline of [false, true]) {
    const name = offline ? "saved" : "matched";
    await player.play([{ ...item, name, offline, matchLoudness: true }]);
    await settle();
  }
  assert.deepEqual(asked, ["a", "matched", "saved"]);
  await arrive();
  await arrive();
  assert.equal(list.uri, "silence");
  await arrive();
  assert.equal(list.uri, "saved");
});
test("skip a slow failure on advance, stop after a broken repeat circuit", async (t) => {
  const app = setup(t, { slow: true, broken: ["b"] }),
    { list, player, settle, arrive, pass, down, asked } = app;
  await app.start("abc");
  await arrive();
  list.finish();
  await settle();
  await arrive();
  await pass(300);
  assert.equal(player.view().current.name, "c");
  await arrive();
  assert.equal(list.uri, "c");
  assert.match(player.view().error, /Skipped b/);
  player.setRepeat("all");
  down.add("a");
  down.add("c");
  await pass(1000);
  list.finish();
  await settle();
  for (let i = 0; i < 3; i++) {
    await arrive();
    await pass(500);
  }
  assert.equal(player.view().playing, false);
  assert.deepEqual(asked, ["a", "b", "c", "a", "b", "c"]);
});
test("a file that has gone is fetched once more", async (t) => {
  const app = setup(t),
    { list, player, asked, settle, pass, down } = app;
  await app.start("abc");
  list.gone.add("b");
  list.finish();
  await settle();
  await pass(3000);
  assert.ok(asked.includes("b!"));
  assert.equal(list.uri, "b");
  assert.ok(list.isLoaded && list.playing);
  down.add("c");
  list.gone.add("c");
  list.finish();
  await settle();
  await pass(3000);
  assert.equal(player.view().error, "No c");
});
test("a file that still won't play after refresh cannot trap repeat all", async (t) => {
  const app = setup(t),
    { list, player, asked, settle, pass } = app;
  player.setRepeat("all");
  await app.start("abc");
  list.corrupt.add("b");
  list.finish();
  await settle();
  await pass(3000);
  await pass(3000);
  assert.equal(list.uri, "c");
  assert.match(player.view().error, /Skipped b/);
  list.corrupt.add("a");
  list.corrupt.add("c");
  list.finish();
  await settle();
  for (let i = 0; i < 8; i++) await pass(3000);
  assert.equal(player.view().playing, false);
  assert.deepEqual(
    asked.filter((name) => name.endsWith("!")),
    ["b!", "a!", "b!", "c!"],
  );
});
