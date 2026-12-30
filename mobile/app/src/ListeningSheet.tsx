import React, { useEffect, useState } from "react";
import {
  FlatList,
  Keyboard,
  Pressable,
  ScrollView,
  TextInput,
  View,
} from "react-native";
import { Key } from "./Hardware";
import {
  IconChevronDown,
  IconPause,
  IconPencil,
  IconPlay,
  IconRepeat,
  IconSkipBack,
  IconSkipForward,
  IconX,
} from "./icons";
import { clock } from "./motion";
import { Playhead } from "./Playhead";
import { Button, IconButton, Sheet, Txt, s } from "./ui";
import { c, font, tabular, type } from "./theme";
import type { Item } from "./state";
import { appendMixNote } from "./drafts";
import * as drafts from "./savedDrafts";
import type { useListening } from "./useListening";

const modes = { off: "all", all: "one", one: "off" } as const;
export function ListeningSheet({
  player: p,
  dismiss,
  openSong,
}: {
  player: ReturnType<typeof useListening>;
  dismiss: () => void;
  openSong: (song: Item, at: number) => void;
}) {
  // Freeze the song and playhead at the tap. The queue can advance while typing.
  const [mark, setMark] = useState<{ id: string; name: string; at: number }>();
  const [saved, setSaved] = useState("");
  useEffect(() => {
    if (!saved) return;
    const timer = setTimeout(() => setSaved(""), 3400);
    return () => clearTimeout(timer);
  }, [saved]);
  const item = p.current;
  if (!item) return null;
  if (mark)
    return (
      <MixNote
        name={mark.name}
        at={mark.at}
        cancel={() => setMark(undefined)}
        save={(note) => {
          const text = appendMixNote(drafts.read(mark.id, null), mark.at, note);
          drafts.write(mark.id, null, text);
          drafts.flush();
          setMark(undefined);
          setSaved("Saved in the Cue draft for " + mark.name);
        }}
      />
    );
  const ready = !p.loading && p.duration > 0;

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
          Now Playing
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
          {item.name || "Untitled"}
        </Txt>
        <Txt
          role="footnote"
          color={p.error ? c.warning : c.muted}
          numberOfLines={2}
        >
          {p.error ||
            (p.loading
              ? "Loading mix…"
              : `${Math.round(item.bpm)} BPM${item.offline ? " · Offline" : ""} · Song ${p.index + 1} of ${p.queue.length}`)}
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
      <View
        style={[
          s.row,
          { justifyContent: "space-between", paddingHorizontal: 4 },
        ]}
      >
        <Key
          label={"Note at " + clock(p.time)}
          disabled={!ready}
          style={{ minHeight: 40, paddingHorizontal: 12 }}
          on={() =>
            setMark({ id: item.id, name: item.name || "Untitled", at: p.time })
          }
        >
          <IconPencil size={17} color={c.foreground} />
          <Txt role="footnote" weight="medium">
            Note at {clock(p.time)}
          </Txt>
        </Key>
        <Pressable
          accessibilityRole="button"
          accessibilityLabel="Open song in editor here"
          disabled={!ready}
          accessibilityState={{ disabled: !ready }}
          style={{ minHeight: 44, justifyContent: "center" }}
          onPress={() => {
            if (p.playing) void p.toggle();
            openSong(item, p.time);
          }}
        >
          <Txt
            role="footnote"
            color={ready ? c.emerald : c.muted}
            weight="medium"
          >
            Open song here
          </Txt>
        </Pressable>
      </View>
      {!!saved && (
        <Txt
          role="caption"
          numberOfLines={2}
          color={c.emerald}
          accessibilityLiveRegion="polite"
        >
          {saved}
        </Txt>
      )}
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

function MixNote({
  name,
  at,
  cancel,
  save,
}: {
  name: string;
  at: number;
  cancel: () => void;
  save: (note: string) => void;
}) {
  const [note, edit] = useState("");
  const onCancel = () => {
    Keyboard.dismiss();
    cancel();
  };
  return (
    <Sheet open close={onCancel} locked={!!note.trim()}>
      <ScrollView
        keyboardShouldPersistTaps="handled"
        contentContainerStyle={{ gap: 12 }}
      >
        <View style={s.row}>
          <Txt role="title" weight="bold" numberOfLines={1} style={s.fill}>
            {name}
          </Txt>
          <Txt style={tabular} color={c.emerald}>
            {clock(at)}
          </Txt>
        </View>
        <TextInput
          accessibilityLabel="Mix note"
          placeholder="What would you change here?"
          placeholderTextColor={c.muted}
          autoFocus
          multiline
          value={note}
          onChangeText={edit}
          keyboardAppearance="dark"
          style={{
            ...type.body,
            fontFamily: font.regular,
            color: c.foreground,
            backgroundColor: c.card,
            borderRadius: 12,
            padding: 12,
            minHeight: 100,
            maxHeight: 180,
            textAlignVertical: "top",
          }}
        />
        <Txt role="footnote" color={c.muted}>
          Review this note in the song’s Cue draft before sending it.
        </Txt>
        <View style={[s.row, { justifyContent: "space-between" }]}>
          <Button label="Cancel" on={onCancel} />
          <Button
            label="Add to draft"
            light
            disabled={!note.trim()}
            on={() => {
              Keyboard.dismiss();
              save(note);
            }}
          />
        </View>
      </ScrollView>
    </Sheet>
  );
}
