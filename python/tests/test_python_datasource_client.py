import ast
import importlib
import unittest
from pathlib import Path
from unittest.mock import patch

datasource_client = importlib.import_module("grafana_utils.clients.datasource_client")
GrafanaError = importlib.import_module("grafana_utils.dashboards.common").GrafanaError
GrafanaApiError = importlib.import_module(
    "grafana_utils.dashboards.common"
).GrafanaApiError
MODULE_PATH = (
    Path(__file__).resolve().parents[1]
    / "grafana_utils"
    / "clients"
    / "datasource_client.py"
)


class StubTransport(object):
    def __init__(self, responses=None, error=None):
        self.responses = dict(responses or {})
        self.error = error
        self.calls = []

    def request_json(self, path, params=None, method="GET", payload=None):
        self.calls.append(
            {
                "path": path,
                "params": dict(params or {}),
                "method": method,
                "payload": payload,
            }
        )
        if self.error is not None:
            raise self.error
        key = (method, path)
        if key not in self.responses:
            raise AssertionError("Unexpected request %s %s" % (method, path))
        return self.responses[key]


class DatasourceClientTests(unittest.TestCase):
    def test_datasource_client_module_parses_as_python39_syntax(self):
        source = MODULE_PATH.read_text(encoding="utf-8")
        try:
            ast.parse(source, filename=str(MODULE_PATH), feature_version=(3, 9))
        finally:
            pass

    def test_datasource_client_list_datasources_returns_dict_items_only(self):
        client = datasource_client.GrafanaDatasourceClient(
            base_url="http://grafana.example.com",
            headers={},
            timeout=30,
            verify_ssl=True,
            transport=StubTransport(
                responses={
                    ("GET", "/api/datasources"): [
                        {"id": 1, "uid": "prom-main"},
                        "ignore-me",
                    ]
                }
            ),
        )

        rows = client.list_datasources()

        self.assertEqual(rows, [{"id": 1, "uid": "prom-main"}])

    def test_datasource_client_fetch_datasource_by_uid_if_exists_returns_none_on_404(
        self,
    ):
        class MissingTransport(StubTransport):
            def request_json(self, path, params=None, method="GET", payload=None):
                raise datasource_client.GrafanaApiError(404, path, "not found")

        client = datasource_client.GrafanaDatasourceClient(
            base_url="http://grafana.example.com",
            headers={},
            timeout=30,
            verify_ssl=True,
            transport=MissingTransport(),
        )

        self.assertIsNone(client.fetch_datasource_by_uid_if_exists("missing"))

    def test_datasource_client_create_datasource_posts_payload(self):
        transport = StubTransport(
            responses={("POST", "/api/datasources"): {"id": 7, "message": "created"}}
        )
        client = datasource_client.GrafanaDatasourceClient(
            base_url="http://grafana.example.com",
            headers={},
            timeout=30,
            verify_ssl=True,
            transport=transport,
        )

        response = client.create_datasource(
            {"name": "Prometheus Main", "type": "prometheus"}
        )

        self.assertEqual(response["id"], 7)
        self.assertEqual(transport.calls[0]["method"], "POST")

    def test_datasource_client_delete_datasource_issues_uid_delete(self):
        transport = StubTransport(
            responses={
                ("DELETE", "/api/datasources/uid/prom-main"): {"message": "deleted"}
            }
        )
        client = datasource_client.GrafanaDatasourceClient(
            base_url="http://grafana.example.com",
            headers={},
            timeout=30,
            verify_ssl=True,
            transport=transport,
        )

        response = client.delete_datasource("prom-main")

        self.assertEqual(response["message"], "deleted")
        self.assertEqual(transport.calls[0]["path"], "/api/datasources/uid/prom-main")

    def test_datasource_client_with_org_id_clones_client_headers(self):
        client = datasource_client.GrafanaDatasourceClient(
            base_url="http://grafana.example.com",
            headers={"Authorization": "Bearer token"},
            timeout=30,
            verify_ssl=True,
            ca_cert="/tmp/grafana-ca.pem",
            transport=StubTransport(),
        )

        with patch.object(
            datasource_client, "build_json_http_transport", return_value=StubTransport()
        ) as build:
            scoped = client.with_org_id("9")

        self.assertEqual(build.call_args.kwargs["ca_cert"], "/tmp/grafana-ca.pem")
        self.assertEqual(build.call_args.kwargs["headers"]["X-Grafana-Org-Id"], "9")
        self.assertEqual(scoped.headers["X-Grafana-Org-Id"], "9")
        self.assertEqual(client.headers, {"Authorization": "Bearer token"})
        self.assertEqual(scoped.ca_cert, "/tmp/grafana-ca.pem")
