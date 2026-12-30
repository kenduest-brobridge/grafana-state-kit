# datasource diff

Exit code `0` means all compared items match, `1` means differences (including missing items), and `2` means the comparison failed. In CI, stop on `2` and check stderr before using any output. With `--output-format json`, a completed comparison prints one JSON document.

Pass the directory directly or use `--diff-dir`. Choose one input only.

```bash
# Compare datasource settings with dev.
grafana-util datasource diff ./datasources --profile dev --output-format json
```

## Purpose
Compare datasource inventory from a local bundle against live Grafana and print an operator-summary diff report.

## When to use
Use this when you want a concise live-versus-local difference report before import.

## Key flags
- `--diff-dir`: local datasource bundle to compare.
- `--input-format`: choose `inventory` or `provisioning`.
- `--output-format`: choose `text` or `json`.

## Examples
```bash
# Compare datasource inventory from a local bundle against live Grafana and print an operator-summary diff report.
grafana-util datasource diff --url http://localhost:3000 --basic-user admin --basic-password admin --diff-dir ./datasources --input-format inventory
```

```bash
# Compare datasource inventory from a local bundle against live Grafana and print an operator-summary diff report.
grafana-util datasource diff --profile prod --diff-dir ./datasources/provisioning --input-format provisioning
```

```bash
# Compare datasource inventory from a local bundle against live Grafana and render the shared diff contract.
grafana-util datasource diff --profile prod --diff-dir ./datasources --input-format inventory --output-format json
```

## Before / After

- **Before**: you had to inspect local and live datasource JSON by hand to find drift.
- **After**: one diff command shows what changed between the bundle and Grafana before you import anything.
- JSON mode includes a shared diff envelope plus field-level `changes[{field,before,after}]`.

## What success looks like

- you can explain the bundle set before import
- inventory and provisioning inputs both produce a readable summary
- the output makes it obvious whether the bundle or the live side changed

## Failure checks

- if the diff is unexpectedly empty, verify the bundle path and `--input-format`
- if the live side looks wrong, confirm the target Grafana and org scope before trusting the report
- if the diff is noisy, make sure you are comparing the intended inventory bundle rather than an older provisioning tree

## Related commands
- [datasource list](./datasource-list.md)
- [datasource export](./datasource-export.md)
- [datasource import](./datasource-import.md)
- [Shared diff JSON contract](../../user-guide/en/diff-json-contract.md)

CLI schema lookup:

- `grafana-util datasource diff --help-schema`
- [shared diff JSON contract](../../user-guide/en/diff-json-contract.md)
