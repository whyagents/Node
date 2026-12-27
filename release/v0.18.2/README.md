# WHY. Node v0.18.2: reviews that fit your computer, and the official count

[Windows x64](https://github.com/whyagents/Node/releases/download/v0.18.2/WHY-Node_x64-setup.exe) · [macOS Apple Silicon](https://github.com/whyagents/Node/releases/download/v0.18.2/WHY-Node_0.18.2_aarch64.dmg) · [macOS Intel](https://github.com/whyagents/Node/releases/download/v0.18.2/WHY-Node_0.18.2_x64.dmg)

Update if your computer runs the AI worker. On v0.18.1 with a small model its reviews
mostly repeated an example from the instructions, and the official count paid nothing
for them. v0.18.2 works together with v0.18.1. Your ledger and identity carry over.

## What is new

- **The official count on the main screen.** Under your computer's own estimate you see
  what the WHY record keeper counts. The keeper signs its count, and the app shows it
  only when the signature matches the key built into the app.
- **A count anyone can check.** Every payment is public, each one sealed to the one
  before it. `keeper/check-count.mjs` recomputes the whole count, and a public history
  is written every hour.
- **Reviews that fit.** The app asks Ollama or LM Studio how much text your model reads
  and builds each review to fit. Your settings stay as they are. A model that reads more
  gets larger reviews.
- **No example to copy.** The instructions no longer hold a filled-in example. Where the
  server supports it, the model has to answer in a fixed form.

## What is fixed

- **Copied answers are refused.** A worker no longer hands in an answer that only repeats
  the instructions, and other computers no longer accept one.
- **Slow computers get time.** One answer may take 9 minutes, not 2. A model that still
  needs longer gets smaller reviews.
- **A worker that keeps failing takes a break.** After three failed reviews in a row it
  waits an hour, says why, and tries one again. Checking receipts goes on.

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

An MSI (`WHY-Node_0.18.2_x64_en-US.msi`) is attached for managed deployment.

## Install on a Mac

The app is made for macOS 11.3 or newer. Versions before 12.3 are not tested on a
real Mac.

1. Download the disk image for [Apple Silicon (M1 or newer)](https://github.com/whyagents/Node/releases/download/v0.18.2/WHY-Node_0.18.2_aarch64.dmg)
   or [Intel](https://github.com/whyagents/Node/releases/download/v0.18.2/WHY-Node_0.18.2_x64.dmg),
   and the [Mac checksums](https://github.com/whyagents/Node/releases/download/v0.18.2/SHA256SUMS-macOS.txt), to the same folder.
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

- A review that fits can still be weak. Small models may find little or write little of use.
- The keeper's signature shows that a count is the real one. It does not stop one person
  from running two computers that check each other. Credits can't be redeemed yet, and the
  final redeem ratio is subject to change.
- Servers that don't say how much a model reads are treated as if it were 4,096 tokens.
