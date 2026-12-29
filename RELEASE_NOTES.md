## What’s new in Vibe 0.14.0

**Make a playlist of your own songs.** Choose **File → Listen to playlists…** to queue saved projects without closing the one you’re working on. Match loudness across songs, shuffle a copy and use the system media controls to pause, seek or skip. In the editor, Next and Previous move 15 seconds. Right-click the speaker to check a mix in mono without changing its export.

**Keep a part you just played.** Press **Shift+R** after playing a MIDI keyboard to catch a phrase you forgot to record. For an audio recording, right-click the clip and choose **Turn into notes** to get editable MIDI alongside the muted original.

**Try a whole song from a loop.** Select bars or set a loop, then choose **Bars → Build a song from this loop**. Listen with **Alt+P**, accept with **Tab** or dismiss with **Esc**. Section edits now carry tempo ramps and automation with the music.

**Move lyrics between a recording and a video.** Open **Notes & lyrics → …** beside **+ Lyric**. Import timed LRC or SRT files, paste a verse at the playhead or export LRC, SRT or plain text. Enhanced LRC keeps syllable timing. SRT supports overlapping and multiline cues.

**Hear the edit you made.** Stem separation keeps clip trims and produces audible parts even when you split a muted clip again. Hover over the EQ graph to read frequency and gain. The EQ display and piano roll do less work as you edit.

**Take your mixes offline on iPhone.** The companion app is in testing. Pair it with your computer to stream mixes or download songs and playlists for offline listening. Play all follows your search and sorting. Skip tracks from the Lock Screen, save a timestamped note to a Cue draft or open the song where you’re listening. In desktop Recent, **Keep in Connect** keeps a project available to your phone after it leaves the recent list.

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
