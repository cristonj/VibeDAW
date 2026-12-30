import React, { useState } from "react";
import { ActivityIndicator, View } from "react-native";
import { call, demo } from "./connect";
import type { Downloads } from "./useDownloads";
import { icons, IconCopy, IconPencil, IconPlay } from "./icons";
import { NameSheet } from "./NameSheet";
import { formatBytes, type OfflineState } from "./offlineLibrary";
import { copyName, type Item } from "./state";
import {
  Button,
  IconButton,
  Menu,
  Notice,
  Sheet,
  Txt,
  explain,
  s,
  type Action,
} from "./ui";
import { c } from "./theme";

/** Offline download management plus rename, duplicate and delete for one song. */
export function SongMenu({
  item,
  names,
  reload,
  canManage = true,
  online = true,
  offline,
  busyOffline,
  downloads,
  onPlaySaved,
}: {
  item: Item;
  names: string[];
  reload: () => Promise<void>;
  canManage?: boolean;
  online?: boolean;
  offline?: OfflineState;
  busyOffline: boolean;
  downloads: Downloads;
  onPlaySaved: (song: Item) => void;
}) {
  const { matchLoudness, transfer, keepSongs, removeSongs } = downloads;
  const [mode, set] = useState<"rename" | "copy" | "delete">(),
    [busy, wait] = useState(false),
    [error, fail] = useState("");
  const close = () => {
    set(undefined);
    fail("");
  };
  const live = offline?.live ?? item;
  const { id, revision } = live;

  async function remove() {
    wait(true);
    fail("");
    try {
      await call({ type: "song.delete", id, revision });
      close();
      void reload();
    } catch (e) {
      fail(explain(e));
    } finally {
      wait(false);
    }
  }

  if (busyOffline) {
    return (
      <View
        accessible
        accessibilityLabel={`Updating offline copy of ${item.name}`}
        style={{
          width: 44,
          height: 44,
          alignItems: "center",
          justifyContent: "center",
        }}
      >
        <ActivityIndicator size="small" color={c.sky} />
      </View>
    );
  }

  const actions: Action[] = [];
  if (!demo && offline) {
    const { stale, saved, modeDiffers } = offline;
    if (
      online &&
      offline.live &&
      !transfer &&
      (!saved || stale || modeDiffers)
    ) {
      const title = !saved
        ? "Keep offline"
        : stale
          ? "Update offline copy"
          : matchLoudness
            ? "Redownload matched"
            : "Redownload original";
      actions.push({
        id: "offline-keep",
        title,
        detail: matchLoudness
          ? "Save with Match Loudness"
          : "Save at the original level",
        icon: stale ? icons.Update : icons.Download,
        on: () => void keepSongs([live], null),
      });
    }
    if (saved && online && stale) {
      actions.push({
        id: "play-saved",
        title: "Play Saved Copy",
        detail: formatBytes(saved.bytes),
        icon: IconPlay,
        on: () => onPlaySaved(saved),
      });
    }
    if (saved && !transfer) {
      actions.push({
        id: "offline-remove",
        title: "Remove Download",
        detail: formatBytes(saved.bytes),
        icon: icons.Trash,
        on: () => removeSongs([id], null),
      });
    }
  }

  const editable = canManage && online && (!offline || !!offline.live);
  if (editable) {
    actions.push(
      {
        id: "rename",
        title: "Rename",
        icon: IconPencil,
        on: () => set("rename"),
      },
      {
        id: "copy",
        title: "Duplicate",
        icon: IconCopy,
        on: () => set("copy"),
      },
      {
        id: "delete",
        title: "Delete",
        icon: icons.Trash,
        danger: true,
        on: () => set("delete"),
      },
    );
  }

  if (!actions.length) return null;

  return (
    <>
      <Menu actions={actions}>
        {(open) => (
          <IconButton
            icon={icons.Ellipsis}
            label={"Options for " + item.name}
            color={c.muted}
            on={open}
          />
        )}
      </Menu>
      {mode === "rename" && (
        <NameSheet
          title="Rename Song"
          label="Song name"
          value={live.name}
          action="Rename"
          close={close}
          save={async (name) => {
            if (name !== live.name)
              await call({
                type: "song.edit",
                id,
                revision,
                edit: { kind: "rename", name },
              });
            void reload();
          }}
        />
      )}
      {mode === "copy" && (
        <NameSheet
          title="Duplicate Song"
          label="Name of the copy"
          value={copyName(live.name, names)}
          action="Duplicate"
          close={close}
          save={async (name) => {
            await call({ type: "song.copy", id, name });
            void reload();
          }}
        />
      )}
      <Sheet open={mode === "delete"} locked={busy} close={close}>
        <View style={{ gap: 12 }}>
          <Txt role="title" weight="bold">
            Delete {live.name}?
          </Txt>
          <Txt color={c.muted}>
            The computer moves this project to Deleted songs.
            {offline?.saved ? " Your offline mix stays on this phone." : ""}
          </Txt>
          {!!error && <Notice message={error} />}
          <View style={s.row}>
            <View style={s.fill}>
              <Button full label="Cancel" disabled={busy} on={close} />
            </View>
            <View style={s.fill}>
              <Button
                full
                danger
                label="Delete"
                loading={busy}
                disabled={busy}
                on={() => void remove()}
              />
            </View>
          </View>
        </View>
      </Sheet>
    </>
  );
}
