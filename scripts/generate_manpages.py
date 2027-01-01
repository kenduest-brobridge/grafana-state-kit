#!/usr/bin/env python3
"""Generate roff manpages from docs/commands/en Markdown source."""

from __future__ import annotations

import argparse
import json
import re
from dataclasses import dataclass
from pathlib import Path

from docgen_command_docs import (
    CommandDocPage,
    command_doc_cli_path,
    get_command_docs_dir,
    parse_command_page,
    parse_inline_subcommands,
)
from docgen_common import REPO_ROOT, VERSION, check_outputs, print_written_outputs, write_outputs


MAN_DIR = REPO_ROOT / "docs" / "man"
MANPAGE_ROUTER_CONTRACT = REPO_ROOT / "scripts" / "contracts" / "manpage-router.json"
DATE = "2027-01-02"
LEGACY_ROOT_SOURCE_PAGES = {"overview.md"}


@dataclass(frozen=True)
class NamespaceSpec:
    """Describe one namespace-level manpage and where its content comes from."""

    stem: str
    cli_path: str
    title: str
    root_doc: str
    aliases: tuple[str, ...] = ()
    sub_docs: tuple[str, ...] = ()
    related_manpages: tuple[str, ...] = ()
    workflow_notes: tuple[str, ...] = ()


