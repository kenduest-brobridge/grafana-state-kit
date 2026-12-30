# 實戰錦囊與最佳實踐

本章整理幾個真的會用到的 Grafana 維運配方。重點不只是指令本身，而是什麼時候該用、成功長什麼樣、失敗先查哪裡。

請把每個錦囊當成一個小型案例讀。先看問題是否符合你的現場，再確認「適合什麼時候用」是否吻合，最後才執行命令。命令是案例的最後一步，不是整個案例本身。

## 適用對象

- 想快速套用既有維運做法的人
- 需要把 dashboard、alert、access 的常見操作做成標準套路的人
- 想先看成功判準與失敗檢查點的人

## 主要目標

- 把常見情境拆成可重複的做法
- 先讓你知道哪個 lane、哪個流程比較對
- 減少靠猜來操作 Grafana 的次數

## 採用前後對照

- 以前：維運範例看起來像沒有結構的命令集合。
- 現在：每個錦囊都先說問題、再說安全路徑、再說預期結果，最後補上要先檢查的失敗點。

## 成功判準

- 你可以直接照著範例走，而且知道第一步哪裡是安全的。
- 你看得懂什麼結果代表工作流真的成功。
- 你也知道哪一種失敗應該先停下來，不要直接碰 live。

## 失敗時先檢查

- 如果錦囊假設的 source lane 不對，先停下來調整，不要繼續。
- 如果輸出或預覽跟你想要的結果不同，先檢查 staged input，再決定要不要動 live。
- 如果這個範例對你的任務還是太薄，請改看指令參考取得精確旗標。

---

## 處理中斷的匯入與復原

### 何時需要 --yes

一般匯入預設預覽。加上 `--overwrite` 直接新增或更新，加上 `--overwrite --dry-run` 只看覆寫計畫。告警覆寫仍須提供 `--if-match`。

| 操作 | 何時加 `--yes` |
| --- | --- |
| Dashboard、Alert、Datasource 匯入 | 只新增時使用。Dashboard 和 Datasource 跨組織建立新組織時也需要 |
| Dashboard、Alert 還原 | 確認要寫入。只還原仍存在的項目 |
| Access team | 單用只建缺少的團隊。需移除成員時用 `--overwrite --yes` |
| Access user | 只有移除團隊成員時才搭配 `--overwrite` 使用 |
| Access org、service-account | 直接用 `--overwrite`。不可單用 `--yes` |

### 中斷後核對新增紀錄

第一次新增前，stderr 會列出私有紀錄檔 `grafana-created-*.jsonl`。它位於 `$XDG_STATE_HOME/grafana-util/imports/`，未設定時使用 `~/.local/state/grafana-util/imports/`。成功後只會清除本次紀錄。若無法安全寫入意圖，就不送出該筆新增。

按 `op` 配對同一筆操作。只有 `intent` 表示結果未知，可能尚未送出，也可能已經生效。看到 `confirmed` 表示已收到成功回應。先用原設定檔和組織查詢線上資源，依 UID 或 `row:2` 等序號對照原匯入資料，再決定是否重試或清理。保留原始輸入順序。寫入前重查不能鎖住其他操作者。

若出現 `(path omitted) route=…`，請比對同一站點過去的寫入摘要和紀錄檔。短碼可區分同主機的子路徑，不含帳密或查詢參數，不能代替核對完整設定檔。

### 檢查狀態並比對備份

匯入中斷後不會自動回滾。覆寫匯入在修改已比對的既有紀錄前，會先把先前狀態備份到私有的 `before-*` 同層目錄或新的 `--backup-dir ./before` 路徑。請先將該備份與線上 Grafana 比對。面板、告警與資料來源的 `diff` 在相符時回傳結束代碼 `0`，有變更時回傳 `1`，發生錯誤時回傳 `2`。Access 的 user、team、org 與 service-account 都有 `diff`。比對完成即回傳 `0`，即使有差異也一樣，錯誤回傳 `1`。請讀取差異內容，再用匯入預覽確認會寫入哪些項目。以下按備份類型選一行執行。

```bash
# 比對面板內容，忽略修訂版號。
grafana-util dashboard diff ./before --profile dev --ignore-version
# 比對線上告警資源與本機檔案。
grafana-util alert diff ./before --profile dev
# 比對線上資料來源與本機檔案。
grafana-util datasource diff ./before --profile dev
```

### 決定重試或復原

所有匯入預設皆為預覽，加上 `--overwrite` 才會直接寫入。先重新預覽原始匯入，確認不會覆蓋其他人的修改再重試。若線上紀錄出現非預期變更而需回到先前狀態，請改以 `./before` 進行復原。面板與告警使用 `restore` 復原既有紀錄，支援的遺失資源則先以 `import --missing-only` 預覽後再確認重建。資料來源與存取資源沒有 `restore` 指令，建議先以 `--overwrite --dry-run` 預覽再執行 `--overwrite` 重新匯入 `./before`。

