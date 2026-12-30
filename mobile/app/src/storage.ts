import { Platform, Settings } from "react-native";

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
