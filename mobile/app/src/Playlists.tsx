import React, { useEffect, useMemo, useState, type ReactNode } from "react";
import {
  ActivityIndicator,
  Pressable,
  ScrollView,
  StyleSheet,
  TextInput,
  View,
  useWindowDimensions,
} from "react-native";
import Svg, { Path } from "react-native-svg";
import { demo } from "./connect";
import { storage, downloadLabel, type Downloads, type Transfer } from "./useDownloads";
import { Key, feel } from "./Hardware";
import { IconCheck, IconChevronRight, IconPencil, IconPlay, IconX, icons, type Icon } from "./icons";
import {
  formatBytes,
  indexById,
  offlineStatus,
  playableQueue,
  playlistOfflineSummary,
  type PlaylistOffline,
  type PlayOptions,
} from "./offlineLibrary";
import { useLanguage } from "./Language";
import * as model from "./playlistModel";
import type { Playlist } from "./playlistModel";
import type { Item } from "./state";
import { c, font, tabular } from "./theme";
import { Button, EmptyState, IconButton, Notice, Search, Sheet, Txt, s } from "./ui";

const KEY = "vibePlaylists";
let demoLists: Playlist[] | undefined;

const loadStored = (isDemo: boolean) =>
  isDemo ? (demoLists ??= model.demoPlaylists()) : model.readPlaylists(storage(KEY));
const saveStored = (isDemo: boolean, next: Playlist[]) =>
  isDemo ? void (demoLists = next) : void storage(KEY, JSON.stringify(next));

/** Clears private playlists stored for the paired computer on App unlink. */
export const forgetPlaylists = () => void storage(KEY, "[]");

const IconShuffle: Icon = ({ size = 20, color = c.foreground, strokeWidth = 2 }) => (
  <View pointerEvents="none" accessible={false} style={{ width: size, height: size, flexShrink: 0 }}>
    <Svg width={size} height={size} viewBox="0 0 24 24">
      <Path
        d="M3 7h3c2.5 0 3.5 2 5 5s2.5 5 5 5h5M3 17h3c2.5 0 3.5-2 5-5s2.5-5 5-5h5M18 4l3 3-3 3M18 14l3 3-3 3"
        fill="none"
        stroke={color}
        strokeWidth={strokeWidth}
        strokeLinecap="round"
        strokeLinejoin="round"
      />
    </Svg>
  </View>
);

type ViewState =
  | null
  | { kind: "list" | "create" }
  | { kind: "detail" | "pick" | "rename" | "delete"; id: string };

const countLabel = (n: number) => (n === 1 ? "1 song" : `${n} songs`);

function playlistSub(
  p: Playlist,
  playableCount: number,
  missingCount: number,
  hasCatalog: boolean,
  online: boolean,
  off: PlaylistOffline | null,
  transfer: Transfer | null,
) {
  if (transfer?.playlistId === p.id) {
    return transfer.kind === "remove"
      ? "Removing downloads…"
      : `Downloading ${Math.min(transfer.done + 1, transfer.total)} of ${transfer.total}…`;
  }
  if (!p.entries.length) return "Empty";
  const parts: string[] = [];
  if (!hasCatalog) {
    parts.push(countLabel(p.entries.length));
  } else if (!online) {
    const unavail = p.entries.length - playableCount;
    parts.push(playableCount ? `${countLabel(playableCount)} offline` : "Not downloaded");
    if (playableCount && unavail > 0) parts.push(`${unavail} not downloaded`);
  } else {
    parts.push(countLabel(playableCount) + (missingCount ? ` · ${missingCount} unavailable` : ""));
  }
  if (off && online && off.savedCount > 0) {
    const size = formatBytes(off.bytes);
    if (off.staleCount > 0) {
      parts.push(off.staleCount === 1 ? "1 update" : `${off.staleCount} updates`);
    } else if (off.savedCount === p.entries.length) {
      parts.push(size ? `Offline · ${size}` : "Offline");
    } else {
      parts.push(`${off.savedCount}/${p.entries.length} offline`);
    }
  } else if (off && !online && off.bytes > 0) {
    parts.push(formatBytes(off.bytes));
  }
  return parts.join(" · ");
}