NAMESPACE_SPECS: tuple[NamespaceSpec, ...] = (
    NamespaceSpec(
        stem="grafana-util-dashboard",
        cli_path="grafana-util dashboard",
        title="dashboard browse, export, import, restore, diff, summary, dependencies, and policy workflows",
        root_doc="dashboard.md",
        aliases=("grafana-util db",),
        sub_docs=(
            "dashboard-browse.md",
            "dashboard-get.md",
            "dashboard-clone.md",
            "dashboard-clone-folder.md",
            "dashboard-list.md",
            "dashboard-history.md",
            "dashboard-export.md",
            "dashboard-import.md",
            "dashboard-restore.md",
            "dashboard-plan.md",
            "dashboard-patch.md",
            "dashboard-review.md",
            "dashboard-serve.md",
            "dashboard-edit-live.md",
            "dashboard-publish.md",
            "dashboard-delete.md",
            "dashboard-diff.md",
            "dashboard-dependencies.md",
            "dashboard-summary.md",
            "dashboard-variables.md",
            "dashboard-policy.md",
            "dashboard-impact.md",
            "dashboard-convert-raw-to-prompt.md",
            "dashboard-convert-export-layout.md",
        ),
        related_manpages=(
            "grafana-util",
            "grafana-util-datasource",
            "grafana-util-status",
            "grafana-util-status-snapshot",
        ),
        workflow_notes=(
            "Dashboard export intentionally separates output lanes for different workflows. Treat the raw export tree as the canonical replay or import source unless a command explicitly asks for another lane.",
            "summary and dependencies are read-only analysis commands, not mutation paths.",
            "browse reads either live Grafana state or local exports. Local export browse stays read-only; live browse also offers metadata and JSON edits and delete previews for the selected dashboard or subtree.",
            "restore previews updates to existing dashboards by default and writes only with --yes. Save the JSON preview outside the input, review it, and pass it with --if-match before writing.",
        ),
    ),
    NamespaceSpec(
        stem="grafana-util-alert",
        cli_path="grafana-util alert",
        title="alert export, import, restore, planning, apply, routing, and authoring workflows",
        root_doc="alert.md",
        sub_docs=(
            "alert-export.md",
            "alert-import.md",
            "alert-restore.md",
            "alert-diff.md",
            "alert-plan.md",
            "alert-apply.md",
            "alert-delete.md",
            "alert-add-rule.md",
            "alert-clone-rule.md",
            "alert-add-contact-point.md",
            "alert-set-route.md",
            "alert-preview-route.md",
            "alert-new-rule.md",
            "alert-new-contact-point.md",
            "alert-new-template.md",
            "alert-list-rules.md",
            "alert-list-contact-points.md",
            "alert-list-mute-timings.md",
            "alert-list-templates.md",
        ),
        related_manpages=(
            "grafana-util",
            "grafana-util-workspace",
            "grafana-util-status",
        ),
        workflow_notes=(
            "The safest alert workflow is: author or update desired files, inspect the delta with alert plan, then execute only reviewed changes with alert apply.",
            "alert restore previews by default. Writing with --yes requires --if-match from a fresh restore preview. Restore does not delete newly created resources or recover secrets Grafana withheld.",
        ),
    ),
    NamespaceSpec(
        stem="grafana-util-datasource",
        cli_path="grafana-util datasource",
        title="datasource catalog, export, import, diff, plan, browse, and mutation workflows",
        root_doc="datasource.md",
        aliases=("grafana-util ds",),
        sub_docs=(
            "datasource-types.md",
            "datasource-list.md",
            "datasource-browse.md",
            "datasource-export.md",
            "datasource-import.md",
            "datasource-diff.md",
            "datasource-plan.md",
            "datasource-add.md",
            "datasource-modify.md",
            "datasource-delete.md",
        ),
        related_manpages=(
            "grafana-util",
            "grafana-util-dashboard",
            "grafana-util-status",
            "grafana-util-status-snapshot",
        ),
        workflow_notes=(
            "Datasource export follows a masked recovery contract. Treat the canonical export JSON as the replay source. Treat provisioning output as a derived projection for Grafana provisioning workflows.",
        ),
    ),
    NamespaceSpec(
        stem="grafana-util-access",
        cli_path="grafana-util access",
        title="access-management workflows for users, teams, orgs, and service accounts",
        root_doc="access.md",
        sub_docs=(
            "access-user.md",
            "access-org.md",
            "access-team.md",
            "access-service-account.md",
            "access-service-account-token.md",
            "access-browse.md",
            "access-plan.md",
        ),
        related_manpages=(
            "grafana-util",
            "grafana-util-config",
            "grafana-util-status",
        ),
    ),
    NamespaceSpec(
        stem="grafana-util-config",
        cli_path="grafana-util config",
        title="manage repo-local grafana-util configuration workflows",
        root_doc="config.md",
        related_manpages=(
            "grafana-util",
            "grafana-util-status",
            "grafana-util-access",
        ),
    ),
    NamespaceSpec(
        stem="grafana-util-status",
        cli_path="grafana-util status",
        title="read live and staged Grafana state through a shared status surface",
        root_doc="status.md",
        related_manpages=(
            "grafana-util",
            "grafana-util-workspace",
            "grafana-util-config",
            "grafana-util-dashboard",
            "grafana-util-alert",
            "grafana-util-datasource",
            "grafana-util-access",
            "grafana-util-status-snapshot",
        ),
    ),
    NamespaceSpec(
        stem="grafana-util-workspace",
        cli_path="grafana-util workspace",
        title="workspace scan, test, preview, apply, package, and ci workflows",
        root_doc="workspace.md",
        related_manpages=(
            "grafana-util",
            "grafana-util-status",
            "grafana-util-alert",
            "grafana-util-status-snapshot",
        ),
    ),
    NamespaceSpec(
        stem="grafana-util-status-snapshot",
        cli_path="grafana-util status snapshot",
        title="export and review Grafana snapshot inventory bundles",
        root_doc="snapshot.md",
        related_manpages=(
            "grafana-util",
            "grafana-util-status",
            "grafana-util-dashboard",
            "grafana-util-datasource",
            "grafana-util-workspace",
        ),
    ),
)


def roff_text(text: str) -> str:
    """Escape plain text for simple roff output."""
    escaped = text.replace("\\", r"\\").replace("-", r"\-")
    return re.sub(r"`([^`]+)`", lambda match: rf"\fB{match.group(1)}\fR", escaped)


def roff_name(text: str) -> str:
    return text.replace("\\", r"\\").replace("-", r"\-")


def roff_example_block(examples: tuple[str, ...]) -> list[str]:
    if not examples:
        return []
    lines: list[str] = []
    for example in examples:
            lines.extend([".EX", example, ".EE"])
    return lines


