import React from "react";
import { FlatList, Pressable, View } from "react-native";
import { Key } from "./Hardware";
import {
  IconChevronDown,
  IconPause,
  IconPlay,
  IconRepeat,
  IconSkipBack,
  IconSkipForward,
  IconX,
} from "./icons";
import { clock } from "./motion";
import { Playhead } from "./Playhead";
import { IconButton, Sheet, Txt, s } from "./ui";
import { c, tabular } from "./theme";
import type { useListening } from "./useListening";

const modes = { off: "all", all: "one", one: "off" } as const;
export function ListeningSheet({
  player: p,
  dismiss,
}: {
  player: ReturnType<typeof useListening>;
  dismiss: () => void;
}) {
  if (!p.current) return null;
  const repeat = { off: "Repeat off", all: "Repeat all", one: "Repeat one" }[
    p.repeat
  ];
  return (
    <Sheet open close={dismiss}>
      <View style={s.row}>
        <IconButton
          icon={IconChevronDown}
          label="Minimize player"
          on={dismiss}
        />
        <Txt weight="bold" style={{ flex: 1, textAlign: "center" }}>
          Now playing
        </Txt>
        <IconButton
          icon={IconX}
          label="Close player"
          on={() => {
            p.close();
            dismiss();
          }}
        />
      </View>
      <View style={{ paddingHorizontal: 6, gap: 2, marginTop: 12 }}>
        <Txt
          weight="bold"
          style={{ fontSize: 24, lineHeight: 30 }}
          numberOfLines={2}
        >
          {p.current.name || "Untitled"}
        </Txt>
        <Txt
          role="footnote"
          color={p.error ? c.warning : c.muted}
          numberOfLines={2}
        >
          {p.error ||
            (p.loading
              ? "Loading mix…"
              : `${Math.round(p.current.bpm)} BPM · Song ${p.index + 1} of ${p.queue.length}`)}
        </Txt>
        <Playhead time={p.time} duration={p.duration} seek={p.seek} />
        <View
          style={[s.row, { justifyContent: "space-between", marginTop: -9 }]}
        >
          <Txt role="caption" style={tabular}>
            {clock(p.time)}
          </Txt>
          <Txt role="caption" style={tabular}>
            {clock(p.duration)}
          </Txt>
        </View>
      </View>
      <View
        style={[
          s.row,
          { justifyContent: "center", gap: 18, marginVertical: 14 },
        ]}
      >
        <Key
          on={p.previous}
          label="Previous song"
          style={{ width: 56, minHeight: 48 }}
        >
          <IconSkipBack size={22} color={c.foreground} />
        </Key>
        <Key
          on={p.toggle}
          label={p.playing ? "Pause" : "Play"}
          brand
          style={{ width: 76, minHeight: 58 }}
        >
          {p.playing ? (
            <IconPause size={28} color={c.onPrimary} />
          ) : (
            <IconPlay size={28} color={c.onPrimary} />
          )}
        </Key>
        <Key on={p.next} label="Next song" style={{ width: 56, minHeight: 48 }}>
          <IconSkipForward size={22} color={c.foreground} />
        </Key>
      </View>
      <View style={s.row}>
        <Txt weight="bold" style={s.fill}>
          Queue
        </Txt>
        <Pressable
          accessibilityRole="button"
          accessibilityLabel={repeat}
          onPress={() => p.setRepeat(modes[p.repeat])}
          style={[s.row, { minHeight: 44, gap: 6 }]}
        >
          <IconRepeat
            size={17}
            color={p.repeat === "off" ? c.muted : c.emerald}
          />
          <Txt role="label" color={p.repeat === "off" ? c.muted : c.emerald}>
            {repeat}
          </Txt>
        </Pressable>
      </View>
      <FlatList
        data={p.queue}
        style={{ flexGrow: 0, flexShrink: 1 }}
        extraData={p.index}
        keyExtractor={(item, i) => item.id + ":" + i}
        renderItem={({ item, index }) => {
          const active = index === p.index;
          return (
            <Pressable
              accessibilityRole="button"
              accessibilityLabel={"Play " + item.name}
              accessibilityState={{ selected: active }}
              onPress={() => (active ? p.seek(0) : p.play(p.queue, index))}
              style={({ pressed }) => [
                s.row,
                {
                  paddingHorizontal: 12,
                  minHeight: 50,
                  borderRadius: 10,
                  backgroundColor: pressed
                    ? c.selected
                    : active
                      ? c.groupedCard
                      : "transparent",
                },
              ]}
            >
              <Txt
                role="label"
                color={active ? c.emerald : c.muted}
                style={[tabular, { minWidth: 18 }]}
              >
                {index + 1}
              </Txt>
              <Txt
                numberOfLines={1}
                style={s.fill}
                weight={active ? "bold" : "medium"}
              >
                {item.name || "Untitled"}
              </Txt>
              <Txt role="caption" color={c.muted}>
                {Math.round(item.bpm)} BPM
              </Txt>
            </Pressable>
          );
        }}
      />
    </Sheet>
  );
}
