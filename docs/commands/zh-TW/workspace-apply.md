# `grafana-util workspace apply`

## 用途

寫入 Dashboard 時會移除備份的數字 ID 與版本號。若計畫顯示目標規則已有註解或通知路由設定，且替換可能清除這些內容，該規則只能預覽。

指定的預覽檔不存在時，請確認路徑，或在原本的 `workspace preview` 指令加上 `--save-plan plan.json` 重新產生。套用前請先檢查新檔案。CLI 不會改用其他預覽檔。

用 `--live 計畫檔` 指定要寫入 Grafana 的預覽。先確認變更與目標 profile。一般使用不必另外執行 review。

## 主要旗標
- `--live`：指定先前 preview 用 `--save-plan` 儲存的 JSON。
- `--allow-folder-delete`、`--allow-policy-reset`：分別允許刪除資料夾、重設通知政策。
- `--preview-file` 搭配 `--approve`：只輸出本機執行內容。舊腳本可繼續加 `--execute-live` 寫入。自動搜尋出多個候選檔案時會停止寫入。

## 範例
```bash
# 將已儲存的計畫寫入 lab。
grafana-util workspace apply --live plan.json --profile lab
```

## 相關指令
- [workspace](./workspace.md)
- [workspace preview](./workspace-preview.md)
- [workspace ci](./workspace.md#ci)
