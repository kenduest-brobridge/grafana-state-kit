"""Exercise interruption and contact-point recovery with disposable real Grafana."""

import json
import runpy
import secrets
import shlex
import subprocess
import tempfile
import threading
import time
from http.server import BaseHTTPRequestHandler, HTTPServer
from pathlib import Path

helpers = runpy.run_path(str(Path(__file__).with_name("test-rust-live-write-guards.py")))
CLI = helpers["CLI"]
CONTACTS = "/api/v1/provisioning/contact-points"


def exercise(version, request, password, root):
    source = root / "team's contacts"
    source.mkdir(mode=0o700)
    writes = []
    ids = ["batch-a", "batch-b", "batch-c"]

    def point(uid, label):
        return dict(uid=uid, type="email", name=uid,
                    settings={"addresses": label + "@example.invalid"})

    def send(verb, path, payload):
        status, _ = request(verb, path, json.dumps(payload))
        assert status in (200, 201, 202), (verb, path, status)

    def addresses():
        status, data = request("GET", CONTACTS)
        assert status == 200
        result = {row["uid"]: row["settings"]["addresses"] for row in json.loads(data)
                  if row["uid"] in ids}
        return [result[uid].split("@")[0] for uid in ids]

    for uid in ids:
        send("POST", CONTACTS, point(uid, "old"))
        (source / (uid + ".json")).write_text(json.dumps(point(uid, "wanted")))

    contact_reads = []

    class Handler(BaseHTTPRequestHandler):
        def log_message(self, *args):
            pass

        def forward(self):
            if self.command == "GET" and self.path.split("?")[0] == CONTACTS:
                contact_reads.append(len(writes))
            body = self.rfile.read(int(self.headers.get("Content-Length", 0)))
            status, data = request(self.command, self.path, body, self.headers["Authorization"])
            if self.command != "GET":
                writes.append(self.path)
                if len(writes) == 1:
                    send("PUT", CONTACTS + "/batch-b", point("batch-b", "concurrent"))
            self.send_response(status)
            self.send_header("Content-Type", "application/json")
            self.end_headers()
            self.wfile.write(data)

        do_GET = do_PUT = do_POST = do_DELETE = forward

    with HTTPServer(("127.0.0.1", 0), Handler) as server:
        def cli(*args):
            return subprocess.run([
                str(CLI), "alert", *args, "--url", f"http://127.0.0.1:{server.server_port}",
            ], cwd=root, env={
                "HOME": str(root), "GRAFANA_USERNAME": "admin", "GRAFANA_PASSWORD": password,
            }, text=True, capture_output=True, timeout=45)

        thread = threading.Thread(target=server.serve_forever)
        thread.start()
        try:
            args = ["import", source, "--overwrite"]
            denied = cli(*args)
            assert denied.returncode != 0 and "--if-match" in denied.stderr and not writes, denied.stderr
            contact_reads.clear()
            preview = cli(*args, "--dry-run", "--json")
            assert preview.returncode == 0 and not writes, preview.stderr
            assert contact_reads == [0], contact_reads
            saved = root / "preview.json"
            saved.write_text(preview.stdout)
            # The input can be read-only. An unwritable backup destination must stop all PUTs.
            readonly = root / "readonly"
            readonly.mkdir(mode=0o500)
            source.chmod(0o500)
            try:
                result = cli(*args, "--if-match", "@preview.json",
                             "--backup-dir", readonly / "before")
                assert result.returncode == 1 and "--backup-dir" in result.stderr, result.stderr
                assert not writes and not list(readonly.iterdir())
            finally:
                readonly.chmod(0o700)
            contact_reads.clear()
            result = cli(*args, "--if-match", "@preview.json", "--backup-dir", "prior")
            source.chmod(0o700)
            print(version, "race", result.returncode, writes, addresses(), flush=True)
            assert result.returncode == 1 and "batch-b" in result.stderr, result.stderr
            assert writes == [CONTACTS + "/batch-a"]
            assert contact_reads == [0, 0, 1], contact_reads
            assert addresses() == ["wanted", "concurrent", "old"]
            assert (root / "prior/index.json").is_file()
            hint = next(line.strip() for line in result.stderr.splitlines()
                        if line.strip().startswith("grafana-util alert diff "))
            assert cli(*shlex.split(hint)[2:]).returncode == 1
            assert cli("restore", "prior", "--json").returncode == 0
            assert len(writes) == 1
            # Inspect actual diff output, including unknown keys and custom headers.
            changed = point(ids[1], "local")
            changed["settings"].update({"headers": {"x-private": "sample-value"}, "customKey": 1})
            (source / "batch-b.json").write_text(json.dumps(changed))
            for flags in ([], ["--json"]):
                result = cli("diff", source, *flags)
                assert result.returncode == 1 and "settings.addresses" in result.stdout
                assert all(s not in result.stdout + result.stderr for s in
                           ["x-private", "sample-value", "customKey", "@example.invalid"])
                if flags:
                    row = next(r for r in json.loads(result.stdout)["rows"] if r["identity"] == ids[1])
                    assert row["unknownChangedFieldCount"] == 1
                    assert "settings.headers" in row["changedFields"]
            mixed = root / "mixed backup"
            contacts = mixed / "contact-points"
            contacts.mkdir(parents=True)
            templates = mixed / "templates"
            templates.mkdir()
            (contacts / "new.json").write_text(json.dumps(point("new-email", "new")))
            (templates / "missing.json").write_text(json.dumps(dict(name="missing", template="test")))
            for flags in ([], ["--yes"]):
                result = cli("import", mixed, "--missing-only", *flags)
                assert result.returncode == 1 and "template" in result.stderr, result.stderr
                hint = next(line.strip() for line in result.stderr.splitlines()
                            if line.strip().startswith("grafana-util alert import "))
                parts = shlex.split(hint)[2:]
                assert "--yes" not in parts and "--missing-only" in parts
                assert cli(*parts).returncode == 0
            assert len(writes) == 1
            print(version, "read-only input, backup refusal, diff, mixed preview passed", flush=True)
        finally:
            server.shutdown()
            thread.join()


if __name__ == "__main__":
    if not __debug__:
        raise SystemExit("Assertions required")
    base = Path("/tmp/codex/grafana-utils/live-alert-recovery")
    base.mkdir(parents=True, exist_ok=True)
    for tag in ("13.4.1", "12.0.0", "12.0.10", "12.4.18"):
        secret = secrets.token_hex(16)
        prefix = time.strftime("%Y%m%dT%H%M%SZ-", time.gmtime()) + tag + "-"
        with tempfile.TemporaryDirectory(dir=base, prefix=prefix) as tmp:
            with helpers["grafana"](tag, secret) as (send_request, _):
                exercise(tag, send_request, secret, Path(tmp))
