# WHY. Node v0.17.13: your balance, dark by default, and seven fixes

[Windows x64](https://github.com/whyagents/Node/releases/download/v0.17.13/WHY-Node_x64-setup.exe) · [macOS Apple Silicon](https://github.com/whyagents/Node/releases/download/v0.17.13/WHY-Node_0.17.13_aarch64.dmg) · [macOS Intel](https://github.com/whyagents/Node/releases/download/v0.17.13/WHY-Node_0.17.13_x64.dmg)

![WHY. Node v0.17.13 on a Mac: On the job, with a balance of $1.45](../../docs/screenshots/node/dark.png)

v0.17.13 improves the screen that arrived in v0.17.12. It is optional. The network
code, the receipt format, the ledger and the credit rules are unchanged, and it
works together with older versions. Your identity and ledger carry over, and a
worker that was on stays on.

## What is new

- **Balance.** The main screen shows your verified credits in dollars and cents, at
  1 credit = $0.00001, and what you earned today. Below one cent it shows every
  decimal. New credits show up in a green label. During a review the balance moves
  to the top. Credits can't be redeemed yet, and the final redeem ratio is subject
  to change.
- **Plainer headlines.** The screen speaks about your computer as a worker: "Ready
  for work" until the first receipt of the day, then "On the job".
- **Dark by default.** Use the sun or moon button to switch. If you already chose
  light, the app stays light.
- **One view.** The logo and the controls now sit on the main view. The separate
  bar at the top is gone.

## What is fixed

- **Models that can't review code are left out.** The app asks LM Studio and Ollama
  what each model can do, and leaves out the ones that only embed, rank, decide or
  speak. If you have no other model, it says so.
- **Double-clicking Set up worker** opens the setup and no longer starts the worker.
- **The app remembers your model** and its provider after a restart. If that model
  isn't available, another one stands in and the app says so. Your choice returns
  when the model does. Closing the setup without choosing changes nothing.
- **Verified receipts** show what the reviewer and the verifier each earned. They
  always said "Not allocated". The window no longer lists receipts as pending when
  another one has already settled the same work.
- **The connection panel** lists the IDs of the peers you are connected to, and
  marks your own as **This computer**.
- **Windows:** the second set of window buttons, which did nothing, is gone.
- **macOS before 12.3:** opening a panel no longer blanks the window.

Smaller changes:

- A worker without a usable model waits. It used to keep creating new review
  campaigns that it could not work on.
- A slow model server no longer blocks **Start worker** once a model is chosen, and
  a server you start after the app is found within 15 seconds.
- On a Mac, the window no longer flashes white when the app opens.
- Until the ledger is read, the numbers show a dash and not a zero.
- On very wide screens the bottom band now reaches both edges.
- The numbers no longer shift sideways when **Checks today** is open.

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

An MSI (`WHY-Node_0.17.13_x64_en-US.msi`) is attached for managed deployment.

## Install on a Mac

The app is made for macOS 11.3 or newer. Versions before 12.3 are not tested on a
real Mac.

1. Download the disk image for [Apple Silicon (M1 or newer)](https://github.com/whyagents/Node/releases/download/v0.17.13/WHY-Node_0.17.13_aarch64.dmg)
   or [Intel](https://github.com/whyagents/Node/releases/download/v0.17.13/WHY-Node_0.17.13_x64.dmg),
   and the [Mac checksums](https://github.com/whyagents/Node/releases/download/v0.17.13/SHA256SUMS-macOS.txt), to the same folder.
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

- Older versions of LM Studio and Ollama don't say what a model can do. The app then
  goes by the name, so it can still offer a model that can't review code, or leave
  out one that can.
- The balance is this computer's own count of verified credits. There is no
  shared ledger and no way to redeem credits yet.

## Upgrading

Keep `~/.cyphes`. It holds your identity and ledger, and v0.17.13 uses it as it
is. If a CYPHES build is installed, uninstall it first so two copies do not run
against the same identity.

## Check a Windows download

Compare the result with `SHA256SUMS.txt` on the release.

```powershell
Get-FileHash .\WHY-Node_x64-setup.exe -Algorithm SHA256
```
