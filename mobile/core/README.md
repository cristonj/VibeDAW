# Vibe Connect

Run `cargo test` and `cargo clippy --all-targets` here. The transport test uses direct local addresses.

For an arm64 iPhone build, run `.\build-ios.ps1` on Windows with Orchard and
`rustup target add aarch64-apple-ios`, or `bash build-ios.sh` on macOS with Xcode.
Both stage the library and C header in the Expo module's ignored ios/lib directory.

The app's `eas-build-pre-install` hook runs `bash ../core/build-ios.sh` before
CocoaPods if the library is missing. Keep `mobile/core` in the upload so the hook can install rustup if
needed, add the device target and build the archive. Simulator builds need a
separate simulator archive. See [iOS release checks](../../docs/ios-release.md).
