import type { Item } from "./state";
import type { Playlist } from "./playlistModel";

export type OfflineState = {
  /** Live catalog entry from the computer, if currently listed. */
  live: Item | null;
  /** Saved offline copy on this phone, if downloaded. */
  saved: Item | null;
  /** Live revision differs from the saved copy. */
  stale: boolean;
  /** Saved copy's loudness mode differs from the current preference. */
  modeDiffers: boolean;
  /** Song exists only as a phone download (offline or removed on computer). */
  savedOnly: boolean;
};

export type PlayOptions = {
  online: boolean;
  matchLoudness: boolean;
  /** Play saved copies even when online and stale (e.g. Offline filter). */
  preferSaved?: boolean;
};

export type PlaylistOffline = {
  total: number;
  savedCount: number;
  staleCount: number;
  /** Live entries in this playlist that are not downloaded yet. */
  toKeep: Item[];
  /** Live entries in this playlist whose saved copy is stale. */
  toUpdate: Item[];
  /** Song IDs in this playlist that have a saved copy on this phone. */
  savedIds: string[];
  /** Total size of saved copies referenced by this playlist. */
  bytes: number;
};

/** Parses persisted Match loudness preference; defaults to false (matching desktop). */
export function readMatchLoudness(value: unknown): boolean {
  return value === true || value === "true" || value === "1";
}

/** Strips offline-only fields before sending a live song to core.keep. */
export function cleanKeepItem(item: Item): Item {
  return {
    id: item.id,
    name: item.name,
    revision: item.revision,
    bpm: item.bpm,
    updatedAt: item.updatedAt,
  };
}

function normalizeSaved(item: Item): Item {
  const bytes =
    typeof item.bytes === "number" &&
    Number.isFinite(item.bytes) &&
    item.bytes >= 0
      ? item.bytes
      : undefined;
  return {
    id: item.id,
    name: item.name,
    revision: item.revision,
    bpm: item.bpm,
    updatedAt: item.updatedAt,
    offline: true,
    matchLoudness: Boolean(item.matchLoudness),
    ...(bytes !== undefined ? { bytes } : {}),
  };
}

/** Deduplicates saved downloads to at most one copy per song ID. */
export function normalizeDownloads(
  items: readonly Item[] | undefined | null,
): Item[] {
  if (!Array.isArray(items)) return [];
  const seen = new Set<string>();
  const out: Item[] = [];
  for (const item of items) {
    if (
      !item ||
      typeof item.id !== "string" ||
      !item.id ||
      typeof item.revision !== "string"
    )
      continue;
    if (seen.has(item.id)) continue;
    seen.add(item.id);
    out.push(normalizeSaved(item));
  }
  return out;
}

export function indexById(items: readonly Item[]): Map<string, Item> {
  return new Map(items.map((item) => [item.id, item]));
}

/** Upserts a newly kept offline item while keeping one saved copy per song. */
export function applyKept(downloads: readonly Item[], kept: Item): Item[] {
  const normalized = normalizeSaved(kept);
  let replaced = false;
  const next = downloads.map((item) => {
    if (item.id !== normalized.id) return item;
    replaced = true;
    return normalized;
  });
  return replaced ? next : [...next, normalized];
}

/** Removes one saved download by song ID. */
export function applyRemoved(downloads: readonly Item[], id: string): Item[] {
  return downloads.filter((item) => item.id !== id);
}

/** Combines live computer songs with any saved-only songs on this phone. */
export function mergeCatalog(
  live: readonly Item[],
  downloads: readonly Item[],
): Item[] {
  if (!downloads.length) return live.slice();
  if (!live.length) return downloads.slice();
  const liveIds = new Set(live.map((item) => item.id));
  return [...live, ...downloads.filter((item) => !liveIds.has(item.id))];
}

