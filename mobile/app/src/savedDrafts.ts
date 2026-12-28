import { Platform, Settings } from "react-native";
import { draftKey, readDrafts, withDraft, type Drafts } from "./drafts";

const KEY = "vibeDrafts";
let all: Drafts =
  Platform.OS === "ios" ? readDrafts(Settings.get(KEY)) : {};
let timer: ReturnType<typeof setTimeout> | undefined;
function keep() {
  clearTimeout(timer);
  timer = undefined;
  if (Platform.OS === "ios") Settings.set({ [KEY]: all });
}
export const read = (song: string, thread: string | null) =>
  all[draftKey(song, thread)] ?? "";
export function write(song: string, thread: string | null, text: string) {
  const normalized = text.trim() ? text : "";
  if (read(song, thread) === normalized) return;
  all = withDraft(all, draftKey(song, thread), normalized);
  if (!normalized) return keep();
  clearTimeout(timer);
  timer = setTimeout(keep, 400);
}
/** Persist any pending debounced draft immediately (e.g. when leaving or backgrounding). */
export function flush() {
  if (timer !== undefined) keep();
}
/** Drafts belong to the computer this phone was linked to. */
export function forget() {
  all = {};
  keep();
}
