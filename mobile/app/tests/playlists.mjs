import test from "node:test";
import assert from "node:assert/strict";
import * as model from "../src/playlistModel.ts";

const item = (id, name) => ({ id, name, bpm: 120, updatedAt: 1000, revision: "r1" });
const ids = (p) => p.entries.map((e) => e.id);

test("creating and reopening playlists preserves older lists", () => {
  let lists = [];
  for (let i = 0; i <= 100; i++) lists = model.createPlaylist(lists, "Set " + i).lists;
  assert.deepEqual(
    model.readPlaylists(JSON.stringify(lists)).map((p) => p.name),
    lists.map((p) => p.name),
  );
  assert.equal(lists.at(-1).name, "Set 0");
});

test("create, rename, reorder and delete a playlist", () => {
  const [a, b, c] = [item("a", "First"), item("b", "Second"), item("c", "Third")];
  assert.throws(() => model.createPlaylist([], "   "), /playlist name/i);

  const {
    lists,
    created: { id },
  } = model.createPlaylist([], "  Road Trip  ");
  assert.equal(lists[0].name, "Road Trip");
  let saved = model.renamePlaylist(lists, id, "Late Drive");
  assert.equal(saved[0].name, "Late Drive");
  for (const song of [a, b, c]) saved = model.toggleSong(saved, id, song);
  saved = model.moveSong(saved, id, 2, -1);
  assert.deepEqual(ids(saved[0]), ["a", "c", "b"]);
  assert.deepEqual(ids(model.moveSong(saved, id, 0, -1)[0]), ["a", "c", "b"]);
  saved = model.removeSong(model.toggleSong(saved, id, c), id, "a");
  assert.deepEqual(ids(saved[0]), ["b"]);
  assert.deepEqual(model.deletePlaylist(saved, id), []);
});

test("missing songs stay visible while playback skips them, sync names and prune", () => {
  const [b, c] = [item("b", "Two"), item("c", "Three Renamed")];
  const list = {
    id: "p1",
    name: "Mix",
    entries: [
      { id: "gone", name: "Deleted" },
      { id: "b", name: "Two" },
      { id: "c", name: "Three" },
    ],
  };

  const resolved = model.resolvePlaylist(list, [b, c]);
  assert.equal(resolved.missingCount, 1);
  assert.equal(resolved.rows[0].item, null);
  assert.deepEqual(
    resolved.playable.map((x) => x.id),
    ["b", "c"],
  );

  const synced = model.syncNames([list], [b, c]);
  assert.equal(synced[0].entries[0].name, "Deleted");
  assert.equal(synced[0].entries[2].name, "Three Renamed");
  assert.equal(model.syncNames(synced, [b, c]), synced);
  assert.deepEqual(ids(model.pruneUnavailable(synced, "p1", [b, c])[0]), ["b", "c"]);
});

test("readPlaylists restores valid JSON, dedupes, and ignores corrupt payloads", () => {
  const raw = JSON.stringify([
    {
      id: "p1",
      name: "  Favs  ",
      updatedAt: 42,
      entries: [{ id: "s1", name: "One" }, { id: "s1", name: "Dup" }, "s2", { id: "" }],
    },
    { id: "p1", name: "Dup", entries: [] },
    { id: "p2", name: "   ", entries: [] },
    null,
  ]);
  assert.deepEqual(model.readPlaylists(raw), [
    {
      id: "p1",
      name: "Favs",
      entries: [
        { id: "s1", name: "One" },
        { id: "s2", name: "Untitled song" },
      ],
    },
  ]);
  assert.deepEqual(model.readPlaylists("{bad"), []);
  assert.deepEqual(model.readPlaylists(null), []);
});

test("shuffleItems is non-mutating and demoPlaylists return isolated copies", () => {
  const src = [item("1", "One"), item("2", "Two"), item("3", "Three")];
  const out = model.shuffleItems(src, () => 0);
  assert.deepEqual(
    src.map((x) => x.id),
    ["1", "2", "3"],
  );
  assert.deepEqual(out.map((x) => x.id).sort(), ["1", "2", "3"]);
  assert.notDeepEqual(
    out.map((x) => x.id),
    ["1", "2", "3"],
  );
  const [d1, d2] = [model.demoPlaylists(), model.demoPlaylists()];
  assert.ok(d1.length > 0 && d1 !== d2);
});
