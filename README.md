[![Glint — A Dynamic Island for Windows, with sound controls, the music player and Drop Shelf](Preview/Glint.png)](#demo)

<div align="center">

**Windows x64 · Rust · Win32 · MIT**

Keep your music, calls, timers and notifications at the top of your screen.

Hover to expand. Scroll to switch. Right-click for settings.

<a href="https://github.com/MqMrMqR/Glint/releases/latest/download/Glint-Setup-x64.msi"><img src="Preview/Install.svg" width="238" alt="Download the Windows installer"></a>&nbsp;&nbsp;
<a href="https://github.com/MqMrMqR/Glint/releases/latest/download/Glint-Portable-x64.zip"><img src="Preview/Portable.svg" width="238" alt="Download the portable ZIP"></a>

[Quick start](Quickstart.md) · [User guide](Guide.md) · [API](API.md) · [Discord](DISCORD.md) · [Releases](https://github.com/MqMrMqR/Glint/releases) · [Checksums](https://github.com/MqMrMqR/Glint/releases/latest/download/SHA256SUMS.txt)

</div>

## Demo

[![Glint switches from music to lyrics, sound, a voice call, split islands, notifications, focus, battery and a file shelf](Preview/Demo.webp)](https://github.com/MqMrMqR/Glint/releases/latest/download/Glint-Tour.mp4)

<div align="center">

[Watch the 17-second tour at 60 fps](https://github.com/MqMrMqR/Glint/releases/latest/download/Glint-Tour.mp4) · [Track transitions](docs/Track-switch.mp4) · [Tools in motion](docs/Tools.mp4) · [Magnetic edges](docs/Magnetic-edges.mp4)

</div>

## Get started

<img align="right" width="300" src="docs/Island-Settings.png" alt="General settings with the island style selected">

1. **Install or extract.** The MSI lets you choose a desktop shortcut and a tray icon separately. For the portable edition, extract the ZIP and keep both apps together.
2. **Run Glint.** Right-click the island on the primary display, or open **Glint Settings** from Start. Try **Test alert**. Allow notification access if Windows prompts you.
3. **Pick a shape.** Choose a floating **Dynamic Island** or an attached **Notch**. Drag the top edge to reposition it. The group snaps gently to the center.
4. **Play a song.** Hover to open the controls. Scroll to change activities, then move away to keep the selected page in view.

[Learn the gestures](Quickstart.md) · [Read the privacy notes](Guide.md#scope-and-privacy)

<br clear="both">

## One song, two views

| Notch | Dynamic Island |
| :---: | :---: |
| ![Player attached to the screen](docs/Notch-Player.png) | ![Floating player](docs/Island-Player.png) |
| ![Compact notch](docs/Notch-Compact.png) | ![Compact island](docs/Island-Compact.png) |

Control Spotify, YouTube and other players that share a Windows media session. The waveform follows real output levels. Switch to lyrics to follow the current line. If the album color is too close to white, Glint highlights the active word in blue.

| Lyrics with a light cover | Two outputs and a microphone |
| :---: | :---: |
| ![A blue word on an otherwise white line](docs/Island-Lyrics.png) | ![Two speakers and one microphone](docs/Island-Volume3.png) |

**Synced lyrics** is on by default. Glint checks for a local LRC file first. For online matching it sends Spotify track details to LRCLIB. [Change matching and word emphasis](Guide.md#spotify-lyrics).

## Choose the idle view

<p align="center"><img width="592" src="docs/Island-IdleHomePair.png" alt="A blank home island between music and a call"></p>

**General → Idle** lets you keep the island black, place activities on either side of a permanent black center, hide it above the screen when idle or show the time. [Compare idle modes](Guide.md#idle-island).

## Check your batteries

<p align="center"><img width="420" src="docs/Island-Batteries.png" alt="Sample readings for AirPods, a low mouse battery and a charging keyboard"></p>

Open **Tools → Battery → View battery**. Click a device to follow its charge in the compact island. Connected mice, keyboards, headphones and controllers appear when they report their level. An **≈** marks a nearby AirPods estimate. [How battery readings work](Guide.md#connected-batteries).

## Keep two things in view

<p align="center"><img width="720" src="docs/Split.png" alt="Separate activities along the top edge"></p>

Open **Islands** and set **Synced lyrics** to **Full**. Keep the player in the middle and the current line beside it. Choose a small **Badge** for a copy event or **Merge** for volume. Drag a side island to switch sides or adjust the gap. Hover to inspect it and move away to return to the original layout.

| [Discord voice](DISCORD.md) | [Focus Timer](Guide.md#tools) | [Drop Shelf](Guide.md#tools) |
| :---: | :---: | :---: |
| ![Sample call](docs/Island-Discord.png) | ![Focus timer with controls](docs/Island-Focus.png) | ![File cards with thumbnails](docs/Island-Shelf.png) |
| Follow the speaker and sync the call timer. | Start a session, take a break or add five minutes. | Drop a file here and drag it into another app later. |

Discord voice requires an eligible account and Discord approval for restricted RPC scopes. It may be unavailable to some users. All previews use sample data.

## For developers

Starting with **0.9.4**, any Windows app can [keep a mode or tool visible](API.md#persistent-activities). Glint uses the idle center or moves the label beside a playing track. The sender only supplies text and a lifetime.

<p align="center"><img width="500" src="docs/Notch-Bridge.png" alt="A drawing app showing its current tool beside music"></p>

For a source build, [compile Glint](#build-and-check), quit any older copy, and run `target\release\glint.exe`. Open `target\release\Glint-Settings.exe` to enable local events. Probe the running window before sending activities. Glint 0.9.3 accepts temporary notices only.

[Try the Python activity demo](examples/activity.py) · [Detect support](API.md#discover-support-on-windows)

Show a build result or export progress in Glint. Turn on **Allow local apps to send events (API)** in **Glint Settings**, then send one UTF-8 JSON object to `Glint.exe --event-stdin`.

```json
{"v":1,"type":"progress","app":"Studio","id":"export-1","title":"Rendering preview","body":"Preview.mp4","progress":65}
```

<p align="center"><img width="448" src="docs/Island-Progress.png" alt="A local app displays 65 percent export progress"></p>

Reuse the same app and ID to update or dismiss an event. The switch is off by default. When enabled, local apps in the same session can supply display text.

[API reference](API.md) · [Python demo](examples/export.py) · [PowerShell example](examples/Notify.ps1)

## Roadmap

- [x] Floating islands, Notch, lyrics, audio devices and file shelf
- [x] Standalone settings, Windows installer and a local events API
- [ ] Choose a monitor and save a different layout for each display
- [ ] Import and export layouts without carrying over account or device details
- [ ] Add keyboard shortcuts for switching activities and opening the shelf

## Help wanted

[Report a bug or propose a feature](https://github.com/MqMrMqR/Glint/issues). Display scaling, multiple monitors, different audio drivers and player support are especially helpful to test. Include your Windows version and Glint version. Remove private notifications and account details from screenshots.

## Build and check

Use stable Rust with the MSVC toolchain, Visual Studio C++ Build Tools and a Windows SDK that includes the resource compiler.

```powershell
cargo build --release --locked
.\target\release\glint.exe --settings
.\target\release\glint.exe --test
```

The second launch sends a command to the existing instance. The `--test` flag previews a sample banner.

```powershell
cargo fmt --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --locked
```

To test the activity lease with Python 3 on Windows, run the following command. It uses a private receiver, sends three renewals five seconds apart, then checks that the label expires 15 seconds after the final renewal when the sender exits without dismissing it. The test takes about 30 seconds and leaves the running overlay and its permissions alone.

```powershell
cargo test --locked activity_sender_exit -- --ignored --nocapture
```

These optional Windows tests exercise Explorer file objects and the hover state after a drop, cancellation or missed mouse exit. They use the local README and a hidden test window.

```powershell
cargo test --locked drop_shelf -- --include-ignored
cargo test --locked preview_round_trip -- --ignored
```

An optional integration test uses an interactive Windows session with notification access enabled. It posts one silent Windows toast, checks the title and body, then removes the tagged test toast and verifies its removal.

```powershell
cargo test --locked windows_toast_round_trip -- --ignored --nocapture
```

The media integration test creates a temporary, silent session and sends controls only to its own test track. The read-only probe reports capabilities without printing titles or artists. The frame benchmark opens a temporary overlay and requires the regular app to be closed.

```powershell
cargo test --locked windows_media_round_trip -- --ignored --nocapture
cargo test --locked check_available_players -- --ignored --nocapture
cargo test --locked live_meter -- --ignored --nocapture
cargo test --release --locked measure_overlay_frames -- --ignored --nocapture
```

To regenerate the UI previews from the renderer, set `$env:GLINT_SNAPSHOTS = "1"` and run `cargo test draw_states_and_check_alpha`. The test writes PNGs into `target`. To render the silent MP4, install FFmpeg with libx264 on PATH and run `cargo test --locked _preview -- --ignored`.

### Package for Windows x64

Install WiX 5 with its matching WixToolset.UI.wixext extension. From PowerShell, run `.\scripts\package.ps1`. Use `-Wix` and `-Extension` to provide explicit paths. It builds both binaries, the per-user MSI, the portable ZIP and SHA-256 checksums in `dist`. The release binaries are unsigned.

## License

[MIT](LICENSE)