def emit_example_entries(lines: list[str], entries: list[tuple[str, str]]) -> None:
    if not entries:
        return
    lines.append(".SH EXAMPLES")
    for caption, example in entries:
        if caption:
            # A paragraph break directly after .SH is redundant.
            if lines[-1] != ".SH EXAMPLES":
                lines.append(".PP")
            lines.append(roff_text(caption))
        lines.extend([".EX", example, ".EE"])


def emit_header(lines: list[str], stem: str, title: str, *, version: str = VERSION) -> None:
    lines.extend(
        [
            '.\\" Generated by scripts/generate_manpages.py from docs/commands/en/.',
            f'.TH {stem.upper()} 1 "{DATE}" "grafana-util {version}" "User Commands"',
            ".SH NAME",
            f"{roff_name(stem)} \\- {roff_text(title)}",
        ]
    )


def emit_see_also(lines: list[str], manpages: tuple[str, ...]) -> None:
    if not manpages:
        return
    lines.append(".SH SEE ALSO")
    lines.append(",\n".join(rf"\fB{stem}\fR(1)" for stem in manpages))


def emit_when(lines: list[str], page: CommandDocPage) -> None:
    bullet_lines = [line[2:] for line in page.when_lines if line.startswith("- ")]
    if bullet_lines and len(bullet_lines) == len(page.when_lines):
        for bullet in bullet_lines:
            lines.extend([".IP \\(bu 2", roff_text(bullet)])
        return
    if page.when:
        lines.extend([".PP", roff_text(page.when)])


def emit_line_section(lines: list[str], title: str, entries: tuple[str, ...]) -> None:
    if not entries:
        return
    lines.append(f".SH {title}")
    bullet_lines = [line[2:] for line in entries if line.startswith("- ")]
    if bullet_lines and len(bullet_lines) == len(entries):
        for bullet in bullet_lines:
            lines.extend([".IP \\(bu 2", roff_text(bullet)])
        return
    for index, entry in enumerate(entries):
        if index:
            lines.append(".PP")
        lines.append(roff_text(entry))


def emit_common_options(lines: list[str], key_flags: tuple[str, ...]) -> None:
    if not key_flags:
        return
    lines.append(".SH COMMON OPTIONS")
    for flag in key_flags:
        if ":" in flag:
            name, description = flag.split(":", 1)
            lines.extend([".TP", rf".B {roff_text(name.strip())}", roff_text(description.strip())])
        else:
            lines.extend([".IP \\(bu 2", roff_text(flag)])


def man_stem_for_cli_path(cli_path: str) -> str:
    """Convert a CLI path like 'grafana-util access service-account' into a man stem."""
    normalized = re.sub(r"\s+", "-", cli_path.strip())
    normalized = normalized.replace("`", "")
    return normalized


def render_when_summary(page: CommandDocPage) -> str:
    """Return a compact 'when to use' sentence for command listings."""
    def normalize_fragment(text: str) -> str:
        normalized = text.strip()
        lowered = normalized.lower()
        for prefix in (
            "use this namespace when ",
            "use this when ",
            "use when ",
            "when you ",
            "when ",
        ):
            if lowered.startswith(prefix):
                normalized = normalized[len(prefix):]
                lowered = normalized.lower()
                break
        return normalized[:1].upper() + normalized[1:] if normalized else normalized

    bullet_lines = [normalize_fragment(line[2:]) for line in page.when_lines if line.startswith("- ")]
    if bullet_lines and len(bullet_lines) == len(page.when_lines):
        return "Use when: " + "; ".join(bullet_lines)
    if page.when:
        return "Use when: " + normalize_fragment(page.when)
    return ""


def render_listing_summary(page: CommandDocPage) -> str:
    """Combine purpose and use-case guidance for command tables."""
    parts = [page.purpose.strip()]
    when_summary = render_when_summary(page).strip()
    if when_summary:
        parts.append(when_summary)
    return " ".join(part for part in parts if part)


def render_router_listing_summary(page: CommandDocPage) -> str:
    """Return the short summary used by root manpage indexes."""
    return page.purpose.strip()


def load_manpage_router_contract(path: Path = MANPAGE_ROUTER_CONTRACT) -> dict:
    """Load root manpage router copy from a data contract."""
    return json.loads(path.read_text(encoding="utf-8"))


