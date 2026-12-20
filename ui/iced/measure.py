"""Linux desktop smoke test. Only the native host is counted in PSS."""
import json
import os
from pathlib import Path
from statistics import median
import subprocess
import sys
import tempfile
import time

BINARY = Path(__file__).resolve().parent / "target/release/weft-iced"
PROBE = r"""#!/bin/sh
set -eu
test -t 0 && test -t 1
test -z "${WEFT_AUTO_GL:-}"
sleep 1
printf '\033[36mweft\033[0m  ~/workspace  \033[32mmain\033[0m\n'
stty size
touch "ready-$$"
while [ ! -e start ]; do sleep 0.2; done
awk 'BEGIN {for(i=1;i<=20000;i++) print i, "GET /api/items 200 OK"}'
printf '\033[32mReady\033[0m\n'
touch "done-$$"
exec cat
"""


def sample(pid):
    root = Path(f"/proc/{pid}")
    lines = (root / "smaps_rollup").read_text().splitlines()
    pss = next(int(line.split()[1]) for line in lines if line.startswith("Pss:"))
    fields = (root / "stat").read_text().split()
    cpu = sum(map(int, fields[13:15])) / os.sysconf("SC_CLK_TCK")
    return pss / 1024, cpu


def measure(binary=BINARY):
    with tempfile.TemporaryDirectory() as directory:
        root = Path(directory)
        # Launch from a different folder so the probe also checks that all
        # three panes honor the configured starting directory.
        profile = root / "iced"
        profile.mkdir()
        (profile / "settings.json").write_text(
            json.dumps({"startup_directory": directory}), encoding="utf-8"
        )
        probe = root / "probe"
        probe.write_text(PROBE)
        probe.chmod(0o700)
        # Automatic selection follows the host's installed/login shell, not
        # the inherited SHELL variable. Pin the probe for all three PTYs.
        config = root / "config.toml"
        config.write_text(
            f"[terminal]\nshell = {json.dumps(str(probe), ensure_ascii=False)}\n",
            encoding="utf-8",
        )
        env = dict(os.environ, WEFT_DATA_DIR=directory, WEFT_CONFIG=str(config))
        app = subprocess.Popen([binary, "--three"], cwd=profile, env=env)
        try:
            for phase in ("ready", "done"):
                deadline = time.monotonic() + 20
                peak = 0
                while len(list(root.glob(f"{phase}-*"))) != 3:
                    if app.poll() is not None or time.monotonic() > deadline:
                        raise RuntimeError(f"Three PTYs did not reach {phase}")
                    peak = max(peak, sample(app.pid)[0])
                    time.sleep(0.1)
                if phase == "done":
                    elapsed = time.monotonic() - output_start
                    consumed = sample(app.pid)[1] - output_cpu
                    print(f"60,000 lines written to PTYs in {elapsed:.2f}s, "
                          f"host CPU {consumed:.2f}s during writes")
                time.sleep(1)
                _, cpu = sample(app.pid)
                start = time.monotonic()
                samples = []
                for _ in range(30):
                    time.sleep(0.2)
                    mem, end_cpu = sample(app.pid)
                    samples.append(mem)
                usage = (end_cpu - cpu) * 100 / (time.monotonic() - start)
                print(f"{phase}: median {median(samples):.1f} MiB, sampled peak "
                      f"{max(peak, max(samples)):.1f} MiB, idle CPU {usage:.2f}%")
                if phase == "ready":
                    output_cpu = sample(app.pid)[1]
                    output_start = time.monotonic()
                    (root / "start").touch()
        finally:
            app.terminate()
            app.wait(timeout=5)


if __name__ == "__main__":
    measure(Path(sys.argv[1]).resolve() if len(sys.argv) > 1 else BINARY)
