import { useCallback, useEffect, useRef, useState } from "react";
import { Alert, Platform, Settings } from "react-native";
import { call, demo } from "./connect";
import type { Item } from "./state";
import { explain } from "./ui";
import { c } from "./theme";
import {
  formatBytes,
  type OfflineState,
  applyKept,
  applyRemoved,
  cleanKeepItem,
  normalizeDownloads,
  readMatchLoudness,
} from "./offlineLibrary";

export type Transfer = {
  activeId: string | null;
  ids: ReadonlySet<string>;
  done: number;
  total: number;
  playlistId: string | null;
  kind: "keep" | "remove";
};

export function storage(key: string, write?: string) {
  try {
    if (Platform.OS === "ios") {
      if (write !== undefined) Settings.set({ [key]: write });
      else return Settings.get(key);
    } else if (Platform.OS === "web" && typeof localStorage !== "undefined") {
      if (write !== undefined) localStorage.setItem(key, write);
      else return localStorage.getItem(key);
    }
  } catch {}
  return null;
}

/** The same song can be visible in the library and in a playlist. */
export function downloadLabel(
  id: string,
  status: OfflineState,
  online: boolean,
  transfer: Transfer | null,
) {
  if (transfer?.ids.has(id)) {
    const text =
      transfer.activeId !== id
        ? "Queued…"
        : transfer.kind === "remove"
          ? "Removing…"
          : "Downloading…";
    return { text, color: c.sky };
  }
  const { saved, stale, savedOnly } = status;
  if (!saved) return { text: online ? "" : "Not downloaded", color: c.muted };
  const text =
    online && stale
      ? "Update available"
      : savedOnly
        ? "Saved"
        : "Offline";
  return {
    text: [text, saved.matchLoudness && "Matched", formatBytes(saved.bytes)]
      .filter(Boolean)
      .join(" · "),
    color: online && stale ? c.warning : c.emerald,
  };
}

const MATCH = "vibeMatchLoudness";

/** Downloads belong to the paired computer and outlive the current connection. */
export function useDownloads(canMatch: boolean) {
  const [preferMatched, setMatchLoudness] = useState(() =>
    readMatchLoudness(storage(MATCH)),
  );
  // Older hosts return an ordinary mix even when asked for matching.
  // Keep the preference for when the host upgrades, without retrying it.
  const matchLoudness = canMatch && preferMatched;
  const [downloads, setDownloads] = useState<Item[]>([]);
  const [transfer, report] = useState<Transfer | null>(null);
  const [offlineError, setOfflineError] = useState("");
  const active = useRef(false);
  const mounted = useRef(true);
  const generation = useRef(0);
  useEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
      generation.current++;
    };
  }, []);

  const toggleMatchLoudness = useCallback(() => {
    storage(MATCH, matchLoudness ? "0" : "1");
    setMatchLoudness(!matchLoudness);
  }, [matchLoudness]);

  // Pull-to-refresh can race a download. An older snapshot must never win.
  const refreshDownloads = useCallback(async () => {
    if (demo || active.current) return;
    const token = ++generation.current;
    try {
      const { items } = await call<{ items: Item[] }>({
        type: "core.downloads",
      });
      if (token === generation.current) setDownloads(normalizeDownloads(items));
    } catch (e) {
      if (token === generation.current) setOfflineError(explain(e));
    }
  }, []);

  async function run(batch: Item[] | string[], playlistId: string | null) {
    if (demo || !mounted.current || active.current || !batch.length) return;
    active.current = true;
    generation.current++;
    setOfflineError("");
    const kind = typeof batch[0] === "string" ? "remove" : "keep";
    const ids = batch.map((song) =>
      typeof song === "string" ? song : song.id,
    );
    let done = 0;
    try {
      // Decode one mix at a time. Completed songs remain playable during a batch.
      for (const song of batch) {
        if (!mounted.current) return;
        const id = ids[done];
        report({
          activeId: id,
          ids: new Set(ids.slice(done)),
          done,
          total: batch.length,
          playlistId,
          kind,
        });
        if (typeof song === "string") {
          await call({ type: "core.remove", id });
          if (mounted.current) setDownloads((list) => applyRemoved(list, id));
        } else {
          const { item } = await call<{ item: Item }>({
            type: "core.keep",
            item: cleanKeepItem(song),
            matchLoudness,
          });
          if (!item || item.id !== id)
            throw new Error("The download was incomplete.");
          if (mounted.current) setDownloads((list) => applyKept(list, item));
        }
        done++;
      }
    } catch (e) {
      if (mounted.current) {
        const progress = done
          ? (kind === "keep" ? "Downloaded " : "Removed ") +
            done +
            " of " +
            batch.length +
            ". "
          : "";
        setOfflineError(progress + explain(e));
      }
    } finally {
      active.current = false;
      if (mounted.current) report(null);
    }
  }

  function removeSongs(ids: string[], playlistId: string | null) {
    const count = ids.length;
    Alert.alert(
      count === 1 ? "Remove this download?" : "Remove " + count + " downloads?",
      "This removes the audio from this phone, including in other playlists. Your computer’s files stay untouched.",
      [
        { text: "Cancel", style: "cancel" },
        {
          text: "Remove",
          style: "destructive",
          onPress: () => void run(ids, playlistId),
        },
      ],
    );
  }

  return {
    downloads,
    refreshDownloads,
    transfer,
    offlineError,
    setOfflineError,
    matchLoudness,
    toggleMatchLoudness,
    keepSongs: run,
    removeSongs,
  };
}

export type Downloads = ReturnType<typeof useDownloads>;