def manpage_router_entries(contract: dict) -> dict[str, str]:
    """Return validated root command summaries keyed by command family."""
    entries = contract.get("top_level_commands", [])
    summaries = {entry["command"]: entry["summary"] for entry in entries}
    expected = {spec.cli_path.removeprefix("grafana-util ") for spec in NAMESPACE_SPECS}
    missing = sorted(expected - set(summaries))
    extra = sorted(set(summaries) - expected)
    if missing or extra:
        raise ValueError(
            "manpage-router.json top_level_commands mismatch: "
            f"missing={missing or 'none'} extra={extra or 'none'}"
        )
    return summaries


def render_top_level_summary(spec: NamespaceSpec, summaries: dict[str, str]) -> str:
    """Return a short router summary for the root grafana-util(1) page."""
    command = spec.cli_path.removeprefix("grafana-util ")
    summary = summaries[command]
    return f"{summary} See {spec.stem}(1)."


def build_namespace_example_entries(
    cli_path: str, root_page: CommandDocPage, subcommands: list[CommandDocPage]
) -> list[tuple[str, str]]:
    pages_by_prefix = sorted(subcommands, key=lambda page: len(page.title.split()), reverse=True)
    entries: list[tuple[str, str]] = []
    seen: set[str] = set()

    def infer_caption(example: str) -> str:
        stripped = example.strip()
        for page in pages_by_prefix:
            command_prefix = f"{cli_path} {page.title}"
            if stripped == command_prefix or stripped.startswith(command_prefix + " "):
                return f"{page.title}: {page.purpose}"
        return root_page.purpose

    for example in root_page.examples:
        if example not in seen:
            seen.add(example)
            entries.append((infer_caption(example), example))
    for page in subcommands:
        for example in page.examples:
            if example in seen:
                continue
            seen.add(example)
            entries.append((f"{page.title}: {page.purpose}", example))
            if len(entries) >= 6:
                return entries
    return entries


def load_subcommands(spec: NamespaceSpec, command_docs_dir: Path) -> list[CommandDocPage]:
    if spec.sub_docs:
        return [parse_command_page(command_docs_dir / filename, spec.cli_path) for filename in spec.sub_docs]
    return parse_inline_subcommands(command_docs_dir / spec.root_doc, spec.cli_path)


def generate_namespace_manpage(
    spec: NamespaceSpec,
    *,
    command_docs_dir: Path,
    version: str = VERSION,
) -> str:
    """Build one namespace-level manpage from the command-doc source pages."""
    root_page = parse_command_page(command_docs_dir / spec.root_doc, spec.cli_path)
    subcommands = load_subcommands(spec, command_docs_dir)

    lines: list[str] = []
    emit_header(lines, spec.stem, spec.title, version=version)
    lines.extend([".SH SYNOPSIS", rf".B {spec.cli_path} [\fISUBCOMMAND\fR] [\fIOPTIONS\fR]"])
    for alias in spec.aliases:
        lines.extend([".PP", rf".B {alias} [\fISUBCOMMAND\fR] [\fIOPTIONS\fR]"])
    lines.extend([".SH DESCRIPTION", roff_text(root_page.purpose)])
    emit_when(lines, root_page)
    emit_line_section(lines, "COMMAND GROUPS", root_page.command_group_lines)
    emit_line_section(lines, "WORKFLOW LANES", root_page.workflow_lines)
    emit_line_section(lines, "WHEN TO START HERE", root_page.choose_lines)
    emit_line_section(lines, "BEFORE / AFTER", root_page.before_after_lines)
    lines.append(".SH SUBCOMMANDS")
    for page in subcommands:
        lines.extend([".TP", rf".B {roff_text(page.title)}", roff_text(render_listing_summary(page))])
    emit_common_options(lines, root_page.key_flags)
    emit_line_section(lines, "SUCCESS CRITERIA", root_page.success_lines)
    emit_line_section(lines, "FAILURE CHECKS", root_page.failure_lines)
    emit_line_section(lines, "WORKFLOW NOTES", spec.workflow_notes)

    emit_example_entries(lines, build_namespace_example_entries(spec.cli_path, root_page, subcommands)[:6])
    emit_see_also(lines, spec.related_manpages)
    return "\n".join(lines) + "\n"


