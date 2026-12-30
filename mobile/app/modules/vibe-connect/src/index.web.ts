// Metro picks this adapter only in the browser. The native module remains
// responsible for file protection, background playback and networking on iOS.
import { createRemote, type Bridge } from "./remote";
import { browserStorage } from "./storage";

declare global {
  interface Window { openVibeClient?: () => Promise<Bridge> }
}
const remote = createRemote(browserStorage(), async () => {
  if (!window.isSecureContext || !window.openVibeClient)
    throw new Error("Open the Vibe remote over HTTPS to pair a device.");
  return window.openVibeClient();
});
export const available = true;
export const { call, status, pair, unlink } = remote;

// A second tab can revoke this tab's identity while it has a song open.
if (typeof BroadcastChannel !== "undefined") {
  const changes = new BroadcastChannel("vibe-remote");
  changes.onmessage = () => window.location.reload();
  remote.onChange(() => changes.postMessage("device"));
}
