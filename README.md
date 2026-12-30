<div align="center">

<img src="site/mark.svg" alt="" width="72">

# Vibe

**English** · [简体中文](README_ZH.md)

**The open-source agentic DAW. Not a music generator.**

A complete music studio for Windows, macOS and Linux, with an AI producer that edits the same notes, clips and effects you do. Native, offline-first and free for good.

[![Total downloads](https://img.shields.io/github/downloads/cristonj/VibeDAW/total?label=downloads)](https://github.com/cristonj/VibeDAW/releases)
[![Latest release](https://img.shields.io/github/v/release/cristonj/VibeDAW?label=release)](https://github.com/cristonj/VibeDAW/releases/latest)
[![Checks](https://img.shields.io/github/actions/workflow/status/cristonj/VibeDAW/checks.yml?branch=main&label=checks)](https://github.com/cristonj/VibeDAW/actions/workflows/checks.yml)
[![GitHub stars](https://img.shields.io/github/stars/cristonj/VibeDAW?style=flat&label=stars)](https://github.com/cristonj/VibeDAW/stargazers)
[![MIT license](https://img.shields.io/github/license/cristonj/VibeDAW)](LICENSE)

**[Download](https://vibedaw.org/)** · [User guide](docs/guide.md) · [Releases](https://github.com/cristonj/VibeDAW/releases) · [Contributing](CONTRIBUTING.md)

</div>

## Set Up Vibe with One Prompt

Copy this into a coding assistant that can install apps on your computer. For manual setup, follow the [installation guide](docs/guide.md#install).

```text
Install Vibe DAW on this computer. Detect my OS and CPU, check for an existing
installation, and use the matching desktop package from the latest stable
release at https://github.com/cristonj/VibeDAW/releases/latest. Verify its
SHA-256 against SHA256SUMS.txt from that same release before running it.
Stop if the package or checksum is missing, the hash differs, or the OS blocks
installation. Keep my projects, settings and security protections intact.
Launch Vibe if possible, report the version and install location, and show me
how to play the demo. Leave cloud sync, remote hosting and AI accounts off
unless I ask to set them up.
```

![Last Light in Vibe with audio and MIDI tracks, mixer channels and the Cue chat](site/studio.webp)

## How AI Works in Vibe

Vibe applies the idea behind AI coding tools to music production. A coding assistant edits source files you can read and change. Vibe’s optional AI assistant, Cue, edits the notes, clips, tracks and effects in your project.

You can describe a musical goal even if you don’t know the technique to achieve it. Ask Cue to make the vocal easier to hear, or specify exactly which frequencies to cut on the guitars. You can inspect the resulting EQ settings, adjust them yourself and hear the difference.

You decide how much to delegate. Cue can help arrange a whole song, edit a few selected bars or explain a mix without changing anything. The full studio works offline without AI.

This page describes the latest work on `main`. See the [release notes](https://github.com/cristonj/VibeDAW/releases/latest) for what’s in the current download.

## Highlights

### Cue Works Inside Your Song

- **Real edits, live.** Cue reads the whole arrangement, measures levels and frequency balance, and changes the actual notes, clips, automation and effects. Each edit lights up as it lands and plays on the next pass. You can keep editing at the same time. One undo takes back the whole reply.
- **Choose a model for each Cue thread.** Connect Codex, Antigravity, Claude Code, OpenCode, Grok Build, Muse Code and other [agent clients](docs/guide.md#more-agents-and-local-models), or use a local model through Ollama, LM Studio or vLLM. Models with audio input can listen to the mix. Others can use local measurements.
- **Steer it mid-reply.** Send a correction or queue what comes next. Codex takes live updates and Gemini resumes with your new prompt. Ask for several takes and compare them with your original.
- **Scripts for the fiddly parts.** Cue writes short scripts to accent every downbeat, match vocal levels or synthesize a sound from raw samples. They run in a closed engine with no files or network. A script that fails changes nothing.
- **Precise context.** Mention a track, sample or effect with `@`. Combine skills like `$groove` and `$mix`. Attach a reference recording, screenshot or lyric sheet, or [dictate on your own computer](docs/guide.md#working-with-cue).
- **Know what is left.** Check supported plan limits, compare usage across providers and estimate costs with your own model rates. [Update all](docs/guide.md#updates) keeps Vibe and supported clients current. [Plans and usage](docs/guide.md#plans-limits-and-usage)

### A Complete Studio Without AI

- **An engine that keeps up.** The audio engine is native Rust. Our [stress test](docs/development.md#performance-checks) plays 98,304 notes on 48 channels while making more than 900 edits in eight seconds, with no missing audio frames.
- **Compose.** Piano roll with [chord labels](docs/guide.md#notes-and-drums), step grid, a rack for every instrument, linked patterns, ghost notes, and bends and slides for each note. Save [note chains](docs/guide.md#notes-and-drums) that turn chords into rhythms, add harmonies and echoes, or follow a groove extracted from a recording. Mix odd meters, tempo ramps and key changes in one song.
- **Tab to complete music.** Write a couple of bars and press **Alt+P** to hear a continuation in your mix. Keep a word, a bar or the whole phrase with **Tab**. For a full arrangement, use **Bars → Build a song from this loop**, listen first and accept the sections together.
- **Record.** 24-bit takes with a metronome, count-in, punch, loop passes, ratings and comping. Forgot to press Record? **Shift+R** keeps your last MIDI keyboard performance.
- **Edit audio.** Warp markers, time-stretch, pitch and formant shifts, vocal tuning, noise repair, beat and key detection, transient slicing and stem separation, all on your computer. Turn an instrument or drum recording into editable notes and keep the source audio.
- **Mix and export.** VST® 3 instruments and effects, buses, eight sends per track, sidechain ducking, EQ, compression, gate, limiter, LUFS and true peak. Automate anything by drawing it or performing it on a hardware knob. Check your mix in mono, then export in stereo at a loudness you choose.
- **Select anything together.** Hold **Ctrl** to pick clips, tracks, notes, automation points or lyrics, then change them in one move. Right-click for a menu on everything.

### From Performance to Page

- **Recordings become sheet music.** Vibe listens to an instrument or a drum kit on your computer and writes down what it is sure of.
- **Notation for players.** Guitar and bass get real tab with optional chord diagrams. Other instruments get fingerings, valves or slide positions. Transpose each part, then print it, save a PDF or export MusicXML.
- **Lyrics that sing.** Turn an English vocal into timed lines without uploading it. Tap along to time each word, perform with a full-screen teleprompter and exchange timed lyrics as LRC or SRT.

### Version Control for Songs

- **Nothing is lost.** Branch an idea, hear two mixes at the same beat and merge at the level of notes and tracks. Undo a bass edit and keep the drums you changed later.
- **An open format.** History is stored in [Music Version Control (MVC)](https://github.com/cristonj/mvc), a separate open standard with its own specification, Rust library and command line. You can also [back up songs in Git or review them on GitHub](docs/guide.md#git-and-github).

### Your Songs Go Where You Go

- **Bring a session across.** Open a copy of an Ableton Live, REAPER, LMMS or DAWproject arrangement. See [what transfers](docs/guide.md#formats-and-limits).
- **Export everything.** WAV up to 96 kHz and 32-bit float, aligned stems, DAWproject and expressive MIDI. With FFmpeg installed, also FLAC, AIFF, MP3, AAC, Opus and Vorbis.
- **Edit on another computer.** [Vibe Connect](docs/guide.md#vibe-connect) opens every project on your main computer from another one, or from your phone, after pairing once with a private code. It is experimental and needs no account.
- **Listen while you work.** Build [playlists of saved songs](docs/guide.md#listen-to-saved-songs), match their loudness and skip between them with your media keys. In the editor, those keys jump 15 seconds.
- **Control Vibe from a browser.** Choose **Open Browser Remote** on the website, pair with your desktop using a one-time code and add the remote to your Android home screen. [Pairing, permissions and offline listening](docs/browser-remote.md)
- **Take your songs with you.** The [iPhone companion](docs/guide.md#vibe-on-your-phone), now in testing, plays mixes from your computer. Keep playlists offline, skip tracks from the Lock Screen and add a timestamped note to a Cue draft while listening.

<table>
<tr>
<td width="50%"><img src="site/threads.webp" alt="Cue threads grouped by project"></td>
<td width="50%"><img src="site/score.webp" alt="Last Light in sheet music view with guitar tab, track selection and MusicXML export"></td>
</tr>
<tr>
<td><img src="site/usage.webp" alt="Messages, tokens and working time for three AI plans over 30 days"></td>
<td><img src="site/history.webp" alt="Song history with a harmony on its own branch merged into Main"></td>
</tr>
</table>

<table>
<tr>
<td width="50%">
<img src="site/mixer.webp" alt="Mixer with effect dials, faders and meters">
<img src="site/rack.webp" alt="Rack with the steps of every instrument for one bar">
</td>
<td width="50%">
<img src="site/automation.webp" alt="A low-pass filter sweep">
<img src="site/lyrics.webp" alt="Word timing for the first line of a verse">
</td>
</tr>
</table>

## Get Started

1. **[Download Vibe](docs/guide.md#install)** for Windows, macOS or Linux.
2. Press **Space** to play the *Afterglow* demo, then **File → New project** to start your own.
3. Optionally [connect Cue](docs/guide.md#cue-setup) to your preferred agent or local model.

Take apart a finished song: compare the [two-track sketch](examples/last-light/sketch.mp3) with the [full mix of *Last Light*](examples/last-light/last-light.mp3), then [open the editable project](examples/last-light/last-light.vibe).

## Documentation

| | |
| --- | --- |
| [User guide](docs/guide.md) | Install, editing, mixing, recording, Cue, privacy and sync |
| [Development](docs/development.md) | Building, testing, packaging and the codebase |
| [Languages](docs/localization.md) | Device language, Spanish and Simplified Chinese coverage, and translation workflow |
| [Autocomplete](docs/autocomplete.md) | How music autocomplete works |
| [Versions](docs/versions.md) | Version control for songs: checkpoints, versions and musical merging |
| [Samples](docs/samples.md) | The CC0 sample library and its sources |
| [Editing workflow audit](docs/fl-parity.md) | What Vibe has, and what is next |

## Privacy

Vibe works offline. Cue is optional; when you use it, Vibe sends the prompt, the song's structure and recent conversation to your provider through its official client. Models that accept audio can also listen to the mix; turn that off in Settings. Threads stay on your computer. Cloud sync is opt-in. Details are in the [privacy section of the guide](docs/guide.md#privacy-and-provider-terms).

## Contributing

Bug reports, ideas and pull requests are welcome. Start with [CONTRIBUTING.md](CONTRIBUTING.md) and the [development guide](docs/development.md).

```sh
cargo run --release --locked
```

## License

Vibe is [MIT licensed](LICENSE). The bundled [Inter typefaces](https://github.com/rsms/inter) use the [SIL Open Font License](src/skin/inter/LICENSE.txt). Built with [egui](https://github.com/emilk/egui). Icons from [Shared Icons](https://github.com/cristonj/shared-icons). Every other dependency and its license is listed in [third-party.txt](legal/third-party.txt).

<img src="site/vst-compatible.svg" alt="VST Compatible" width="96" />

VST is a registered trademark of Steinberg Media Technologies GmbH. Vibe is an independent project. OpenAI, Google, Anthropic and Steinberg do not make, sponsor or endorse it.
