"""Verify import receipts, overwrite guards and recovery on disposable Grafana."""

import json
import runpy
import secrets
import subprocess
import tempfile
import threading
from http.server import BaseHTTPRequestHandler, HTTPServer
from pathlib import Path

helpers = runpy.run_path(str(Path(__file__).with_name("test-rust-live-write-guards.py")))


def check(version):
    password = secrets.token_hex(16)
    with helpers["grafana"](version, password) as (request, address), tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)

        def api(method, path, body=None, org=None):
            status, raw = request(method, path, None if body is None else json.dumps(body), org_id=org)
            assert 200 <= status < 300, (method, path, status)
            return json.loads(raw)

        env = {"HOME": tmp, "TMPDIR": tmp, "GRAFANA_USERNAME": "admin", "GRAFANA_PASSWORD": password}
        journals = root / ".local/state/grafana-util/imports"

        def check_journal(file, uids):
            assert file.stat().st_mode & 0o077 == 0 and file.parent.stat().st_mode & 0o077 == 0
            assert password not in file.read_text()
            events = [json.loads(row) for row in file.read_text().splitlines()]
            assert [(e["op"], e["state"], e["id"]) for e in events] == [
                (1, "intent", uids[0]), (1, "confirmed", uids[0]), (2, "intent", uids[1])
            ]
            assert all(e["kind"] == "datasource" for e in events)

        def cli(*args, failure=None, endpoint=address):
            result = subprocess.run(
                [helpers["CLI"], *args, "--url", "http://" + endpoint],
                env=env,
                cwd=tmp, capture_output=True, text=True, timeout=40,
            )
            assert password not in result.stderr + result.stdout
            if failure:
                assert result.returncode != 0 and failure in result.stderr, result.stderr
            else:
                assert result.returncode == 0, result.stderr
            return result

        def preview(cmd):
            result = cli(*cmd, "--dry-run", "--json")
            assert "Write target:" not in result.stderr
            assert len(json.loads(result.stdout)["ifMatch"]) == 64
            (root / "preview.json").write_text(result.stdout)

        orgs = root / "orgs"
        orgs.mkdir()
        bundle = orgs / "orgs.json"
        org_cmd = ["access", "org", "import", "--input-dir", "orgs", "--overwrite"]
        bundle.write_text(json.dumps([{"name": "Guarded"}]))
        preview(org_cmd)
        assert not any(o["name"] == "Guarded" for o in api("GET", "/api/orgs"))
        bundle.write_text(json.dumps([{"name": "Changed"}]))
        cli(*org_cmd, "--if-match", "@preview.json", failure="changed since preview")
        assert not any(o["name"] == "Changed" for o in api("GET", "/api/orgs"))
        preview(org_cmd)
        cli(*org_cmd, "--if-match", "@preview.json")
        assert any(o["name"] == "Changed" for o in api("GET", "/api/orgs"))
        preview(org_cmd)
        unchanged = json.loads((root / "preview.json").read_text())
        assert unchanged["rows"][0]["action"] == "skip" and unchanged["summary"]["updated"] == 0
        assert journals.is_dir() and not list(journals.iterdir())

        uid = "recovery-db"
        ds = dict(uid=uid, name="Recovery DB", type="prometheus", access="proxy",
                  url="http://old.invalid", basicAuth=True, basicAuthUser="example")
        api("POST", "/api/datasources", ds)
        path = "/api/datasources/uid/" + uid
        cli("datasource", "export", "--output-dir", "ds")
        cmd = ["datasource", "import", "ds", "--overwrite"]

        # Forward to real Grafana, injecting a competing write after its first read.
        raced = False
        posts = []
        landed = threading.Event()
        release = threading.Event()

        class Handler(BaseHTTPRequestHandler):
            def log_message(self, *args):
                pass

            def forward(self):
                nonlocal raced
                self.path = self.path.removeprefix("/stage-route").removeprefix("/prod-route")
                body = self.rfile.read(int(self.headers.get("Content-Length", 0)))
                if self.command == "POST" and self.path == "/api/datasources":
                    posts.append(json.loads(body)["uid"])
                    if len(posts) == 2:
                        self.send_error(500)
                        return
                status, data = request(self.command, self.path, body, self.headers["Authorization"])
                if self.command == "POST" and len(posts) == 4 and 200 <= status < 300:
                    landed.set()
                    release.wait(15)
                    return
                if self.command == "GET" and self.path == path and not raced:
                    api("PUT", path, dict(ds, url="http://other-writer.invalid"))
                    raced = True
                self.send_response(status)
                self.send_header("Content-Type", "application/json")
                self.end_headers()
                self.wfile.write(data)

            do_GET = do_PUT = do_POST = forward

        with HTTPServer(("127.0.0.1", 0), Handler) as server:
            thread = threading.Thread(target=server.serve_forever)
            thread.start()
            try:
                proxy = f"127.0.0.1:{server.server_port}"
                cli(*cmd, "--backup-dir", "race-before", endpoint=proxy, failure="changed after import review")
                assert raced and api("GET", path)["url"] == "http://other-writer.invalid"
                api("POST", "/api/datasources", dict(ds, uid="another", name="Another"))
                cli("datasource", "export", "--output-dir", "pair")
                api("DELETE", path)
                api("DELETE", "/api/datasources/uid/another")
                journals.chmod(0o755)
                try:
                    cli("datasource", "import", "pair", "--overwrite", endpoint=proxy,
                        failure="Cannot save creation intent")
                    assert not posts and not api("GET", "/api/datasources")
                finally:
                    journals.chmod(0o700)
                failed = cli("datasource", "import", "pair", "--overwrite", endpoint=proxy + "/stage-route",
                             failure="Check confirmed creations")
                receipt, = journals.glob("grafana-created-*.jsonl")
                assert receipt.name in failed.stderr and "stage-route" not in receipt.read_text()
                assert len(posts) == 2
                check_journal(receipt, posts)
                assert [d["uid"] for d in api("GET", "/api/datasources")] == posts[:1]
                cli("datasource", "import", "pair", "--overwrite", "--backup-dir", "retry-before")
                assert list(journals.iterdir()) == [receipt]
                api("DELETE", path)
                api("DELETE", "/api/datasources/uid/another")
                # The second create lands, but the process dies before it gets a response.
                with subprocess.Popen(
                    [helpers["CLI"], "datasource", "import", "pair", "--overwrite", "--url", "http://" + proxy + "/prod-route"],
                    cwd=tmp, env=env, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True,
                ) as process:
                    try:
                        assert landed.wait(12)
                    finally:
                        process.kill()
                        release.set()
                    _, error = process.communicate(timeout=5)
                    assert process.returncode < 0
                interrupted, = set(journals.iterdir()) - {receipt}
                assert interrupted.name in error and "prod-route" not in interrupted.read_text()
                check_journal(interrupted, posts[2:])
                markers = [json.loads(f.read_text().splitlines()[0])["server"] for f in (receipt, interrupted)]
                assert markers[0] != markers[1] and all("route=" in marker for marker in markers)
                assert markers[0] in failed.stderr and markers[1] in error
                assert {d["uid"] for d in api("GET", "/api/datasources")} == set(posts[2:])
                api("DELETE", "/api/datasources/uid/another")
            finally:
                server.shutdown()
                thread.join()
        api("PUT", path, dict(ds, url="http://stage.invalid"))
        preview(cmd)
        private = secrets.token_hex(24)
        api("PUT", path, dict(ds, url="http://concurrent.invalid", secureJsonData={"basicAuthPassword": private}))
        cli(*cmd, "--if-match", "@preview.json", failure="changed since preview")
        assert api("GET", path)["url"] == "http://concurrent.invalid"
        assert not list(root.glob("before-*"))
        preview(cmd)
        cli(*cmd, "--if-match", "@preview.json", "--backup-dir", "prior-db")
        assert api("GET", path)["url"] == ds["url"]
        assert all(private not in p.read_text() for p in (root / "prior-db").rglob("*.json"))
        recover_db = ["datasource", "import", "prior-db", "--overwrite"]
        preview(recover_db)
        cli(*recover_db, "--if-match", "@preview.json")
        recovered = api("GET", path)
        assert recovered["url"] == "http://concurrent.invalid"
        assert recovered["secureJsonFields"]["basicAuthPassword"]
        api("DELETE", path)
        api("POST", "/api/datasources", ds)
        cli(*recover_db, failure="original")
        assert api("GET", path)["url"] == ds["url"]

        other = api("POST", "/api/orgs", {"name": "Recovery Org"})["orgId"]
        api("POST", "/api/datasources", ds, other)
        cli("datasource", "export", "--all-orgs", "--output-dir", "both")
        routed = ["datasource", "import", "--use-export-org", "--overwrite"]
        for org in (1, other):
            api("PUT", path, dict(ds, url=f"http://org{org}.invalid"), org)
        preview([*routed, "both"])
        api("PUT", path, dict(ds, url="http://rival.invalid"), other)
        cli(*routed, "both", "--if-match", "@preview.json", failure="changed since preview")
        assert api("GET", path)["url"] == "http://org1.invalid"
        preview([*routed, "both"])
        cli(*routed, "both", "--if-match", "@preview.json", "--backup-dir", "both-before")
        assert all(api("GET", path, org=org)["url"] == ds["url"] for org in (1, other))
        preview([*routed, "both-before"])
        cli(*routed, "both-before", "--if-match", "@preview.json")
        assert api("GET", path)["url"] == "http://org1.invalid"
        assert api("GET", path, org=other)["url"] == "http://rival.invalid"

        login = "recovery-user"
        user = dict(login=login, email=login + "@example.invalid", name="Recovery User")
        user_id = api("POST", "/api/admin/users", dict(user, password=secrets.token_hex(16)))["id"]
        team_id = api("POST", "/api/teams", {"name": "ops"})["teamId"]
        teams = f"/api/users/{user_id}/teams"
        role = f"/api/org/users/{user_id}"
        api("PATCH", role, {"role": "Viewer"})
        assert not api("GET", teams)
        (root / "users").mkdir()
        (root / "users/users.json").write_text(json.dumps([dict(user, orgRole="Editor", teams=["ops"])]))
        cmd = ["access", "user", "import", "--scope", "org", "--input-dir", "users", "--overwrite"]
        preview(cmd)
        api("PATCH", role, {"role": "Editor"})
        cli(*cmd, "--if-match", "@preview.json", failure="changed since preview")
        assert not api("GET", teams)
        api("PATCH", role, {"role": "Viewer"})
        preview(cmd)
        (root / "locked").mkdir(mode=0o500)
        try:
            cli(*cmd, "--backup-dir", "locked/backup", failure="--backup-dir")
            assert not api("GET", teams)
        finally:
            (root / "locked").chmod(0o700)
        write = cli(*cmd, "--if-match", "@preview.json", "--backup-dir", "prior")
        assert "Write target:" in write.stderr and address in write.stderr
        assert [item["id"] for item in api("GET", teams)] == [team_id]
        assert password not in (root / "prior/users.json").read_text()
        restore = [*cmd[:-2], "prior", "--overwrite"]
        preview(restore)
        cli(*restore, failure="--yes")
        assert api("GET", teams)
        cli(*restore, "--yes", "--if-match", "@preview.json")
        assert not api("GET", teams)
        assert next(u["role"] for u in api("GET", "/api/org/users") if u["login"] == login) == "Viewer"
        api("POST", f"/api/teams/{team_id}/members", {"userId": user_id})
        (root / "groups").mkdir()
        (root / "groups/teams.json").write_text(json.dumps([dict(name="ops", members=[], admins=[])]))
        team = ["access", "team", "import", "--overwrite", "--input-dir"]
        preview([*team, "groups"])
        cli(*team, "groups", "--yes", "--if-match", "@preview.json", "--backup-dir", "prior-team")
        assert not api("GET", teams)
        preview([*team, "prior-team"])
        cli(*team, "prior-team", "--if-match", "@preview.json")
        assert [item["id"] for item in api("GET", teams)] == [team_id]
        print(version, "org JSON, drift, HTTP 500, kill, multi-org and membership recovery passed", flush=True)


if __name__ == "__main__":
    if not __debug__:
        raise SystemExit("Enable Python assertions for live checks.")
    for tag in ("13.4.1", "12.0.0", "12.0.10", "12.4.18"):
        check(tag)
