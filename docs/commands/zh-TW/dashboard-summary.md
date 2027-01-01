# dashboard summary

## 用途
分析 Grafana 或本機匯出目錄中的面板、變數、資料來源與查詢。

## 何時使用
要看表格或產生治理報告時，選擇 `summary`。需要 Mermaid 或 DOT 關聯圖時，使用 [dashboard dependencies](./dashboard-dependencies.md)。兩者均支援線上與離線來源。

## 採用前後對照

執行前選定組織或匯出目錄，完成後從報告找出需要進一步檢查的面板。

## 重點旗標
- `--input-dir` 指定本機匯出目錄。
- `--page-size`：儀表板搜尋的每頁筆數。
- `--concurrency`：最大平行抓取工作數。單一組織平行掃描時，每張面板遇到 HTTP 429 或 502–504，含首次請求合計最多三次。若無權讀取目前組織，掃描會停止。
- `--org-id`：分析指定的 Grafana org。
- `--all-orgs`：跨所有可見 org 分析。
- `--output-format`、`--output-file`、`--interactive`、`--no-header`：輸出控制。
- `--report-columns`：把 table、csv 或 tree-table 的 query 輸出裁成指定欄位。可用 `all` 展開完整 query 欄位集合。
- `--list-columns`：列出支援的 `--report-columns` 值後直接結束。
- `--progress`：顯示抓取進度。

## 先決定輸出長什麼樣

- `table` / `text`：給人直接看，適合手動盤點與 review 前確認
- `governance` / `governance-json`：給 `policy`、`impact` 或後續治理流程重用
- `queries-json`：給查詢層分析或外部工具接手
- `interactive`：來源已經確認正確，想現場往下鑽時再開

## 範例

```bash
# 從備份產生治理報告。
grafana-util dashboard summary --input-dir ./dashboards/raw --output-format governance-json
```

```bash
# 用 repo 既有 profile 盤點 live Grafana。
grafana-util dashboard summary --profile prod --output-format governance
```

```bash
# 直接連到 live Grafana，用 interactive 模式現場查看結果。
grafana-util dashboard summary --url http://localhost:3000 --basic-user admin --prompt-password --interactive
```

## 成功判準

- 你能在不先匯出的情況下，看出 live 環境有哪些 dashboard 與查詢結構
- 治理或查詢輸出夠穩定，可直接交給 policy、impact、CI 或其他維運人員
- 結果反映所選的 live 組織或本機匯出目錄

## 失敗時先檢查

- 如果結果看起來比 UI 少，先檢查 org 範圍、憑證與資料夾權限
- 如果下一步指令無法讀取輸出，先確認你選的是 `governance-json`、`queries-json`，還是只給人看的表格
- 如果 interactive 能看到、JSON 卻不對，先比對 `--output-format` 與頂層結構
- 若要可重現的離線報告，保留匯出目錄並使用 `dashboard summary --input-dir ./dashboards/raw`

## 相關指令
- [dashboard dependencies](./dashboard-dependencies.md)
- [dashboard variables](./dashboard-variables.md)
- [dashboard impact](./dashboard-impact.md)
- [dashboard policy](./dashboard-policy.md)
