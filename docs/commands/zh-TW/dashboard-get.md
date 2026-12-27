# dashboard get

使用清單中的 UID 直接印出 JSON 草稿。加 `--output` 另存新檔，舊的 `--dashboard-uid` 仍需搭配 `--output`。輸出可能包含查詢內容，請留意終端與 CI 紀錄。

```bash
# 印出面板草稿。
grafana-util dashboard get cpu-main --profile dev
```

## 用途
將一個線上儀表板抓取成 API 安全的本地 JSON 草稿。

## 何時使用
當您需要把某個線上儀表板複製成本地版本，方便檢視、修補、複製或後續釋出時，使用這個指令。

## 重點旗標
- `grafana-util dashboard get cpu-main --ownership --profile dev` 只輸出 UID 與管理來源。`git-sync-managed` 請回來源儲存庫修改，`file-provisioned` 請改佈建檔。`managed-unknown` 表示來源未確認，`api-managed` 不代表具有寫入權限。此摘要不能搭配 `--output`。
- `--dashboard-uid`：要抓取的線上 Grafana 儀表板 UID。
- `--output`：將抓回來的草稿寫到這個路徑。
- 共用線上旗標：`--url`、`--token`、`--basic-user`、`--basic-password`、`--profile`。

## 範例
```bash
# 將一個線上儀表板抓取成 API 安全的本地 JSON 草稿。
grafana-util dashboard get --profile prod --dashboard-uid cpu-main --output ./cpu-main.json
```

```bash
# 將一個線上儀表板抓取成 API 安全的本地 JSON 草稿。
grafana-util dashboard get --url http://localhost:3000 --basic-user admin --basic-password admin --dashboard-uid cpu-main --output ./cpu-main.json
```

```bash
# 將一個線上儀表板抓取成 API 安全的本地 JSON 草稿。
grafana-util dashboard get --url http://localhost:3000 --token "$GRAFANA_API_TOKEN" --dashboard-uid cpu-main --output ./cpu-main.json
```

## 相關指令
- [dashboard clone](./dashboard-clone.md)
- [dashboard patch](./dashboard-patch.md)
- [dashboard review](./dashboard-review.md)
