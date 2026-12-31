# dashboard export

## 用途
將儀表板匯出成適合 Git 管理的 `raw/`、`prompt/` 與 `provisioning/` 檔案，必要時也可附帶逐版本 `history/` 成品。

沒有面板時，匯出索引和中繼資料會記錄零筆。`--all-orgs` 的摘要也會列出空組織。用 Classic 比對時，請選該組織的 `raw/` 目錄，加了 `--native` 則選 `classic/raw/`。若有舊面板或舊組織目錄殘留，請改用新目錄。

原生 API 回傳零筆時會產生空的 `objects/` 目錄和索引。若只匯出原生格式，而 Grafana 未提供任何指定的穩定版 API，匯出會失敗。請連同索引和中繼資料一起保存。

面板匯出會先在各目標目錄準備整批暫存檔，再逐檔替換。請預留可同時容納新舊備份的磁碟空間。覆寫會拒絕符號連結、唯讀檔及 Unix 硬連結。如果替換失敗，CLI 會嘗試回復先前的檔案，並列出需要手動回復的原檔位置。

## 何時使用
當您需要一個本地匯出樹，供後續匯入、檢視、比對、Git review 或檔案 provisioning 工作流程使用時，使用這個指令。若您也需要每個匯出 org 範圍各自的版本歷史成品，請加上 `--include-history`。`prompt/` 路徑是給 Grafana UI 匯入用，不是給 dashboard API 匯入用；如果您只有一般或 raw 的 dashboard JSON，需要先轉成 prompt JSON，請使用 `dashboard convert raw-to-prompt`。

## 匯出單張儀表板供 Grafana 匯入
要用 CLI 匯回，請保留資料來源參照，匯出後用 `grafana-util dashboard import ./out/share/cpu.classic.json --profile lab --dry-run` 預覽。支援原生 v2 的站台也能用相同方式匯回 v2 檔案。含未解析輸入的外部分享檔請使用 Grafana 介面。

用 `--dashboard-uid` 指定已儲存的儀表板，格式可選 `--model classic`（預設）或 `--model v2`。預設保留資料來源參照。若希望在 Grafana 匯入時重選資料來源，加上 `--share-externally`。

```bash
# 以 Classic JSON 保留原資料來源引用。
grafana-util dashboard export --profile lab --dashboard-uid cpu --model classic --output-dir ./out
# 讓接收者在 v2 匯入時選擇資料來源。
grafana-util dashboard export --profile lab --dashboard-uid cpu --model v2 --share-externally --output-dir ./out
```

上例分別產生 `out/share/cpu.classic.json` 與 `out/share/cpu.v2.external.json`。加上 `--dry-run` 只驗證、不寫檔。覆寫檔案要指定 `--overwrite`。單張匯出與整批備份、run 目錄、歷史、provisioning 和 `--portable-v2` 分開使用。

- Classic 分享會建立 `__inputs` 並重設查詢變數的選值。Grafana 12 請用 Classic。指定 v2 需要穩定版 API，遇到 404 會停止。
- V2 分享使用 Grafana 查詢標籤，保留資料來源變數與跨面板查詢參照。請使用目前組織的 namespace。若含 Library Panel，請用 Classic 或由 Grafana 官方匯出功能將它轉成一般面板。
- 跨實例分享需要資料來源讀取權限。檔案仍可能包含查詢、常數、資料來源顯示名稱和自訂中繼資料，交付前請檢查。

## 採用前後對照
- **採用前**：匯出比較像一次性的備份動作，之後能不能 review、inspect 或 replay，通常要走到下一步才知道。
- **採用後**：匯出會變成整條工作流的第一份 artifact，後面可以接 inspect、diff、dry-run import 與 Git review。

