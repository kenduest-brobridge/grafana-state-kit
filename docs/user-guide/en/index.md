# Operator Handbook

## Language

- English handbook: [current page](./index.md)
- Traditional Chinese handbook: [繁體中文手冊](../zh-TW/index.md)
- English command reference: [Command Reference](../../commands/en/index.md)
- Traditional Chinese command reference: [指令參考](../../commands/zh-TW/index.md)

---

| Task | Start here |
| :--- | :--- |
| Install, connect, and check that Grafana is reachable | [Getting Started](getting-started.md) |
| Take a dashboard backup | [Reliable Backups](scenarios.md) |
| Follow proven command sequences | [Best Practices & Recipes](recipes.md) |
| Restore existing dashboards from a backup | [dashboard restore](../../commands/en/dashboard-restore.md) |
| Review a local workspace before applying it | [Workspace Review & Status](status-workspace.md) |
| Diagnose a failed command | [Troubleshooting & Glossary](troubleshooting.md) |

## Before / After

| Before | After |
| :--- | :--- |
| Operators jump between live UI checks, local JSON edits, and one-off scripts without a shared review trail. | Start from the role path, then move through status, workspace review, and command-specific docs before applying changes. |
| A command reference is used as the first stop, so workflow questions get answered by flag hunting. | Use the handbook to choose the lane and evidence, then use the command reference only for exact syntax. |

## What success looks like

- you can identify whether the work starts with live status, workspace review, dashboard evidence, alert planning, datasource handling, or access management
- each next command has a reason and a review artifact, not just a remembered flag
- command reference pages are used after the workflow choice is clear

## Failure checks

- if you are unsure whether to inspect live state or staged files, start with [Workspace Review & Status](status-workspace.md)
- if you are looking for exact flags before choosing a lane, read the role path first
- if a page feels like a feature list, switch to the task chapter that matches your operator question

## How to read this handbook

1. Start with what the tool is for.
2. Read the getting started chapter.
3. Choose the role or task chapter that matches your work.
4. Switch to the command reference when you need exact subcommands or flags.

## Book map

### Part 1: Start here

- [What grafana-util is for](what-is-grafana-util.md)
- [Getting Started](getting-started.md)

### Part 2: Role paths

- [New User Path](role-new-user.md)
- [SRE / Ops Path](role-sre-ops.md)
- [Automation / CI Path](role-automation-ci.md)

### Part 3: Operation surfaces

- [Workspace Review & Status](status-workspace.md)
- [Dashboard Management](dashboard.md)
- [Data source Management](datasource.md)
- [Alerting Governance](alert.md)
- [Access Management](access.md)

### Part 4: Design principles

- [Architecture & Design Principles](architecture.md)

### Part 5: Reference and troubleshooting

- [Practical Scenarios](scenarios.md)
- [Best Practices & Recipes](recipes.md)
- [Technical Reference](reference.md)
- [Troubleshooting & Glossary](troubleshooting.md)

## Reading by role

- New user: start with [What grafana-util is for](what-is-grafana-util.md), then [New User Path](role-new-user.md), then [Getting Started](getting-started.md).
- SRE / operator: start with [SRE / Ops Path](role-sre-ops.md), then [Workspace Review & Status](status-workspace.md), [Dashboard Management](dashboard.md), [Data source Management](datasource.md), and [Troubleshooting & Glossary](troubleshooting.md).
- Identity / access administrator: start with [Access Management](access.md), then [Technical Reference](reference.md), then the [Command Reference](../../commands/en/index.md).
- Automation / CI owner: start with [Automation / CI Path](role-automation-ci.md), then [Technical Reference](reference.md), then the [Command Reference](../../commands/en/index.md).
- Maintainer / architect: start with [Architecture & Design Principles](architecture.md), then [Developer guide](../../DEVELOPER.md), then the internal docs under [docs/internal/README.md](https://github.com/kenduest-brobridge/grafana-state-kit/blob/main/docs/internal/README.md).

## Reading notes

- The footer `Next` and `Previous` links are the intended way to continue chapter by chapter.
- Use the handbook for process and context; use the command reference for exact syntax.
- When you need terminal-shaped lookup, open the command reference or the manpage instead of reconstructing flags from memory.
- If a page starts to feel like a feature list, ask whether you are choosing a workflow or looking up flags. Stay in the handbook for the first job; switch to the command reference for the second.
