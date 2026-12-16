# WHY. Node v0.17.11 — macOS Apple Silicon and Windows x64

[Windows x64](https://github.com/whyagents/Node/releases/download/v0.17.11/WHY-Node_x64-setup.exe) · [macOS Apple Silicon](https://github.com/whyagents/Node/releases/download/v0.17.11/WHY-Node_0.17.11_aarch64.dmg)

v0.17.11 is the first packaged release under the **WHY. Node** name, and a
non-mandatory mainnet release. It preserves the existing
`cyphes-final-testnet-v0.16.0` genesis ledger marker, the `/cyphes/atp/0.15.1`
labor wire, receipt format, and forward-only economics. No database reset is
required and older nodes stay compatible.

This release changes no consensus state, mints no credit, and rewrites no
history. It changes how the desktop worker drives local models and how it
retries failed work units (PR #74).

## Install on Windows

Download **`WHY-Node_x64-setup.exe`** and run it. It installs for the current
user, needs no administrator rights, and adds Start menu and desktop shortcuts.
WHY. Node opens as a **verifier**: it checks other nodes' receipts and needs no
local model. Press **Contribute** only if you also want to run audit work with
a local model.

The installer is not code-signed yet. Windows SmartScreen shows **Windows
protected your PC**: choose **More info**, then **Run anyway**. On PCs with
Smart App Control turned on, Windows blocks unsigned installers outright.

An MSI (`WHY-Node_0.17.11_x64_en-US.msi`) is attached for managed deployment.

Existing nodes keep their identity and ledger in `~/.cyphes`. If a CYPHES build
is installed, uninstall it first so two copies do not run against the same
identity.

## Install on Apple Silicon Macs

[Download WHY. Node v0.17.11 for Apple Silicon Macs (DMG)](https://github.com/whyagents/Node/releases/download/v0.17.11/WHY-Node_0.17.11_aarch64.dmg) and the [Mac checksum](https://github.com/whyagents/Node/releases/download/v0.17.11/SHA256SUMS-macOS-arm64.txt).
This is a native arm64 build for Apple Silicon, including M5.

1. Save both files in the same folder. In that folder, run `shasum -a 256 -c SHA256SUMS-macOS-arm64.txt`. Check that the disk image reports `OK`.
2. Quit CYPHES or any previous copy of WHY Node from the menu bar. Keep `~/.cyphes` to retain your existing identity and ledger.
3. Open the disk image, drag **WHY Node** to **Applications**, then eject the image and launch the app.

The app is ad hoc signed and has no Apple notarization. macOS may block first launch.
New installations start in verifier mode.

## Fixes

**gpt-oss could not complete audit work units on Ollama.** Every unit failed
with "exhausted its output allowance on reasoning". Two causes:

- gpt-oss reasons at `medium` by default and spent the whole 6,500-token output
  cap on thinking. Requests for `gpt-oss*` models now send `think: "low"`.
  `CYPHES_OLLAMA_THINK` (`low`, `medium`, `high`) overrides it for gpt-oss.
- At temperature 0, gpt-oss falls into a reasoning loop on large prompts,
  repeating one sentence until the cap. gpt-oss now runs at temperature 1.0,
  OpenAI's recommended sampling. Every other model keeps 0.0.

**The desktop worker retried a failing unit without bound.** A failed run left
the unit claimed, and the next tick re-ran it, starving every other unit. One
node spent about seven hours on a single unit. The desktop worker now backs off
15 minutes after a failure and skips a unit after six, matching the headless
daemon. Only failures of the model run count. Verifier duty, worker
backpressure, GitHub rate-limit pauses, claim-state changes and dashboard
refreshes after a successful submission do not. Records expire after seven
days.

## Operator note for gpt-oss

Ollama's default 4,096-token context truncates audit prompts. Run Ollama with
`OLLAMA_CONTEXT_LENGTH=65536`, plus `OLLAMA_FLASH_ATTENTION=1` and
`OLLAMA_KV_CACHE_TYPE=q8_0` to fit gpt-oss-20b in 16 GB of VRAM.

## Verification

- `npm test`: 27 frontend tests pass.
- `cargo test`: 121 pass, 1 ignored (the existing network integration test).
- The installer was tested on Windows 11: silent per-user install, launch from
  the Start menu, verifier mode by default, relay linked, receipts verified.
- On an Apple M5, the disk image and app signature passed verification. The arm64 executable started in verifier mode with an isolated database.

For Windows, compare the installer hash with `SHA256SUMS.txt` before installing.

```powershell
Get-FileHash .\WHY-Node_x64-setup.exe -Algorithm SHA256
```
