---
name: vibe-dev
description: "Develop and verify Vibe DAW in a T3 worktree, including its Rust desktop editor, Cue, audio engine, phone companion and portal. Use for changes in the Vibe repository."
---

# Vibe development

Start with the relevant row of the [repository map](../../../docs/development.md#repository-map). Commands below run from the checkout root.

## Keep the edit loop small

- In a linked checkout, use `python scripts/dev.py test -- editor::roll studio::interaction::grid` with the filters that match the change. After `--`, libtest accepts several alternatives in one process. Check the number that ran. Use `-- --list` to find names. The helper also accepts `check`, `build`, `run` and `clippy`. It locks dependencies and shares build intermediates across worktrees of this clone. Plain Cargo uses the local target. Keep one profile and one build owner when several agents edit together.
- Use `python scripts/dev.py clippy --all-targets -- -D warnings` and `cargo fmt --check` for Rust. Run the normal suite once after integrating desktop changes. For CPU-heavy audio work use `--profile quick`. Run timing probes alone on an idle machine.
- Normal tests use fake providers. Select an ignored test by its full name. Live provider tasks can send prompts and spend plan credits, and real plug-in tests load native code. Check the [diagnostic instructions](../../../docs/development.md#build-and-verify) and the user's authorization first.

## Check the behavior at its boundary

| Change | Where to start and what to check |
| --- | --- |
| Controls, selection, scrolling | Use `studio::testkit` for headless input and ink bounds. Exercise the action on the small window and at fractional scaling. Inspect a demo capture with a scratch profile. Keep egui calls outside locked input, data and memory closures. When controls change, run the `every_place_opens_and_the_list_of_controls_is_current` test with `VIBE_WRITE_CONTROLS=1` for that command only. Review the diff in `src/producer/controls.txt`, then rerun it normally alongside `narrow_window_preserves_project_tempo` for File menu changes. |
| Editing or Cue | Prefer shared operations in `src/edit`. Work on a draft and validate before committing. Check the editor and Cue entry points, undo and conflicting edits. The model's edit vocabulary lives in `src/producer/cue.md`. |
| Audio | Keep allocations, blocking and I/O off the callback. Compare `performance::sound_fingerprints` on the same machine and profile for transparent changes. Use the [performance checks](../../../docs/development.md#performance-checks) to distinguish CPU work from dropouts. |
| Saved project or history | Check [format gates](../../../docs/vibe-format.md), old project round trips, interrupted saves and `versions::laws`. Keep fixtures and training data separate from disposable build outputs. |
| Phone or Connect | Follow the request through `mobile/app/src`, `mobile/core`, `shared/connect.rs` and `src/studio/link`. For a pure model change, run `node --experimental-strip-types --test mobile/app/tests/lyrics.mjs` with the matching test file. This works before installing dependencies. With the lockfile installed, `npm --prefix mobile/app run verify` covers app tests, types and store copy. For protocol changes, run host and phone core tests. Keep the editor’s exact-length loop preview separate from the listening mix with tails, loudness variants and explicitly saved downloads. Test a cold offline launch, locked playback and unlink for changes to that cache. See [iOS checks](../../../docs/ios-release.md#check-it-on-windows). |
| Portal or account | Use the root npm lockfile. Check `npm run test:sync`, the Python portal tests and the allowlisted output of `scripts/portal.py`. |

## Release work

Use the [release checklist](../../../docs/development.md#release) for a release candidate. Capture from the exact executable being reviewed. Leave the public links pointed at the published version until its successor is available. Preparing a candidate does not authorize tagging, publishing or submitting a store build.
