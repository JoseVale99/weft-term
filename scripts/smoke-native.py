"""Start the real desktop in a fresh profile and check the rendered frame."""
from contextlib import contextmanager
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time

binary = Path(sys.argv[1]).resolve(strict=True)
if os.name == "nt":
    # PE optional header, Subsystem field (same offset for PE32 and PE32+).
    with binary.open("rb") as exe:
        exe.seek(0x3C)
        pe = int.from_bytes(exe.read(4), "little")
        exe.seek(pe + 24 + 68)
        subsystem = int.from_bytes(exe.read(2), "little")
        if subsystem != 2:
            raise RuntimeError(f"Expected Windows GUI subsystem (2), got {subsystem}")

@contextmanager
def temporary_profile():
    profile = tempfile.TemporaryDirectory()
    try:
        yield profile.name
    finally:
        # On Windows the console host can briefly hold the working directory
        # after the GUI process exits. Never suppress a persistent lock.
        for attempt in range(51):
            try:
                profile.cleanup()
                break
            except PermissionError:
                if os.name != "nt" or attempt == 50:
                    raise
                time.sleep(0.1)


with temporary_profile() as folder:
    root = Path(folder)
    config = root / "config.toml"
    shell = "cmd.exe" if os.name == "nt" else "/bin/sh"
    config.write_text(
        f"[terminal]\nshell = {json.dumps(shell)}\n", encoding="utf-8"
    )
    env = dict(os.environ, WEFT_DATA_DIR=folder, WEFT_CONFIG=str(config))
    proc = subprocess.Popen([binary, "--single", "--capture"], cwd=root, env=env)
    try:
        frame = root / "weft-preview.ppm"
        for _ in range(120):
            if proc.poll() is not None:
                raise RuntimeError(f"Desktop exited with {proc.returncode}")
            if frame.exists():
                header = frame.read_bytes().split(b"\n", 3)
                if len(header) == 4:
                    w, h = map(int, header[1].split())
                    if len(header[3]) == w * h * 3 and len(set(header[3])) > 12:
                        print(f"Rendered {w}x{h} on {sys.platform}")
                        break
            time.sleep(0.25)
        else:
            raise RuntimeError("No complete rendered frame")
    finally:
        proc.terminate()
        proc.wait(timeout=10)