### 解決漂移衝突

每次預覽都應輸出到輸入目錄之外的新檔案，再核對設定檔、組織與預計變更。寫入時 stderr 的目的地摘要只顯示站點，不含 URL 路徑。告警的覆寫匯入與還原必須提供 `--if-match`，面板、資料來源與存取資源則為選填。若 `--if-match` 拒絕過期摘要，或復原因目標不相符與識別不存在而中止，請重新比對並檢視線上變更，產生新的預覽後再寫入。

```bash
# 儲存面板的還原預覽。
grafana-util dashboard restore ./before --profile dev --json > dashboard-recovery.json
# 先核對面板預覽再寫入。
grafana-util dashboard restore ./before --profile dev --yes --if-match @dashboard-recovery.json

# 告警備份另用以下流程。
grafana-util alert restore ./before --profile dev --json > recovery.json
# 先核對預覽再寫入。
grafana-util alert restore ./before --profile dev --yes --if-match @recovery.json

# 資料來源備份另用以下流程。
grafana-util datasource import ./before --profile dev --overwrite --dry-run --json > ds-recovery.json
# 先核對預覽再寫入。
grafana-util datasource import ./before --profile dev --overwrite --if-match @ds-recovery.json
```

### 復原團隊成員

請在原組織匯入 Access 團隊備份，並比對預覽與線上名單。寫入摘要若出現 `(path omitted)`，表示網址路徑已隱藏。同一主機有多套 Grafana 時，請先核對設定檔的完整路徑。多人操作或自動化時建議使用指紋。

```bash
# 預覽團隊和成員的還原結果。
grafana-util access team import --input-dir ./before --profile admin --overwrite --dry-run --json > recovery.json
# 確認要移除的成員後才加 --yes。
grafana-util access team import --input-dir ./before --profile admin --overwrite --if-match @recovery.json --yes
```

沒有移除成員時可省略 `--yes`。其他備份請參閱[使用者](../../commands/zh-TW/access-user.md)、[組織](../../commands/zh-TW/access-org.md)和[服務帳戶](../../commands/zh-TW/access-service-account.md)。

### 驗證結果與機密資料

復原不會移除新建立的紀錄，也不會還原資料來源機密或服務帳戶權杖。資料來源復原會保留現有機密，組織範圍的使用者復原不含 Team Admin 角色，且移除團隊成員須先核對受影響成員再加 `--yes`。請讀取 `diff` 內容核對殘留差異，尤其是 Access。

## 錦囊 1：跨環境搬移面板

CLI 搬移請使用 Classic 匯出目錄，`prompt/` 檔案供 Grafana 網頁匯入。以下假設已設定 `dev` 和 `stage` 兩個 profile。切換環境時，請明確指定目的端。

```bash
# 將 dev 的面板匯出至本機目錄。
grafana-util dashboard export --profile dev --output-dir ./dev-assets
# 預覽匯入測試環境的結果。
grafana-util dashboard import ./dev-assets --profile stage --dry-run
```

核對目的端、面板 UID 和資料夾後，將 `--dry-run` 換成 `--yes` 再執行匯入。預設不覆寫既有 UID。使用預設目錄時，匯出可省略 `--output-dir`，匯入則指定 `./dashboards`。若要保留每次備份，請使用不同目錄。

### 資料夾或資料來源 UID 不同時

以下範例會沿用來源資料夾結構，並把來源 UID 對應到已核對的目標 UID。面板都要放進 General 時可省略 `--ensure-folders`，UID 相同時可省略 `--map-datasource`。

```bash
# 預覽建立資料夾與測試環境的資料來源對應。
grafana-util dashboard import ./dev-assets --profile stage --ensure-folders --map-datasource prom-dev=prom-stage --dry-run
```

寫入時沿用相同選項。若使用混合格式備份且要保留 Classic 資料夾，比對與匯入都指定 `--input-format raw`，並從標準錯誤輸出的 `selected=` 確認格式。另需比對內容時，可執行 `grafana-util dashboard diff ./dev-assets --profile stage --map-datasource prom-dev=prom-stage`。

### 更新既有面板

備份後印出的復原預覽指令會保留原本指定的目的端 `--profile`。執行前請核對目標，沿用同一份設定檔和連線覆寫參數。指令會省略網址和憑證。

預覽時加上 `--overwrite --backup-dir ./before --dry-run`。核對預覽列出的 `--if-match` 指令後再執行。要復原覆寫，先用 `grafana-util dashboard restore ./before --profile stage` 預覽，確認目的端及後續編輯後再加上 `--yes`。還原會跳過已不存在的面板。要重建已刪除的面板，請從原始備份選取該面板，先做匯入預覽。

