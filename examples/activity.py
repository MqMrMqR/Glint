"""Glint local events v1 for Windows. Only the Python standard library is needed."""
import ctypes as C
from ctypes import wintypes as W
import json
import time


class CopyData(C.Structure):
    _fields_ = [("dwData", C.c_size_t), ("cbData", W.DWORD), ("lpData", C.c_void_p)]


user32 = C.WinDLL("user32", use_last_error=True)
find = user32.FindWindowW
find.argtypes = [W.LPCWSTR, W.LPCWSTR]
find.restype = W.HWND
prop = user32.GetPropW
prop.argtypes = [W.HWND, W.LPCWSTR]
prop.restype = W.HANDLE
send_timeout = user32.SendMessageTimeoutW
send_timeout.argtypes = [
    W.HWND, W.UINT, W.WPARAM, W.LPARAM, W.UINT, W.UINT, C.POINTER(C.c_size_t)
]
send_timeout.restype = C.c_ssize_t


def receiver():
    """Rediscover the opt-in and HWND every time, including after a restart."""
    hwnd = find("Glint.NotificationOverlay.v1", None)
    if hwnd and prop(hwnd, "Glint.LocalEvents.Activity.v1") == 1:
        return hwnd
    return None


def _send(event):
    hwnd = receiver()
    if not hwnd:
        return False
    raw = json.dumps(event, ensure_ascii=False, separators=(",", ":")).encode("utf-8")
    if len(raw) > 4096:
        raise ValueError("Glint accepts at most 4096 UTF-8 bytes")
    data = C.create_string_buffer(raw, len(raw))
    packet = CopyData(0x474C4901, len(raw), C.addressof(data))
    result = C.c_size_t()
    # WM_COPYDATA, SMTO_BLOCK | SMTO_ABORTIFHUNG | SMTO_ERRORONEXIT.
    ok = send_timeout(hwnd, 0x004A, 0, C.addressof(packet), 0x23, 250, C.byref(result))
    return bool(ok and result.value == 1)


def activity(app, item_id, title, *, hint=None, body=None, ttl_ms=15000, hint_ms=1850):
    """Send a mode change or renew the same title without a shortcut."""
    event = dict(v=1, type="activity", app=app, id=item_id, title=title,
                 layout="adaptive", ttlMs=ttl_ms)
    if hint:
        event["hint"] = hint
    if body:
        event["body"] = body
    if hint or body:
        event["hintMs"] = hint_ms
    return _send(event)


def dismiss(app, item_id):
    return _send(dict(v=1, type="dismiss", app=app, id=item_id))


if __name__ == "__main__":
    # In an application, run sends on a worker and use your own stable pair.
    pair = ("Studio Demo", "tool")
    if not activity(*pair, "Drawing", hint="Eraser", body="E"):
        raise SystemExit("Start a compatible Glint build and enable local events in Glint Settings.")
    try:
        time.sleep(5)
        if not activity(*pair, "Drawing"):
            raise SystemExit("Glint did not accept the renewal.")
        time.sleep(1)
        if not activity(*pair, "Editing", body="Tab"):
            raise SystemExit("Glint did not accept the change.")
        time.sleep(3)
    finally:
        dismiss(*pair)