def generate_subcommand_manpage(
    spec: NamespaceSpec,
    page: CommandDocPage,
    *,
    version: str = VERSION,
) -> tuple[str, str]:
    """Build one per-subcommand manpage from a parsed command doc page."""
    full_cli_path = f"{spec.cli_path} {page.title}".strip()
    return generate_command_doc_manpage(
        full_cli_path,
        page,
        version=version,
        see_also=("grafana-util", spec.stem),
    )


def generate_command_doc_manpage(
    full_cli_path: str,
    page: CommandDocPage,
    *,
    version: str = VERSION,
    see_also: tuple[str, ...] = ("grafana-util",),
) -> tuple[str, str]:
    """Build one manpage from one parsed command doc page."""
    stem = man_stem_for_cli_path(full_cli_path)
    lines: list[str] = []
    emit_header(lines, stem, page.purpose or f"{page.title} workflow", version=version)
    lines.extend([".SH SYNOPSIS", rf".B {full_cli_path} [\fIOPTIONS\fR]"])
    lines.extend([".SH DESCRIPTION", roff_text(page.purpose)])
    emit_when(lines, page)
    emit_line_section(lines, "COMMAND GROUPS", page.command_group_lines)
    emit_line_section(lines, "WORKFLOW LANES", page.workflow_lines)
    emit_line_section(lines, "WHEN TO START HERE", page.choose_lines)
    emit_line_section(lines, "BEFORE / AFTER", page.before_after_lines)
    emit_common_options(lines, page.key_flags)
    emit_line_section(lines, "SUCCESS CRITERIA", page.success_lines)
    emit_line_section(lines, "FAILURE CHECKS", page.failure_lines)
    if page.recovery:
        lines.extend([".SH IMPORT RECOVERY", roff_text(page.recovery)])
        if page.recovery_examples:
            lines.extend([".EX", *page.recovery_examples, ".EE"])
    emit_example_entries(lines, [(page.purpose, example) for example in page.examples])
    emit_see_also(lines, see_also)
    return f"{stem}.1", "\n".join(lines) + "\n"


def iter_standalone_command_pages(command_docs_dir: Path) -> list[tuple[str, CommandDocPage]]:
    """Return command-doc pages backed by standalone Markdown files."""
    root_docs = {Path(spec.root_doc).stem for spec in NAMESPACE_SPECS}
    root_docs.add("index")
    pages: list[tuple[str, CommandDocPage]] = []
    for source in sorted(command_docs_dir.glob("*.md")):
        if source.stem in root_docs or source.name in LEGACY_ROOT_SOURCE_PAGES:
            continue
        cli_path = command_doc_cli_path(source, "grafana-util " + source.stem.replace("-", " "))
        if cli_path is None:
            continue
        try:
            page = parse_command_page(source, cli_path)
        except ValueError:
            continue
        pages.append((cli_path, page))
    return pages


