import { AppState, Platform } from "react-native";
import { resume } from "./connect";

/** Subscribe only while the screen is focused. Browser connectivity and
 * visibility often change together, so combine them into one refresh. */
export function onReturn(refresh: () => void) {
  let live = true;
  let timer: ReturnType<typeof setTimeout>;
  const schedule = () => {
    clearTimeout(timer);
    timer = setTimeout(async () => {
      if (AppState.currentState === "background") return;
      await resume();
      if (live) refresh();
    }, 200);
  };
  const sub = AppState.addEventListener("change", (state) => {
    if (state === "active") schedule();
  });
  if (Platform.OS === "web") window.addEventListener("online", schedule);
  return () => {
    live = false;
    clearTimeout(timer);
    sub.remove();
    if (Platform.OS === "web") window.removeEventListener("online", schedule);
  };
}
