"""Check create journals against disposable Grafana before and after a lost write."""

import json
import runpy
import secrets
import signal
import subprocess
import tempfile
import threading
import time
from http.server import BaseHTTPRequestHandler, HTTPServer
from pathlib import Path

helpers = runpy.run_path(str(Path(__file__).with_name("test-rust-live-write-guards.py")))
RULES = "/api/v1/provisioning/alert-rules"
POSTS = {"dashboard": "/api/dashboards/db", "grafana-alert-rule": RULES, "access-org": "/api/orgs"}


def prepare(source, kind, names):
    source.mkdir()
    if kind == "access-org":
        (source / "orgs.json").write_text(json.dumps([{"name": name} for name in names]))
        return ["access", "org", "import", "--input-dir", source, "--overwrite"]
    for name in names:
        if kind == "dashboard":
            doc = {"dashboard": dict(uid=name, title=name, schemaVersion=38, panels=[]), "meta": {}}
        else:
            # Paused expression-only rules need no external datasource.
            doc = dict(
                uid=name, title=name, folderUID="journal", ruleGroup=name, condition="A",
                isPaused=True, noDataState="OK", execErrState="OK", orgID=1,
                data=[dict(refId="A", datasourceUid="__expr__", queryType="",
                           relativeTimeRange={"from": 0, "to": 0},
                           model=dict(refId="A", type="math", expression="1 > 2",
                                      datasource={"type": "__expr__", "uid": "__expr__"}))],
            )
            doc["for"] = "0s"
        (source / (name + ".json")).write_text(json.dumps(doc))
    family = "dashboard" if kind == "dashboard" else "alert"
    return [family, "import", source, "--missing-only", "--yes"]


def read_back(request, kind, names):
    if kind == "access-org":
        status, data = request("GET", "/api/orgs")
        assert status == 200, status
        return {row["name"]: str(row["id"]) for row in json.loads(data) if row["name"] in names}
    found = {}
    for name in names:
        prefix = "/api/dashboards/uid/" if kind == "dashboard" else RULES + "/"
        status, data = request("GET", prefix + name)
        if status == 404:
            continue
        assert status == 200, (kind, name, status)
        row = json.loads(data)
        if kind == "dashboard":
            row = row["dashboard"]
        assert row["title"] == name and row["uid"] == name
        found[name] = row["uid"]
    return found


def exercise(root, request, password, kind, fault):
    names = [f"{kind}-{fault}-{suffix}" for suffix in ("a", "b")]
    args = prepare(root / "input", kind, names)
    assert not read_back(request, kind, names)
    state = root / "state"
    env = {"HOME": str(root), "TMPDIR": str(root), "XDG_STATE_HOME": str(state),
           "GRAFANA_USERNAME": "admin", "GRAFANA_PASSWORD": password}
    landed = threading.Event()
    release = threading.Event()
    writes = []

    class Handler(BaseHTTPRequestHandler):
        def log_message(self, *args):
            pass

        def forward(self):
            body = self.rfile.read(int(self.headers.get("Content-Length", 0)))
            if self.command != "GET":
                writes.append((self.command, self.path.partition("?")[0]))
                if writes[-1] != ("POST", POSTS[kind]) or len(writes) > 2:
                    self.send_error(409)
                    return
                if len(writes) == 2 and fault == "500":
                    self.send_error(500)
                    return
            status, data = request(self.command, self.path, body, self.headers["Authorization"],
                                   org_id=self.headers.get("X-Grafana-Org-Id"))
            if self.command == "POST" and len(writes) == 2 and 200 <= status < 300:
                landed.set()
                release.wait(30)
                return
            self.send_response(status)
            self.send_header("Content-Type", "application/json")
            self.end_headers()
            self.wfile.write(data)

        do_GET = do_POST = do_PUT = do_PATCH = do_DELETE = forward

    with HTTPServer(("127.0.0.1", 0), Handler) as server:
        url = f"http://127.0.0.1:{server.server_port}"
        thread = threading.Thread(target=server.serve_forever)
        thread.start()
        try:
            with subprocess.Popen([helpers["CLI"], *args, "--url", url], cwd=root, env=env,
                                  stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True) as process:
                try:
                    if fault == "kill" and landed.wait(15):
                        process.kill()
                    stdout, stderr = process.communicate(timeout=30)
                finally:
                    if process.poll() is None:
                        process.kill()
                    release.set()
        finally:
            server.shutdown()
            thread.join()

    assert password not in stdout + stderr
    assert writes == [("POST", POSTS[kind])] * 2, (kind, fault, writes, stderr)
    if fault == "kill":
        assert landed.is_set() and process.returncode == -signal.SIGKILL, stderr
    else:
        assert process.returncode == 1 and "500" in stderr, stderr
    live = read_back(request, kind, names)
    assert set(live) == set(names if fault == "kill" else names[:1]), live
    journal, = (state / "grafana-util/imports").glob("grafana-created-*.jsonl")
    raw = journal.read_text()
    assert password not in raw and journal.name in stderr
    rows = [json.loads(line) for line in raw.splitlines()]
    assert [row["state"] for row in rows] == ["intent", "confirmed", "intent"], rows
    assert all(row["kind"] == kind and type(row["op"]) is int for row in rows), rows
    assert rows[0]["op"] == rows[1]["op"] != rows[2]["op"], rows
    assert rows[1]["id"] == live[names[0]], rows
    expected = ["row:1", "row:2"] if kind == "access-org" else names
    assert [rows[0]["id"], rows[2]["id"]] == expected, rows


if __name__ == "__main__":
    if not __debug__:
        raise SystemExit("Enable Python assertions for live checks.")
    base = Path("/tmp/codex/grafana-utils/live-create-interruption")
    base.mkdir(parents=True, exist_ok=True)
    for tag in ("13.4.1", "12.0.0", "12.0.10", "12.4.18"):
        secret = secrets.token_hex(16)
        with helpers["grafana"](tag, secret) as (send, _):
            code, _ = send("POST", "/api/folders", json.dumps(dict(uid="journal", title="Journal")))
            assert code in (200, 201), (tag, code)
            for resource in POSTS:
                for mode in ("500", "kill"):
                    prefix = time.strftime("%Y%m%dT%H%M%SZ-", time.gmtime()) + f"{tag}-{resource}-{mode}-"
                    with tempfile.TemporaryDirectory(dir=base, prefix=prefix) as tmp:
                        exercise(Path(tmp), send, secret, resource, mode)
                    print(tag, resource, mode, "journal and live readback passed", flush=True)
