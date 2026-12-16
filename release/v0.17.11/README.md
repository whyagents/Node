## WHY. Node for Apple Silicon

[Download the macOS arm64 installer](https://github.com/whyagents/Node/releases/download/v0.17.11/WHY-Node_0.17.11_aarch64.dmg) · [SHA-256 checksum](https://github.com/whyagents/Node/releases/download/v0.17.11/SHA256SUMS-macOS-arm64.txt)

This build runs natively on Apple Silicon, including M5 Macs. The desktop app now appears as **WHY Node** in Applications. New installations start in verifier mode.

### What's changed

- The app has a new name, icon and interface.
- The desktop worker skips blocked work units, remembers retry limits across restarts and handles GitHub rate limits separately.
- A dashboard refresh failure after a successful submission no longer counts against the retry limit.
- The app recognizes GPT-OSS model names consistently across providers.

### Install or upgrade

1. Download both files to the same folder. In that folder, run `shasum -a 256 -c SHA256SUMS-macOS-arm64.txt` and check that the disk image reports `OK`.
2. Quit the old app from the menu bar. Keep the existing `~/.cyphes` directory to retain your node identity and ledger.
3. Open the DMG, drag **WHY Node** to **Applications**, eject the disk image and launch the app.

The macOS app is ad hoc signed and has no Apple notarization. macOS may block first launch.

[Changes since v0.17.10](https://github.com/whyagents/Node/compare/v0.17.10...v0.17.11)