## 重點旗標
- `--dashboard-uid`：將指定的儀表板匯出成 `share/` 下的單一 JSON 檔。
- `--model`：單張匯出可選 `classic` 或穩定版 `v2`。Grafana 12 請用 Classic。
- `--share-externally`：準備匯入時的資料來源選項。分享前請檢查查詢、常數與顯示名稱。
- `--output-dir`：匯出樹的目標目錄。
- `--org-id`：匯出指定的 Grafana org。
- `--all-orgs`：把每個可見 org 匯出到各自的子目錄。建議使用 Basic auth。
- `--flat`：直接把檔案寫入各個匯出變體目錄。
- `--overwrite`：取代既有的匯出檔案。
- `--without-raw`、`--without-prompt`、`--without-provisioning`：略過某個變體。
- `--include-history`：把逐版本 dashboard 歷史成品寫到每個匯出 org 範圍下的 `history/<uid>/vN.history.json`。
- `--native`：`--resource-format all` 的簡化寫法；加入目標實際提供的所有 stable native dashboard resource lane。不能和明確的 `--resource-format` 同時使用。
- `--resource-format`：加入原生 App Platform resource lane，可選 `none`（預設）、`v1`、`v2`、`all`。
- `--portable-v2`：清除 native v2 lane 已知的伺服器 metadata。須搭配 `--resource-format v2|all` 或 `--native`，且目標必須提供 v2 API；其他 lane 維持原本輸出。
- `--resource-namespace`：覆寫 resource export 使用的 App Platform namespace。resource-only export 必填；mixed export 未指定時，Grafana OSS 的 org 1 使用 `default`，其他 org 使用 `org-<id>`。
- `--provider-name`、`--provider-org-id`、`--provider-path`：自訂產生的 provisioning provider 檔案。
- `--provider-disable-deletion`、`--provider-allow-ui-updates`、`--provider-update-interval-seconds`：調整 provisioning 行為。
- `--run`：未指定 `--output-dir` 時，寫入 artifact workspace run。`timestamp` 會建立新的時間戳 run，`latest` 會重用最新紀錄的 run。
- `--run-id`：未指定 `--output-dir` 時，寫入指定名稱的 artifact workspace run。
- `--dry-run` 會檢查目標路徑衝突，不寫入檔案。實際匯出仍可能受可用空間或寫入權限限制。

## 說明
- 完整備份建議使用新目錄。歷史版本清理也納入同一批次。若替換期間斷電或強制終止程式，目錄仍可能混有新舊版本。請保留最近一次驗證過的備份，另開新目錄重試。
- UID 為 `index` 的面板會存成 `dashboard~index.json`，保留 `index.json` 給清單使用。檔案內的 UID 不變。
- 若兩個 UID 產生相同路徑，請將這兩張面板分別匯出到不同目錄。`--overwrite` 無法解決這類衝突。
- 預設會寫出 `raw/`、`prompt/`、`provisioning/`。
- 啟用 resource lane 時會使用 family layout：classic lanes 放到 `classic/`，原生 envelope 寫到 `resource-v1/objects/` 與／或 `resource-v2/objects/`。預設會原樣封存原生 envelope。
- `--portable-v2` 完整保留 v2 `spec`、resource name、來源 namespace、folder annotation、自訂 labels／annotations 與 ownership metadata。只移除 `status`、已知 server ObjectMeta 欄位（`uid`、`resourceVersion`、`generation`、`creationTimestamp`、`deletionTimestamp`、`deletionGracePeriodSeconds`、`managedFields`、`selfLink`）、`grafana.app/deprecatedInternalID` label，以及三個 server annotations：`grafana.app/createdBy`、`grafana.app/updatedBy`、`grafana.app/updatedTimestamp`。未知 metadata 仍會保留。
- Portable v2 export 要求每個 resource 都有穩定的 v2 Dashboard 身分，且 namespace 與此次要求一致。Resource-v2 import 以 `--resource-namespace` 選擇目的 namespace；artifact 保留的來源 namespace 不會覆寫目的地。來源 folder UID 不適用於目的地時，可透過 import 的 `--folder-uid` 取代。Ownership metadata 仍然可見；portable export 不會繞過 managed destination 的匯入保護。
- 預設 export 仍然只產生 Classic，保留既有 `raw/`、`prompt/` 與 `provisioning/` 行為。若下一步要讓 import 自動選擇可用的 resource-v2，請使用 `--native`。
- 寫入前會先 probe collection endpoint。明確指定 `v1` 或 `v2` 時，404 會直接報錯；`all` 只略過回傳 404 的版本，權限與伺服器錯誤不會被誤判成 unsupported。
- Resource artifact 是給 `/apis/dashboard.grafana.app/...` 使用，不是 Grafana UI import；v2 的 `spec.elements` 會完整保留，不會轉成 classic `panels`。
- Resource-only export（`--without-raw --without-prompt --without-provisioning --resource-format v1|v2|all`）必須指定 `--resource-namespace`，之後會直接列舉並寫出 served 的 App Platform collection，不需要 legacy dashboard、folder、datasource 或 org API 權限。
- Resource-only export 不支援 `--all-orgs`；每個 App Platform namespace 請個別執行一次匯出。
- Grafana Cloud resource endpoint 使用像 `stacks-123` 的 stack namespace；請以 `--resource-namespace stacks-123` 指定。
- 搭配 `--all-orgs` 時，優先用 Basic auth。
- 非 flat 的 `raw/` 與 `prompt/` 匯出會對齊 Grafana folder path，例如 `Platform / Team / Infra` 會成為 `raw/Platform/Team/Infra/`。
- Dashboard JSON 檔名使用穩定的 dashboard UID，例如 `raw/Platform/Team/Infra/cpu-main.json`，因此 title 變更只會改內容，不會造成檔案 rename。
- export index 會記錄每個 dashboard 的 `folderUid`、`folderTitle` 與完整 `folderPath`，讓後續 repair、review、conversion workflow 不必依賴 dashboard JSON 內一定有 `meta.folderUid`。
- 舊版匯出若仍是 leaf folder layout，可用 `dashboard convert export-layout` 修復。
- `--flat` 會把檔案直接寫在各變體目錄下。
- `--include-history` 會在每個匯出 org 範圍下加上逐版本 `history/<uid>/vN.history.json` 檔案。
- provider 檔案會寫到 `provisioning/provisioning/dashboards.yaml`。
- `raw/` 給 API import 或 diff，`prompt/` 給 UI import，`provisioning/` 給 file provisioning。
- 對 Grafana Git Sync target，Git repository 才是部署來源。Export output 可作為證據、review 或 migration input，但後續應更新 repo/PR 路徑，不要用直接 API import 繞過來源流程。

