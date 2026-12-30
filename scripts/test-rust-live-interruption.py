"""Exercise interrupted Classic dashboard restores using disposable Grafana images."""

import json
import runpy
import secrets
import shlex
import signal
import subprocess
import tempfile
import threading
import time
from http.server import BaseHTTPRequestHandler, HTTPServer
from pathlib import Path


guards = runpy.run_path(str(Path(__file__).with_name("test-rust-live-write-guards.py")))
CLI = guards["CLI"]
grafana = guards["grafana"]
SAVE = "/api/dashboards/db"


def exercise(version, request, password, root, mode, landed):
    case = f"{mode}-{'saved' if landed else 'dropped'}"
    directory = root / case
    source = directory / "source"
    source.mkdir(parents=True)
    uids = [f"{case}-{number}" for number in range(1, 4)]

    def read(uid):
        status, data = request("GET", "/api/dashboards/uid/" + uid)
        assert status == 200, (uid, status)
        return json.loads(data)["dashboard"]

    originals = {}
    for uid in uids:
        seed = {"dashboard": {"uid": uid, "title": uid, "panels": [], "schemaVersion": 41}}
        assert request("POST", SAVE, json.dumps(seed))[0] == 200
        originals[uid] = read(uid)
        candidate = dict(originals[uid], title=uid + " changed")
        (source / f"{uid}.json").write_text(json.dumps({"dashboard": candidate}))

    writes = []
    interrupted = threading.Event()
    release = threading.Event()

    class Handler(BaseHTTPRequestHandler):
        def log_message(self, *args):
            pass

        def forward(self):
            body = self.rfile.read(int(self.headers.get("Content-Length", 0)))
            if self.command != "GET":
                writes.append(json.loads(body)["dashboard"]["uid"])
                assert self.command == "POST" and self.path == SAVE
                if len(writes) == 2:
                    if landed:
                        assert request("POST", SAVE, body)[0] == 200
                    interrupted.set()
                    # Leave the response pending until the CLI times out or is killed.
                    if mode != "disconnect":
                        release.wait(15)
                    return
            status, data = request(self.command, self.path, body, self.headers["Authorization"])
            self.send_response(status)
            self.send_header("Content-Type", "application/json")
            self.end_headers()
            self.wfile.write(data)

        do_GET = do_POST = do_PUT = do_PATCH = do_DELETE = forward

    def command(*args):
        return [str(CLI), "dashboard", *args, "--url", f"http://127.0.0.1:{server.server_port}"]

    env = {"HOME": str(directory), "GRAFANA_USERNAME": "admin", "GRAFANA_PASSWORD": password}
    saved = uids[:2 if landed else 1]

    def diff(path, different):
        result = subprocess.run(
            command("diff", path, "--ignore-version", "--json"),
            env=env, cwd=directory, text=True, capture_output=True, timeout=15,
        )
        assert result.returncode == 1, (result.returncode, result.stderr)
        report = json.loads(result.stdout)
        rows = {row["identity"]: row["status"] for row in report["rows"]}
        assert rows == {uid: "different" if uid in different else "same" for uid in uids}, rows

    with HTTPServer(("127.0.0.1", 0), Handler) as server:
        thread = threading.Thread(target=server.serve_forever)
        thread.start()
        try:
            if mode == "disconnect" and not landed:
                directory.chmod(0o500)
                try:
                    denied = subprocess.run(command("restore", source, "--yes"),
                                            env=env, cwd=directory, text=True,
                                            capture_output=True, timeout=15)
                    assert denied.returncode == 1 and "--backup-dir" in denied.stderr, denied.stderr
                    assert not writes and not list(directory.glob("before-*"))
                finally:
                    directory.chmod(0o700)
            with subprocess.Popen(
                command("restore", source, "--yes", "--timeout", "2"),
                env=env, cwd=directory, text=True, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
            ) as process:
                try:
                    if mode == "kill":
                        assert interrupted.wait(10)
                        process.kill()
                    _, error = process.communicate(timeout=12)
                finally:
                    release.set()
                    if process.poll() is None:
                        process.kill()
                assert process.returncode == (-signal.SIGKILL if mode == "kill" else 1), error
                assert interrupted.is_set() and writes == uids[:2], (writes, error)
                assert "Saved 3 existing dashboards" in error, error
                if mode != "kill":
                    assert uids[1] in error and "not attempted: 1" in error, error
                    suggestion = next(line.strip() for line in error.splitlines()
                                      if line.strip().startswith("grafana-util dashboard diff "))
                    parts = shlex.split(suggestion)[2:]
                    assert "--yes" not in parts and "--ignore-version" in parts
                    check = subprocess.run(command(*parts, "--json"), env=env, cwd=directory,
                                           text=True, capture_output=True, timeout=15)
                    assert check.returncode == 1, check.stderr
                    assert {r["identity"] for r in json.loads(check.stdout)["rows"]
                            if r["status"] == "same"} == set(saved)

            backup, = directory.glob("before-*")
            snapshots = [json.loads(p.read_text())["dashboard"] for p in backup.rglob("*.json")]
            assert {doc["uid"]: doc for doc in snapshots} == originals
            for uid in uids:
                live = read(uid)
                assert live["title"] == (uid + " changed" if uid in saved else uid)
                assert live["version"] == originals[uid]["version"] + int(uid in saved)
            diff(source, set(uids) - set(saved))
            diff(backup, saved)
            assert writes == uids[:2]
            print(version, case, "verified backup, readback and both diffs", flush=True)
        finally:
            server.shutdown()
            thread.join()


if __name__ == "__main__":
    if not __debug__:
        raise SystemExit("Disable Python optimization to run the assertions.")
    base = Path("/tmp/codex/grafana-utils/live-interruption")
    base.mkdir(parents=True, exist_ok=True)
    for tag in ("12.0.0", "12.0.10", "12.4.18", "13.4.1"):
        secret = secrets.token_hex(16)
        prefix = time.strftime("%Y%m%dT%H%M%SZ-", time.gmtime()) + tag + "-"
        with tempfile.TemporaryDirectory(dir=base, prefix=prefix) as tmp:
            with grafana(tag, secret) as (send, _):
                for failure in ("disconnect", "timeout", "kill"):
                    for committed in (False, True):
                        exercise(tag, send, secret, Path(tmp), failure, committed)