const FlexBtn = (props: React.ComponentProps<typeof Button>) => (
  <View style={s.fill}>
    <Button full {...props} />
  </View>
);

const Head = ({
  title,
  detail,
  back,
  onBack,
  right,
}: {
  title: string;
  detail?: string;
  back?: string;
  onBack?: () => void;
  right?: ReactNode;
}) => (
  <View style={[s.row, { gap: 4 }]}>
    {onBack && back && <IconButton icon={icons.ChevronLeft} label={back} glyph={22} on={onBack} />}
    <View style={s.fill}>
      <Txt role="title" weight="bold" numberOfLines={2}>
        {title}
      </Txt>
      {!!detail && (
        <Txt role="caption" color={c.muted} numberOfLines={1}>
          {detail}
        </Txt>
      )}
    </View>
    {right}
  </View>
);

const RowText = ({
  title,
  sub,
  dimmed,
  subColor,
}: {
  title: string;
  sub: string;
  dimmed?: boolean;
  subColor?: string;
}) => (
  <View style={s.fill}>
    <Txt weight="medium" color={dimmed ? c.muted : c.foreground} numberOfLines={2}>
      {title}
    </Txt>
    <Txt role="caption" color={subColor ?? c.muted} numberOfLines={2}>
      {sub}
    </Txt>
  </View>
);

