# `grafana-util status resource export`

`summary` 和 `export` 產生相同的遮蔽清單。這份清單不能還原。比對相同只代表摘要欄位相同。

## 用途
匯出經過遮蔽的清單供離線審查，無法用於還原資源。

## 重點旗標
- `--source-id`：指定代表實例、組織和讀取權限範圍的非機密代號。
- `--output-file`：每次使用新的 JSON 路徑，避免覆蓋既有資料。
- `--namespace`：預設為 `default`。
- `--api-mode`：variables 可用 auto 或 v2，三種規則須指定 v1beta1。

## 補充說明
Grafana 13.4.1 提供 variables、app-alert-rules、recording-rules 與 rule-sequences。API 讀取失敗會寫入不含項目的失敗紀錄並以非零狀態退出。實測 Grafana 12 對應端點回傳 404。

## 範例
```bash
# 儲存應用程式告警規則快照。
grafana-util status resource export app-alert-rules --api-mode v1beta1 --profile lab --source-id lab-org1 --output-file rules.json
```

## 相關指令
- [resource](./resource.md)
- [resource diff](./resource-diff.md)
