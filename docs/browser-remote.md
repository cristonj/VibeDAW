# Browser Remote

Vibe Remote is the companion interface for a browser, including Android. The desktop renders the audio and owns the projects. An installed web app uses the same pairing and local storage as its browser profile where the browser shares site data.

## Pair Your Browser

1. Leave Vibe open on the computer with your projects. Open **Projects → Connect**, turn on **Host on this computer**, then choose **Pair a device**.
2. On a device you trust, open **Open Browser Remote** on the Vibe website. Check that you are on the intended site before entering a code. Scan the QR code if your browser offers the scanner, or paste the code. It expires after five minutes and works once.
3. Select **Pair**. A paired browser can read and edit **every project** in the hosted library. No account is required.
4. On Android, use the browser menu to install the app or add it to the home screen. Keep using the same browser profile. Clearing site data or using another profile can require a fresh code.

**Try the demo** works without a computer. Use the Songs menu to exit the demo before pairing.

## What Works

- Browse the library, play a mix, change levels, arrange clips, edit MIDI and lyrics, read a score and work with Cue using the desktop's configured provider. Controls depend on the capabilities reported by that desktop.
- Save listening mixes for later. The first visit needs a connection. After the service worker installs, the remote can reopen without a network. Explicit downloads stay in browser storage subject to the device's storage limits. A download is a rendered mix, so keep your original project on the computer.
- Keep the host online for edits and fresh renders. Refresh after reconnecting if a revision has changed. An interrupted save can have reached the host. Check the song before repeating it.
- Use the native iPhone companion for microphone takes and dictation. Camera scanning depends on the browser's QR detector and camera permission. Paste works without a camera. Background play and lock-screen controls depend on the browser and OS.

## Disconnect

Choose **Songs → … → Unlink This Device** and confirm to remove the local pairing, saved mixes, playlists and unsent drafts. The desktop projects stay in place. If the device is lost, revoke pairings using **Disconnect → Unlink** on the desktop. Remote revocation cannot erase copies that have already been saved to another device.

## Implementation and Local Checks

The Expo app uses a web-specific Connect adapter. The [iroh browser transport](https://docs.iroh.computer/languages/wasm-browser) uses relays. The WebAssembly client uses the same invitation parser, authenticated endpoint and request format as the native client. It connects to the usual host without opening an HTTP listener on the desktop. The invitation stays out of the URL. IndexedDB holds the device identity, cached song data and downloads, while the service worker only caches the published app files under `/remote/`. Use a trusted origin and keep third-party scripts off the remote.

For a complete local portal build, install Node.js, Python, stable Rust and a C compiler with a WebAssembly target such as Clang. From the repository root run these commands.

```sh
npm ci
npm --prefix mobile/app ci
python -m pip install -r requirements.txt
rustup target add wasm32-unknown-unknown
cargo install --locked wasm-bindgen-cli --version 0.2.130 --bin wasm-bindgen
python scripts/portal.py --with-remote
```

Serve `dist-portal` as the root of a local web server and open `/remote/` through localhost or HTTPS. The plain portal build omits the remote and is for lightweight website checks in a separate output directory. The Netlify build includes the remote. The WebAssembly version in the build command must match the pin in `mobile/browser/Cargo.toml`.

Before publishing, pair a throwaway library, close and reopen the browser, check a reversible mixer edit from the desktop, download a song, disconnect the network and play the download. Reconnect, revoke the browser, check that playback controls remain available, then unlink and confirm the library is cleared. Check Android installation and the camera on a real device.
