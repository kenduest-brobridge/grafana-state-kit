# dashboard summary

## 用途
分析 Grafana 或本機匯出目錄中的面板、變數、資料來源與查詢。

## 何時使用
要看表格或產生治理報告時，選擇 `summary`。需要 Mermaid 或 DOT 關聯圖時，使用 [dashboard dependencies](./dashboard-dependencies.md)。兩者均支援線上與離線來源。

## 範例
```bash
# 從備份產生治理報告。
grafana-util dashboard summary --input-dir ./dashboards/raw --output-format governance-json
```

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

## 範例（由淺到深）

```bash
# 先用 repo 既有 profile 盤點 live Grafana。
grafana-util dashboard summary --profile prod --output-format governance
```

```bash
# 直接連到 live Grafana，先用 interactive 模式現場看內容。
grafana-util dashboard summary --url http://localhost:3000 --basic-user admin --basic-password admin --interactive
```

```bash
# 產生可重用的治理輸出，留給後續 policy / impact / CI。
grafana-util dashboard summary --url http://localhost:3000 --token "$GRAFANA_API_TOKEN" --output-format governance
```

## 成功判準

- 你能在不先匯出的情況下，看出 live 環境有哪些 dashboard 與查詢結構
- 產物格式足以直接接到下一步，而不是還要重新抓一次資料
- 同一份輸出可以支撐 review、治理或影響分析，而不是每一步都重跑不同命令

## 失敗時先檢查

- 如果結果看起來比 UI 少，先檢查 org、權限與憑證，不要先懷疑 renderer
- 如果要給下一步工具吃，先確認你選的是 `governance-json` 或 `queries-json`，而不是只有人看得懂的格式
- 如果 interactive 能看到、JSON 卻不對，先比對 `--output-format` 與 top-level shape

## 相關指令
- [dashboard dependencies](./dashboard-dependencies.md)
- [dashboard variables](./dashboard-variables.md)
- [dashboard impact](./dashboard-impact.md)
- [dashboard policy](./dashboard-policy.md)
