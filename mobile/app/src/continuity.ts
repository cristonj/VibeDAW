/** Transport controls and edit permissions are independent. Only the matching
 * local revision can start without a successful host check. */
export function canStartMix(playable: boolean, verified: boolean, ready: boolean) {
  return playable && (verified || ready);
}

export const deviceUnlinked = (message: string) => /device unlinked|pair again/i.test(message);

/** Both recorders share this gate. Check it again when a pending read resolves.
 * A take that spans multiple foreground events only needs one refresh. */
export function recordingGate() {
  let busy = false;
  let pending = false;
  return {
    set(value: boolean) {
      busy = value;
      if (!busy && pending) {
        pending = false;
        return true;
      }
      return false;
    },
    defer() {
      if (busy) pending = true;
      return busy;
    },
  };
}

/** A late reconnect must not restart polling after the user has left. */
export function reconnect(resume: () => Promise<void>, refresh: () => void) {
  let latest = 0;
  return {
    cancel() { latest++; },
    async run() {
      const ticket = ++latest;
      await resume();
      if (ticket === latest) refresh();
    },
  };
}
