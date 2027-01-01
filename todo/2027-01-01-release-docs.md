# Release documentation review

Keep the release handoff limited to documentation. No version bump or tag in this pass.

- [x] Verify the published assets and compare the installed v0.14.0 CLI with dev. The older import needs an explicit dry run.
- [x] Shorten both repository homepages. Separate release-safe examples from current checkout syntax.
- [x] Check operator guides, command references, links and generated output. Verified the macOS arm64 archive against SHA256SUMS, installed it in isolation and checked the quick start with both CLI parsers. All 214 documentation inputs, 12 focused Python tests, AI workflow, generated HTML and manpage checks passed. Linux RPM instructions were checked against release assets only.

Check dev CI before promotion. GitHub displays the main branch README and publishes Pages from main.
