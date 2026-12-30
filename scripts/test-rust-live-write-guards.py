"""Test Classic contact secrets and native v2 races with disposable Grafana images."""

import base64
import json
import secrets
import subprocess
import tempfile
import threading
import time
from contextlib import contextmanager
from http.client import HTTPConnection
from http.server import BaseHTTPRequestHandler, HTTPServer
from pathlib import Path


CLI = Path(__file__).resolve().parents[1] / "rust/target/debug/grafana-util"
COLLECTION = "/apis/dashboard.grafana.app/v2/namespaces/default/dashboards"
NAME = "missing-only-race"
ITEM = f"{COLLECTION}/{NAME}"
RESOURCE = {
    "apiVersion": "dashboard.grafana.app/v2",
    "kind": "Dashboard",
    "metadata": {"name": NAME, "namespace": "default"},
    "spec": {
        "title": "Import candidate",
        "cursorSync": "Off",
        "elements": {},
        "layout": {"kind": "GridLayout", "spec": {"items": []}},
        "annotations": [],
        "variables": [],
    },
}


@contextmanager
def grafana(version, password):
    container = subprocess.check_output([
        "docker", "run", "--pull=never", "-d", "--rm", "-p", "127.0.0.1::3000",
        "-e", f"GF_SECURITY_ADMIN_PASSWORD={password}",
        "-e", "GF_PLUGINS_PREINSTALL_DISABLED=true",
        "-e", "GF_ANALYTICS_REPORTING_ENABLED=false",
        "-e", "GF_ANALYTICS_CHECK_FOR_UPDATES=false",
        f"grafana/grafana:{version}",
    ], text=True).strip()
    try:
        address = subprocess.check_output(
            ["docker", "port", container, "3000/tcp"], text=True
        ).strip()
        assert address.startswith("127.0.0.1:") and address != "127.0.0.1:3001"
        token = base64.b64encode(f"admin:{password}".encode()).decode()

        def request(method, path, body=None, authorization=f"Basic {token}", *, org_id=None):
            connection = HTTPConnection(address, timeout=10)
            try:
                headers = {"Content-Type": "application/json", "Authorization": authorization}
                if org_id is not None:
                    headers["X-Grafana-Org-Id"] = str(org_id)
                connection.request(method, path, body, headers)
                response = connection.getresponse()
                return response.status, response.read()
            finally:
                connection.close()

        deadline = time.monotonic() + 90
        while time.monotonic() < deadline:
            try:
                status, body = request("GET", "/api/health")
                if status == 200 and json.loads(body)["database"] == "ok":
                    assert json.loads(body)["version"] == version, body
                    break
            except ConnectionError:
                pass
            time.sleep(1)
        else:
            raise TimeoutError(f"Grafana {version} did not start")
        yield request, address
    finally:
        subprocess.run(["docker", "rm", "-f", container], check=True, stdout=subprocess.DEVNULL)


def check_contact(version, request, password, directory, address, kind, key):
    api = "/api/v1/provisioning/contact-points"
    uid = "test-" + kind
    original, rotated = ("https://example.invalid/" + secrets.token_hex(16) for _ in range(2))
    settings = {key: original}
    if kind == "webhook":
        settings.update(url="https://example.invalid/notify", username="test")
    seed = dict(uid=uid, type=kind, name=uid, settings=settings)
    assert request("POST", api, json.dumps(seed))[0] in (200, 201, 202)

    def verify_secret(expected):
        # Test-only, against the fresh container. Never print or save decrypted settings.
        status, body = request("GET", api + "/export?decrypt=true&format=json")
        assert status == 200 and expected.encode() in body

    def cli(*args, code=0):
        result = subprocess.run([
            str(CLI), "alert", *args, "--url", "http://" + address,
        ], cwd=directory, env={
            "HOME": str(directory), "GRAFANA_USERNAME": "admin", "GRAFANA_PASSWORD": password,
        }, capture_output=True, text=True, timeout=40)
        assert all(s not in result.stdout + result.stderr for s in (original, rotated))
        assert result.returncode == code, (args[0], result.returncode)
        return result

    export = directory / ("export-" + kind)
    cli("export", "--output-dir", export)
    documents = (json.loads(p.read_text()) for p in (export / "raw/contact-points").rglob("*.json"))
    doc = next(d for d in documents if isinstance(d, dict) and d.get("spec", {}).get("uid") == uid)
    assert original not in json.dumps(doc) and doc["spec"]["settings"][key] == "[REDACTED]"
    source = directory / kind
    source.mkdir(mode=0o700)

    def write(value):
        fields = doc["spec"]["settings"]
        fields.pop(key, None)
        if value is not None:
            fields[key] = value
        (source / "point.json").write_text(json.dumps(doc))

    def replace(preview, apply):
        review = json.loads(cli(*preview, "--json").stdout)
        cli(*apply, "--if-match", review["ifMatch"])

    overwrite = ("import", source, "--overwrite")
    for preview, apply in (
        (("restore", source), ("restore", source, "--yes")),
        ((*overwrite, "--dry-run"), overwrite),
    ):
        for invalid in (None, "", "  ", False):
            write(invalid)
            assert "secret" in cli(*preview, code=1).stderr.lower()
            assert "secret" in cli(*apply, "--if-match", "0" * 64, code=1).stderr.lower()
            verify_secret(original)
        doc["spec"]["disableResolveMessage"] = not doc["spec"].get("disableResolveMessage", False)
        write("[REDACTED]")
        replace(preview, apply)
        verify_secret(original)
    write(rotated)
    cli("diff", source, code=1)
    cli("diff", source, "--json", code=1)
    replace((*overwrite, "--dry-run"), overwrite)
    verify_secret(rotated)
    write("[REDACTED]")
    cli("import", source, "--missing-only", "--yes")
    verify_secret(rotated)
    assert request("DELETE", api + "/" + uid)[0] in (200, 202, 204)
    cli("restore", source)
    sibling = source / "a-valid.json"
    valid = json.loads(json.dumps(doc))
    valid["spec"].update(uid="sibling", name="sibling", settings=settings)
    valid["metadata"].update(uid="sibling", name="sibling")
    sibling.write_text(json.dumps(valid))
    for flags in ([], ["--missing-only"]):
        for confirm in ([], ["--yes"]):
            result = cli("import", source, *flags, *confirm, code=1)
            assert "secret" in result.stderr.lower()
            assert uid in result.stderr and "private" in result.stderr
            status, data = request("GET", api)
            assert status == 200 and not any(row["uid"] in (uid, "sibling") for row in json.loads(data))
    sibling.unlink()
    write(rotated)
    cli("import", source, "--missing-only", "--yes")
    verify_secret(rotated)
    print(version, kind, "contact point checks passed", flush=True)


