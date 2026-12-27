# `grafana-util workspace import-resource`

## 用途

如果寫入回應空白或不符合資源格式，即使讀回的設定相符，也無法確認是本次命令寫入。請先核對目標，再重新預覽。

指定一個 Grafana 原生 JSON 檔即可預覽。加上 `--apply` 可建立資源。要更新整份 spec 時，請再指定一個新的備份路徑。

## 範例
```bash
# 預覽 region 資源，不寫入。
grafana-util workspace import-resource region.json --profile lab
# 將 region 資源寫入 lab。
grafana-util workspace import-resource region.json --profile lab --apply
# 更新前備份現有資源。
grafana-util workspace import-resource region.json --profile lab --apply --backup-file previous.json
```

## 輸入
Variable 使用 `dashboard.grafana.app/v2`，AlertRule、RecordingRule 與 RuleSequence 使用 `rules.alerting.grafana.app/v1beta1`。以檔案中的版本決定 API。不可匯入 status 遮蔽清單。以下為自訂變數範例。

```json
{
  "apiVersion": "dashboard.grafana.app/v2",
  "kind": "Variable",
  "metadata": {"name": "region", "namespace": "default"},
  "spec": {"kind": "CustomVariable", "spec": {
    "name": "region", "query": "east,west", "current": {"text": "east", "value": "east"},
    "options": [], "multi": false, "includeAll": false, "hide": "dontHide",
    "skipUrlSync": false, "allowCustomValue": true
  }}
}
```

請提供完整 spec。metadata 僅保留 name、namespace、選填的 uid、resourceVersion 和 grafana.app/folder 註解。規則須指定資料夾。資料夾變數使用 `名稱--資料夾UID`。目的組織 1 對應 default，其他組織對應 org-編號。

## 主要旗標
- `--dry-run`：預設只讀取目標並列出變更欄位名稱。伺服器會在寫入時完成最終驗證。
- `--apply`：重查目標、寫入一次並讀回。內容相同時跳過寫入。
- `--backup-file`：更新前保存舊 spec。備份是可能含機密的明文，請放在安全位置。復原時用同一指令預覽備份檔，再套用並另選新備份路徑。
- `--if-match`：選填。帶入預覽的 fingerprint 可在檔案、目標或版本變動時停止。未指定時按當下重新查到的狀態和檔案中的 UID、版本條件執行。

遇到版本衝突或寫入結果不確定時，請檢查實際資源並重新預覽。指令不會自動重送寫入或刪除資源。

## 還原先前的設定

請在已有的私人目錄選用新檔名。備份失敗時不會送出更新，請勿用未完成的檔案還原。更新成功後，先預覽備份並確認目標，再執行還原。第二份備份會保留還原前的狀態。

```bash
# 預覽從備份還原的結果。
grafana-util workspace import-resource previous.json --profile lab
# 還原備份並保存還原前的狀態。
grafana-util workspace import-resource previous.json --profile lab --apply --backup-file before-restore.json
# 預覽從備份還原的結果。
grafana-util workspace import-resource previous.json --profile lab
```

最後一次預覽應顯示 `unchanged`。要偵測預覽後的變更，可在第二個命令加上 `--if-match` 並帶入第一個命令的 fingerprint。

## 相關指令
- [workspace](./workspace.md)
