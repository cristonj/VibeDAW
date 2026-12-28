## What’s new in Vibe 0.13.1

**See the chord as you play.** The Chords row follows the active clip in the piano roll. It names power chords and inversions, groups repeated strums and follows notes that keep ringing. Hover over a narrow segment to see its full name. Articulation names such as Staccato and Pizzicato now stay on one line.

**Choose a model for each Cue thread.** Open **Settings → Providers → Add provider** to search for an agent or local server.

- Connect OpenCode 2, Grok Build, Muse Code, GitHub Copilot, Mistral Vibe, Kimi Code, Qwen Code, Kiro CLI, Factory Droid, JetBrains Junie, Goose or Pi through pi-acp. You can also configure up to eight trusted ACP clients.
- Run models on your computer with Ollama, LM Studio or vLLM. Text-only mode works with models that lack tool calling.
- Keep favorite models close at hand. Cue checks that your selected destination is still available before sending. The new connections use song details and audio measurements without attaching a mix.

**Track usage by provider, model and day.** Select a metric or a provider in **Settings → Usage** to explore tokens, cache hits, messages and time spent. Enter your own model rates to estimate costs in USD. The view shows how much of the reported usage has rates and keeps account-wide Codex totals separate.

**Update Vibe and Cue together.** Choose **Update all** in Providers or Updates & about. Vibe updates supported clients, lists busy or separately managed installations and verifies the app download. Choose **Restart to update** when you’re ready.

If you’re using 0.13.0, open **Settings → Updates & about → Check now**, download 0.13.1 and restart. You’ll see **Update all** in the new version.

### Which file to download

| System | File |
| --- | --- |
| Windows | `Vibe-Windows-x64.msi` installs Vibe. `Vibe-Windows-x64.exe` runs without installing. |
| macOS 12 or later, Apple silicon or Intel | `Vibe-macOS-universal.dmg` |
| Ubuntu, Debian and their relatives | `Vibe-Linux-x64.deb` or `Vibe-Linux-arm64.deb` |
| Other Linux | `Vibe-Linux-x64.tar.gz` or `Vibe-Linux-arm64.tar.gz` |

Windows packages are unsigned. The universal Mac image lacks Apple notarization. Compare your download with `SHA256SUMS.txt` before installing. Linux needs glibc 2.35 or newer.

**Upgrading from 0.12.1 or earlier?** Save your work, quit Vibe and install the package for your platform from the assets below. The updater in those versions rejects the download, because the repository was renamed.

[Installation and platform notes](https://github.com/cristonj/VibeDAW/blob/v0.13.1/docs/guide.md#install) · [Project compatibility](https://github.com/cristonj/VibeDAW/blob/v0.13.1/docs/vibe-format.md) · [Full changes](https://github.com/cristonj/VibeDAW/compare/v0.13.0...v0.13.1)
