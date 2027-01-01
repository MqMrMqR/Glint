"""Run with Python 3 and the path to Glint.exe as the first argument."""
import json
import subprocess
import sys
import time


def send(executable, **fields):
    event = {"v": 1, "app": "Studio", "id": "export-1", **fields}
    result = subprocess.run(
        [executable, "--event-stdin"],
        input=json.dumps(event, ensure_ascii=False).encode("utf-8"),
        timeout=4,
    )
    if result.returncode:
        raise SystemExit(f"Glint exited with code {result.returncode}. See API.md.")


if __name__ == "__main__":
    if len(sys.argv) != 2:
        raise SystemExit("Usage: python export.py PATH_TO_GLINT_EXE")
    for value in [0, 25, 50, 75, 100]:
        send(sys.argv[1], type="progress", title="Rendering preview", progress=value)
        time.sleep(0.55)
    send(sys.argv[1], type="notify", title="Export complete", body="Preview.mp4")