export function Playlists({
  items,
  visibleItems: barItems,
  play,
  liveMap,
  savedMap,
  playOpts,
  offline,
}: {
  items: Item[];
  visibleItems: Item[];
  play: (items: Item[], startIndex?: number) => void;
  liveMap: ReadonlyMap<string, Item>;
  savedMap: ReadonlyMap<string, Item>;
  playOpts: PlayOptions;
  offline: Downloads;
}) {
  const { t } = useLanguage();
  const { online, matchLoudness } = playOpts;
  const { transfer, offlineError, keepSongs, removeSongs } = offline;
  const mode = demo;
  const { width, height } = useWindowDimensions();
  const narrow = width < 375;
  const [lists, setLists] = useState<Playlist[]>(() => loadStored(mode));
  const [view, setView] = useState<ViewState>(null);
  const [name, setName] = useState("");
  const [filter, setFilter] = useState("");

  // The library unmounts on unlink. Keep the demo and paired lists separate.
  const commit = (next: Playlist[]) => {
    saveStored(mode, next);
    setLists(next);
  };
  const update = (fn: (cur: Playlist[]) => Playlist[]) => commit(fn(lists));
  useEffect(() => {
    const synced = model.syncNames(lists, items);
    if (synced !== lists) commit(synced);
  }, [lists, items, mode]);

  const close = () => {
    setView(null);
    setFilter("");
  };
  const launch = (queue: Item[], startIndex = 0) => {
    if (!queue.length) return;
    close();
    play(queue, startIndex);
  };

  const byId = useMemo(() => indexById(items), [items]);
  const active = view && "id" in view ? lists.find((p) => p.id === view.id) : undefined;
  const kind = view && "id" in view && !active ? "list" : (view?.kind ?? null);
  const resolved = active && kind === "detail" ? model.resolvePlaylist(active, byId) : null;
  const activePlayable =
    active && kind === "detail"
      ? playableQueue(active.entries, liveMap, savedMap, playOpts)
      : [];
  const playableAt = new Map(activePlayable.map((x, idx) => [x.id, idx]));
  const activeOffline =
    !mode && active && kind === "detail"
      ? playlistOfflineSummary(active, liveMap, savedMap)
      : null;
  const included = active && kind === "pick" ? new Set(active.entries.map((e) => e.id)) : null;
  const term = filter.trim().toLowerCase();
  const filtered = term ? items.filter((x) => x.name.toLowerCase().includes(term)) : items;

  const openPick = (id: string) => {
    setFilter("");
    setView({ kind: "pick", id });
  };
  const openName = (next: "create" | "rename", p?: Playlist) => {
    setName(p?.name ?? "");
    setView(next === "rename" && p ? { kind: "rename", id: p.id } : { kind: "create" });
  };
  const submitName = () => {
    if (!view || !name.trim()) return;
    if (view.kind === "create") {
      const res = model.createPlaylist(lists, name);
      commit(res.lists);
      setFilter("");
      setView({ kind: items.length ? "pick" : "detail", id: res.created.id });
    } else if (view.kind === "rename") {
      const id = view.id;
      update((cur) => model.renamePlaylist(cur, id, name));
      setView({ kind: "detail", id });
    }
  };

  const scrollBox = { flexGrow: 0, flexShrink: 1, maxHeight: Math.min(420, Math.max(180, height * 0.5)) };
  const barKey = (
    IconEl: Icon,
    text: string,
    label: string,
    on: () => void,
    opts?: { emphasis?: boolean; disabled?: boolean; flex?: number },
  ) => (
    <View style={{ flex: opts?.flex ?? 1 }}>
      <Key label={label} emphasis={opts?.emphasis} disabled={opts?.disabled} on={on} style={st.key}>
        <IconEl size={15} color={c.foreground} />
        <Txt role="label" weight="bold" numberOfLines={1} style={{ flexShrink: 1 }}>
          {text}
        </Txt>
      </Key>
    </View>
  );

  const activeSize = activeOffline ? formatBytes(activeOffline.bytes) : "";
  const activeTransferring = !!active && transfer?.playlistId === active.id;

  return (
    <View style={st.bar}>
      {barKey(IconPlay, t("Play All"), t("Play all songs"), () => launch(barItems, 0), {
        emphasis: barItems.length > 0,
        disabled: !barItems.length,
      })}
      {barKey(IconShuffle, t("Shuffle"), t("Shuffle all songs"), () => launch(model.shuffleItems(barItems), 0), {
        disabled: !barItems.length,
      })}
      {barKey(
        icons.Layers,
        !narrow && lists.length ? `${t("Playlists")} (${lists.length})` : t("Playlists"),
        t("Open playlists"),
        () => setView({ kind: "list" }),
        { flex: 1.2 },
      )}

      <Sheet open={view !== null} close={close}>
        {kind === "list" && (
          <View style={st.body}>
            <Head
              title={t("Playlists")}
              detail={
                mode
                  ? "Demo playlists stay separate from your paired library."
                  : "Private listening lists kept on this phone."
              }
              right={
                <>
                  <Button
                    compact
                    icon={icons.Plus}
                    label="New"
                    hint="New Playlist"
                    on={() => openName("create")}
                  />
                  <IconButton icon={IconX} label="Close playlists" glyph={20} on={close} />
                </>
              }
            />
            <ScrollView style={scrollBox} keyboardShouldPersistTaps="handled">
              {!lists.length ? (
                <EmptyState
                  title="No Playlists Yet"
                  detail="Group songs from your computer into private listening lists on this phone."
                >
                  <Button light icon={icons.Plus} label="Create Playlist" on={() => openName("create")} />
                </EmptyState>
              ) : (
                lists.map((p, i) => {
                  const info = model.resolvePlaylist(p, byId);
                  const queue = playableQueue(p.entries, liveMap, savedMap, playOpts);
                  const off = mode ? null : playlistOfflineSummary(p, liveMap, savedMap);
                  const isBusy = transfer?.playlistId === p.id;
                  return (
                    <View key={p.id} style={[s.row, st.row, i > 0 && st.sep]}>
                      <Pressable
                        accessibilityRole="button"
                        accessibilityLabel={`Open playlist ${p.name}`}
                        onPress={() => {
                          feel("pick");
                          setView({ kind: "detail", id: p.id });
                        }}
                        style={({ pressed }) => [s.row, s.fill, st.listTap, pressed && st.dim]}
                      >
                        <View style={st.badge}>
                          {isBusy ? (
                            <ActivityIndicator size="small" color={c.sky} />
                          ) : (
                            <icons.Layers size={19} color={c.foreground} />
                          )}
                        </View>
                        <RowText
                          title={p.name}
                          subColor={
                            isBusy
                              ? c.sky
                              : off && off.staleCount > 0 && online
                                ? c.warning
                                : off && off.savedCount > 0 && off.savedCount === p.entries.length
                                  ? c.emerald
                                  : c.muted
                          }
                          sub={playlistSub(
                            p,
                            queue.length,
                            info.missingCount,
                            items.length > 0,
                            online,
                            off,
                            transfer,
                          )}
                        />
                      </Pressable>
                      <IconButton
                        icon={IconPlay}
                        label={`Play ${p.name}`}
                        glyph={19}
                        disabled={!queue.length}
                        on={() => launch(queue, 0)}
                      />
                      <IconChevronRight size={16} color={c.muted} />
                    </View>
                  );
                })
              )}
            </ScrollView>
          </View>
        )}

        {kind === "detail" && active && resolved && (
          <View style={st.body}>
            <Head
              title={active.name}
              detail={playlistSub(
                active,
                activePlayable.length,
                resolved.missingCount,
                items.length > 0,
                online,
                activeOffline,
                transfer,
              )}
              back="Back to playlists"
              onBack={() => setView({ kind: "list" })}
              right={<IconButton icon={IconX} label="Close playlists" glyph={20} on={close} />}
            />
            <View style={[s.row, { gap: 8 }]}>
              <FlexBtn
                light={activePlayable.length > 0}
                icon={IconPlay}
                label="Play"
                hint={`Play ${active.name}`}
                disabled={!activePlayable.length}
                on={() => launch(activePlayable, 0)}
              />
              <FlexBtn
                icon={IconShuffle}
                label="Shuffle"
                hint={`Shuffle ${active.name}`}
                disabled={!activePlayable.length}
                on={() => launch(model.shuffleItems(activePlayable), 0)}
              />
            </View>
            <View style={[s.row, { gap: 4 }]}>
              <FlexBtn
                icon={icons.Plus}
                label="Add Songs"
                hint={`Add Songs to ${active.name}`}
                on={() => openPick(active.id)}
              />
              <IconButton
                icon={IconPencil}
                label={`Rename ${active.name}`}
                glyph={20}
                on={() => openName("rename", active)}
              />
              <IconButton
                icon={icons.Trash}
                label={`Delete ${active.name}`}
                glyph={20}
                color={c.onDanger}
                on={() => setView({ kind: "delete", id: active.id })}
              />
            </View>
            {activeOffline && active.entries.length > 0 && (
              <View style={[st.banner, st.offlineCard]}>
                {activeTransferring && transfer ? (
                  <View style={[s.row, { gap: 10 }]}>
                    <ActivityIndicator size="small" color={c.sky} />
                    <Txt role="caption" color={c.sky} style={s.fill}>
                      {transfer.kind === "remove"
                        ? "Removing offline downloads…"
                        : `Downloading ${Math.min(transfer.done + 1, transfer.total)} of ${transfer.total}…`}
                    </Txt>
                  </View>
                ) : (
                  <View style={[s.row, { flexWrap: "wrap", gap: 8 }]}>
                    <Txt
                      role="caption"
                      color={
                        activeOffline.staleCount > 0 && online
                          ? c.warning
                          : activeOffline.savedCount === active.entries.length && activeOffline.savedCount > 0
                            ? c.emerald
                            : c.muted
                      }
                      style={[s.fill, { minWidth: 120 }]}
                    >
                      {activeOffline.staleCount > 0 && online
                        ? `${
                            activeOffline.staleCount === 1
                              ? "1 saved copy is outdated"
                              : `${activeOffline.staleCount} saved copies are outdated`
                          }${activeSize ? " · " + activeSize : ""}`
                        : activeOffline.savedCount === active.entries.length && activeOffline.savedCount > 0
                          ? `Saved offline${activeSize ? " · " + activeSize : ""}`
                          : activeOffline.savedCount > 0
                            ? `${activeOffline.savedCount} of ${active.entries.length} offline${
                                activeSize ? " · " + activeSize : ""
                              }`
                            : online
                              ? "Keep songs on this phone"
                              : "Connect to computer to download"}
                    </Txt>
                    <View style={[s.row, { gap: 6, flexWrap: "wrap" }]}>
                      {online && activeOffline.toKeep.length > 0 && (
                        <Button
                          compact
                          icon={icons.Download}
                          label="Keep offline"
                          hint={`Keep ${active.name} offline`}
                          disabled={!!transfer}
                          on={() => keepSongs(activeOffline.toKeep, active.id)}
                        />
                      )}
                      {online && activeOffline.toUpdate.length > 0 && (
                        <Button
                          compact
                          icon={icons.Update}
                          label={
                            activeOffline.toUpdate.length === 1
                              ? "Update"
                              : `Update (${activeOffline.toUpdate.length})`
                          }
                          hint={`Update offline copies in ${active.name}`}
                          disabled={!!transfer}
                          on={() => keepSongs(activeOffline.toUpdate, active.id)}
                        />
                      )}
                      {activeOffline.savedIds.length > 0 && (
                        <IconButton
                          icon={icons.Trash}
                          glyph={18}
                          size={36}
                          color={c.muted}
                          label={`Remove offline downloads for ${active.name}`}
                          disabled={!!transfer}
                          on={() => removeSongs(activeOffline.savedIds, active.id)}
                        />
                      )}
                    </View>
                  </View>
                )}
              </View>
            )}
            {!!offlineError && !mode && <Notice message={offlineError} />}
            {online && resolved.missingCount > 0 && items.length > 0 && (
              <View style={[s.row, st.banner]}>
                <Txt role="caption" color={c.warning} style={s.fill}>
                  {resolved.missingCount === 1
                    ? "1 unavailable song will be skipped."
                    : `${resolved.missingCount} unavailable songs will be skipped.`}
                </Txt>
                <Button
                  compact
                  label="Remove"
                  hint="Remove unavailable songs"
                  on={() => update((cur) => model.pruneUnavailable(cur, active.id, items))}
                />
              </View>
            )}
            <ScrollView style={scrollBox} keyboardShouldPersistTaps="handled">
              {!resolved.rows.length ? (
                <EmptyState
                  title="This Playlist Is Empty"
                  detail="Add songs from your paired library to start listening."
                >
                  <Button
                    light
                    icon={icons.Plus}
                    label="Add Songs"
                    hint={`Add Songs to ${active.name}`}
                    on={() => openPick(active.id)}
                  />
                </EmptyState>
              ) : (
                resolved.rows.map(({ entry, item }, i) => {
                  const songName = item ? item.name : entry.name;
                  const startAt = playableAt.get(entry.id);
                  const canPlay = startAt !== undefined;
                  const status = offlineStatus(entry.id, liveMap, savedMap, matchLoudness);
                  const badge = downloadLabel(entry.id, status, online, transfer);
                  const sub = !item && online
                    ? items.length ? "Unavailable on computer" : "Waiting for library"
                    : [item && online && item.bpm + " BPM", badge.text].filter(Boolean).join(" · ");
                  const subColor = !item && online && items.length ? c.warning : badge.color;
                  return (
                    <View key={entry.id} style={[st.songRow, narrow && st.songNarrow, i > 0 && st.sep]}>
                      <Pressable
                        accessibilityRole="button"
                        accessibilityLabel={canPlay ? `Play from ${songName}` : `${songName}, ${sub}`}
                        accessibilityState={{ disabled: !canPlay }}
                        disabled={!canPlay}
                        onPress={() => {
                          feel();
                          if (canPlay) launch(activePlayable, startAt);
                        }}
                        style={({ pressed }) => [
                          s.row,
                          !narrow && s.fill,
                          st.songTap,
                          !canPlay && { opacity: 0.55 },
                          canPlay && pressed && st.dim,
                        ]}
                      >
                        <Txt role="caption" color={c.muted} style={[tabular, st.num]}>
                          {i + 1}
                        </Txt>
                        <RowText title={songName} dimmed={!canPlay} subColor={subColor} sub={sub} />
                      </Pressable>
                      <View style={st.controls}>
                        {resolved.rows.length > 1 && (
                          <>
                            <IconButton
                              icon={icons.ChevronUp}
                              glyph={19}
                              label={`Move ${songName} up`}
                              disabled={i === 0}
                              on={() => update((cur) => model.moveSong(cur, active.id, i, -1))}
                            />
                            <IconButton
                              icon={icons.ChevronDown}
                              glyph={19}
                              label={`Move ${songName} down`}
                              disabled={i === resolved.rows.length - 1}
                              on={() => update((cur) => model.moveSong(cur, active.id, i, 1))}
                            />
                          </>
                        )}
                        <IconButton
                          icon={icons.Trash}
                          glyph={19}
                          label={`Remove ${songName} from ${active.name}`}
                          on={() => update((cur) => model.removeSong(cur, active.id, entry.id))}
                        />
                      </View>
                    </View>
                  );
                })
              )}
            </ScrollView>
          </View>
        )}

        {kind === "pick" && active && included && (
          <View style={st.body}>
            <Head
              title="Add Songs"
              detail={`${active.name} · ${countLabel(active.entries.length)}`}
              back={`Back to ${active.name}`}
              onBack={() => setView({ kind: "detail", id: active.id })}
              right={
                <Button
                  compact
                  light
                  label="Done"
                  hint={`Done editing ${active.name}`}
                  on={() => setView({ kind: "detail", id: active.id })}
                />
              }
            />
            {items.length > 6 && (
              <View style={{ marginHorizontal: -16 }}>
                <Search value={filter} change={setFilter} label="Filter songs" />
              </View>
            )}
            <ScrollView style={scrollBox} keyboardShouldPersistTaps="handled">
              {!items.length ? (
                <EmptyState
                  title="No Songs Available"
                  detail="Save a song on your computer to add it to this playlist."
                />
              ) : !filtered.length ? (
                <EmptyState title="No Matching Songs" detail="Try another search term." />
              ) : (
                filtered.map((item, i) => {
                  const has = included.has(item.id);
                  const isOffline = !mode && savedMap.has(item.id);
                  return (
                    <Pressable
                      key={item.id}
                      accessibilityRole="checkbox"
                      accessibilityState={{ checked: has }}
                      accessibilityLabel={`${has ? "Remove" : "Add"} ${item.name}`}
                      onPress={() => {
                        feel("pick");
                        update((cur) => model.toggleSong(cur, active.id, item));
                      }}
                      style={({ pressed }) => [s.row, st.pickRow, i > 0 && st.sep, pressed && st.dim]}
                    >
                      <RowText
                        title={item.name}
                        sub={`${item.bpm} BPM${isOffline ? " · Offline" : ""}`}
                        subColor={isOffline ? c.emerald : c.muted}
                      />
                      <View style={[st.check, has && st.checked]}>
                        {has && <IconCheck size={16} color={c.onPrimary} />}
                      </View>
                    </Pressable>
                  );
                })
              )}
            </ScrollView>
          </View>
        )}

        {(kind === "create" || kind === "rename") && (
          <View style={{ gap: 12 }}>
            <Head
              title={kind === "create" ? "New Playlist" : "Rename Playlist"}
              back={kind === "create" ? "Back to playlists" : "Back to playlist"}
              onBack={() =>
                setView(kind === "rename" && active ? { kind: "detail", id: active.id } : { kind: "list" })
              }
            />
            <View>
              <TextInput
                accessibilityLabel="Playlist name"
                placeholder="Playlist name"
                placeholderTextColor={c.muted}
                value={name}
                onChangeText={setName}
                maxLength={100}
                autoFocus
                selectTextOnFocus
                returnKeyType="done"
                keyboardAppearance="dark"
                onSubmitEditing={submitName}
                style={st.nameInput}
              />
            </View>
            <Button
              light
              full
              label={kind === "create" ? "Create" : "Rename"}
              hint={kind === "create" ? "Create Playlist" : "Save playlist name"}
              disabled={!name.trim()}
              on={submitName}
            />
          </View>
        )}

        {kind === "delete" && active && (
          <View style={{ gap: 12 }}>
            <Txt role="title" weight="bold">
              Delete {active.name}?
            </Txt>
            <Txt color={c.muted}>
              This only removes the playlist on this phone. Your songs stay on your computer.
            </Txt>
            <View style={s.row}>
              <FlexBtn
                label="Cancel"
                hint="Keep playlist"
                on={() => setView({ kind: "detail", id: active.id })}
              />
              <FlexBtn
                danger
                label="Delete"
                hint={`Confirm delete ${active.name}`}
                on={() => {
                  update((cur) => model.deletePlaylist(cur, active.id));
                  setView({ kind: "list" });
                }}
              />
            </View>
          </View>
        )}
      </Sheet>
    </View>
  );
}

