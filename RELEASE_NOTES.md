## What’s new in Vibe 0.14.0

**Control playback away from the studio window.** Start a song and use your system’s media controls to play, pause or seek. Next and Previous jump 15 seconds within the song. Stop playback to release the controls.

**Move lyrics between a recording and a video.** Open **Notes & lyrics → …** beside **+ Lyric**. Import timed LRC or SRT files, paste a verse at the playhead or export LRC, SRT or plain text. Enhanced LRC keeps syllable timing. SRT supports overlapping and multiline cues.

**Hear the edit you made.** Stem separation keeps clip trims and produces audible parts even when you split a muted clip again. Hover over the EQ graph to read frequency and gain. The EQ display and piano roll do less work as you edit.

**Listen to your own mixes on iPhone.** The companion app is in testing. Pair it with your computer to make private playlists, shuffle, repeat and skip songs from the Lock Screen. Your computer renders the mixes and needs to stay online. The phone loads the first mix and prepares upcoming songs as you listen.

On Vibe 0.13 or later, choose **Settings → Updates & about → Check now**, save your work and restart after downloading the update.

### Which file to download

| System | File |
| --- | --- |
| Windows | `Vibe-Windows-x64.msi` installs Vibe. `Vibe-Windows-x64.exe` runs without installing. |
| macOS 12 or later, Apple silicon or Intel | `Vibe-macOS-universal.dmg` |
| Ubuntu, Debian and their relatives | `Vibe-Linux-x64.deb` or `Vibe-Linux-arm64.deb` |
| Other Linux | `Vibe-Linux-x64.tar.gz` or `Vibe-Linux-arm64.tar.gz` |

Windows packages are unsigned. The universal Mac image lacks Apple notarization. Compare your download with `SHA256SUMS.txt` before installing. Linux needs glibc 2.35 or newer.

**Upgrading from 0.12.1 or earlier?** Save your work, quit Vibe and install the package for your platform from the assets below. The updater in those versions rejects the download, because the repository was renamed.

[Installation and platform notes](https://github.com/cristonj/VibeDAW/blob/v0.14.0/docs/guide.md#install) · [Project compatibility](https://github.com/cristonj/VibeDAW/blob/v0.14.0/docs/vibe-format.md) · [Full changes](https://github.com/cristonj/VibeDAW/compare/v0.13.1...v0.14.0)
