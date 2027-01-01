# Glint local events · v1

Send a notice, report progress or keep a [persistent activity](#persistent-activities) visible from a Windows desktop app. The API works offline on Windows. It requires no account or HTTP server.

<img src="docs/Island-Progress.png" width="448" alt="Glint showing an export at 65 percent">

## Send your first event

1. Start Glint 0.9.0 or later. Open **Glint Settings** and check **Allow local apps to send events (API)**. The switch starts off.
2. Start `Glint.exe` with the single argument `--event-stdin`. Write one UTF-8 JSON object without a byte order mark to standard input, close the pipe and wait for the process to exit.
3. Check the exit code. A zero means Glint queued the event. The user's full-screen, layout and notification settings can affect visibility.

```json
{"v":1,"type":"notify","app":"Studio","id":"export-1","title":"Export complete","body":"Preview.mp4"}
```

From a checkout with the standard per-user installation, try either example. For a portable install, use the full path of your extracted `Glint.exe`.

```powershell
$glint = "$env:LOCALAPPDATA\Programs\Glint\Glint.exe"
.\examples\Notify.ps1 -Glint $glint
python .\examples\export.py $glint
```

[PowerShell notification](https://github.com/MqMrMqR/Glint/blob/main/examples/Notify.ps1) · [Python progress demo](https://github.com/MqMrMqR/Glint/blob/main/examples/export.py)

## Persistent activities

Glint **0.9.4** adds `activity` to local events **v1**. Glint 0.9.3 and earlier builds of v1 support temporary notices only. Check the running window for support, since it also reflects the user's opt-in. The [Python example](https://github.com/MqMrMqR/Glint/blob/main/examples/activity.py) does this on each send using only the Windows API and the Python standard library.

| Empty center | Music in the center |
| :---: | :---: |
| <img src="docs/Island-Activity.png" width="272" alt="Drawing with an Eraser shortcut in the center"> | <img src="docs/Notch-Bridge.png" width="500" alt="Drawing and its shortcut beside the music player"> |

### Try it

Enable **Allow local apps to send events (API)** in **Glint Settings**. With a compatible overlay running, run the demo from the repository root.

```powershell
python examples/activity.py
```

The demo shows a shortcut, renews the mode after five seconds, changes it and dismisses it. Start or pause music during the demo to see Glint move the same label.

### Start or update

Choose a stable `app` and `id`. Use one pair for a mode and its shortcuts. Replace the example text with your own. Glint treats every title as display text.

```json
{"v":1,"type":"activity","app":"Studio","id":"tool","title":"Drawing","layout":"adaptive","ttlMs":15000,"hint":"Eraser","body":"E","hintMs":1850}
```

The **title** stays visible. **hint** and **body** fade together after about 1.85 seconds. A body alone can show the key that entered the mode. Changes replace the previous shortcut in the same slot.

```json
{"v":1,"type":"activity","app":"Studio","id":"tool","title":"Editing","layout":"adaptive","ttlMs":15000,"body":"Tab","hintMs":1850}
```

### Renew without replaying a shortcut

Send just the current title and lease fields on a timer. For a 15-second lease, send this every **five seconds** without an update. Run the timer and synchronous sends on a worker thread. Sending the same title without `hint`, `body` or `hintMs` only extends the lease. It leaves any live shortcut on its original timer. To show a new shortcut, include it explicitly.

```json
{"v":1,"type":"activity","app":"Studio","id":"tool","title":"Editing","layout":"adaptive","ttlMs":15000}
```

The lease counts from the last accepted update. If the sender exits unexpectedly, Glint removes the activity when the lease expires. Activities live in memory, make no sound and never enter notification history. On a Glint restart the next accepted renewal restores the current title.

### End silently

Stop the renewal timer and dismiss the pair when the mode ends or your app exits. For a neutral tool such as a pointer, start with no activity and return to it by dismissing. A separate command can still send a temporary `notify`.

```json
{"v":1,"type":"dismiss","app":"Studio","id":"tool"}
```

The same pair identifies one item across all event types. A `notify` or `progress` with that pair replaces the activity. Give independent commands a different ID if the mode should stay active.

### Placement and visibility

- **Adaptive** uses the full idle center in both Dynamic Island and Notch. A blank center, including Home, is available.
- **Merge** updates the same pair in place. **Bridge** places a label beside an occupied center. Glint recalculates placement when media, calls, tools and alerts change. Only `adaptive` is a wire value. Merge and Bridge describe the results.
- With multiple senders, older live activities keep their order. The compact view has two side slots. Temporary system events take priority there. Waiting activities keep their own deadlines.
- Auto-hide can reveal a new mode or shortcut briefly. Heartbeats never reveal it. Full-screen hiding, Windows reduced motion and the user's notification layout remain in effect. Turning off local events removes the capability, queued events and local display data.
- Glint never returns another app's content or placement to a sender. An acknowledgment only reports queue acceptance.

### Discover support on Windows

1. Find the receiver using `FindWindowW(L"Glint.NotificationOverlay.v1", NULL)`.
2. On that HWND, check `GetPropW(hwnd, L"Glint.LocalEvents.Activity.v1") == (HANDLE)1`. Glint advertises this property only while local events are enabled. A missing window, missing property or rejection can mean the feature is unavailable. Fall back to your own UI or send one legacy notice for an explicit command. Never turn a heartbeat into a stream of notifications.
3. Use the [v1 transport](#native-transport) below. The sender must never set the property. Recheck the HWND and property after restarts and permission changes. A positive probe does not guarantee acceptance.

## Temporary notices and progress

Send each object in a separate invocation. Reuse the same case-sensitive `app` and `id` pair to replace a previous message in the recent list. Active updates refresh its display time. A dismiss for an unknown pair is harmless.

```json
{"v":1,"type":"progress","app":"Studio","id":"export-1","title":"Rendering preview","body":"Preview.mp4","progress":65}
```

```json
{"v":1,"type":"dismiss","app":"Studio","id":"export-1"}
```

## Event fields

| Field | Rules |
| --- | --- |
| `v` | Required integer, currently `1` |
| `type` | Required string, `notify`, `progress`, `activity` or `dismiss` |
| `app` | Required display name, 1–40 characters |
| `id` | Required key, 1–64 ASCII letters, digits, underscores, periods or hyphens |
| `title` | Required for notify, progress and activity, 1–96 characters |
| `body` | Optional for notify, progress and activity, 1–240 characters. For activities this is a transient key label. |
| `progress` | Required only for progress, an integer from 0 to 100 |
| `layout` | Activity only. Defaults to `"adaptive"`, the only accepted value |
| `ttlMs` | Activity only. Integer from 1 to 60000 milliseconds, default 15000 |
| `hint` | Activity only. Optional transient action label, 1–96 characters |
| `hintMs` | Activity with hint or body only. Integer from 1 to 60000 milliseconds, default 1850, capped at the lease duration |

Dismiss accepts only the first four fields. Unknown keys, empty strings after trimming, embedded control characters and bidirectional overrides are rejected. Lengths count Unicode scalar values. Limit the entire encoded object to 4,096 bytes. The display may shorten long text.

## Process result

| Code | Meaning | Suggested action |
| --- | --- | --- |
| 0 | Accepted | Continue |
| 2 | Invalid request | Check encoding, argument count, fields and size |
| 3 | Glint is closed | Ask the user to start the overlay |
| 4 | Disabled, rejected or busy | Check the opt-in and slow down updates |
| 5 | Windows delivery failed or timed out | Check the desktop session and process integrity levels |

For direct argument APIs, `[path, "--event", json_string]` also works. Pass the JSON as one argument. Prefer standard input to avoid shell quoting and exposing content in process listings. Keep updates to a few per second. Across all senders Glint accepts at most 24 messages per second and buffers up to 16 pending messages. Newer queued updates for the same pair can supersede older ones.

## Trust and privacy

The switch permits apps on the same interactive desktop to submit display text. The app label is self-reported. Any eligible local program can imitate that label or replace a matching local event. Glint prefixes temporary notices with **Local** and marks activities with a blue dot. Never include secrets or rely on these messages to authenticate a sender. The API cannot execute commands, read notifications, control playback or dismiss Windows alerts.

## Native transport

The CLI forwards the object via `WM_COPYDATA` to the window class `Glint.NotificationOverlay.v1`. Native senders may send the same bytes with `dwData = 0x474c4901`, `cbData` equal to the byte length and no trailing NUL. Use a synchronous `SendMessageTimeoutW` call with a bounded timeout and keep the buffer alive until the call returns. Glint checks permission on receipt and again before applying the queue. A return value of `1` means accepted. Prefer the CLI for compatibility.
