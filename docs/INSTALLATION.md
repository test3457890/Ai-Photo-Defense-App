# Installation and platform verification

This is a source-build development preview. No signed installers or verified public binaries exist yet.

| Platform | Target | Verification requirement |
|---|---|---|
| Windows 10/11 x64 | x86_64-pc-windows-msvc | CI MSVC build passed; Windows 10/11 GUI runtime smoke, file dialogs and signing pending |
| macOS Intel | x86_64-apple-darwin | CI Intel target build passed; Intel Mac GUI runtime smoke and notarization pending |
| macOS Apple Silicon | aarch64-apple-darwin | CI Apple Silicon target build passed; Mac GUI runtime smoke and notarization pending |
| Linux x64 | x86_64-unknown-linux-gnu | CI and local builds passed; native preview/export/lab checked; broader desktop coverage pending |

Install the Rust toolchain through rustup. `rust-toolchain.toml` selects the exact version. Windows requires Visual Studio Build Tools with Desktop development with C++; macOS requires Xcode command line tools. Linux requires a C linker, X11 or Wayland desktop libraries, a usable system font, an xdg-desktop-portal backend for rfd dialogs, and ALSA development headers for local audio playback (Debian/Ubuntu: `sudo apt-get install libasound2-dev pkg-config`). At run time the window needs libxkbcommon-x11 (Debian/Ubuntu: `libxkbcommon-x11-0`), which minimal installations may lack; the .deb package declares it. A headless shell can run the CLI but cannot directly start a graphical window without a desktop display.

```sh
cargo build --locked -p photo-cli
cargo build --locked -p photo-desktop
cargo run --locked -p photo-desktop
```

GPU hardware is not required. The initial UI uses a CPU renderer; the optional CLIP experiment runs on CPU. Rust package downloads require internet for the first build. The resulting app performs no model downloads or update checks. Offline operation requires building dependencies and installing any manually reviewed model artifact beforehand.

The experimental model feature is separate:

```sh
cargo build --locked -p photo-cli --features experimental-clip
```

Read [the experimental model guide](EXPERIMENTAL_CLIP.md) before using it. No model is bundled. Do not download untrusted executable model formats or treat a matching user-provided checksum as proof of publisher identity.

## Update a Windows source checkout

Close the desktop application before updating a Windows Git checkout. After applying the update, run `launch-ai-photo-defense.bat -Rebuild` to rebuild the desktop and CLI with the existing locked Cargo setup. The app itself stays offline and unsigned CI packages are handled separately.

Run these from the project folder. The first command checks the official GitHub repository. The second applies a fast-forward to a clean `main` checkout.

```powershell
powershell -NoProfile -ExecutionPolicy RemoteSigned -File scripts/update-source.ps1
powershell -NoProfile -ExecutionPolicy RemoteSigned -File scripts/update-source.ps1 -Apply
```

Keep a normal Git clone for source updates. If you use a downloaded ZIP, get a fresh source copy and move your own settings and data using this project's backup instructions.

## Unsigned CI installer artifacts

`.github/workflows/release.yml` (triggered by `v*` tags or manual `workflow_dispatch`, without publishing GitHub Releases) builds unsigned preview installer artifacts with `SHA256SUMS.txt`, `LICENSE`, `THIRD_PARTY.md`, `PRIVACY.md`, and a CycloneDX SBOM (`scripts/sbom.py`):

- **Windows x64**: `.msi` (`cargo-wix` + `crates/desktop/wix/main.wxs`). Unsigned builds trigger Windows SmartScreen warnings until code-signed.
- **Linux x64**: `.deb` (`cargo-deb`) and `.AppImage` (`appimagetool`). Verify `SHA256SUMS.txt` with `sha256sum -c SHA256SUMS.txt`. These need glibc 2.35 or newer (Ubuntu 22.04, Debian 12). The published 1.0.1 packages were built on a newer system and need glibc 2.43.
- **macOS (Intel x64 & Apple Silicon arm64)**: `.dmg` containing `AI Photo Defense.app`. Unsigned and un-notarized builds trigger macOS Gatekeeper warnings until signed and notarized.
