# dashboard dependencies

## 用途
查看面板、變數、資料來源與告警之間的關係。可讀取 Grafana 或本機匯出目錄。

## 何時使用
要看依賴關係或畫圖時使用此命令。需要表格、查詢清單或治理報告時，使用 [dashboard summary](./dashboard-summary.md)。

## 採用前後對照

從面板目錄或已儲存的報告產生關聯圖，便能看出每個資料來源有哪些面板使用。

## 重點旗標
- `--profile` 或 `--url` 指定線上來源。離線分析用 `--input-dir`。
- `--input-format` 可選 `raw`、`provisioning`、`git-sync`。混合目錄用 `--input-type raw` 或 `--input-type source` 指定來源。
- 將 `dashboard summary` 的 `governance-json` 和 `queries-json` 報告分別傳給 `--governance` 和 `--queries`，用 `--alert-contract` 加入告警關聯。
- `--output-format` 可選 `text`、`json`、`mermaid`、`dot`。
- `--output-file` 寫入檔案，`--also-stdout` 同時輸出至終端。`--interactive` 開啟互動檢視。

## 範例
```bash
# 以 Mermaid 繪製線上相依關係。
grafana-util dashboard dependencies --profile dev --output-format mermaid
# 離線查看相依關係。
grafana-util dashboard dependencies --input-dir ./dashboards/raw --output-format text
# 讀取佈建面板並輸出 JSON。
grafana-util dashboard dependencies --input-dir ./dashboards/provisioning --input-format provisioning --output-format json
```

## 相關指令
- [dashboard export](./dashboard-export.md)
- [dashboard diff](./dashboard-diff.md)
- [dashboard policy](./dashboard-policy.md)
