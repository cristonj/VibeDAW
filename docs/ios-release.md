# iPhone app release

The app is in `mobile/app`. Its Rust networking library is in `mobile/core`. Releases are manual, and there are no over-the-air updates: every change needs a new build.

| | |
| --- | --- |
| Bundle ID | `org.vibedaw.app` |
| App Store ID | `6825012825` |
| Apple team | `FRW37USW79` |
| EAS project | `2bed4eb6-60cb-45e2-a29f-466d8f72564f`, owner `crisj` |

## Check it on Windows

[Orchard](../mobile/core/README.md) builds and runs the app without a Mac.

```powershell
cargo test --locked --manifest-path mobile/core/Cargo.toml
.\mobile\core\build-ios.ps1
npm.cmd --prefix mobile/app ci --ignore-scripts --no-audit --no-fund
npm.cmd --prefix mobile/app run verify
orchard build --project mobile/app --build-profile production --plan-only --sign adhoc
```

`--plan-only` prints the plan without building. To build an ad hoc signed test archive, replace it with `--execute --out <folder>`. Run `orchard sim --help` for simulator options. Before release, also test pairing, the camera, audio and local network access on a real iPhone.

If an Orchard build stops in React Native SVG or Screens, check the CocoaPods header mappings and the React Native minor-version define in the generated xcconfigs. Windows builds with hardlinked pod headers can include the same header under two paths. A link failure for `-lvibe_connect_core` after a successful Rust build can also mean the linker missed the pod’s library search path. Check that it receives `-L` with the absolute path of `mobile/app/modules/vibe-connect/ios/lib`. Keep local toolchain workarounds out of source dependencies.

After changing the Rust core, check the link step before testing a cached build. A new signature and JavaScript bundle can accompany an old executable. In the current Orchard layout, set `$out` to the build output folder and run these checks.

```powershell
$core = Get-Item -LiteralPath mobile/app/modules/vibe-connect/ios/lib/libvibe_connect_core.a
$linked = Get-Item -LiteralPath "$out/work/0/Vibe/Vibe" -ErrorAction Stop
if ($linked.LastWriteTimeUtc -lt $core.LastWriteTimeUtc) { throw "Rebuild with a fresh output folder" }
orchard validate signed-ipa "$out/Vibe.ipa" --ad-hoc
```

If the link is stale, use a fresh output folder and `--no-cache` for the build. Verify that **Keep offline** works in the resulting app. Signing alone cannot verify which version of the core was linked.

## Check listening on a real iPhone

1. Pair with a test library containing at least three songs. Create a playlist, change its order and reopen the app. Confirm the list persists and the demo has separate playlists.
2. Play the list. Lock the phone through two track changes. Check title, position, play, pause, seek, previous and next in Control Center and from a headset. Test shuffle, repeat one, repeat all and the end of a queue.
3. Pause while a mix loads. Edit the next song on the host and disconnect during a later render. Check that retry or skip works, and that playback stays paused when requested.
4. Open a song, record a take and return to the list. Check that only one player owns the Lock Screen. Move a test song out of the library and check the unavailable entry. On a test pairing, confirm unlinking clears playlists and leaves the host projects intact.
5. Save two songs in a playlist, then switch to airplane mode, force-quit and reopen. Play both from **Offline** with the screen locked. Reconnect, change one song on desktop and check both the saved version and the updated live version. Interrupt an update and verify that the earlier download still plays.
6. Compare **Match loudness** with the original mix. Confirm the song can ring out and that the editor loop restarts on the beat. Check search and sort before **Play all**.
7. Add a mix note late in one song and finish typing after the next starts. Confirm the first song’s unsent draft has the original timestamp. Use **Open song here** on an unchanged song and on a changed one. Verify that only the unchanged version seeks. Confirm removing a download leaves the desktop file and playlist entries intact, and that unlinking removes downloads.

## Set the version

1. Set `version` in `mobile/app/app.config.ts` and `mobile/app/package.json`. App Store Connect needs a higher version for each public release.
2. Leave the build number alone. EAS stores it and raises it for each production build.
3. Update `mobile/store/en-US/whats_new.txt`, then run `node mobile/store/check.mjs`.

