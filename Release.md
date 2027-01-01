# Glint 0.9.2

Battery Island now shows the charge of connected accessories alongside your PC. Check your headphones, mouse, keyboard or controller without leaving the app you're using.

[**Install for Windows x64**](https://github.com/MqMrMqR/Glint/releases/download/v0.9.2/Glint-Setup-x64.msi) · [**Portable ZIP**](https://github.com/MqMrMqR/Glint/releases/download/v0.9.2/Glint-Portable-x64.zip) · [Watch the tour](https://github.com/MqMrMqR/Glint/releases/download/v0.9.2/Glint-Tour.mp4)

### Connected batteries

| Accessories | AirPods |
| :---: | :---: |
| ![Sample charge levels for a headset, mouse and keyboard](https://raw.githubusercontent.com/MqMrMqR/Glint/v0.9.2/docs/Island-Batteries.png) | ![Sample estimates for each earbud and the case](https://raw.githubusercontent.com/MqMrMqR/Glint/v0.9.2/docs/Island-AirPods.png) |

- Right-click the island and choose **Tools → Battery → View battery**. Use the arrows to browse more than three devices.
- Click a device to follow it in the compact island. Click again to return to automatic selection, which favors the lowest battery among devices on battery power.
- Set your low battery threshold and choose **Events** or **Pinned**. Devices drop out of the list after they disconnect.
- Fixed a missing reading on AirPods Pro 3 when both earbuds broadcast the same battery levels. Glint combines matching readings and hides conflicting values.

### How it works

Glint reads supported Windows battery properties and the standard Bluetooth LE Battery Service. Some wireless receivers only report charge through vendor software.

**Nearby AirPods** is on by default. If one connected pair has “AirPods” in its name and Windows has no charge reading, Glint listens locally for nearby battery broadcasts. Open the case near your PC to refresh. **≈** marks an estimate in 10% steps. Another nearby pair can affect these readings. Glint clears estimates after 30 seconds without a fresh signal. Turn off **Nearby AirPods** in Battery settings to disable this fallback.

### Updating

Quit Glint before running the installer or replacing the portable files. Both editions keep your per-user settings. Closing Glint ends the current focus timer and clears the temporary Drop Shelf.

Tested on Windows 11 x64. The binaries are unsigned. [SHA-256 checksums](https://github.com/MqMrMqR/Glint/releases/download/v0.9.2/SHA256SUMS.txt) cover the installer, portable ZIP, both executables and the tour.

[Quick start](https://github.com/MqMrMqR/Glint/blob/v0.9.2/Quickstart.md) · [Battery guide](https://github.com/MqMrMqR/Glint/blob/v0.9.2/Guide.md#connected-batteries) · [Report a problem](https://github.com/MqMrMqR/Glint/issues)
