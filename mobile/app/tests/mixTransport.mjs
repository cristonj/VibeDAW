import test from "node:test";
import assert from "node:assert/strict";
import { MixTransport } from "../src/mixTransport.ts";

test("a Lock Screen resume or pause wins over the editor's last command", () => {
  const mix = new MixTransport();
  const player = { currentTime: 32.5, playing: true, paused: false };
  mix.follow(player);
  mix.capture(player);
  assert.equal(mix.playing, true);
  assert.equal(mix.time, 32.5);

  mix.follow(player);
  Object.assign(player, { currentTime: 36, playing: false, paused: true });
  mix.capture(player);
  assert.equal(mix.playing, false);
  assert.equal(mix.time, 36);
});

test("two edits during a handoff don't treat an internal pause as Stop", () => {
  const mix = new MixTransport();
  const player = { currentTime: 16, playing: true, paused: false };
  mix.follow(player);
  mix.capture(player);
  Object.assign(player, { currentTime: 0, playing: false, paused: true });
  mix.capture(player);
  assert.equal(mix.playing, true);
  assert.equal(mix.time, 16);
});

test("a passage keeps its own controls until the full song is ready", () => {
  const mix = new MixTransport();
  const player = { currentTime: 0, playing: false, paused: true };
  const excerpt = { currentTime: 4, playing: true, paused: false };
  mix.follow(excerpt, 60);
  mix.capture(player);
  excerpt.currentTime = 5.25;
  mix.capture(excerpt);
  assert.equal(mix.time, 65.25);
  assert.equal(mix.playing, true);

  mix.follow(player);
  mix.release();
  mix.time = 20;
  mix.playing = false;
  mix.capture(player);
  mix.capture(excerpt);
  assert.equal(mix.time, 20);
  assert.equal(mix.playing, false);
});
