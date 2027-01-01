# Glint user guide

[Quick start](Quickstart.md) · [Downloads](https://github.com/MqMrMqR/Glint/releases/latest) · [Developer API](API.md) · [Discord](DISCORD.md)

Glint is a free, MIT-licensed Windows app built in Rust. It shows media controls and new notifications along the top edge of your primary display. Choose **Notch** for a shape attached to the screen edge or **Dynamic Island** for a floating pill.

| Notch | Dynamic Island |
| :---: | :---: |
| ![Notch during playback](docs/Notch-Compact.png) | ![Dynamic Island during playback](docs/Island-Compact.png) |
| ![Expanded notch player](docs/Notch-Player.png) | ![Expanded island player](docs/Island-Player.png) |
| ![Notch with a test notification](docs/Notch-Banner.png) | ![Floating test notification](docs/Island-Banner.png) |

## Now playing

Start playback in Spotify or a browser that shares its media session with Windows. Glint uses [Windows media sessions](https://learn.microsoft.com/en-us/uwp/api/windows.media.control.globalsystemmediatransportcontrolssession) to read the current title, artist, cover and timeline. When several sources are available, active playback takes priority over paused sessions. Browser integration depends on the site and browser. YouTube playback needs to appear in Windows media controls.

- Hover over the artwork to expand the controls. Click the center button to play or pause. Use the arrows to change tracks. Click or drag the timeline to seek. Unavailable controls are dimmed.
- The six bars follow measured output energy. Glint looks for the playing application's render device, then falls back to the Windows default output. Audio from other apps on the same device may also move the bars. Glint uses a WASAPI loopback stream while playing and discards each packet immediately. If the stream is unavailable it tries the endpoint peak meter. The visualizer never opens a microphone.
- Track changes move the title and artwork together. Previous and Next use opposite directions. An alert arriving over an expanded player appears below the controls.
- **Auto-hide** is off by default. When you enable it, the notch and its side islands disappear between events, even during playback, calls and focus sessions. A track change, play or pause, a new speaker or a file drop reveals them for about 2.8 seconds. Alerts and power events follow their own timers. Bring the pointer close to the top at the saved location to reveal the controls. Optional privacy lights stay visible. Turn Auto-hide off to keep ongoing activities visible.
- **Placement** is saved per user. Drag the compact main island or the top edge of an expanded activity left or right to move the group. The group gently snaps to the center. Side islands snap back to their natural gap when you drag them close to the group. Drag a side activity outward to adjust spacing or across the center to swap sides. Press Esc during the drag to cancel. Use **Settings → Islands → Reset positions** to restore the original layout. The screen edges limit travel so controls remain accessible.
- Geometry follows a damped spring that preserves velocity on reversal. During transitions the app schedules draws at the primary display's reported refresh rate up to 360 Hz. The compact playback indicator runs at up to 60 Hz.

## Idle island

Right-click the island and open **General → Idle**, or choose **Idle island** in Glint Settings. The same choice applies to Dynamic Island and Notch.

| Mode | What you see |
| --- | --- |
| **Blank** | A black island while idle. Playback, calls and active tools use the main island. This is the default. |
| **Home** | The black center stays at the saved position. Up to two activities appear beside it. Hover over a side to open it and move away to return. |
| **Hide** | The island slides above the screen when idle. Move the pointer to the top edge at its saved position to bring it back. Playback and calls keep it visible. |
| **Clock** | The current time while idle. |

A paused player is still available on hover. Paused music, old notifications and a connected accessory by themselves do not keep the island active. A pinned battery, an active timer or items in Drop Shelf count as ongoing activities. Alerts can still appear in every mode.

Home places visible running activities on the sides, even if their usual side setting is Off. Badge and Full keep their chosen sizes. Use **Pages** to hide an activity entirely. **Auto-hide** takes priority in every mode and also hides ongoing activities between events.

## Pages and controls

Hover over Glint and turn the mouse wheel to switch activities. Most activities use a 376 × 192 logical area. Sound fits the number of selected devices. The page indicator follows the slide and disappears with a single page. The player picks up the cover color in its progress bar and a subtle background gradient. An incoming notification can extend the panel below the controls.

Move away to keep your page selection. The idle mode controls the compact view when there is no activity. Hover again to reopen it. **Synced lyrics** keeps the current line on screen, including after a volume change or alert. Long lines scroll with the track timeline. If Spotify is no longer available, Glint switches to an available activity.

[Watch the activity transitions](docs/Activities.mp4) · [Watch the track controls](docs/Track-switch.mp4)

| Compact lyrics | Compact voice |
| --- | --- |
| ![Current line](docs/Island-MiniLyrics.png) | ![Active speaker and time](docs/Island-MiniDiscord.png) |

| Page | What it does |
| --- | --- |
| Now Playing | Play, pause, skip or seek. The speaker opens Volume and the bell opens Notifications. |
| Synced lyrics | Available for Spotify. The current line follows playback, pause and seek. |
| Volume | Control each input or output independently. Use the icon to mute or unmute a channel. The compact HUD follows the selected device. |
| Discord | Select **Settings → General → Discord voice → Connect** for the [room, participant and speaker display](DISCORD.md). |
| Notifications | Review recent Windows alerts and open settings. |
| Battery Island | Check your PC and connected accessories. Select a device to follow its charge in the compact island. |
| Focus Timer | Start, pause, extend and reset a focus block or break. |
| Drop Shelf | Hold file references between Explorer and other desktop apps. |

| Adaptive notification | Volume and Discord |
| --- | --- |
| ![Notification under an open player](docs/Island-Inline.png) | ![Volume control](docs/Island-Volume.png) ![Discord page with sample data](docs/Island-Discord.png) |

The two linked MP4 previews run at 60 fps. All illustrations use synthetic test data. Glint does not save screenshots of your desktop or sessions.

| Single device | Multiple devices |
| --- | --- |
| ![One output](docs/Island-Volume.png) | ![Two outputs and a microphone](docs/Island-Volume3.png) |

## Tools

Right-click Glint and choose **Tools**. Select Battery, Focus or Drop Shelf. Use **Side island** to choose Off, Badge or Full for each tool. **Pages** controls the wheel order and visibility. A side activity grows from the selected pill, then returns to its spot when the pointer leaves. The overlay keeps a small margin at high zoom.

| Battery Island | Focus Timer | Drop Shelf |
| --- | --- | --- |
| ![Charging example](docs/Island-Battery.png) | ![Paused focus timer](docs/Island-Focus.png) | ![Sample files](docs/Island-Shelf.png) |

- **Battery** offers Events, Pinned and Off. Choose **View battery** to inspect the current readings. Events last six seconds when a device reports its level on connection, a power source or charging state changes, a battery fills up or charge drops through the threshold (5–50%). **Power alerts** controls these events. **Off** stops accessory checks.
- **Focus** defaults to 25 minutes of work and a 5 minute break. Adjust work from 1 to 120 minutes and breaks from 1 to 60. Use **+5** to extend the current block. Automatic transitions and a completion chime are optional. New lengths apply to the next block. Exiting Glint ends a running session.
- **Drop Shelf** accepts files and folders dragged from Explorer. When hidden, hover near the saved position before dropping onto the revealed surface. Drag a card to another app to copy it. Local photos, videos and music show Windows thumbnails when available. A background worker asks the Windows Shell for previews. Unsupported formats and unavailable artwork use file type icons. Glint keeps the previews in memory. Windows may use its thumbnail cache. Moving away folds the shelf back into the compact view after a drop or cancellation. **×** removes a reference and **Clear** empties the shelf. Paths stay in memory and files stay in their original location. Choose Off, 3, 6, 12, 24 or 48 items. A lower limit keeps existing items until removed. Turning the shelf off clears it. **Clear after drag** removes an item only when the target accepts the copy. App-specific virtual objects without filesystem paths are unsupported.

[Tools settings](docs/Island-Tools.png) · [Watch the three tools expand](docs/Tools.mp4)

### Connected batteries

| PC and accessories | Nearby AirPods |
| :---: | :---: |
| ![A charging PC and connected devices](docs/Island-BatteriesPC.png) | ![Example of two earbuds and their charging case](docs/Island-AirPods.png) |

- Choose **Tools → Battery → View battery**. The list groups Windows interfaces by physical device. The arrows switch between groups of three. A red ring marks low charge. A lightning bolt means the device reports that it is charging. Hover over **This PC** for power status or remaining time.
- Click a battery to follow it until it disconnects or you quit Glint. Click the same battery to return to automatic selection. The compact island favors the lowest charge among devices that are not charging. A power alert temporarily shows the affected device. **Pinned** keeps the activity available between alerts. Auto-hide and your page visibility settings still apply.
- Windows supplies battery levels for supported Bluetooth and USB devices. Glint can also read the standard Bluetooth LE Battery Service on already connected devices when Windows grants access. Some wireless receivers only expose charge in vendor software. Glint never infers a charge from the time since connection.
- **Nearby AirPods** is enabled by default. If one connected pair has “AirPods” in its name and no Windows reading, Glint listens locally for public Bluetooth LE battery broadcasts. Open the case near the computer. **≈** indicates an estimate in 10% steps. The left earbud, right earbud and case appear only when reported. With no reading, a dash replaces the percentage.
- The nearby signal cannot prove ownership. Another pair in range can affect results. Glint combines matching reports from the two earbuds, hides conflicting levels and clears readings after 30 seconds without a fresh report. Turn off **Nearby AirPods** to disable listening. Glint keeps battery readings and identifiers in memory and does not upload them.

## Local app activities

Open **Glint Settings** and turn on **Allow local apps to send events (API)** to let desktop apps show a current tool or mode. A blue dot marks a local activity. The title can occupy an idle center or sit beside music. A command label and its key disappear together while the mode stays active. Turning off the switch removes local events. The names and labels come from local apps and can be imitated. [Developer examples and privacy](API.md#persistent-activities)

## Islands and quick events

Right-click the overlay and select **Islands**. Glint can show one primary activity and up to two side activities. Set **Synced lyrics** to **Full** to place the current line beside Music. Enable **Music → Full** too if you want the reverse arrangement while using Lyrics. Hover over an activity to open it. Events temporarily take priority over a pinned activity. Spring motion reunites the pieces as each event ends.

| Choice | Behavior |
| --- | --- |
| Off | Disable this event or keep the activity available only through the page selector. |
| Merge | Temporarily use the primary island. |
| Badge | Keep the current activity visible with a small circular indicator beside it. |
| Full | Place the title or status in a separate pill. |

The compact music view uses a 196 × 40 logical pill. The two elements retain their edge spacing as the view expands. The composition follows [Apple's Live Activities guidance](https://developer.apple.com/design/human-interface-guidelines/live-activities).

| Activity layout | Behavior |
| --- | --- |
| ![Layout choices](docs/Island-Islands.png) | ![Behavior choices](docs/Island-Behavior.png) |

**Copy** uses Windows clipboard format changes. **Paste shortcut** detects Ctrl+V or Shift+Insert while enabled. **Image capture** detects image formats on the clipboard and Print Screen. Quick events use format metadata only. The separate **Paste ID** action explicitly reads a short numeric application ID. Glint stores no key history. A shortcut can be cancelled or fail, an ordinary image copy can look like a capture, and a context-menu paste or a screenshot saved only to disk can go undetected.

## Behavior

- **Magnetic edges** gently pulls the nearest edge toward the pointer as you approach a compact island. When you leave an expanded island, the edge follows the pointer briefly and eases back as the island closes. Adjust **Strength** from 10% to 160% or use the switch to turn the effect off. The default strength is 50%. [Watch the edge follow the pointer](docs/Magnetic-edges.mp4).
- **Full screen** offers Float or Hide for an application covering the primary display. The default is Hide. Exclusive fullscreen applications can prevent desktop overlays from appearing.
- **Privacy dots** are opt-in. Amber represents microphone use and green represents camera use. The indicators combine microphone capture session state with read-only Windows capability access timestamps. The lights sit outside the rightmost island, even while settings are open. Auto-hide leaves only the lights visible when a device is active. Use **Brightness** to set their opacity from 10% to 100%. Apps and drivers can leave incomplete or stale usage information. These dots are supplementary and do not control device permissions.
- **Windows banners → Quiet** uses the system-wide Do not disturb switch in Windows Settings for this session. This can bring Settings to the front. [Priority exceptions still apply](https://support.microsoft.com/en-gb/windows/experience/notifications-and-do-not-disturb-in-windows). Glint leaves an existing quiet session alone. Choose **Restore** to end one started by Glint. On normal exit or loss of notification access, Glint also attempts to restore it. Check Windows Settings after a crash, a manual override or an unsuccessful restore. If the switch is unavailable, **Manage** opens the notification settings. No alerts are deleted.
- **Glint chime** plays a short locally synthesized sound. It is on by default. It can sound alongside Windows if quiet mode is off, including when enabling it for a preview. New alerts replace the displayed alert immediately while older ones remain in the recent list.

### Spotify lyrics

In **Behavior → Lyric emphasis**, choose Tint, Pulse, Underline or Off. Enhanced LRC entries with inline word timestamps use their own timing. For line-only files Glint estimates word timing from the length of each word and the duration of the line. This is approximate, particularly on long instrumental breaks.

The active word uses the cover accent. A pale or very dark cover switches to a contrasting blue to keep the word visible.

![White album theme with a blue active word](docs/Island-Lyrics.png)

Online matching is on by default. If there is no matching local LRC file, Glint sends the title, artist, album and duration of the current Spotify track to [LRCLIB](https://lrclib.net/docs). Turn off **General → Synced lyrics** to disable online matching. Glint requests time-coded text only. Availability depends on the song and the metadata shared by Spotify.

You can use your own timestamped LRC files offline. Save a UTF-8 file as `%LOCALAPPDATA%\Glint\Lyrics\Artist - Title.lrc`. Replace characters invalid in filenames with an underscore. Glint checks that folder first when the track changes. Restart Glint to reload the current file.

### Discord voice

Right-click Glint and select **General → Discord voice**. Select **Connect Discord** and approve the request in Discord desktop. The public Glint application ID is included. Read [the setup guide for users and app owners](DISCORD.md) for application IDs, tester access, public client configuration and grant removal. The Discord page uses desktop RPC and the official Discord CDN. Tracked time starts when Glint observes a channel. Select the timer to sync an existing call manually. Glint keeps a local clock record to resume across restarts of the overlay. Discord controls access to voice scopes. Some accounts cannot connect until Discord grants access to the restricted scopes.

### Pages and audio devices

In **Settings → Pages**, use the arrows to reorder activities. Click a status to cycle through the available choices. **On** keeps a page in the rotation. **Off** removes it from wheel navigation. Each service has its own controls. **Restore defaults** resets the order and visibility together.

**Auto** is the default for three pages. Discord appears during a call, Battery when an accessory is present, during a power event or while pinned and Focus during a session. Drop Shelf starts on. Switch it to **Auto** to show it only when it holds files. Use **Settings → Tools** to open a tool directly even when it is idle. The last enabled page stays available if everything else is hidden. Lyrics require Spotify playback.

Hovering a secondary activity previews it temporarily. A deliberate wheel change selects the page to reopen. In Home mode the center stays blank.

In **Audio**, select any combination of active inputs and outputs. Use the bottom arrows for more devices. Select **Use default output** to follow the system again. A single remaining device can be replaced by selecting a second and deselecting the first. Choices are saved by endpoint ID in `%LOCALAPPDATA%\Glint\audio.json`. Glint leaves the system's default routing unchanged.

Open **Volume** to see one row per device. Outputs are blue and inputs are amber. Each channel has a slider and mute button. Click a name to make that channel active for the compact HUD. The gear opens Audio settings. The panel grows from one to three rows. Use the header arrows for additional groups of three. Moving a muted microphone's slider leaves it muted. The visualizer continues to follow music playback on the render device.

| Page order | Audio devices |
| --- | --- |
| ![Page controls](docs/Island-Pages.png) | ![Simulated audio devices](docs/Island-Audio.png) |

## Get started

Start `Glint.exe`. The first banner shows how to open settings. Right-click the island to choose a shape and click **Send test notification**. Open the separate `Glint-Settings.exe` for the tray icon and [local events](API.md). If Windows asks for notification access, allow it to see real alerts. The built-in test works even while the listener is off.

Right-click the overlay to open **Settings**. Move **Size** between 75% and 140% to resize either shape. The previews respond as you drag. Settings stays at your system scale so the slider stays under the pointer.

<img src="docs/Notch-Settings.png" width="448" alt="Glint appearance and notification settings">

| Gesture | Action |
| --- | --- |
| Click the bell in the player or scroll to Notifications | Show up to three recent alerts from this session |
| Move away from the panel | Keep the selected activity in compact form |
| Click a recent alert | Show its banner again |
| Hover over a banner | Pause the five-second countdown |
| Click the banner | Dismiss it in Glint only |
| Right-click the overlay, click the gear, or launch Glint again | Open settings |
| Choose **Quit** in settings | Close Glint |

Check **Settings → Privacy & security → Notifications** in Windows if access is blocked.

## Scope and privacy

- Glint reads new Windows toast notifications through [UserNotificationListener](https://learn.microsoft.com/en-us/windows/apps/design/shell/tiles-and-notifications/notification-listener). Alerts drawn entirely inside another app are outside its reach. A short-lived alert may disappear between checks.
- The optional Quiet action changes Windows Do not disturb for the session. Otherwise Windows controls its own banners. Glint leaves the taskbar layout and startup entries unchanged. The installer offers a desktop shortcut and a tray icon independently.
- Glint shows the source app's own text and icon when available. It shortens long lines. The interface is in English.
- Recent alerts stay in memory. Turning off **Notifications** in Glint clears the queue and recent list. The app saves the shape, size, Discord link preference, auto-hide, synced lyrics and notification preferences in `%LOCALAPPDATA%\Glint\preferences.ini`. Media metadata and artwork stay in memory. Glint has no analytics. Network requests cover LRCLIB matching (on by default), Discord authorization and Discord CDN profiles. The tray and local API switches are stored under `HKCU\Software\MqMrMqR\Glint`. The Discord refresh grant uses Windows Credential Manager. Windows notifications use an application logo with a Shell icon fallback. The notification listener API does not expose arbitrary sender images. A unique Discord call name matching a Discord notification title can supply an avatar as described in the setup guide.
- Glint 0.9.4 is an unsigned Windows x64 build. It was tested on Windows 11. It uses Direct2D and DirectWrite in a non-activating layered Win32 window.