## Build and upload

1. Merge to `main`.
2. In GitHub, open **Actions → iOS app → Run workflow**.
3. Leave **submit** off to build only. Turn it on to upload the finished build to App Store Connect. Submission requires `main`.

The workflow tests the Rust core and app, checks the TypeScript and store metadata, then builds on an EAS Mac. It needs the `EXPO_TOKEN` repository secret. Signing credentials and the App Store Connect API key are stored in EAS.

The Rust library is not in Git. On the EAS Mac, the `eas-build-pre-install` script in `mobile/app/package.json` runs `mobile/core/build-ios.sh`. It must install rustup and the `aarch64-apple-ios` target if they are missing, build against the `xcrun` iPhone SDK and leave `libvibe_connect_core.a` in `mobile/app/modules/vibe-connect/ios/lib/`. If linking fails, check that step of the EAS log first.

Uploading does not request App Review or release the app. In App Store Connect:

1. Wait for processing, then test the build in TestFlight.
2. Copy the text from `mobile/store/en-US/` and add current screenshots. The app supports iPad, so iPad screenshots are required too.
3. Select the build, check App Privacy and export compliance, then submit for review.
4. Release it manually after approval.

## App Review

Reviewers do not have a hosting computer. They can tap **Try the demo** on the pairing screen to use sample songs and a scripted Cue on the phone. No account is needed. Paste `mobile/store/en-US/review_notes.txt` into the review notes and check that every step works in the submitted build.

Cue on a real host sends prompts and song details to the AI provider connected on that computer. Apple's guideline 5.1.2(i) requires apps to disclose sharing personal data with third-party AI and get permission first. Before submitting, confirm the app does this.

## App Privacy

Proposed answer: **Data Not Collected**. The owner must confirm it against the submitted build.

- The developer runs no server for the app and receives no songs, chats or analytics. There are no accounts, ads or tracking.
- Songs, mixes and messages travel encrypted between the phone and the paired computer.
- Only rendered audio in the playback cache and offline downloads uses [Protected Until First User Authentication](https://support.apple.com/guide/security/data-protection-classes-secb010e978a/web) within the Vibe Connect folder. This lets the player open the next mix after the device locks. The app keeps the saved pairing and cached song documents under Complete Protection.
- The camera scans a pairing QR code. The microphone records vocal takes on request. Takes stay on the phone until the musician sends them to the song, shares them or deletes them. Local network access is used to reach the computer.
- iroh's discovery and relay services can see IP addresses and device IDs, but not the content. Apple counts data kept by third-party partners as collected, so check iroh's retention policy.
- Cue runs on the host. The [AI provider's terms](guide.md#privacy-and-provider-terms) apply to what the host sends.

## Export compliance

`app.config.ts` sets `ITSAppUsesNonExemptEncryption` to `false`. The reasoning is that iroh uses only standard TLS 1.3 over QUIC to protect connections, with no proprietary cryptography, and that this is exempt under Note 4 to Category 5, Part 2 of the US export rules.

**The owner must confirm this before submitting.** The encryption comes from the bundled Rust library, not from iOS. [Apple's documentation table](https://developer.apple.com/help/app-store-connect/reference/app-information/export-compliance-documentation-for-encryption/) treats a standard algorithm outside Apple's operating system separately and asks for a French encryption declaration if the app is sold in France. Check whether you need the declaration, or leave France out of availability. Also check whether US rules require a self-classification report or a notice for public source code. If the exemption does not apply, change the setting to `true` and follow App Store Connect's questions. This page is not legal advice.

## Check signing before an upload

Open **Credentials → iOS** for `org.vibedaw.app` in EAS. Match its selected distribution certificate and provisioning profile with an active pair in App Store Connect. Check both expiration dates before building. Several valid profiles can coexist.

On December 28, 2026, the active Vibe App Store profiles included one expiring December 29, 2026 and one expiring November 10, 2027. Confirm the selected pair covers the upload date. EAS manages the build number separately.

If renewal is needed, manage credentials from `mobile/app` with `npx eas-cli@24.10.0 credentials --platform ios`. Check every app using a shared certificate before retiring it. Run the workflow with **submit** off to confirm production signing.
