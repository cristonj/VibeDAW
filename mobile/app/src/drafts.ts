import type { Part, Thread, Turn } from "./state";
import { clock } from "./motion.ts";

/** Unsent Cue messages, kept by song and thread. */
export type Drafts = Record<string, string>;
const LIMIT = 40;
export const draftKey = (song: string, thread: string | null) =>
  song + "/" + (thread ?? "new");
export function withDraft(drafts: Drafts, key: string, text: string): Drafts {
  const { [key]: _, ...rest } = drafts;
  if (!text.trim()) return rest;
  // Newest last, so the oldest go first when there are too many.
  return Object.fromEntries(
    [...Object.entries(rest), [key, text]].slice(-LIMIT),
  );
}
/** What the composer opens with: unsent text, plus a mention added on the way in. */
export function openingText(saved: string, mention = "") {
  if (!saved.trim()) return mention;
  if (!mention.trim() || saved.includes(mention.trim())) return saved;
  return saved.trimEnd() + " " + mention;
}
/** Appends a mention or dictated phrase with single-space separation. */
export function appendSnippet(
  draft: string,
  snippet: string,
  trailingSpace = true,
) {
  const text = snippet.trim();
  if (!text) return draft;
  const base = draft.trimEnd();
  return (base ? base + " " : "") + text + (trailingSpace ? " " : "");
}
/** Keep each listening note on a new line in the song's unsent Cue draft. */
export function appendMixNote(draft: string, seconds: number, note: string) {
  if (!note.trim()) return draft;
  const text = draft.trimEnd();
  const stamp = clock(Number.isFinite(seconds) ? Math.max(0, seconds) : 0);
  return (text ? text + "\n" : "") + "[" + stamp + "] " + note.trim();
}
/** Saved text comes from an earlier version, so check it. */
export function readDrafts(value: unknown): Drafts {
  if (!value || typeof value !== "object" || Array.isArray(value)) return {};
  return Object.fromEntries(
    Object.entries(value).filter(([, text]) => typeof text === "string"),
  ) as Drafts;
}

export type TrackRef = Pick<
  Extract<Part, { kind: "track" }>,
  "track" | "name" | "color"
>;
export type MentionChunk =
  | { kind: "text"; text: string }
  | { kind: "track"; track: TrackRef };

/** Splits plain reply text around `@Track` mentions, preferring longer names and word boundaries. */
export function mentionChunks(
  content: string,
  tracks: readonly TrackRef[],
): MentionChunk[] {
  if (!tracks.length || !content.includes("@"))
    return [{ kind: "text", text: content }];
  const candidates = tracks
    .filter((t) => t.name.length > 0)
    .sort((a, b) => b.name.length - a.name.length);
  const chunks: MentionChunk[] = [];
  let start = 0;
  for (const match of content.matchAll(/@/g)) {
    const i = match.index!;
    if (i < start) continue;
    if (i > 0 && /\w/.test(content[i - 1])) continue;
    const track = candidates.find((t) => {
      const end = i + 1 + t.name.length;
      return (
        content.slice(i + 1, end).toLowerCase() === t.name.toLowerCase() &&
        !/\w/.test(content[end] ?? "")
      );
    });
    if (!track) continue;
    if (i > start) chunks.push({ kind: "text", text: content.slice(start, i) });
    chunks.push({ kind: "track", track });
    start = i + 1 + track.name.length;
  }
  if (start < content.length)
    chunks.push({ kind: "text", text: content.slice(start) });
  return chunks;
}

const serializedTurns = new WeakMap<Turn, string>();
function turnKey(turn: Turn) {
  let cached = serializedTurns.get(turn);
  if (cached === undefined) {
    cached = JSON.stringify(turn);
    serializedTurns.set(turn, cached);
  }
  return cached;
}

/** Keeps unchanged turns and thread references across polls, and smooths desktop 1s `startedAt` jitter. */
export function mergeThread(old: Thread | undefined, next: Thread): Thread {
  if (!old) return next;
  let sameTurns = old.turns.length === next.turns.length;
  const turns = next.turns.map((turn, i) => {
    const prev = old.turns[i];
    if (prev && turnKey(prev) === turnKey(turn)) return prev;
    sameTurns = false;
    return turn;
  });
  const startedAt =
    old.busy &&
    next.busy &&
    old.turns.length === next.turns.length &&
    old.live?.question === next.live?.question &&
    old.startedAt != null &&
    next.startedAt != null &&
    Math.abs(old.startedAt - next.startedAt) < 2000
      ? old.startedAt
      : next.startedAt;
  const sameMeta =
    old.thread === next.thread &&
    old.title === next.title &&
    old.busy === next.busy &&
    old.startedAt === startedAt &&
    old.updatedAt === next.updatedAt &&
    old.error === next.error &&
    JSON.stringify(old.queue) === JSON.stringify(next.queue) &&
    JSON.stringify(old.question ?? null) ===
      JSON.stringify(next.question ?? null) &&
    JSON.stringify(old.plan ?? null) === JSON.stringify(next.plan ?? null) &&
    JSON.stringify(old.live ?? null) === JSON.stringify(next.live ?? null);
  if (sameTurns && sameMeta) return old;
  return { ...next, startedAt, turns };
}