## Artifact workspace 輸出

如果沒有指定 `--output-dir`，`dashboard export` 會寫到所選 profile config 的 artifact workspace。預設設定檔是目前目錄的 `grafana-util.yaml`，也可以用 root `--config <file>` 或 `GRAFANA_UTIL_CONFIG` 指定。

如果 config 沒有設定 `artifact_root`，預設目錄是設定檔旁邊的 `.grafana-util/artifacts`。相對路徑的 `artifact_root` 也會以設定檔所在目錄為基準解析。

run layout 如下：

```text
<artifact_root>/<profile-or-default>/runs/<run-id>/dashboards/
<artifact_root>/<profile-or-default>/latest-run.json
```

新匯出建議使用 `--run timestamp`，需要固定 run 名稱時使用 `--run-id <name>`；`--run latest` 較適合後續本機讀取命令用來讀取最新成功 run。

## 匯出變體差異

`dashboard export` 預設一次產生三種 dashboard 表示法。這不是因為工具想多寫幾份檔案，而是因為 Grafana 後面有三條完全不同的入口：CLI/API 回放、UI 匯入，以及檔案 provisioning。匯出時先把三種路徑分清楚，後面 review、交接、部署時才不需要猜「這份 JSON 到底能不能拿去 import」。

把 `raw/` 當成現場原始底片。它最接近 API 讀回來的狀態，適合拿來備份、比對、審查、dry-run，再由 `dashboard import` 推回 Grafana。如果這次匯出是為了留下可追溯、可重跑、可放進 Git 的紀錄，通常從 `raw/` 開始。

把 `prompt/` 當成要交給人進 Grafana UI 的版本。它整理成 UI Import dashboard 流程比較能接受的形狀，目的是讓接手的人可以用瀏覽器匯入，而不是讓自動化流程直接 API replay。若手上只有一般 dashboard JSON 或 `raw/` 檔案，先用 `dashboard convert raw-to-prompt` 轉成這條路徑。

把 `provisioning/` 當成 Grafana 從磁碟讀取的部署投影。它包含 dashboard JSON 與 provider YAML，適合被掛進 Grafana provisioning path，讓 Grafana 啟動或 reload provisioning 時接管。它不是互動式匯入，也不應該取代 `raw/` 成為審查與回放的主要來源。

| 變體 | 內容 | 適合下一步 | 注意事項 |
| :--- | :--- | :--- | :--- |
| `raw/` | 從 Grafana API 讀回並保留 API 匯入所需上下文的 dashboard JSON。 | `dashboard import`、`dashboard diff`、`dashboard review`、`dashboard dependencies`、`workspace scan/test/preview`。 | 這是最適合拿來做 CLI replay、比對、審查與 Git 版本控管的格式。若不確定要留哪一種，先保留 `raw/`。 |
| `prompt/` | 轉成 Grafana UI 匯入提示可接受的 dashboard JSON。 | 人工交接、貼到 Grafana UI 的 Import dashboard 流程、把一般 dashboard JSON 整理成 UI 匯入格式。 | 不是給 `dashboard import` API replay 用。若手上只有一般或 raw JSON，使用 `dashboard convert raw-to-prompt` 轉成這個格式。 |
| `provisioning/` | 檔案 provisioning 目錄，含 dashboard JSON 與 provider YAML。 | 掛載到 Grafana provisioning path、建立 GitOps-style 檔案供應流程。 | provider YAML 預設位於 `provisioning/provisioning/dashboards.yaml`。這條路徑適合由 Grafana 啟動或 reload provisioning 時讀取，不是互動式 API 匯入流程。 |
| `resource-v1/`、`resource-v2/` | 原生 App Platform dashboard resource envelope。 | API 證據、resource-aware review 與 Git 管理流程。 | 由 `--resource-format` 啟用，不能拿去 Grafana UI import prompt。 |