const st = StyleSheet.create({
  bar: { flexDirection: "row", paddingHorizontal: 16, paddingTop: 2, paddingBottom: 6, gap: 6 },
  key: { minHeight: 44, paddingHorizontal: 6, gap: 4 },
  body: { flexShrink: 1, gap: 10 },
  row: { gap: 8, paddingVertical: 8 },
  sep: { borderTopWidth: 1, borderColor: c.border },
  listTap: { minHeight: 48, gap: 12 },
  badge: {
    width: 40,
    height: 40,
    borderRadius: 12,
    alignItems: "center",
    justifyContent: "center",
    backgroundColor: c.subtle,
  },
  banner: {
    gap: 10,
    backgroundColor: c.card,
    borderRadius: 12,
    borderWidth: 1,
    borderColor: c.border,
    paddingHorizontal: 12,
    paddingVertical: 8,
  },
  offlineCard: {
    paddingVertical: 8,
  },
  songRow: { flexDirection: "row", alignItems: "center", gap: 6, paddingVertical: 6 },
  songNarrow: { flexDirection: "column", alignItems: "stretch", gap: 2 },
  songTap: { minHeight: 44, gap: 10 },
  num: { width: 22, textAlign: "right" },
  controls: { flexDirection: "row", alignItems: "center", justifyContent: "flex-end" },
  pickRow: { minHeight: 52, gap: 12, paddingVertical: 8 },
  check: {
    width: 26,
    height: 26,
    borderRadius: 13,
    alignItems: "center",
    justifyContent: "center",
    borderWidth: 1.5,
    borderColor: c.border,
  },
  checked: { backgroundColor: c.emerald, borderWidth: 0 },
  nameInput: {
    minHeight: 48,
    padding: 12,
    borderRadius: 12,
    color: c.foreground,
    backgroundColor: c.screen,
    fontSize: 17,
    fontFamily: font.medium,
  },
  dim: { opacity: 0.72 },
});
