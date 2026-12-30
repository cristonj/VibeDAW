import assert from "node:assert/strict";
import test from "node:test";
import { canStartMix, deviceUnlinked, recordingGate, reconnect } from "../src/continuity.ts";

test("a disconnected session can restart an already loaded current mix", () => {
  assert.equal(canStartMix(true, false, true), true);
  assert.equal(canStartMix(true, false, false), false);
  assert.equal(canStartMix(true, true, false), true);
  assert.equal(canStartMix(false, true, true), false);
});
test("an expired invitation or a sleeping computer is not a revoked device", () => {
  assert.ok(deviceUnlinked("Device unlinked. Pair again."));
  assert.ok(!deviceUnlinked("Host unreachable. Open Vibe on that computer and retry."));
  assert.ok(!deviceUnlinked("Pairing expired or this device was unlinked. Copy a fresh code from the host."));
});
test("foreground and in-flight refreshes defer through either kind of take", () => {
  const gate = recordingGate();
  assert.ok(!gate.defer());
  gate.set(true);
  assert.ok(gate.defer());
  assert.ok(gate.defer());
  assert.ok(gate.set(false));
  assert.ok(!gate.set(false));
  assert.ok(!gate.defer());
});
test("reconnect completes before polls and stale callbacks stay canceled", async () => {
  const events = [];
  let finish;
  const request = reconnect(
    () => new Promise((resolve) => { finish = resolve; events.push("core.resume"); }),
    () => events.push("poll"),
  );
  const pending = request.run();
  assert.deepEqual(events, ["core.resume"]);
  finish();
  await pending;
  assert.deepEqual(events, ["core.resume", "poll"]);
  const old = request.run();
  request.cancel();
  finish();
  await old;
  assert.deepEqual(events, ["core.resume", "poll", "core.resume"]);
});
