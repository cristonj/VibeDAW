import test from "node:test";
import assert from "node:assert/strict";
import {
  appendMixNote,
  appendSnippet,
  mentionChunks,
  mergeThread,
  openingText,
} from "../src/drafts.ts";

test("mix notes preserve an unsent request and the time of each tap", () => {
  const original = "Keep the lead\nMove the kick";
  const one = appendMixNote(original, 102.91, "  Bass up  ");
  assert.equal(one, original + "\n[1:42] Bass up");
  assert.equal(appendMixNote(one, 5, "   "), one);
  assert.equal(appendMixNote(one, 122, "Fade"), one + "\n[2:02] Fade");
  assert.equal(appendMixNote("", -0.1, "Pickup"), "[0:00] Pickup");
});

test("openingText and appendSnippet handle blank drafts and spacing cleanly", () => {
  assert.equal(openingText("   ", "@Bass "), "@Bass ");
  assert.equal(openingText("Fix this  ", ""), "Fix this  ");
  assert.equal(appendSnippet("", "@Bass (track ID 0)"), "@Bass (track ID 0) ");
  assert.equal(
    appendSnippet("   ", "@Bass (track ID 0)"),
    "@Bass (track ID 0) ",
  );
  assert.equal(
    appendSnippet("Make it warmer  ", "at bar 5"),
    "Make it warmer at bar 5 ",
  );
  assert.equal(
    appendSnippet("  Keep indent  ", "at bar 5"),
    "  Keep indent at bar 5 ",
  );
  assert.equal(
    appendSnippet("Tighter kick", "around the chorus", false),
    "Tighter kick around the chorus",
  );
  assert.equal(appendSnippet("Keep me", "   "), "Keep me");
});

test("mentionChunks prefers longer track names and respects word boundaries", () => {
  const tracks = [
    { track: 0, name: "Bass", color: "#111" },
    { track: 1, name: "Bass synth", color: "#222" },
    { track: 2, name: "", color: "#333" },
  ];
  assert.deepEqual(
    mentionChunks(
      "Check @Bass synth, @Bassist, user@Bass, and @bass (track ID 0).",
      tracks,
    ),
    [
      { kind: "text", text: "Check " },
      { kind: "track", track: tracks[1] },
      { kind: "text", text: ", @Bassist, user@Bass, and " },
      { kind: "track", track: tracks[0] },
      { kind: "text", text: " (track ID 0)." },
    ],
  );
});

test("mergeThread preserves references on unchanged polls and smooths startedAt jitter", () => {
  const turn = {
    question: "Lower bass",
    answer: "Done",
    workedSecs: 3,
    steps: ["Measured"],
    checks: [],
  };
  const first = {
    thread: "t1",
    title: "Mix",
    busy: true,
    startedAt: 100_000,
    error: null,
    queue: ["Next"],
    question: null,
    plan: [{ step: "Listen", status: "doing" }],
    live: { steps: ["Listening"], text: "" },
    turns: [turn],
  };
  const poll1 = mergeThread(first, {
    ...first,
    startedAt: 100_850,
    queue: ["Next"],
    plan: [{ step: "Listen", status: "doing" }],
    live: { steps: ["Listening"], text: "" },
    turns: [{ ...turn, steps: ["Measured"] }],
  });
  assert.equal(poll1, first);
  assert.equal(poll1.startedAt, 100_000);

  const poll2 = mergeThread(first, {
    ...first,
    startedAt: 100_900,
    live: { steps: ["Listening"], text: "Warming up" },
    turns: [{ ...turn, steps: ["Measured"] }],
  });
  assert.notEqual(poll2, first);
  assert.equal(poll2.turns[0], turn);
  assert.equal(poll2.startedAt, 100_000);

  // A back-to-back new turn resets startedAt even within 2s.
  const poll3 = mergeThread(first, {
    ...first,
    startedAt: 101_200,
    live: { question: "Next", steps: [], text: "" },
    turns: [
      { ...turn, steps: ["Measured"] },
      { ...turn, question: "Second" },
    ],
  });
  assert.equal(poll3.startedAt, 101_200);
  assert.equal(poll3.turns[0], turn);
});