def generate_top_level_manpage(*, command_docs_dir: Path, version: str = VERSION) -> str:
    """Build the top-level grafana-util(1) page from namespace metadata."""
    router_contract = load_manpage_router_contract()
    router_intro = router_contract.get("top_level_intro", [])
    if len(router_intro) != 2:
        raise ValueError("manpage-router.json top_level_intro must contain two strings")
    top_level_summaries = manpage_router_entries(router_contract)
    lines: list[str] = []
    emit_header(
        lines,
        "grafana-util",
        "manage Grafana resources from the command line",
        version=version,
    )
    lines.extend(
        [
            ".SH SYNOPSIS",
            r".B grafana-util [\fB\-\-help\fR] [\fB\-\-version\fR]",
            ".PP",
            r".B grafana-util \fICOMMAND\fR [\fISUBCOMMAND\fR] [\fIOPTIONS\fR]",
        ]
    )
    for spec in NAMESPACE_SPECS:
        lines.extend([".PP", rf".B {spec.cli_path} [\fISUBCOMMAND\fR] [\fIOPTIONS\fR]"])
    lines.extend(
        [
            ".SH DESCRIPTION",
            "Use grafana-util to inspect, back up, compare and update Grafana resources. Use workspace preview to check a batch of changes before writing.",
            ".PP",
            router_intro[0],
            ".SH TOP-LEVEL COMMANDS",
            router_intro[1],
        ]
    )
    for spec in NAMESPACE_SPECS:
        lines.extend(
            [
                ".TP",
                rf".B {spec.cli_path.removeprefix('grafana-util ')}",
                roff_text(render_top_level_summary(spec, top_level_summaries)),
            ]
        )
    lines.append(".SH SUBCOMMAND MANPAGES")
    subcommand_sections: dict[str, list[tuple[str, CommandDocPage]]] = {}
    listed_stems: set[str] = set()
    for spec in NAMESPACE_SPECS:
        subcommands = load_subcommands(spec, command_docs_dir)
        if not subcommands:
            continue
        namespace = spec.cli_path.removeprefix("grafana-util ")
        section_entries = subcommand_sections.setdefault(namespace, [])
        for page in subcommands:
            full_cli_path = f"{spec.cli_path} {page.title}".strip()
            stem = man_stem_for_cli_path(full_cli_path)
            listed_stems.add(stem)
            section_entries.append((stem, page))
    for cli_path, page in iter_standalone_command_pages(command_docs_dir):
        stem = man_stem_for_cli_path(cli_path)
        if stem in listed_stems:
            continue
        namespace = cli_path.split()[1]
        subcommand_sections.setdefault(namespace, []).append((stem, page))
        listed_stems.add(stem)
    for namespace, pages in subcommand_sections.items():
        lines.extend([".SS " + roff_text(namespace)])
        for stem, page in pages:
            lines.extend(
                [
                    ".TP",
                    rf".B {roff_text(stem)}(1)",
                    roff_text(render_router_listing_summary(page)),
                ]
            )
    lines.extend(
        [
            ".SH WORKSPACE ROUTING",
            ".B workspace",
            "Workspace review and apply workflows for local Grafana artifacts. The public CLI surface and generated manpages live under grafana-util workspace and the grafana-util-workspace*(1) pages.",
            ".SH COMMON CONNECTION AND AUTH PATTERN",
            "Many live Grafana commands accept a shared connection pattern. Prefer repo-local profiles for repeatable work, use direct Basic auth for bootstrap or admin-heavy flows, and use direct tokens for scoped automation where the permission envelope is already understood.",
        ]
    )
    for name, description in (
        ("--url", "Grafana base URL."),
        ("--token", "Grafana API token."),
        ("--basic-user", "HTTP basic-auth username."),
        ("--basic-password", "HTTP basic-auth password."),
        ("--prompt-password", "Prompt interactively for the basic-auth password."),
        ("--prompt-token", "Prompt interactively for the API token."),
        ("--profile", "Load defaults from the selected repo-local profile in grafana-util.yaml."),
        ("--timeout", "Override request timeout where supported."),
        ("--verify-ssl", "Enable or disable TLS certificate verification where supported."),
    ):
        lines.extend([".TP", rf".B {roff_text(name)}", roff_text(description)])
    lines.extend(
        [
            ".PP",
            "For environment-backed secrets, the usual pattern is to store them in grafana-util.yaml via password_env or token_env, then run the live command with --profile rather than repeating secrets on every command line.",
            ".PP",
            "Cross-org inventory such as --all-orgs, plus org or user administration, is usually safest with an admin-backed profile or direct Basic auth. Narrow API tokens may only see a subset of orgs or may be rejected entirely for broader administration surfaces.",
            ".SH CONFIGURATION",
            "grafana-util uses repo-local profile configuration by design.",
            ".TP",
            ".I grafana-util.yaml",
            "Primary profile configuration file. By default it is resolved in the current working directory.",
            ".TP",
            ".B GRAFANA_UTIL_CONFIG",
            "Overrides the default config file path.",
            ".TP",
            ".I .grafana-util.secrets.yaml",
            "Optional encrypted secret store used by profile-backed secret resolution.",
            ".TP",
            ".I .grafana-util.secrets.key",
            "Optional local key file used by the encrypted-file secret store mode.",
            ".SH DOCUMENTATION",
            "To render a checked-in manpage from the repo, run man ./docs/man/<name>.1 on BSD or macOS systems, or man -l docs/man/<name>.1 on GNU/Linux systems whose man implementation supports -l.",
            ".PP",
            "This repository provides generated top-level, namespace-level, and per-subcommand manpages sourced from docs/commands/en/.",
        ]
    )
    emit_example_entries(
        lines,
        [
            ("Open the unified CLI help and command namespace list.", "grafana-util --help"),
            ("Inspect the dashboard namespace help before choosing a live or file-based workflow.", "grafana-util dashboard --help"),
            ("Render staged or live estate state through a repo-local profile.", "grafana-util status live --profile prod --output yaml"),
            ("Render live estate state with direct Basic auth during bootstrap or break-glass work.", "grafana-util status live --url http://localhost:3000 --basic-user admin --prompt-password --output yaml"),
            ("Summarize live Grafana inventory as JSON under the status overview namespace.", "grafana-util status overview live --url http://localhost:3000 --output json"),
            ("Export live dashboards into a local working tree for review or promotion.", "grafana-util dashboard export --profile dev --output-dir ./dashboards"),
            ("Compare dashboard files with dev. Exit status 0 means they match, 1 means differences were found, and 2 means the comparison failed.", "grafana-util dashboard diff ./dashboards --profile dev"),
            ("Preview dashboard replacements in dev. Without --dry-run, --overwrite writes new and existing dashboards without --yes.", "grafana-util dashboard import ./dashboards --profile dev --overwrite --dry-run"),
            ("Preview restoring existing dashboards from a backup in dev. Restore writes only with --yes and skips missing UIDs.", "grafana-util dashboard restore ./before --profile dev"),
            ("Build a reviewable alert plan from desired-state files before apply.", "grafana-util alert plan --desired-dir ./alerts/desired --prune --output json"),
            ("Export datasource inventory into a normalized local bundle.", "grafana-util datasource export --profile dev --output-dir ./datasources"),
        ],
    )
    emit_see_also(lines, tuple(spec.stem for spec in NAMESPACE_SPECS) + ("man",))
    return "\n".join(lines) + "\n"


