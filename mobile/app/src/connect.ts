import { Platform, Settings } from "react-native";
import { storage } from "./storage";
import * as native from "../modules/vibe-connect/src";
import { demoCall, type RequestData } from "./demo";
const forced = !native.available || process.env.EXPO_PUBLIC_VIBE_DEMO === "1";
export let demo =
  forced || Boolean(Platform.OS === "ios" && Settings.get("vibeDemo"));
let paired = true;
let capabilities: string[] = [];
let host: string | null = null;
let discovered = false;
export function advertised(values?: string[]) {
  capabilities = values ?? [];
  discovered = true;
  if (!demo && host)
    storage("vibeCapabilities", JSON.stringify({ host, capabilities }));
}
export async function discover() {
  if (demo || discovered) return;
  const before = host;
  const reply = await native.call<{ capabilities?: string[] }>({ type: "list" });
  if (host === before && !demo) advertised(reply.capabilities);
}
export async function resume() {
  if (demo) return;
  discovered = false;
  await native.call({ type: "core.resume" }).catch(() => {});
}
function clearSession() {
  host = null;
  discovered = false;
  capabilities = [];
  recent.clear();
}
export function supports(
  feature:
    | "voice"
    | "lyrics"
    | "chords"
    | "inserts"
    | "usage"
    | "rack"
    | "reading"
    | "takes"
    | "undo"
    | "songs"
    | "queue"
    | "master"
    | "together"
    | "matchLoudness",
) {
  return demo
    ? feature !== "voice" && feature !== "reading"
    : capabilities.includes(feature + ".1");
}
import type { Item, Song } from "./state";
import { forget } from "./savedDrafts";

export type CallRequest = Omit<RequestData, "id"> & {
  id?: string;
  item?: Item;
  listening?: boolean;
  offline?: boolean;
  matchLoudness?: boolean;
  accept?: string[];
};

const recent = new Map<string, Song>();
export function remember(song: Song) {
  recent.delete(song.id);
  recent.set(song.id, song);
  if (recent.size > 4) recent.delete(recent.keys().next().value!);
}
export const cachedSong = (id: string) => recent.get(id);
export async function diskSong(id: string) {
  if (demo) return;
  return (await native.call<{ song?: Song }>({ type: "core.cachedSong", id }))
    .song;
}
export function setDemo(on: boolean) {
  if (Platform.OS === "ios") Settings.set({ vibeDemo: on });
  clearSession();
  demo = forced || on;
  paired = on;
}
export async function status() {
  if (demo) return { paired };
  const result = await native.status();
  host = result.host;
  try {
    const saved = JSON.parse(storage("vibeCapabilities") ?? "null");
    if (host && saved?.host === host && Array.isArray(saved.capabilities))
      capabilities = saved.capabilities;
  } catch {}
  return result;
}
export const pair = async (code: string) => {
  clearSession();
  if (forced) setDemo(true);
  else {
    await native.pair(code.trim());
    await status();
  }
};
export const unlink = async () => {
  if (demo) setDemo(false);
  else {
    await native.unlink();
    storage("vibeCapabilities", "");
  }
  clearSession();
  forget();
};
const wantsAudio = (type: string) =>
  type === "preview" || type === "snippet" || type === "core.keep";

export const call = <T>(request: CallRequest) => {
  if (demo) {
    if (request.type === "core.downloads")
      return Promise.resolve({ items: [] } as T);
    if (request.type === "core.keep" || request.type === "core.remove")
      return Promise.reject(
        new Error("Offline downloads are unavailable in demo mode."),
      );
    return demoCall<T>({ ...request, id: request.id ?? "" });
  }
  return native.call<T>(
    wantsAudio(request.type)
      ? { ...request, accept: ["flac", "wav"] }
      : request,
  );
};
