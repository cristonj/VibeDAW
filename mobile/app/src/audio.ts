import { Platform } from "react-native";
import { setAudioModeAsync } from "expo-audio";
import { sharedMode } from "./takeNotes";

export const audioMode = sharedMode(setAudioModeAsync);
export function audioSource(path: string | number) {
  return Platform.OS !== "web" &&
    typeof path === "string" &&
    path.startsWith("/")
    ? "file://" + path
    : path;
}
