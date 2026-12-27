# `grafana-util alert diff`

使用 `--output-format json` 時，即使所有項目都相同，標準輸出也只包含一份 JSON 文件。

目錄可直接指定，也可沿用 `--diff-dir`。兩種寫法只能選一種。

```bash
# 比對匯出的告警和 dev 現況。
grafana-util alert diff ./alerts --profile dev --output-format json
```

單一組織的完整匯出可沿用匯出目錄。索引與檔案不一致時，先檢查缺檔或殘留舊檔。若只想處理特定內容，確認後直接指定資源目錄。


## 目的

比較本機 alert 匯出檔與線上 Grafana 資源的差異。

## 使用時機

- 在匯入或規劃之前，先檢查原始匯出目錄與 Grafana 的差異。
- 將 diff 以純文字或結構化 JSON 呈現。

## 主要旗標

- `--diff-dir` 可指定完整匯出或 `raw/` 目錄。
- `--output-format json` 將 diff 呈現為結構化 JSON。
- `--json` 仍保留作為相容旗標，等同於 `--output-format json`。
- `--dashboard-uid-map` 與 `--panel-id-map` 用來在比較時修正關聯的 alert 規則。

## 範例

```bash
# 比較本機 alert 匯出檔與線上 Grafana 資源的差異。
grafana-util alert diff --url http://localhost:3000 --diff-dir ./alerts/raw
```

```bash
# 比較本機 alert 匯出檔與線上 Grafana 資源的差異。
grafana-util alert diff --url http://localhost:3000 --diff-dir ./alerts/raw --output-format json
```

## 相關命令

- [alert](./alert.md)
- [alert export](./alert-export.md)
- [alert import](./alert-import.md)
- [共用 diff JSON contract](../../user-guide/zh-TW/diff-json-contract.md)

CLI schema 快速查詢：

- `grafana-util alert diff --help-schema`
- [共用 diff JSON contract](../../user-guide/zh-TW/diff-json-contract.md)
