import React, { createContext, useCallback, useContext, useState } from "react";
import { Pressable, View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { useMix } from "./useMix";
import type { Loop } from "./loop";
import { clock, musicalPosition } from "./motion";
import { useListening } from "./useListening";
import { ListeningSheet } from "./ListeningSheet";
import { IconPause, IconPlay, IconSkipForward } from "./icons";
import { IconButton, Txt, s } from "./ui";
import { c, tabular } from "./theme";
import type { Item, Song } from "./state";

const EMPTY: Song = {
  id: "",
  name: "",
  revision: "",
  bpm: 120,
  key: "C major",
  duration: 0,
  updatedAt: 0,
  meter: [4, 4],
  tempo: [],
  sections: [],
  lyrics: [],
  tracks: [],
};

type Mix = ReturnType<typeof useMix>;
type PlaybackValue = Mix & {
  song: Song | null;
  verified: boolean;
  loop: boolean;
  /** Bars that repeat instead of the whole song. */
  range?: Loop;
  setLoop: (on: boolean, range?: Loop) => void;
  bind: (song: Song, verified: boolean, at?: number) => void;
};

// Dictation only needs pause. Keep the microphone off the playhead clock.
const PauseContext = createContext<Mix["pause"] | null>(null);
type Listening = ReturnType<typeof useListening>;
const Library = createContext<Pick<Listening, "play" | "close"> | null>(null);
const NowPlaying = createContext<Listening | null>(null);
export function useLibraryPlayer() {
  const value = useContext(Library);
  if (!value) throw new Error("Library requires PlaybackProvider");
  return value;
}
const PlaybackContext = createContext<PlaybackValue | null>(null);

export function PlaybackProvider({ children }: { children: React.ReactNode }) {
  const [song, setSong] = useState<Song | null>(null);
  const [verified, setVerified] = useState(false);
  const [initial, startAt] = useState(0);
  const [{ loop, range }, repeat] = useState<{ loop: boolean; range?: Loop }>({
    loop: false,
  });
  const setLoop = useCallback(
    (loop: boolean, range?: Loop) => repeat({ loop, range }),
    [],
  );
  const id = song?.id;
  // Bars from one song mean nothing in another.
  React.useEffect(() => repeat({ loop: false }), [id]);
  const mix = useMix(
    song ?? EMPTY,
    verified && song !== null,
    loop,
    range,
    initial,
  );
  const listening = useListening(() => {
    mix.pause();
    setSong(null);
    setVerified(false);
  });
  const { play, close } = listening;
  // The library does not need to redraw all its rows with the progress bar.
  const commands = React.useMemo(() => ({ play, close }), [play, close]);
  const bind = useCallback(
    (next: Song, isVerified: boolean, at = 0) => {
      close();
      startAt(at);
      setSong((prev) =>
        prev &&
        prev.id === next.id &&
        prev.revision === next.revision &&
        prev.updatedAt === next.updatedAt
          ? prev
          : next,
      );
      setVerified(isVerified);
    },
    [close],
  );
  return (
    <PlaybackContext.Provider
      value={{ ...mix, song, verified, loop, range, setLoop, bind }}
    >
      <PauseContext.Provider value={mix.pause}>
        <Library.Provider value={commands}>
          <NowPlaying.Provider value={listening}>
            {children}
          </NowPlaying.Provider>
        </Library.Provider>
      </PauseContext.Provider>
    </PlaybackContext.Provider>
  );
}

export function usePlayback() {
  const ctx = useContext(PlaybackContext);
  if (!ctx) throw new Error("usePlayback must be used inside PlaybackProvider");
  return ctx;
}

export function usePause() {
  const pause = useContext(PauseContext);
  if (!pause) throw new Error("usePause must be used inside PlaybackProvider");
  return pause;
}

/** Persistent bottom mini-player shown outside the Song screen while a track is loaded. */
export function MiniPlayer({
  onOpen,
}: {
  onOpen: (song: Item, startTime?: number) => void;
}) {
  const editor = usePlayback();
  const listener = useContext(NowPlaying)!;
  const [open, show] = useState(false);
  const insets = useSafeAreaInsets();
  const item = listener.current;
  const song = item ?? editor.song;
  if (!song || (!item && !editor.playable)) return null;
  const { time, playing, toggle } = item ? listener : editor;
  const duration = item ? listener.duration : editor.song!.duration;
  const pending = item ? listener.loading && playing : editor.pending;
  const pct = Math.max(0, Math.min(1, time / Math.max(0.01, duration)));
  const pos = !item && editor.song && musicalPosition(editor.song, time);
  const detail = pos
    ? `Bar ${pos.bar}.${pos.unit}`
    : `${listener.index + 1} of ${listener.queue.length}`;
  return (
    <View
      pointerEvents="box-none"
      style={{
        position: "absolute",
        left: 10,
        right: 10,
        bottom: Math.max(10, insets.bottom + 6),
      }}
    >
      <View
        style={{
          backgroundColor: c.card,
          borderWidth: 1,
          borderColor: c.border,
          borderRadius: 14,
          overflow: "hidden",
          shadowColor: "#000",
          shadowOpacity: 0.45,
          shadowRadius: 16,
          shadowOffset: { width: 0, height: 6 },
        }}
      >
        <View style={{ height: 2.5, backgroundColor: c.subtle }}>
          <View
            style={{
              height: 2.5,
              width: `${pct * 100}%`,
              backgroundColor: c.primary,
            }}
          />
        </View>
        <View
          style={[
            s.row,
            { paddingHorizontal: 14, paddingVertical: 6, gap: 12 },
          ]}
        >
          <Pressable
            accessibilityRole="button"
            accessibilityLabel={
              item
                ? "Now Playing, " + song.name
                : "Open " + (song.name || "Untitled")
            }
            onPress={() => (item ? show(true) : onOpen(editor.song!))}
            style={{ flex: 1, minHeight: 44, justifyContent: "center" }}
          >
            <Txt weight="bold" numberOfLines={1}>
              {song.name || "Untitled"}
            </Txt>
            <Txt role="micro" color={c.muted} style={tabular} numberOfLines={1}>
              {item && (listener.error || listener.loading)
                ? listener.error || "Loading mix…"
                : `${detail} · ${clock(time)} / ${clock(duration)}`}
            </Txt>
          </Pressable>
          <Pressable
            accessibilityRole="button"
            accessibilityLabel={
              pending ? "Cancel playback" : playing ? "Pause" : "Play"
            }
            onPress={toggle}
            style={{
              width: 44,
              height: 44,
              borderRadius: 22,
              backgroundColor: playing ? c.primary : c.subtle,
              alignItems: "center",
              justifyContent: "center",
            }}
          >
            {playing || pending ? (
              <IconPause size={20} color={c.onPrimary} />
            ) : (
              <IconPlay size={20} color={c.foreground} />
            )}
          </Pressable>
          {item && (
            <IconButton
              icon={IconSkipForward}
              label="Next song"
              on={listener.next}
            />
          )}
        </View>
      </View>
      {item && open && (
        <ListeningSheet
          player={listener}
          dismiss={() => show(false)}
          openSong={(item, at) => {
            show(false);
            onOpen(item, at);
          }}
        />
      )}
    </View>
  );
}
