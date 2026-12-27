# `grafana-util alert import`

既有規則即使在 `alert diff` 顯示相同，使用 `--replace-existing` 仍可能送出更新。重跑前請先查看預覽中的 `would-update`。

匯入完整備份時，檔案的種類和 UID 或名稱必須符合索引。唯一的通知政策樹不需要 UID。若索引已過期，請重新匯出或直接指定要匯入的資源子目錄。

批次寫入中斷時，標準錯誤會列出已收到成功回應的項目、停止位置及後續未嘗試數量。先讀回停止的那筆，再決定是否重試。
只回復規則時，將原始 `raw/rules` 中要回復的檔案複製到空目錄，以 `--replace-existing --dry-run` 預覽，避免改動通知設定。

只搬規則時，指定 `./alerts/raw/rules` 並加上 `--dry-run` 預覽。有連結的規則需先還原對應面板，獨立規則可直接搬移。完整匯出可能包含 Grafana 預設的 `empty` 接收器。若目標缺少該接收器，且備份沒有同名聯絡點，匯入會在寫入前停止。

目錄可直接指定，也可沿用 `--input-dir`。兩種寫法只能選一種。以下只做預覽，移除 `--dry-run` 會嘗試寫入。

```bash
# 預覽告警變更，不寫入。
grafana-util alert import ./alerts --profile dev --dry-run --output-format json
```

單一組織的完整匯出可沿用匯出目錄。索引與檔案不一致時，先檢查缺檔或殘留舊檔。若只想處理特定內容，確認後直接指定資源目錄。


## 目的

用 Grafana API 匯入 alert 資源 JSON 檔。

## 使用時機

- 在 Grafana 內重建已匯出的 alert 套件。
- 搭配 `--replace-existing` 更新既有的 alert 資源。
- 在真正變更前先預覽匯入動作。

## 主要旗標

- `--input-dir` 可指定完整匯出或 `raw/` 目錄。
- `--replace-existing` 會更新識別相符的資源。
- `--dry-run` 預覽匯入流程。
- `--json` 將 dry-run 輸出呈現為結構化 JSON。
- `--dashboard-uid-map` 與 `--panel-id-map` 用來在匯入時修正關聯的 alert 規則。

## 採用前後對照

- 之前：一筆一筆手動重建 alert 資源，或把 JSON 分開貼回 Grafana。
- 之後：直接匯入整份匯出套件，讓命令自己處理整個資源集。

## 成功判準

- dry-run 輸出看起來跟你預期要匯入的資源一致。
- 實際匯入後，規則、聯絡點、靜音時段、範本與政策都回到預期狀態。
- 如果有 dashboard 連動規則，匯入後的對應也還是對的。

## 失敗時先檢查

- 保留原匯出路徑時，可從其他工作目錄執行比對或匯入。若已改名或搬移備份，請先核對索引路徑與 `raw/` 內容。
- 如果 dashboard 連動規則有搬動，匯入前先補上 dashboard / panel 對應表。
- 需要覆蓋既有資源時，記得加 `--replace-existing`。

## 範例

```bash
# 用 Grafana API 匯入 alert 資源 JSON 檔。
grafana-util alert import --url http://localhost:3000 --input-dir ./alerts/raw --replace-existing
```

```bash
# 用 Grafana API 匯入 alert 資源 JSON 檔。
grafana-util alert import --url http://localhost:3000 --input-dir ./alerts/raw --replace-existing --dry-run --json
```

## 相關命令

- [alert](./alert.md)
- [alert export](./alert-export.md)
- [alert diff](./alert-diff.md)
