import test from "node:test";
import assert from "node:assert/strict";
import { library } from "../src/state.ts";
import * as off from "../src/offlineLibrary.ts";
import * as pl from "../src/playlistModel.ts";

const live = (id, name, revision = "r1", updatedAt = 1000) => ({
  id,
  name,
  revision,
  bpm: 120,
  updatedAt,
});

const saved = (id, name, revision = "r1", opts = {}) => ({
  id,
  name,
  revision,
  bpm: 120,
  updatedAt: 1000,
  offline: true,
  matchLoudness: false,
  bytes: 10_000_000,
  ...opts,
});

test("normalizeDownloads enforces one saved copy per song and strips invalid entries", () => {
  const out = off.normalizeDownloads([
    saved("a", "First", "r1", { matchLoudness: true, bytes: 1234 }),
    saved("a", "Duplicate", "r2", { matchLoudness: false, bytes: 9999 }),
    { id: "", name: "Bad", revision: "r1", bpm: 90, updatedAt: 1 },
    saved("b", "Second", "r1", { matchLoudness: undefined, bytes: -5 }),
  ]);
  assert.equal(out.length, 2);
  assert.equal(out[0].revision, "r1");
  assert.equal(out[0].offline, true);
  assert.equal(out[0].matchLoudness, true);
  assert.equal(out[0].bytes, 1234);
  assert.equal(out[1].matchLoudness, false);
  assert.equal(out[1].bytes, undefined);
});

test("applyKept replaces existing song copy in place and applyRemoved deletes only that ID", () => {
  const initial = off.normalizeDownloads([
    saved("a", "One", "r1", { matchLoudness: false, bytes: 1000 }),
    saved("b", "Two", "r1", { matchLoudness: true, bytes: 2000 }),
  ]);
  const updated = off.applyKept(
    initial,
    saved("a", "One", "r2", { matchLoudness: true, bytes: 1500 }),
  );
  assert.equal(updated.length, 2);
  assert.equal(updated[0].revision, "r2");
  assert.equal(updated[0].matchLoudness, true);
  assert.equal(updated[0].bytes, 1500);
  // Original array untouched (leaves saved copy intact on failed update).
  assert.equal(initial[0].revision, "r1");

  const added = off.applyKept(
    updated,
    saved("c", "Three", "r1", { bytes: 3000 }),
  );
  assert.deepEqual(
    added.map((x) => x.id),
    ["a", "b", "c"],
  );
  assert.deepEqual(
    off.applyRemoved(added, "b").map((x) => x.id),
    ["a", "c"],
  );
});

test("mergeCatalog keeps saved-only songs browsable when offline or deleted on computer", () => {
  const liveItems = [live("a", "Alpha Renamed", "r2"), live("b", "Beta", "r1")];
  const downloads = off.normalizeDownloads([
    saved("a", "Alpha", "r1"),
    saved("c", "Saved Only", "r1"),
  ]);
  const merged = off.mergeCatalog(liveItems, downloads);
  assert.deepEqual(
    merged.map((x) => [x.id, x.name]),
    [
      ["a", "Alpha Renamed"],
      ["b", "Beta"],
      ["c", "Saved Only"],
    ],
  );
  // Cold start offline: live is empty, downloads remain browsable.
  assert.deepEqual(
    off.mergeCatalog([], downloads).map((x) => x.id),
    ["a", "c"],
  );
});

test("playableItem preserves saved mode, plays saved copies offline, and applies preference online", () => {
  const liveById = off.indexById([
    live("a", "Current Saved", "r1"),
    live("b", "Stale Saved", "r2"),
    live("c", "Online Only", "r1"),
  ]);
  const savedById = off.indexById(
    off.normalizeDownloads([
      saved("a", "Current Saved", "r1", { matchLoudness: false, bytes: 500 }),
      saved("b", "Stale Saved Old", "r1", { matchLoudness: true, bytes: 800 }),
      saved("d", "Phone Only", "r1", { matchLoudness: false, bytes: 900 }),
    ]),
  );

  // Up-to-date saved copy plays offline with its own actual mode even when preference is true.
  const pA = off.playableItem({ id: "a" }, liveById, savedById, {
    online: true,
    matchLoudness: true,
  });
  assert.deepEqual(
    {
      id: pA.id,
      revision: pA.revision,
      offline: pA.offline,
      matchLoudness: pA.matchLoudness,
    },
    { id: "a", revision: "r1", offline: true, matchLoudness: false },
  );

  // Stale saved copy while online in All view streams latest live revision using preference.
  const pBOnline = off.playableItem({ id: "b" }, liveById, savedById, {
    online: true,
    matchLoudness: false,
  });
  assert.deepEqual(
    {
      id: pBOnline.id,
      revision: pBOnline.revision,
      offline: pBOnline.offline,
      matchLoudness: pBOnline.matchLoudness,
    },
    { id: "b", revision: "r2", offline: false, matchLoudness: false },
  );

  // Stale saved copy while offline (or in Offline filter) plays saved r1 with its saved mode (true) and current title.
  const pBOffline = off.playableItem({ id: "b" }, liveById, savedById, {
    online: false,
    matchLoudness: false,
  });
  assert.deepEqual(
    {
      id: pBOffline.id,
      name: pBOffline.name,
      revision: pBOffline.revision,
      offline: pBOffline.offline,
      matchLoudness: pBOffline.matchLoudness,
    },
    {
      id: "b",
      name: "Stale Saved",
      revision: "r1",
      offline: true,
      matchLoudness: true,
    },
  );
  const pBPreferSaved = off.playableItem({ id: "b" }, liveById, savedById, {
    online: true,
    matchLoudness: false,
    preferSaved: true,
  });
  assert.equal(pBPreferSaved.offline, true);
  assert.equal(pBPreferSaved.revision, "r1");
  assert.equal(pBPreferSaved.matchLoudness, true);

  // Online-only song uses current Match loudness preference when online, unplayable when offline.
  const pCOnline = off.playableItem({ id: "c" }, liveById, savedById, {
    online: true,
    matchLoudness: true,
  });
  assert.equal(pCOnline.offline, false);
  assert.equal(pCOnline.matchLoudness, true);
  assert.equal(
    off.playableItem({ id: "c" }, liveById, savedById, {
      online: false,
      matchLoudness: true,
    }),
    null,
  );

  // Saved-only song stays playable even when online.
  const pD = off.playableItem({ id: "d" }, liveById, savedById, {
    online: true,
    matchLoudness: true,
  });
  assert.equal(pD.offline, true);
  assert.equal(pD.matchLoudness, false);
});

