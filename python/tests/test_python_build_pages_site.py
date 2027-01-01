import importlib.util
import json
import os
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock


REPO_ROOT = Path(__file__).resolve().parents[2]
SCRIPT_PATH = REPO_ROOT / "scripts" / "build_pages_site.py"
SCRIPTS_DIR = REPO_ROOT / "scripts"


def load_module():
    if str(SCRIPTS_DIR) not in sys.path:
        sys.path.insert(0, str(SCRIPTS_DIR))
    spec = importlib.util.spec_from_file_location("build_pages_site", SCRIPT_PATH)
    module = importlib.util.module_from_spec(spec)
    assert spec.loader is not None
    sys.modules.setdefault("build_pages_site", module)
    spec.loader.exec_module(module)
    return module


class BuildPagesSiteTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.portal_contract = json.loads(
            (
                REPO_ROOT / "scripts" / "contracts" / "versioned-docs-portal.json"
            ).read_text(encoding="utf-8")
        )

    def test_parse_semver_tag_accepts_release_tags_only(self):
        module = load_module()

        parsed = module.parse_semver_tag("v1.2.3")

        self.assertIsNotNone(parsed)
        self.assertEqual(parsed.minor_label, "v1.2")
        self.assertIsNone(module.parse_semver_tag("v1.2"))
        self.assertIsNone(module.parse_semver_tag("v1.2.3-rc1"))

    def test_select_latest_tags_per_minor_keeps_highest_patch(self):
        module = load_module()

        selected = module.select_latest_tags_per_minor(
            [
                module.SemverTag(0, 7, 1, "v0.7.1"),
                module.SemverTag(0, 7, 4, "v0.7.4"),
                module.SemverTag(0, 6, 9, "v0.6.9"),
                module.SemverTag(0, 6, 2, "v0.6.2"),
            ]
        )

        self.assertEqual([tag.raw for tag in selected], ["v0.7.4", "v0.6.9"])

    def test_build_version_links_includes_portal_latest_without_dev_by_default(self):
        module = load_module()

        links = module.build_version_links(["v0.7", "v0.6"])

        self.assertEqual(links[0].label, "Version portal")
        self.assertEqual(links[1].target_rel, "latest/index.html")
        self.assertEqual(links[2].target_rel, "v0.7/index.html")

    def test_build_version_links_can_include_dev_for_preview_validation(self):
        module = load_module()

        links = module.build_version_links(["v0.7"], include_dev=True)

        self.assertEqual(links[2].target_rel, "dev/index.html")
        self.assertEqual(links[3].target_rel, "v0.7/index.html")

    def test_render_version_portal_uses_landing_locale_switch_and_dual_language_copy(
        self,
    ):
        module = load_module()
        en = self.portal_contract["locales"]["en"]
        zh = self.portal_contract["locales"]["zh-TW"]

        rendered = module.render_version_portal(
            latest_lane="v0.7",
            version_lanes=["v0.7", "v0.6"],
            has_dev=True,
        )

        self.assertIn('id="locale-select"', rendered)
        self.assertIn('<option value="auto" selected>Auto</option>', rendered)
        self.assertIn('id="landing-i18n"', rendered)
        self.assertIn(en["hero_title"], rendered)
        self.assertIn(zh["hero_title"], rendered)
        self.assertIn(en["jump_prompt"], rendered)
        self.assertIn(zh["jump_prompt"], rendered)
        self.assertIn(
            en["lane_labels"]["latest_release"].format(latest_lane="v0.7"), rendered
        )
        self.assertIn(zh["lane_labels"]["dev_preview"], rendered)
        self.assertNotIn('value="v0.7/index.html"', rendered)
        self.assertIn('value="v0.6/index.html"', rendered)

    def test_render_version_portal_omits_dev_preview_when_not_included(self):
        module = load_module()

        rendered = module.render_version_portal(
            latest_lane="v0.7",
            version_lanes=["v0.7", "v0.6"],
            has_dev=False,
        )

        self.assertIn("latest/index.html", rendered)
        self.assertNotIn("v0.7/index.html", rendered)
        self.assertIn("v0.6/index.html", rendered)
        self.assertNotIn("dev/index.html", rendered)
        self.assertNotIn("Dev preview", rendered)
        self.assertNotIn("開發預覽", rendered)

    def test_render_version_portal_deep_links_outputs_by_lane_and_locale(self):
        module = load_module()

        rendered = module.render_version_portal(
            latest_lane="v0.7",
            version_lanes=["v0.7", "v0.6"],
            has_dev=True,
        )

        self.assertIn('href="latest/handbook/en/index.html"', rendered)
        self.assertIn('href="latest/commands/en/index.html"', rendered)
        self.assertIn('href="latest/man/index.html"', rendered)
        self.assertIn('href="dev/handbook/en/index.html"', rendered)
        self.assertIn('href="dev/commands/en/index.html"', rendered)
        self.assertIn('href="dev/man/index.html"', rendered)
        self.assertIn("latest/handbook/zh-TW/index.html", rendered)
        self.assertIn("latest/commands/zh-TW/index.html", rendered)
        self.assertIn("dev/handbook/zh-TW/index.html", rendered)
        self.assertNotIn('href="#outputs"', rendered)
        self.assertNotIn("Open a docs lane first", rendered)
        self.assertNotIn("先開啟任一版本線", rendered)

    def test_add_legacy_root_manpage_redirects_keeps_stale_lane_link_working(self):
        module = load_module()
        outputs = {
            "latest/man/grafana-util.html": "<html>manpage</html>",
            "latest/man/grafana-util-dashboard.html": "<html>dashboard manpage</html>",
        }

        module.add_legacy_root_manpage_redirects(outputs)

        self.assertIn("latest/html/man/grafana-util.html", outputs)
        self.assertNotIn("latest/html/man/grafana-util-dashboard.html", outputs)
        self.assertIn(
            "url=../../man/grafana-util.html",
            outputs["latest/html/man/grafana-util.html"],
        )
        self.assertIn(
            'href="../../man/grafana-util.html"',
            outputs["latest/html/man/grafana-util.html"],
        )
        self.assertEqual(
            "<html>manpage</html>", outputs["latest/man/grafana-util.html"]
        )


