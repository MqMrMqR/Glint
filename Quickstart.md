# Your first minute with Glint

## Start

- **Installer** • Run `Glint-Setup-x64.msi`. Choose a desktop shortcut and a tray icon independently. Both are optional. Start **Glint** and **Glint Settings** from the Start menu.
- **Portable** • Extract the entire ZIP to a folder you can write to. Keep `Glint.exe` and `Glint-Settings.exe` together. Run `Glint.exe`. The portable app uses the same per-user settings as the installed version.

The first banner explains how to open settings. **Right-click the island** at the top of the primary display. You can also open **Glint Settings** from Start or run `Glint-Settings.exe`. Open **General** for the full appearance panel. Use **Test alert** to preview a notification.

## Choose what appears when idle

Open **General → Idle**. **Blank** is the default black island. **Home** keeps the center black and places activities beside it. **Hide** slides the island above the screen when idle. Hover near its saved top edge to reveal it. **Clock** shows the time instead. Keep **Auto-hide** off to leave ongoing playback and calls visible.

## Try a song

1. Start a track in Spotify or a supported browser. Hover over the cover to expand it.
2. Scroll over the player to switch pages. Move away to keep that page in compact form.
3. Open **Islands** and set **Synced lyrics** to **Full** to follow Spotify lyrics next to the player.
4. Drag the compact island horizontally. Slow down near the middle to center it. Drag a side island to adjust the gap or change sides. Press Esc to cancel or use **Islands → Reset positions**.

Synced lyrics are on by default. For Spotify tracks without a matching local lyrics file, Glint can send the title, artist, album and duration to LRCLIB. Turn off **Synced lyrics** to disable online matching. Choose **Behavior → Lyric emphasis** to change how the active word looks.

## Check your batteries

Right-click the island and open **Tools → Battery → View battery**. Connect a mouse, keyboard, headset or controller that reports its charge to Windows. Click a device to follow it in the compact island. Click it again to return to the lowest battery. Use **Pinned** for continuous display.

An **≈** marks an estimate from nearby AirPods broadcasts. Open the case near the PC for a fresh reading. Turn off **Nearby AirPods** to use Windows readings only. Some accessories only share battery levels with their own software.

## Make it yours

| To do this | Open |
| --- | --- |
| Choose Dynamic Island or Notch, change size, enable Auto-hide | General |
| Show the island in full screen, tune the magnetic edge, change chimes | Behavior |
| Move, hide or automatically show an activity | Pages |
| Pick a microphone, speakers or multiple devices | Audio |
| Start a timer, change the low battery threshold or manage Drop Shelf | Tools |
| Show the system tray icon or allow [local app events](API.md) | Glint Settings |

If the island disappears, leave full screen and bring the pointer to the top near its saved position. Launching Glint a second time opens settings. Allow notification access if Windows prompts you. Discord voice requires a separate [Discord authorization](DISCORD.md) and eligibility for restricted scopes.

**Quit** in General closes the overlay. Closing Glint Settings only closes that window. Quit ends any focus session and releases temporary file references. The original files stay in place.
