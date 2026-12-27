# `grafana-util status resource diff`

## 用途
離線比對兩份資源清單，不需要 Grafana 連線。

## 重點旗標
- `--before`：較早匯出的檔案。
- `--after`：較晚匯出的檔案，來源代號、namespace 和種類必須一致。
- `--full-visibility`：確認兩次完整讀取都能看到全部物件，才將消失的名稱標為已刪除。

## 補充說明
JSON 列出新增、變更、刪除與未知的名稱。即使摘要相同，版本改變也會列為變更。資料不足或權限遭拒時，即使指定完整可見，仍以非零狀態退出。

## 範例
```bash
# 比對兩份本機資源快照。
grafana-util status resource diff --before before.json --after after.json
```

## 相關指令
- [resource](./resource.md)
- [resource export](./resource-export.md)