def write_archived_tag_tree(root, *, skip=None):
    """Mimic a v0.14.0-style tag: modern sources plus prebuilt docs/html."""
    root = Path(root)
    (root / "VERSION").parent.mkdir(parents=True, exist_ok=True)
    (root / "VERSION").write_text("0.14.0\n", encoding="utf-8")
    html_root = root / "docs" / "html"
    html_root.mkdir(parents=True, exist_ok=True)
    (html_root / ".nojekyll").write_text("", encoding="utf-8")
    pages = [
        "index.html",
        "handbook/en/index.html",
        "handbook/zh-TW/index.html",
        "commands/en/index.html",
        "commands/en/dashboard.html",
        "commands/zh-TW/index.html",
        "man/index.html",
    ]
    for rel in pages:
        if rel == skip:
            continue
        page = html_root / rel
        page.parent.mkdir(parents=True, exist_ok=True)
        page.write_text(f"<html>{rel}</html>", encoding="utf-8")
    return html_root


class ArchivedHtmlFallbackTests(unittest.TestCase):
    def setUp(self):
        self.module = load_module()
        self.tmp = tempfile.TemporaryDirectory()
        self.tmp_path = Path(self.tmp.name)

    def tearDown(self):
        self.tmp.cleanup()

    def test_load_archived_html_outputs_maps_pages_under_prefix(self):
        write_archived_tag_tree(self.tmp_path / "src")

        outputs = self.module.load_archived_html_outputs(self.tmp_path / "src", "v0.14")

        self.assertEqual(
            "<html>commands/en/dashboard.html</html>",
            outputs["v0.14/commands/en/dashboard.html"],
        )
        self.assertIn("v0.14/man/index.html", outputs)
        self.assertNotIn("v0.14/.nojekyll", outputs)

    def test_load_archived_html_outputs_rejects_incomplete_tree(self):
        for missing in self.module.ARCHIVED_HTML_REQUIRED:
            with self.subTest(missing=missing):
                src = self.tmp_path / missing.replace("/", "_")
                write_archived_tag_tree(src, skip=missing)
                self.assertIsNone(self.module.load_archived_html_outputs(src, "v0.14"))

    def test_load_archived_html_outputs_rejects_missing_html_dir(self):
        (self.tmp_path / "src" / "docs").mkdir(parents=True)

        self.assertIsNone(
            self.module.load_archived_html_outputs(self.tmp_path / "src", "v0.14")
        )

    def test_load_archived_html_outputs_rejects_symlinks(self):
        outside = self.tmp_path / "outside.html"
        outside.write_text("secret", encoding="utf-8")
        html_root = write_archived_tag_tree(self.tmp_path / "src")
        os.symlink(outside, html_root / "commands" / "en" / "leak.html")

        self.assertIsNone(
            self.module.load_archived_html_outputs(self.tmp_path / "src", "v0.14")
        )

    def test_load_archived_html_outputs_rejects_symlinked_html_root(self):
        real = write_archived_tag_tree(self.tmp_path / "real")
        (self.tmp_path / "src" / "docs").mkdir(parents=True)
        os.symlink(real, self.tmp_path / "src" / "docs" / "html")

        self.assertIsNone(
            self.module.load_archived_html_outputs(self.tmp_path / "src", "v0.14")
        )

    def _run_assemble(self, tags, export_tree, output_dir):
        written = {}

        def fake_generate(config):
            raise FileNotFoundError(
                config.source_root / "docs" / "commands" / "en" / "dashboard-restore.md"
            )

        with (
            mock.patch.object(self.module, "list_release_tags", return_value=tags),
            mock.patch.object(self.module, "export_ref_tree", side_effect=export_tree),
            mock.patch.object(self.module, "has_modern_docs_source", return_value=True),
            mock.patch.object(
                self.module, "generate_outputs", side_effect=fake_generate
            ),
            mock.patch.object(
                self.module, "write_outputs", side_effect=lambda d, o: written.update(o)
            ),
            mock.patch("builtins.print"),
        ):
            self.module.assemble_site(output_dir)
        return written

    def test_assemble_site_falls_back_to_archived_html_for_release_and_latest(self):
        tags = [
            self.module.SemverTag(0, 14, 0, "v0.14.0"),
            self.module.SemverTag(0, 13, 2, "v0.13.2"),
        ]

        written = self._run_assemble(
            tags,
            lambda ref, destination: write_archived_tag_tree(destination),
            self.tmp_path / "site",
        )

        self.assertIn("v0.14/handbook/zh-TW/index.html", written)
        self.assertIn("v0.13/commands/en/dashboard.html", written)
        self.assertIn("latest/man/index.html", written)
        self.assertIn('href="latest/handbook/en/index.html"', written["index.html"])
        self.assertIn("v0.13/index.html", written["index.html"])

    def test_assemble_site_fails_before_deleting_output_without_publishable_release(
        self,
    ):
        output_dir = self.tmp_path / "site"
        output_dir.mkdir()
        (output_dir / "keep.html").write_text("old", encoding="utf-8")
        tags = [self.module.SemverTag(0, 14, 0, "v0.14.0")]

        def export_without_html(ref, destination):
            Path(destination).mkdir(parents=True, exist_ok=True)
            (Path(destination) / "VERSION").write_text("0.14.0\n", encoding="utf-8")

        with self.assertRaises(SystemExit) as ctx:
            self._run_assemble(tags, export_without_html, output_dir)

        self.assertIn("no publishable release", str(ctx.exception))
        self.assertTrue((output_dir / "keep.html").exists())


if __name__ == "__main__":
    unittest.main()
