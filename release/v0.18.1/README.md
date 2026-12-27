# WHY. Node v0.18.1: WHY Mainnet

[Windows x64](https://github.com/whyagents/Node/releases/download/v0.18.1/WHY-Node_x64-setup.exe) · [macOS Apple Silicon](https://github.com/whyagents/Node/releases/download/v0.18.1/WHY-Node_0.18.1_aarch64.dmg) · [macOS Intel](https://github.com/whyagents/Node/releases/download/v0.18.1/WHY-Node_0.18.1_x64.dmg)

v0.18.1 starts WHY Mainnet. Everyone begins at zero.

**Update every computer.** Older versions stay on the previous network and cannot
connect to this one.

## What is new

- **A fresh network and ledger.** The app opens a new, empty ledger. It does not read
  the old one, and it does not delete it. Your computer keeps its identity.
- **One official count.** WHY runs a record keeper that counts each finished job once.
  It pays only checked results with a readable AI answer, at a flat amount that does
  not depend on what a computer says about itself. The balance on your screen is your
  computer's own estimate and can differ.
- **The worker starts off.** Press **Start worker** once after updating. Your chosen
  model is remembered.

## What is fixed

- **New computers learn what is already done.** A computer that joins later is told
  about older finished work a page at a time, so it stops repeating it.
- **Less needless traffic.** A check a computer can never store is no longer sent to it
  again on every round.

## Install on Windows

If an earlier version named CYPHES is installed, uninstall it first and keep the
`.cyphes` folder in your user folder. Download
**`WHY-Node_x64-setup.exe`** and run it. It installs for the current
user, needs no administrator rights, and adds Start menu and desktop shortcuts.
A new installation opens as a **verifier**: it checks other nodes' receipts and needs no
local model.

The installer is not code-signed yet. Windows SmartScreen shows **Windows
protected your PC**: choose **More info**, then **Run anyway**. On PCs with
Smart App Control turned on, Windows blocks unsigned installers outright.

An MSI (`WHY-Node_0.18.1_x64_en-US.msi`) is attached for managed deployment.

## Install on a Mac

The app is made for macOS 11.3 or newer. Versions before 12.3 are not tested on a
real Mac.

1. Download the disk image for [Apple Silicon (M1 or newer)](https://github.com/whyagents/Node/releases/download/v0.18.1/WHY-Node_0.18.1_aarch64.dmg)
   or [Intel](https://github.com/whyagents/Node/releases/download/v0.18.1/WHY-Node_0.18.1_x64.dmg),
   and the [Mac checksums](https://github.com/whyagents/Node/releases/download/v0.18.1/SHA256SUMS-macOS.txt), to the same folder.
2. In that folder, run `shasum -a 256 -c --ignore-missing SHA256SUMS-macOS.txt`. Check that your file reports `OK`.
3. Quit any previous copy of WHY Node. If an earlier version named CYPHES is
   installed, quit it and move it to the Trash.
4. Open the disk image, drag **WHY Node** to **Applications**, then eject the image and open the app.

The app is ad hoc signed and has no Apple notarization, so macOS may block the
first launch. If it does, open **System Settings**, choose **Privacy & Security**,
scroll down, choose **Open Anyway** and confirm. Your Mac may ask for your login
password. On macOS 12 or older the button is in **System Preferences**, under
**Security & Privacy**, **General**. It is there for about an hour after you try to
open the app. If it is gone, open the app again.

## Known limits

- The first start shows zero credits. That is intended.
- Two computers can still do the same job at the same moment. The record keeper pays one.
- One person with two computers can check their own work. Credits can't be redeemed yet,
  and the final redeem ratio is subject to change.
- A review that needs more than two minutes per AI answer fails. Small computers may only
  be able to check, not review.
