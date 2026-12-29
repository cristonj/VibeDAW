import type { AudioPlayer } from "expo-audio";

type Player = Pick<AudioPlayer, "playing" | "paused" | "currentTime">;

/** Only a player that has taken over can report a user pause. A fresh
 * replacement sits paused at zero while it loads and seeks. */
export class MixTransport {
  time = 0;
  playing = false;
  private live?: { player: Player; start: number };

  follow(player: Player, start = 0) {
    this.live = { player, start };
  }

  release() {
    this.live = undefined;
  }

  /** Read native controls immediately before taking their player away.
   * A snippet can keep playing while the full file is being replaced. */
  capture(player: Player) {
    if (this.live?.player !== player) return;
    this.time = this.live.start + player.currentTime;
    this.playing = player.playing || !player.paused;
    this.release();
  }
}
