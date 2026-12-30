// The Expo bundle loads this module only when a paired operation needs it.
let bridge;
window.openVibeClient = () => {
  bridge ??= import("./bridge.js").then(async (module) => {
    await module.default();
    return module;
  }).catch((error) => {
    bridge = undefined;
    throw error;
  });
  return bridge;
};
if ("serviceWorker" in navigator) {
  navigator.serviceWorker.register("/remote/sw.js", { scope: "/remote/" })
    .catch(() => console.warn("Offline startup unavailable in this browser."));
}