test("playableQueue respects visible search and sort while playlists keep full catalog", () => {
  const liveItems = [
    live("1", "Zebra Song", "r1", 3000),
    live("2", "Apple Song", "r1", 1000),
    live("3", "Midnight Song", "r1", 2000),
  ];
  const liveById = off.indexById(liveItems);
  const savedById = new Map();

  // Search + sort by name -> Play all / Shuffle follow visible order.
  const visible = library(liveItems, "song", true);
  const queue = off.playableQueue(visible, liveById, savedById, {
    online: true,
    matchLoudness: true,
  });
  assert.deepEqual(
    queue.map((x) => x.name),
    ["Apple Song", "Midnight Song", "Zebra Song"],
  );
  assert.ok(
    queue.every((x) => x.offline === false && x.matchLoudness === true),
  );

  // Narrow search filters visible Play all, while full catalog still resolves playlist.
  const filtered = library(liveItems, "apple", false);
  const filteredQueue = off.playableQueue(filtered, liveById, savedById, {
    online: true,
    matchLoudness: false,
  });
  assert.deepEqual(
    filteredQueue.map((x) => x.id),
    ["2"],
  );
  const playlist = {
    id: "p1",
    name: "All Three",
    entries: [
      { id: "1", name: "Zebra Song" },
      { id: "3", name: "Midnight Song" },
    ],
  };
  assert.equal(pl.resolvePlaylist(playlist, liveItems).playable.length, 2);
});

test("playlistOfflineSummary separates new downloads from explicit stale updates", () => {
  const liveById = off.indexById([
    live("a", "Current", "r1"),
    live("b", "Stale", "r2"),
    live("c", "Missing", "r1"),
  ]);
  const savedById = off.indexById(
    off.normalizeDownloads([
      saved("a", "Current", "r1", { bytes: 2_000_000 }),
      saved("b", "Stale", "r1", { bytes: 3_000_000 }),
    ]),
  );
  const playlist = {
    id: "p1",
    name: "Commute",
    entries: [
      { id: "a", name: "Current" },
      { id: "b", name: "Stale" },
      { id: "c", name: "Missing" },
      { id: "gone", name: "Deleted" },
    ],
  };
  const summary = off.playlistOfflineSummary(playlist, liveById, savedById);
  assert.equal(summary.total, 4);
  assert.equal(summary.savedCount, 2);
  assert.equal(summary.staleCount, 1);
  assert.equal(summary.bytes, 5_000_000);
  assert.deepEqual(
    summary.toKeep.map((x) => x.id),
    ["c"],
  );
  assert.deepEqual(
    summary.toUpdate.map((x) => x.id),
    ["b"],
  );
  assert.deepEqual(summary.savedIds, ["a", "b"]);
});

test("offlineStatus, readMatchLoudness, cleanKeepItem and formatBytes", () => {
  const liveById = off.indexById([live("a", "A", "r2")]);
  const savedById = off.indexById(
    off.normalizeDownloads([saved("a", "A", "r1", { matchLoudness: false })]),
  );
  const st = off.offlineStatus("a", liveById, savedById, true);
  assert.equal(st.stale, true);
  assert.equal(st.modeDiffers, true);
  assert.equal(st.savedOnly, false);

  assert.equal(off.readMatchLoudness(undefined), false);
  assert.equal(off.readMatchLoudness(false), false);
  assert.equal(off.readMatchLoudness("0"), false);
  assert.equal(off.readMatchLoudness(true), true);
  assert.equal(off.readMatchLoudness("true"), true);
  assert.equal(off.readMatchLoudness("1"), true);

  assert.deepEqual(off.cleanKeepItem(saved("a", "A", "r1", { bytes: 999 })), {
    id: "a",
    name: "A",
    revision: "r1",
    bpm: 120,
    updatedAt: 1000,
  });

  assert.equal(off.formatBytes(undefined), "");
  assert.equal(off.formatBytes(0), "");
  assert.equal(off.formatBytes(512), "512\u00a0B");
  assert.equal(off.formatBytes(2048), "2\u00a0KB");
  assert.equal(off.formatBytes(12.4 * 1024 * 1024), "12.4\u00a0MB");
  assert.equal(off.formatBytes(148 * 1024 * 1024), "148\u00a0MB");
  assert.equal(off.formatBytes(1.5 * 1024 * 1024 * 1024), "1.5\u00a0GB");
});
