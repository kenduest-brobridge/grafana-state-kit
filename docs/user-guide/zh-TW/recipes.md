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

## 錦囊 1：跨環境搬移面板

CLI 搬移請使用 Classic 匯出目錄，`prompt/` 檔案供 Grafana 網頁匯入。以下假設已設定 `dev` 和 `stage` 兩個 profile。切換環境時，請明確指定目的端。

```bash
grafana-util dashboard export --profile dev --output-dir ./dev-assets
grafana-util dashboard import ./dev-assets --profile stage --dry-run
```

核對目的端、面板 UID 和資料夾後，移除 `--dry-run` 再執行匯入。預設不覆寫既有 UID。使用預設目錄時，匯出可省略 `--output-dir`，匯入則指定 `./dashboards`。若要保留每次備份，請使用不同目錄。

### 資料夾或資料來源 UID 不同時

以下範例會沿用來源資料夾結構，並把來源 UID 對應到已核對的目標 UID。面板都要放進 General 時可省略 `--ensure-folders`，UID 相同時可省略 `--map-datasource`。

```bash
grafana-util dashboard import ./dev-assets --profile stage --ensure-folders --map-datasource prom-dev=prom-stage --dry-run
```

寫入時沿用相同選項。若使用混合格式備份且要保留 Classic 資料夾，比對與匯入都指定 `--input-format raw`，並從標準錯誤輸出的 `selected=` 確認格式。另需比對內容時，可執行 `grafana-util dashboard diff ./dev-assets --profile stage --map-datasource prom-dev=prom-stage`。

### 更新既有面板

備份後印出的復原預覽指令會保留原本指定的目的端 `--profile`。執行前請核對目標，沿用同一份設定檔和連線覆寫參數。指令會省略網址和憑證。

預覽時加上 `--replace-existing --backup-dir ./before --dry-run`。核對預覽列出的 `--if-match` 指令後再執行。要復原覆寫，先用 `grafana-util dashboard restore ./before --profile stage` 預覽，確認目的端及後續編輯後再加上 `--yes`。還原會跳過已不存在的面板。要重建已刪除的面板，請從原始備份選取該面板，先做匯入預覽。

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
grafana-util dashboard import --input-dir ./dashboards/raw --replace-existing --dry-run --table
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