/** Computes live/saved/stale status for one song ID. */
export function offlineStatus(
  id: string,
  liveById: ReadonlyMap<string, Item>,
  savedById: ReadonlyMap<string, Item>,
  matchLoudness: boolean,
): OfflineState {
  const live = liveById.get(id) ?? null;
  const saved = savedById.get(id) ?? null;
  return {
    live,
    saved,
    stale: !!live && !!saved && saved.revision !== live.revision,
    modeDiffers: !!saved && Boolean(saved.matchLoudness) !== matchLoudness,
    savedOnly: !!saved && !live,
  };
}

/**
 * Resolves the exact Item (with offline + matchLoudness flags) to pass to play().
 * - Saved copies keep their own revision and actual matchLoudness mode.
 * - Up-to-date saved copies always play offline without a network call.
 * - When offline or preferSaved is set, stale saved copies play their saved version.
 * - When online in the full library, unsaved or stale songs stream live with the user's preference.
 * - Returns null when offline and the song has no saved copy.
 */
export function playableItem(
  item: Pick<Item, "id">,
  liveById: ReadonlyMap<string, Item>,
  savedById: ReadonlyMap<string, Item>,
  opts: PlayOptions,
): Item | null {
  const live = liveById.get(item.id) ?? null;
  const saved = savedById.get(item.id) ?? null;
  if (
    saved &&
    (!opts.online ||
      opts.preferSaved ||
      !live ||
      saved.revision === live.revision)
  ) {
    return { ...saved, name: live?.name ?? saved.name, offline: true };
  }
  if (opts.online && live)
    return { ...live, offline: false, matchLoudness: opts.matchLoudness };
  return null;
}

/** Resolves an ordered list into playable Items, skipping unplayable ones when offline. */
export function playableQueue(
  list: readonly Pick<Item, "id">[],
  liveById: ReadonlyMap<string, Item>,
  savedById: ReadonlyMap<string, Item>,
  opts: PlayOptions,
): Item[] {
  const out: Item[] = [];
  for (const entry of list) {
    const item = playableItem(entry, liveById, savedById, opts);
    if (item) out.push(item);
  }
  return out;
}

export function playlistOfflineSummary(
  playlist: Playlist,
  liveById: ReadonlyMap<string, Item>,
  savedById: ReadonlyMap<string, Item>,
): PlaylistOffline {
  let bytes = 0;
  const toKeep: Item[] = [];
  const toUpdate: Item[] = [];
  const savedIds: string[] = [];
  const seen = new Set<string>();
  for (const entry of playlist.entries) {
    if (seen.has(entry.id)) continue;
    seen.add(entry.id);
    const live = liveById.get(entry.id);
    const saved = savedById.get(entry.id);
    if (saved) {
      savedIds.push(entry.id);
      bytes += saved.bytes ?? 0;
      if (live && saved.revision !== live.revision) {
        toUpdate.push(live);
      }
    } else if (live) {
      toKeep.push(live);
    }
  }
  return {
    total: seen.size,
    savedCount: savedIds.length,
    staleCount: toUpdate.length,
    toKeep,
    toUpdate,
    savedIds,
    bytes,
  };
}

/** Sums bytes across saved offline items. */
export function totalBytes(items: readonly Item[]): number {
  return items.reduce(
    (sum, item) => sum + (item.bytes && item.bytes > 0 ? item.bytes : 0),
    0,
  );
}

/** Formats byte counts into concise human-readable storage sizes. */
export function formatBytes(bytes?: number): string {
  if (typeof bytes !== "number" || !Number.isFinite(bytes) || bytes <= 0)
    return "";
  if (bytes < 1024) return `${Math.round(bytes)}\u00a0B`;
  const kb = bytes / 1024;
  if (kb < 1024) return `${Math.max(1, Math.round(kb))}\u00a0KB`;
  const mb = kb / 1024;
  if (mb < 1024) return `${mb < 100 ? mb.toFixed(1) : Math.round(mb)}\u00a0MB`;
  return `${(mb / 1024).toFixed(1)}\u00a0GB`;
}
