import test from "node:test";
import assert from "node:assert/strict";
import { createRemote } from "../modules/vibe-connect/src/remote.ts";

function fixture() {
  let device, closed = 0, opens = 0, answer;
  const data = new Map(), requests = [];
  const store = {
    device: async () => device,
    replace: async (owner, next) => { assert.equal(owner, device?.session ?? null); data.clear(); device = next; },
    put: async (owner, key, value) => { assert.equal(device?.session, owner); data.set(key, value); },
    get: async (_, key) => data.get(key),
    remove: async (_, key) => data.delete(key),
    list: async () => [...data].filter(([key]) => key.startsWith("mix/")).map(([, value]) => value),
  };
  const client = {
    host: () => "studio",
    close: async () => { closed++; },
    request: async (json) => {
      requests.push(JSON.parse(json));
      return JSON.stringify(await answer);
    },
  };
  const load = async () => ({
    pair: async (code, key) => {
      assert.equal(code, "vibe1-invitation");
      assert.equal(key.length, 32);
      return client;
    },
    connect: async (host, key) => {
      assert.equal(host, "studio");
      assert.deepEqual(key, device.key);
      opens++;
      return client;
    },
  });
  return { store, client, requests, set: (reply) => { answer = reply; }, creates: () => opens, closed: () => closed,
    start: () => createRemote(store, load) };
}

const song = { id: "ab", revision: "one", name: "do not capitalize me" };
const audio = btoa("RIFF....WAVEdata");
test("the browser pairs explicitly, restores its identity and caches confirmed revisions", async () => {
  const f = fixture();
  const remote = f.start();
  assert.equal((await remote.status()).paired, false);
  await remote.pair(" vibe1-invitation ");
  assert.equal((await remote.status()).host, "studio");
  const reopened = f.start();
  f.set({ type: "result", song });
  await reopened.call({ type: "song", id: "ab" });
  assert.equal(f.creates(), 1);
  assert.deepEqual(await reopened.call({ type: "core.cachedSong", id: "ab" }), { song });
  f.set({ type: "error", message: "Device unlinked. Pair again." });
  await assert.rejects(reopened.call({ type: "song.edit", id: "ab" }), /Pair again/);
  assert.deepEqual(f.requests.map((r) => r.type), ["song", "song.edit"]);
  await reopened.unlink();
  assert.equal(f.closed(), 1);
  assert.equal((await reopened.status()).paired, false);
  await assert.rejects(reopened.call({ type: "core.cachedSong", id: "ab" }), /Pair/);
});

test("only explicitly saved listening mixes play offline and a failed replacement leaves the original", async () => {
  const f = fixture();
  const remote = f.start();
  await remote.pair("vibe1-invitation");
  f.set({ type: "result", audio, revision: "one", loudnessMatched: true });
  const { item } = await remote.call({ type: "core.keep", item: song, matchLoudness: true });
  assert.deepEqual(f.requests[0], { type: "preview", id: "ab", revision: "one", listening: true, matchLoudness: true, accept: ["wav"] });
  assert.equal(item.offline && item.matchLoudness, true);
  await assert.rejects(remote.call({ type: "core.keep", item: { ...song, revision: "two" } }), /song changed/);
  const offline = f.start();
  const { path } = await offline.call({ type: "preview", ...item });
  assert.match(path, /^blob:/);
  assert.equal(await (await fetch(path)).text(), atob(audio));
  assert.equal(f.creates(), 0);
  assert.deepEqual((await offline.call({ type: "core.downloads" })).items, [item]);
  await offline.call({ type: "core.remove", id: "ab" });
  await assert.rejects(offline.call({ type: "preview", ...item }), /Download/);
  await offline.unlink();
});

test("late replies cannot restore a song after unlink", async () => {
  const f = fixture();
  const remote = f.start();
  await remote.pair("vibe1-invitation");
  let finish;
  f.set(new Promise((resolve) => { finish = resolve; }));
  const pending = remote.call({ type: "song", id: song.id });
  await new Promise((resolve) => setImmediate(resolve));
  await remote.unlink();
  finish({ type: "result", song });
  await assert.rejects(pending, /Pairing changed/);
});
