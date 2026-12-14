"""Compare Linux desktop binaries with isolated copies of a Laravel/Vite app."""
from pathlib import Path
import os
import signal
import shutil
import socket
import subprocess
import sys
import tempfile
import time
from statistics import median
from measure import sample, BINARY


def children(pid):
    for task in Path(f"/proc/{pid}/task").glob("*/children"):
        try:
            ids = task.read_text().split()
        except OSError:
            continue
        for child in map(int, ids):
            yield child
            yield from children(child)


def ready(port):
    try:
        with socket.create_connection(("127.0.0.1", port), .3):
            return True
    except OSError:
        return False


def run(app, source):
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        work = root / "project"
        shutil.copytree(source, work, symlinks=True,
                        ignore=shutil.ignore_patterns(".git", ".env*", "hot", ".vite", "logs", ".npmrc"))
        (work / "storage/logs").mkdir(parents=True, exist_ok=True)
        ports = []
        for _ in range(2):
            with socket.socket() as sock:
                sock.bind(("127.0.0.1", 0))
                ports.append(sock.getsockname()[1])
        assert ports[0] != ports[1]
        probe = root / "probe"
        probe.write_text(f"""#!/bin/sh
set -eu
test -t 0
if mkdir ../php 2>/dev/null; then
    exec php artisan serve --no-reload --host=127.0.0.1 --port={ports[0]} --tries=1
elif mkdir ../npm 2>/dev/null; then
    exec npm run dev -- --host 127.0.0.1 --strictPort --port {ports[1]}
else
    touch ../third
    exec /bin/sh -i
fi
""")
        probe.chmod(0o700)
        env = dict(os.environ, SHELL=str(probe), WEFT_DATA_DIR=tmp,
                   WEFT_CONFIG=str(root / "config.toml"), APP_ENV="local")
        process = subprocess.Popen([app, "--three"], cwd=work, env=env)
        try:
            for _ in range(160):
                if (root / "third").exists() and all(map(ready, ports)):
                    break
                if process.poll() is not None:
                    raise RuntimeError("Weft exited")
                time.sleep(.25)
            else:
                raise RuntimeError(f"Listeners: {list(map(ready, ports))}")
            time.sleep(5)
            start = time.monotonic()
            cpu = sample(process.pid)[1]
            host, total = [], []
            breakdown = {}
            for _ in range(40):
                time.sleep(.25)
                host.append(sample(process.pid)[0])
                extra = 0
                groups = {}
                for pid in set(children(process.pid)):
                    try:
                        name = Path(f"/proc/{pid}/comm").read_text().strip()
                        amount = sample(pid)[0]
                        extra += amount
                        groups[name] = groups.get(name, 0) + amount
                    except (OSError, StopIteration):
                        continue
                for name, amount in groups.items():
                    breakdown.setdefault(name, []).append(amount)
                total.append(host[-1] + extra)
            usage = (sample(process.pid)[1] - cpu) * 100 / (time.monotonic() - start)
            assert all(map(ready, ports))
            print({name: round(median(values), 1) for name, values in breakdown.items()})
            print(f"{app.name}: Weft {median(host):.1f} MiB, tree {median(total):.1f} MiB, "
                  f"tree peak {max(total):.1f} MiB, host CPU {usage:.2f}%")
        finally:
            owned = []
            for pid in set(children(process.pid)):
                try:
                    if (Path(f"/proc/{pid}/cwd").resolve()).is_relative_to(work):
                        owned.append(os.pidfd_open(pid))
                except OSError:
                    continue
            for sig in (signal.SIGTERM, signal.SIGKILL):
                for fd in owned:
                    try:
                        signal.pidfd_send_signal(fd, sig)
                    except ProcessLookupError:
                        pass
                time.sleep(.5)
            for fd in owned:
                os.close(fd)
            process.terminate()
            process.wait(timeout=5)
            for _ in range(30):
                if not any(map(ready, ports)):
                    break
                time.sleep(.1)
            assert not any(map(ready, ports)), "A test server did not shut down"


if __name__ == "__main__":
    run(Path(sys.argv[2]).resolve() if len(sys.argv) > 2 else BINARY, Path(sys.argv[1]))