def exercise(version, request, password, directory):
    source = directory / "dashboard.json"
    source.write_text(json.dumps(RESOURCE), encoding="utf-8")
    calls = []
    winner = None

    class Handler(BaseHTTPRequestHandler):
        def log_message(self, *args):
            pass

        def forward(self):
            nonlocal winner
            path = self.path.partition("?")[0]
            body = self.rfile.read(int(self.headers.get("Content-Length", 0)))
            if self.command == "POST" and path == COLLECTION and winner is None:
                # Commit a second writer only after the CLI has finished all reads.
                rival = json.loads(body)
                rival["spec"]["title"] = "Concurrent writer"
                status, data = request("POST", COLLECTION, json.dumps(rival))
                assert status == 201, (status, data)
                winner = json.loads(data)
            status, data = request(self.command, self.path, body, self.headers["Authorization"])
            calls.append((self.command, path, status))
            self.send_response(status)
            self.send_header("Content-Type", "application/json")
            self.end_headers()
            self.wfile.write(data)

        do_GET = do_POST = do_PUT = do_PATCH = do_DELETE = forward

    def run():
        calls.clear()
        result = subprocess.run([
            str(CLI), "dashboard", "import", str(source), "--missing-only", "--yes",
            "--url", f"http://127.0.0.1:{server.server_port}",
        ], cwd=directory, env={
            "HOME": str(directory), "GRAFANA_USERNAME": "admin", "GRAFANA_PASSWORD": password,
        }, capture_output=True, text=True, timeout=40)
        print(version, "exit", result.returncode, calls, result.stdout, result.stderr, flush=True)
        return result

    def check_winner():
        status, data = request("GET", ITEM)
        assert status == 200, (status, data)
        live = json.loads(data)
        assert live["spec"]["title"] == "Concurrent writer"
        assert live["metadata"]["resourceVersion"] == winner["metadata"]["resourceVersion"]

    with HTTPServer(("127.0.0.1", 0), Handler) as server:
        thread = threading.Thread(target=server.serve_forever)
        thread.start()
        try:
            first = run()
            assert first.returncode == 1
            if version.startswith("12."):
                assert calls == [("GET", COLLECTION, 404)]
                assert "does not serve dashboard.grafana.app/v2" in first.stderr
                return
            assert calls == [
                ("GET", COLLECTION, 200),
                ("GET", ITEM, 404),
                ("GET", ITEM, 404),
                ("POST", COLLECTION, 409),
            ]
            assert f"failed={NAME}" in first.stderr
            assert "HTTP error 409" in first.stderr
            check_winner()
            replay = run()
            assert replay.returncode == 0 and "Skipped existing dashboards=1" in replay.stdout
            assert ("GET", ITEM, 200) in calls
            assert all(method == "GET" for method, _, _ in calls)
            check_winner()
        finally:
            server.shutdown()
            thread.join()


if __name__ == "__main__":
    if not __debug__:
        raise SystemExit("Disable Python optimization to run the assertions.")
    base = Path("/tmp/codex/grafana-utils/live-write-guards")
    base.mkdir(parents=True, exist_ok=True)
    for tag in ("13.4.1", "12.0.0", "12.0.10", "12.4.18"):
        secret = secrets.token_hex(16)
        prefix = time.strftime("%Y%m%dT%H%M%SZ-", time.gmtime()) + tag + "-"
        with tempfile.TemporaryDirectory(dir=base, prefix=prefix) as tmp:
            with grafana(tag, secret) as (send, endpoint):
                exercise(tag, send, secret, Path(tmp))
                for integration, field in (("webhook", "password"), ("slack", "url")):
                    check_contact(tag, send, secret, Path(tmp), endpoint, integration, field)
