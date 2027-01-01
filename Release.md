# Glint 0.9.4

Windows apps can now keep a mode or tool visible in Glint. A drawing app, for example, can show **Drawing** and briefly display **Eraser · E** when you press a shortcut. The mode stays visible after the shortcut fades.

[**Install for Windows x64**](https://github.com/MqMrMqR/Glint/releases/download/v0.9.4/Glint-Setup-x64.msi) · [**Portable ZIP**](https://github.com/MqMrMqR/Glint/releases/download/v0.9.4/Glint-Portable-x64.zip) · [Watch the tour](https://github.com/MqMrMqR/Glint/releases/download/v0.9.4/Glint-Tour.mp4)

### Turn on live activities

Open **Glint Settings** and enable **Allow local apps to send events (API)**. This switch is off by default. Enable it only if you trust the apps on your desktop. Turning it off clears local events immediately.

| An idle Dynamic Island | A Notch with music playing |
| :---: | :---: |
| <img src="https://raw.githubusercontent.com/MqMrMqR/Glint/v0.9.4/docs/Island-Activity.png" width="272" alt="Drawing mode with the Eraser shortcut"> | <img src="https://raw.githubusercontent.com/MqMrMqR/Glint/v0.9.4/docs/Notch-Bridge.png" width="500" alt="Drawing mode beside the music player"> |

Glint uses the center when it's free and moves the label beside music, calls or other activities when they need the center. Placement stays local to Glint. Activities are silent, stay out of notification history and respect Auto-hide, full-screen hiding and Windows reduced motion.

### For developers

Local events v1 adds `activity` over the same `WM_COPYDATA` transport. Existing `notify`, `progress` and `dismiss` senders keep working.

- Check for `Glint.LocalEvents.Activity.v1` on the running overlay. Glint advertises it only while local events are enabled.
- Reuse the same `app` and `id` for a mode and its shortcuts. Renew every five seconds for the default 15-second lifetime. Omit the shortcut fields on renewal.
- Send `dismiss` when the mode ends. If the sender stops unexpectedly, Glint removes the label when the lease expires.

[API guide](https://github.com/MqMrMqR/Glint/blob/v0.9.4/API.md#persistent-activities) · [Python example](https://github.com/MqMrMqR/Glint/blob/v0.9.4/examples/activity.py)

### Updating

Quit Glint before running the installer or replacing the portable files. Both editions keep your per-user settings. Closing Glint ends the current focus timer and clears the temporary Drop Shelf.

Tested on Windows 11 x64. The binaries are unsigned. [SHA-256 checksums](https://github.com/MqMrMqR/Glint/releases/download/v0.9.4/SHA256SUMS.txt) cover the installer, portable ZIP, both executables and the tour.

[Quick start](https://github.com/MqMrMqR/Glint/blob/v0.9.4/Quickstart.md) · [User guide](https://github.com/MqMrMqR/Glint/blob/v0.9.4/Guide.md#local-app-activities) · [Report a problem](https://github.com/MqMrMqR/Glint/issues)