def generate_manpages(*, command_docs_dir: Path | None = None, version: str = VERSION) -> dict[str, str]:
    """Return docs/man-relative output paths and generated roff contents."""
    resolved_command_docs_dir = command_docs_dir or get_command_docs_dir()
    outputs = {"grafana-util.1": generate_top_level_manpage(command_docs_dir=resolved_command_docs_dir, version=version)}
    for spec in NAMESPACE_SPECS:
        subcommands = load_subcommands(spec, resolved_command_docs_dir)
        outputs[f"{spec.stem}.1"] = generate_namespace_manpage(
            spec,
            command_docs_dir=resolved_command_docs_dir,
            version=version,
        )
        for page in subcommands:
            name, body = generate_subcommand_manpage(spec, page, version=version)
            outputs[name] = body
    for cli_path, page in iter_standalone_command_pages(resolved_command_docs_dir):
        name, body = generate_command_doc_manpage(cli_path, page, version=version)
        outputs.setdefault(name, body)
    return outputs


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(
        description="Generate roff manpages from docs/commands/en Markdown source."
    )
    parser.add_argument("--write", action="store_true", help="Write generated manpages into docs/man/.")
    parser.add_argument("--check", action="store_true", help="Fail if checked-in docs/man output is out of date.")
    return parser


def main(argv: list[str] | None = None) -> int:
    args = build_parser().parse_args(argv)
    outputs = generate_manpages()
    if args.check:
        return check_outputs(MAN_DIR, outputs, "manpages", "python3 scripts/generate_manpages.py --write", prune=True)
    write_outputs(MAN_DIR, outputs, prune=True)
    print_written_outputs(
        MAN_DIR,
        outputs,
        "manpages",
        "docs/commands/en/*.md",
        "docs/man/*.1",
        "docs/man/grafana-util.1",
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
