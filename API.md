# Glint local events · v1

Send a status update, replace it with progress or dismiss it from any desktop program that can launch a process. The API works offline on Windows. It requires no account or HTTP server.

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

## Update one activity

Send each object in a separate invocation. Reuse the same case-sensitive `app` and `id` pair to replace a previous message in the recent list. Active updates refresh its display time. A dismiss for an unknown pair is harmless.

```json
{"v":1,"type":"progress","app":"Studio","id":"export-1","title":"Rendering preview","body":"Preview.mp4","progress":65}
```

```json
{"v":1,"type":"dismiss","app":"Studio","id":"export-1"}
```

| Field | Rules |
| --- | --- |
| `v` | Required integer, currently `1` |
| `type` | Required string, `notify`, `progress` or `dismiss` |
| `app` | Required display name, 1–40 characters |
| `id` | Required key, 1–64 ASCII letters, digits, underscores, periods or hyphens |
| `title` | Required for notify and progress, 1–96 characters |
| `body` | Optional for notify and progress, 1–240 characters |
| `progress` | Required only for progress, an integer from 0 to 100 |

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

The switch permits apps on the same interactive desktop to submit display text. The app label is self-reported. Any eligible local program can imitate that label or replace a matching local event. Glint prefixes local events with **Local**. Never include secrets or rely on these messages to authenticate a sender. The API cannot execute commands, read notifications, control playback or dismiss Windows alerts.

The CLI forwards the object via `WM_COPYDATA` to the window class `Glint.NotificationOverlay.v1`. Native senders may send the same bytes with `dwData = 0x474c4901`, `cbData` equal to the byte length and no trailing NUL. Use a synchronous call with a bounded timeout. A return value of `1` means accepted. Prefer the CLI for compatibility.
