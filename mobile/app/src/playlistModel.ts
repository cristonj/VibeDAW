import { shift, type Item } from "./state.ts";

export type PlaylistEntry = { id: string; name: string };
export type Playlist = { id: string; name: string; entries: PlaylistEntry[] };
export type ResolvedRow = { entry: PlaylistEntry; item: Item | null };

const clean = (s: string) => s.trim().slice(0, 100);
const isObj = (v: unknown): v is Record<string, unknown> => !!v && typeof v === "object" && !Array.isArray(v);

function edit(lists: readonly Playlist[], id: string, fn: (p: Playlist) => Playlist) {
  return lists.map((p) => (p.id === id ? fn(p) : p));
}

/** Validates persisted playlist data (JSON string or array) across app versions. */
export function readPlaylists(value: unknown): Playlist[] {
  let parsed = value;
  if (typeof parsed === "string") {
    try {
      parsed = parsed.trim() ? JSON.parse(parsed) : [];
    } catch {
      return [];
    }
  }
  if (!Array.isArray(parsed)) return [];
  const seenLists = new Set<string>();
  const out: Playlist[] = [];
  for (const raw of parsed) {
    if (!isObj(raw)) continue;
    const id = typeof raw.id === "string" ? raw.id : "";
    const name = typeof raw.name === "string" ? clean(raw.name) : "";
    if (!id.trim() || !name || seenLists.has(id)) continue;
    const seenSongs = new Set<string>();
    const entries: PlaylistEntry[] = [];
    for (const c of Array.isArray(raw.entries) ? raw.entries : []) {
      const sid = typeof c === "string" ? c.trim() : isObj(c) && typeof c.id === "string" ? c.id : "";
      if (!sid.trim() || seenSongs.has(sid)) continue;
      seenSongs.add(sid);
      entries.push({
        id: sid,
        name: (isObj(c) && typeof c.name === "string" && clean(c.name)) || "Untitled song",
      });
    }
    seenLists.add(id);
    out.push({
      id,
      name,
      entries,
    });
  }
  return out;
}

export function createPlaylist(lists: readonly Playlist[], name: string) {
  const trimmed = clean(name);
  if (!trimmed) throw new Error("Enter a playlist name.");
  const base = Date.now().toString(36);
  const taken = new Set(lists.map((p) => p.id));
  let id = base;
  for (let n = 1; taken.has(id); n++) id = base + "_" + n;
  const created: Playlist = { id, name: trimmed, entries: [] };
  return { lists: [created, ...lists], created };
}

export function renamePlaylist(lists: readonly Playlist[], id: string, name: string) {
  const trimmed = clean(name);
  if (!trimmed) throw new Error("Enter a playlist name.");
  return edit(lists, id, (p) => ({ ...p, name: trimmed }));
}

export const deletePlaylist = (lists: readonly Playlist[], id: string) => lists.filter((p) => p.id !== id);

export const toggleSong = (lists: readonly Playlist[], id: string, song: Item) =>
  edit(lists, id, (p) => ({
    ...p,
    entries: p.entries.some((e) => e.id === song.id)
      ? p.entries.filter((e) => e.id !== song.id)
      : [...p.entries, { id: song.id, name: song.name }],
  }));

export const removeSong = (lists: readonly Playlist[], id: string, songId: string) =>
  edit(lists, id, (p) => ({ ...p, entries: p.entries.filter((e) => e.id !== songId) }));

export const moveSong = (lists: readonly Playlist[], id: string, from: number, by: number) =>
  edit(lists, id, (p) => ({ ...p, entries: shift(p.entries, from, by) }));

export function pruneUnavailable(lists: readonly Playlist[], id: string, items: readonly Item[]) {
  const live = new Set(items.map((x) => x.id));
  return edit(lists, id, (p) => ({ ...p, entries: p.entries.filter((e) => live.has(e.id)) }));
}

/** Refreshes cached fallback names when songs are renamed on the computer. */
export function syncNames(lists: Playlist[], items: readonly Item[]) {
  if (!lists.length || !items.length) return lists;
  const names = new Map(items.map((x) => [x.id, x.name]));
  let any = false;
  const next = lists.map((p) => {
    let changed = false;
    const entries = p.entries.map((e) => {
      const live = names.get(e.id);
      if (!live || live === e.name) return e;
      changed = true;
      return { ...e, name: live };
    });
    if (changed) any = true;
    return changed ? { ...p, entries } : p;
  });
  return any ? next : lists;
}

/** Resolves entries against available host songs without dropping missing ones. */
export function resolvePlaylist(playlist: Playlist, items: readonly Item[] | ReadonlyMap<string, Item>) {
  const byId = "get" in items ? items : new Map(items.map((x) => [x.id, x]));
  const rows: ResolvedRow[] = playlist.entries.map((entry) => ({ entry, item: byId.get(entry.id) ?? null }));
  const playable = rows.flatMap((r) => (r.item ? [r.item] : []));
  return { rows, playable, missingCount: rows.length - playable.length };
}

/** Pure Fisher-Yates shuffle without mutating input. */
export function shuffleItems<T>(items: readonly T[], random = Math.random) {
  const out = items.slice();
  for (let i = out.length - 1; i > 0; i--) {
    const j = Math.min(i, Math.max(0, Math.floor(random() * (i + 1))));
    [out[i], out[j]] = [out[j], out[i]];
  }
  return out;
}

/** Starter in-memory playlist for demo mode, separate from paired-computer storage. */
export const demoPlaylists = (): Playlist[] => [
  {
    id: "demo-late-night",
    name: "Late Night Mix",
    entries: [
      { id: "0", name: "Last Light" },
      { id: "2", name: "The Long Way" },
    ],
  },
];
