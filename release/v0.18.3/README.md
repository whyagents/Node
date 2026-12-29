# WHY. Node v0.18.3: a computer that loses its link finds it again

[Windows x64](https://github.com/whyagents/Node/releases/download/v0.18.3/WHY-Node_x64-setup.exe) · [macOS Apple Silicon](https://github.com/whyagents/Node/releases/download/v0.18.3/WHY-Node_0.18.3_aarch64.dmg) · [macOS Intel](https://github.com/whyagents/Node/releases/download/v0.18.3/WHY-Node_0.18.3_x64.dmg)

Update every computer, whether it works or only checks. On v0.18.2 a computer could lose
its link to the network's relay and not get it back until the app was started again.
Meanwhile it could say Online and check nothing. v0.18.3 works together with v0.18.2.
Your ledger and identity carry over.

## What is fixed

- **The link to the relay comes back by itself.** Every new try used to go out the same
  way as the one that had just failed. Now the tries take turns between the app's usual
  port and a new one, until the link is up.
- **Online means the relay is reached.** The main screen says Online only while the link
  to the relay is up. Before, one other linked computer was enough. Offline shows after
  45 seconds without the link.
- **The job list points at code that is there.** 32 of its 280 entries named a file that
  had moved, or a project that is no longer public. A worker that got one of them
  returned an empty job.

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

An MSI (`WHY-Node_0.18.3_x64_en-US.msi`) is attached for managed deployment.

## Install on a Mac

The app is made for macOS 11.3 or newer. Versions before 12.3 are not tested on a
real Mac.

1. Download the disk image for [Apple Silicon (M1 or newer)](https://github.com/whyagents/Node/releases/download/v0.18.3/WHY-Node_0.18.3_aarch64.dmg)
   or [Intel](https://github.com/whyagents/Node/releases/download/v0.18.3/WHY-Node_0.18.3_x64.dmg),
   and the [Mac checksums](https://github.com/whyagents/Node/releases/download/v0.18.3/SHA256SUMS-macOS.txt), to the same folder.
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

- The repair of the relay link was tested on a Mac, against a rebuilt copy of the fault.
  It has not yet been watched recovering on the live network, and it has not been tried
  on Windows.
- A review that fits can still be weak. Small models may find little or write little of use.
- The keeper's signature shows that a count is the real one. It does not stop one person
  from running two computers that check each other. Credits can't be redeemed yet, and the
  final redeem ratio is subject to change.
- Servers that don't say how much a model reads are treated as if it were 4,096 tokens.
