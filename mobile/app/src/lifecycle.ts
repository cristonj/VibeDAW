import { AppState, Platform } from "react-native";
import { reconnect } from "./continuity";
import { resume } from "./connect";

/** Subscribe only while the screen is focused. Browser connectivity and
 * visibility often change together, so combine them into one refresh. */
export function onReturn(refresh: () => void, suspend?: () => void) {
  const job = reconnect(resume, refresh);
  const cancel = () => {
    clearTimeout(timer);
    job.cancel();
    suspend?.();
  };
  let timer: ReturnType<typeof setTimeout>;
  const schedule = () => {
    cancel();
    timer = setTimeout(() => {
      if (AppState.currentState !== "background") void job.run();
    }, 200);
  };
  const sub = AppState.addEventListener("change", (state) => {
    if (state === "active") schedule();
    else cancel();
  });
  if (Platform.OS === "web") window.addEventListener("online", schedule);
  return () => {
    job.cancel();
    clearTimeout(timer);
    sub.remove();
    if (Platform.OS === "web") window.removeEventListener("online", schedule);
  };
}