常見選擇：

- 要做備份、review、diff、dry-run import，從 `raw/` 開始。
- 要把 dashboard 交給人從 Grafana UI 匯入，交付 `prompt/`。
- 要放進 Grafana file provisioning，使用 `provisioning/`，並確認 provider 參數是否符合部署路徑。
- 若 folder 屬於 Git Sync 管理，dashboard JSON 應留在 Git Sync repository，讓 Grafana 從該來源同步；不要把 export output 當成繞過 PR/provisioning workflow 的捷徑。
- 若只需要其中一種輸出，可用 `--without-raw`、`--without-prompt` 或 `--without-provisioning` 減少噪音。

## 成功判準
- 產生出可供 API replay 與進一步 inspect 的 `raw/` 樹
- 如果需要較乾淨的 handoff，也有對應的 `prompt/` 樹
- 如果有加 `--include-history`，每個匯出 org 範圍下都會有對應的逐版本 `history/<uid>/vN.history.json` 樹
- 匯出結果足夠穩定，可直接拿去比對、審查或納入版本控制

## 失敗時先檢查
- 如果 dashboard 數量不對，先檢查 org 範圍，不要先懷疑 exporter
- 如果 `--all-orgs` 的輸出看起來不完整，先確認憑證是否真的看得到所有 org
- 如果預期中的 history 成品沒出現，先確認是否有加上 `--include-history`，也要確認是不是看錯了 org 範圍
- 如果下一步是匯入，先確認這次該沿用 `raw/` 還是 `prompt/`

## 範例
```bash
# 將儀表板匯出成 `raw/`、`prompt/` 與 `provisioning/` 檔案。
grafana-util dashboard export --profile prod --output-dir ./dashboards --overwrite
```

```bash
# 將儀表板匯出成 `raw/`、`prompt/` 與 `provisioning/` 檔案。
grafana-util dashboard export --url http://localhost:3000 --basic-user admin --prompt-password --all-orgs --output-dir ./dashboards --overwrite
```

```bash
# 將儀表板匯出成 `raw/`、`prompt/` 與 `provisioning/` 檔案。
grafana-util dashboard export --url http://localhost:3000 --token "$GRAFANA_API_TOKEN" --output-dir ./dashboards --overwrite
```

```bash
# 匯出 dashboard，並把每個 org 的版本歷史成品一併寫入可重用的目錄樹。
grafana-util dashboard export --url http://localhost:3000 --basic-user admin --prompt-password --all-orgs --include-history --output-dir ./dashboards --overwrite
```

```bash
# 使用時間戳 run id，將 dashboard 匯出到 profile artifact workspace。
grafana-util dashboard export --profile prod --run timestamp --overwrite
```

```bash
# 匯出 Grafana 12+/13 實際提供的所有 stable native resource lane。
grafana-util dashboard export --profile prod --native --output-dir ./dashboards --overwrite
```

```bash
# 使用 resource-scoped token，只匯出 Grafana Cloud App Platform v2 resource。
grafana-util dashboard export --profile prod --without-raw --without-prompt --without-provisioning --resource-format v2 --resource-namespace stacks-123 --output-dir ./dashboards --overwrite
```

```bash
# 為 migration 準備 native v2 artifact，同時保留 spec 與 ownership。
grafana-util dashboard export --profile prod --resource-format v2 --portable-v2 --output-dir ./dashboards --overwrite
```

## 相關指令
- [dashboard dependencies](./dashboard-dependencies.md)
- [dashboard import](./dashboard-import.md)
- [dashboard diff](./dashboard-diff.md)
- [dashboard convert raw-to-prompt](./dashboard-convert-raw-to-prompt.md)
- [dashboard convert export-layout](./dashboard-convert-export-layout.md)
- [dashboard history](./dashboard-history.md)
