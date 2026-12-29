import { useEffect, useMemo, useReducer, useRef } from "react";
import { Platform } from "react-native";
import { Asset } from "expo-asset";
import { useAudioPlaylist } from "expo-audio";
import { File, Paths } from "expo-file-system";
import { audioMode, audioSource } from "./audio";
import { call } from "./connect";
import { listening } from "./listening";
import { wav } from "./midi/model";
import type { Item, Song } from "./state";
import { explain } from "./ui";

/** The native list takes only addresses, not bundled files by number. */
function source(path: string | number) {
  const at = audioSource(path);
  if (typeof at === "string") return { uri: at };
  const asset = Asset.fromModule(at);
  return { uri: asset.localUri ?? asset.uri };
}
async function load(item: Item, refresh: boolean) {
  const mix = async (revision: string) =>
    source(
      (
        await call<{ path: string | number }>({
          type: "preview",
          id: item.id,
          revision,
          refresh,
          listening: true,
          offline: item.offline,
          matchLoudness: item.matchLoudness,
        })
      ).path,
    );
  try {
    return await mix(item.revision).catch(async (e) => {
      // Edited since the queue was made. Play it as it is now.
      if (item.offline || !/song changed/i.test(explain(e))) throw e;
      const { song } = await call<{ song?: Song }>({
        type: "song",
        id: item.id,
      });
      if (!song || song.revision === item.revision) throw e;
      return mix(song.revision);
    });
  } catch (e) {
    throw Error(explain(e));
  }
}
function write() {
  const seconds = 10,
    data = wav([], "keys", 60, seconds);
  if (Platform.OS === "web")
    return URL.createObjectURL(new Blob([data.buffer], { type: "audio/wav" }));
  const file = new File(Paths.cache, "silence.wav");
  file.writeSync(data);
  return file.uri;
}
let written: string | undefined;
const silence = () => ({ uri: (written ??= write()) });

/** Listening to songs one after another, also from the lock screen. */
export function useListening(pauseEditor: () => void) {
  const list = useAudioPlaylist({ updateInterval: 250 });
  const [, changed] = useReducer((n: number) => n + 1, 0);
  const pause = useRef(pauseEditor);
  pause.current = pauseEditor;
  const player = useMemo(
    () =>
      listening({
        list,
        load,
        changed,
        silence,
        async ready() {
          pause.current();
          await audioMode().catch(() => {});
        },
        show(item, note) {
          if (!item) return list.clearLockScreenControls();
          list.setActiveForLockScreen(
            true,
            {
              title: item.name || "Untitled",
              artist: note ?? `Vibe · ${Math.round(item.bpm)} BPM`,
              artworkUrl: source(require("../assets/icon.png")).uri,
            },
            { showNextTrack: true, showPreviousTrack: true },
          );
        },
      }),
    [list],
  );
  useEffect(() => {
    const heard = list.addListener("playlistStatusUpdate", player.sync);
    return () => {
      heard.remove();
      player.close();
    };
  }, [list, player]);
  const { play, toggle, next, previous, seek, close, setRepeat } = player;
  return {
    ...player.view(),
    play,
    toggle,
    next,
    previous,
    seek,
    close,
    setRepeat,
  };
}
