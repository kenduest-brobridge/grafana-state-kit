# Release documentation review

The initial documentation pass shipped on main. The follow-up prepares 0.15.0 on main. Hold the tag for explicit confirmation.

## 0.15.0 documentation and release preparation

- [x] Claude reviewed and edited the English and Traditional Chinese homepages, navigation, operator guides, command references and manual sources.
- [x] Check the release-specific write defaults, installation assets and recovery guidance. Align version metadata and changelog for 0.15.0.
- [x] Regenerate the site and 93 manual pages. Check the documentation contracts, local links, section anchors and CLI examples.

The shared handbook navigation now publishes the diff JSON contract in both languages. The root manual has one examples section and the access manual keeps its token example. The local 0.15.0 binary parsed 520 distinct argument lists with help enabled. This check does not execute writes. Python discovery ran 1,214 tests with two skips.

## Published portal acceptance

The main push deployed an empty version selector. Reproduced with the local tags. The current command list references pages absent from older releases, including dashboard restore in v0.14.0.

- [x] Preserve the HTML bundled with older tags when the current renderer cannot build their manuals. Stop before replacing the site if no release tag is usable.
- [x] All 15 portal tests passed. The seven historical versions built locally. Both languages have ten working portal destinations. The latest directory matches the v0.14 directory.

Eight published pages matched the local assembly after deployment. Hold the v0.15.0 tag and release until Ken confirms.

## 2027-01-02 editorial review

- [x] AGY revised both introductions, the operator guides, developer guide and Rust architecture map.
- [x] Checked both languages, source paths and generated links. Corrected service account token handling and added a regression test for the unsupported `db` command in the manual. The Rust help shortcut still accepts `db --help` even though the parser rejects `db list`.

Acceptance order: commit the reviewed changes, test the committed tree locally, then push main and check CI and Pages. Keep v0.15.0 untagged.

## Initial review

- [x] Verify the published assets and compare the installed v0.14.0 CLI with dev. The older import needs an explicit dry run.
- [x] Shorten both repository homepages. Separate release-safe examples from current checkout syntax.
- [x] Check operator guides, command references, links and generated output. Verified the macOS arm64 archive against SHA256SUMS, installed it in isolation and checked the quick start with both CLI parsers. All 214 documentation inputs, 12 focused Python tests, AI workflow, generated HTML and manpage checks passed. Linux RPM instructions were checked against release assets only.

GitHub displays the main branch README and publishes Pages from main.
