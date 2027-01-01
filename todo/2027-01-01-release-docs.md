# Release documentation review

The initial documentation pass shipped on main. The follow-up prepares 0.15.0 on main. Hold the tag for explicit confirmation.

## 0.15.0 documentation and release preparation

- [x] Claude reviewed and edited the English and Traditional Chinese homepages, navigation, operator guides, command references and manual sources.
- [x] Check the release-specific write defaults, installation assets and recovery guidance. Align version metadata and changelog for 0.15.0.
- [x] Regenerate the site and 93 manual pages. Check the documentation contracts, local links, section anchors and CLI examples.

The shared handbook navigation now publishes the diff JSON contract in both languages. The root manual has one examples section and the access manual keeps its token example. The local 0.15.0 binary parsed 520 distinct argument lists with help enabled. This check does not execute writes. Python discovery ran 1,214 tests with two skips.

Push main for CI and Pages acceptance. Hold the tag and publication until Ken confirms.

## Initial review

- [x] Verify the published assets and compare the installed v0.14.0 CLI with dev. The older import needs an explicit dry run.
- [x] Shorten both repository homepages. Separate release-safe examples from current checkout syntax.
- [x] Check operator guides, command references, links and generated output. Verified the macOS arm64 archive against SHA256SUMS, installed it in isolation and checked the quick start with both CLI parsers. All 214 documentation inputs, 12 focused Python tests, AI workflow, generated HTML and manpage checks passed. Linux RPM instructions were checked against release assets only.

GitHub displays the main branch README and publishes Pages from main.