---

## 錦囊 2：匯入前的依賴性盤點

**問題描述**：dashboard 匯入成功了，但 panel 因缺少 data source 而全部壞掉。

**採用前**：你常常要等匯入完成後，才知道某些 panel 根本接不到需要的 data source。

**採用後**：在正式匯入前，就能先知道缺哪個 data source、哪批 dashboard 會被卡住。

**解決方案**：匯入前先跑 **pre-import inspection**。

```bash
# 做法：匯入前先跑 pre-import inspection。
grafana-util dashboard dependencies --input-dir ./backups/raw --input-format raw --output-format text
```

**檢查重點**：確認依賴報告列出的每個 datasource，都存在於目標環境的 `datasource list`。

**適合什麼時候用**：正式匯入前、promotion bundle 送審前，或確認某批 dashboard export 是否真的可攜時。

**成功判準**：

- 所有必要 data source UID 都在目標環境存在
- 缺少的依賴在匯入前就已被找出
- 你能說清楚哪些 dashboard 被阻擋、原因是什麼

**失敗時先檢查**：

- 目標環境是否用了不同的 data source 命名或 UID 慣例
- 你是否匯出了正確的 lane
- 目標 credential 是否真的能列出你預期的 data source

---

## 錦囊 3：批次加標籤或更名 (Surgical Patching)

**問題描述**：你需要一次幫很多 dashboard 加 tag 或做機械式更名。

**採用前**：這種小改動很容易退化成手改 JSON，或一支很難 review 的臨時腳本。

**採用後**：修改仍然是機械式的，但過程可以 review，匯入前也還能先 preview。

**解決方案**：在迴圈中使用 `patch`，然後在 replay 前先 preview。

```bash
# 對每個 raw dashboard 檔套用同一個本地 tag patch。
for file in ./dashboards/raw/*.json; do
  grafana-util dashboard patch --input "$file" --tag "ManagedBySRE" --output "$file"
done

# replay 前先 dry-run，確認不會直接改 live dashboard。
grafana-util dashboard import ./dashboards/raw --profile dev --overwrite --dry-run --table
```

**適合什麼時候用**：修改是本機、機械式，而且可以清楚 review 的結構調整時。

**不適合什麼時候用**：如果 patch 邏輯太複雜、已經看不出風險，或它其實依賴 live discovery，就不該只用單純迴圈硬改。

**成功判準**：

- 改完的檔案仍能在 Git 中清楚 review
- 重複 patch 不會產生意外漂移
- 匯入前仍會先跑 `--dry-run`

**失敗時先檢查**：

- 你 patch 的是不是正確 lane 與正確檔案集合
- 這次修改是不是其實應該落在 `prompt/` 而不是 `raw/`
- 匯入前是否先跑了 `--dry-run`

---

## 錦囊 4：驗證告警路由邏輯

**問題描述**：通知策略很複雜，你很難只靠眼睛判斷告警最後會送到哪個 receiver。

**解決方案**：使用 `preview-route` 模擬匹配結果。

```bash
# 用一組 critical alert label 模擬 desired route tree 的匹配結果。
grafana-util alert preview-route \
  --desired-dir ./alerts/desired \
  --label service=order \
  --severity critical
```

**目標**：確認輸出中的 `receiver` 是否符合預期的 Slack channel 或 PagerDuty service。

**適合什麼時候用**：label、route 或 notification policy 有變更，而你想在大家先假設「應該會送對地方」之前先得到明確答案時。

**成功判準**：

- 輸出的 receiver 與預期一致
- 本來應該分流 critical 路徑的 label，真的有分流成功
- preview 結果會在 plan/apply 之前先被 review

**失敗時先檢查**：

- preview 使用的 label 是否真的和 rule 實際會送出的 label 一樣
- desired alert files 與 notification policies 是否同步
- 問題是 route 邏輯，還是 rule 本身分類就錯了

---

## 專家建議

- **UID 一致性**：務必在 JSON 中定義穩定的 `uid`，不要依賴自動遞增的 `id`。
- **預覽優先**：任何 live 變動前，先跑 `--dry-run`。
- **Git 整合**：只把 `raw/` 與 `desired/` 視為真正值得版本管理的核心來源。
- **先確認憑證範圍**：recipe 看起來失敗時，先確認 credential 是否真的看得到目標 org、folder 或管理員操作面。
- **角色分工**：流程選擇先看 handbook，需要精確旗標時再切到指令頁。

---
[⬅️ 上一章：技術參考手冊](reference.md) | [🏠 回首頁](index.md) | [➡️ 下一章：疑難排解與名詞解釋](troubleshooting.md)
