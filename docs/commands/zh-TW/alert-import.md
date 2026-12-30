# `grafana-util alert import`

混合備份含有無法安全新增的項目時，`--missing-only` 會中止整批。依照分類數量，在相同目標預覽建議的子目錄。預覽單一目錄不會補齊其他目錄的相依資源。

新增聯絡點前，在限本人讀取且未納入版本控制的副本中，將 `[REDACTED]` 換成目標機密。更新時可保留標記沿用對應機密，或填入新值輪替。若遮蔽欄位遺漏或空白，整批會停止，請依提示的 UID 找出檔案。

`alert export` 產生的 Classic `raw/` JSON 可用於 `alert diff` 和 `alert import`。`status resource export` 匯出的原生規則快照已遮蔽部分欄位，只供盤點比對。若要匯入單一原生規則，請準備完整的 `metadata` 和 `spec`，用 `workspace import-resource` 預覽。

既有規則即使在 `alert diff` 顯示相同，使用 `--overwrite` 仍可能送出更新。重跑前請先查看預覽中的 `would-update`。

匯入完整備份時，檔案的種類和 UID 或名稱必須符合索引。唯一的通知政策樹不需要 UID。若索引已過期，請重新匯出或直接指定要匯入的資源子目錄。

CLI 回報批次寫入失敗時，標準錯誤輸出會列出已收到成功回應的項目、停止位置及後續未嘗試數量。強制中止時可能沒有摘要。重試前請核對備份和線上狀態。

若備份的上層目錄唯讀，請使用 `--backup-dir`，在輸入範圍外可寫入的目錄指定新路徑。CLI 不會自行改存其他地方。部分寫入後，請在相同目標執行提示的唯讀指令，再單獨比對備份。 更新每筆聯絡點前會重查預檢後可見的變更，這項檢查不會鎖定目標。
若只要復原現有規則，可用 [alert restore](./alert-restore.md) 指定備份的 `raw/rules` 目錄預覽。

若只要補回缺少的規則，先用 `grafana-util alert import ./alerts/raw/rules --profile dev --missing-only` 預覽，核對後再加 `--yes`。既有資源會略過。

只搬規則時，指定 `./alerts/raw/rules` 即可預覽。有連結的規則需先還原對應面板，獨立規則可直接搬移。完整匯出可能包含 Grafana 預設的 `empty` 接收器。若目標缺少該接收器，且備份沒有同名聯絡點，匯入會在寫入前停止。

目錄可直接指定，也可使用 `--input-dir`，請擇一。匯入預設只預覽，只新增時加上 `--yes`。**`--overwrite --if-match @preview.json` 會直接寫入，無須 `--yes`。** 若要預覽覆寫，請用 `--overwrite --dry-run`。

```bash
# 預覽告警變更，不寫入。
grafana-util alert import ./alerts --profile dev --output-format json
```

單一組織的完整匯出可沿用匯出目錄。索引與檔案不一致時，先檢查缺檔或殘留舊檔。若只想處理特定內容，確認後直接指定資源目錄。


## 目的

用 Grafana API 匯入 alert 資源 JSON 檔。

## 使用時機

- 在 Grafana 內重建已匯出的 alert 套件。
- 搭配 `--overwrite` 更新既有的 alert 資源。
- 在真正變更前先預覽匯入動作。

## 處理告警漂移與復原

告警覆寫與還原各自需要一次預覽指紋。輸入或線上狀態有變時，先比對再重新預覽。範例將現有資源備份到新目錄。若需撤銷覆寫，請在同一目標預覽 `alert restore ./before`。還原會略過缺項，支援重建的資源可另用 `import --missing-only` 預覽。

```bash
# 預覽既有告警資源的更新。
grafana-util alert import ./alerts --profile dev --overwrite --dry-run --backup-dir ./before --json > preview.json
# 先核對預覽再寫入。
grafana-util alert import ./alerts --profile dev --overwrite --backup-dir ./before --if-match @preview.json
```

## 主要旗標

- `--input-dir` 可指定完整匯出或 `raw/` 目錄。
- `--overwrite` 會更新識別相符的資源。
- `--missing-only` 只可新增有固定 UID 的規則和聯絡點，以及有名稱的靜音時段，無法新增範本或通知政策樹。必要時可單獨指定支援的資源目錄。不可搭配 `--overwrite`、`--backup-dir` 或 `--if-match`。
- `--dry-run` 預覽匯入流程。
- `--output-format text` 是預設預覽格式。使用 `--overwrite --dry-run` 時，用 `--output-format json` 或 `--json` 可取得 `ifMatch`。寫入時請移除 `--dry-run` 和預覽格式選項。
- 覆寫（含通知政策樹）必須用 `--if-match @preview.json` 讀取預覽頂層的 `ifMatch`，或直接傳入 SHA-256 指紋。
- 覆寫前會在輸入路徑旁自動建立獨立的 `before-*` 備份目錄（Unix 上限擁有者存取）。若輸入位於含 `export-metadata.json` 或 `index.json` 的匯出目錄內，備份會放在該匯出目錄旁。可用 `--backup-dir "$HOME/alerts-before"` 指定專案和輸入目錄外的新目錄，並保留備份直到確認復原完成。預覽不建立備份。請將預覽檔存到輸入目錄外。
- 備份只保留更新前的資源。請限制目錄存取權限，另外保管機密。重新匯入備份不會刪除新增項目，也無法還原 Grafana 未回傳的機密。
- `--dashboard-uid-map` 與 `--panel-id-map` 用來在匯入時修正關聯的 alert 規則。

## 採用前後對照

- 之前：一筆一筆手動重建 alert 資源，或把 JSON 分開貼回 Grafana。
- 之後：直接匯入整份匯出套件，讓命令自己處理整個資源集。

## 成功判準

- dry-run 輸出看起來跟你預期要匯入的資源一致。
- 實際匯入後，規則、聯絡點、靜音時段、範本與政策都回到預期狀態。
- 如果有 dashboard 連動規則，匯入後的對應也還是對的。

## 失敗時先檢查

Grafana 12.0 匯出的內建聯絡點可能沒有 UID。只有目標有唯一相符且可見設定相同的聯絡點時，匯入才會略過該項。否則會在寫入前停止。若只要搬移規則，可單獨匯入 `raw/rules`。

- 保留原匯出路徑時，可從其他工作目錄執行比對或匯入。若已改名或搬移備份，請先核對索引路徑與 `raw/` 內容。
- 如果 dashboard 連動規則有搬動，匯入前先補上 dashboard / panel 對應表。
- 需要覆蓋既有資源時，記得加 `--overwrite`。

## 範例

```bash
# 預覽覆寫並核對 JSON 的 ifMatch。
grafana-util alert import ./alerts --profile dev --overwrite --dry-run --json > preview.json
```

```bash
# 核對 preview.json 後，沿用相同來源與目標。
grafana-util alert import ./alerts --profile dev --overwrite --backup-dir ./alerts-before --if-match @preview.json
```

## 相關命令

- [alert](./alert.md)
- [alert export](./alert-export.md)
- [alert diff](./alert-diff.md)
- [alert restore](./alert-restore.md)
