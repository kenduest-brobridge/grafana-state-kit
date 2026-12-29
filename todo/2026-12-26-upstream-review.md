# Grafana 12.0+ 與 grafana-util 相容性審查 · 2026-12-26

## 2026-12-29 · Grafana 14 告警 API 準備

沿用 dev df18f6fd 及 7/10 的原生資源讀取成果。僅驗證告警。先區分單筆與集合 404，確認非 404 不回退，保留原生物件及 12／13 寫入流程。以短效 CLI fixture 與隔離容器驗收。

### 公告與既有範圍

2026-12-28 官方公告 [Grafana-managed rules](https://grafana.com/whats-next/2026-12-28-grafana-managed-ruler-api-routes-to-be-removed-in-grafana-14/)、[通知](https://grafana.com/whats-next/2026-12-28-notification-provisioning-api-routes-to-be-removed-in-grafana-14/) 以自管 14.0.0 移除舊路由為目標。穩定 v1 尚屬計畫。另見 [Prometheus Alerting plugin](https://grafana.com/whats-next/2027-04-27-data-source-managed-alerting-moves-to-the-prometheus-alerting-plugin/)，2027-04-27 是暫定 Cloud 日期，涉及 Prometheus、Mimir、Cortex、Loki 的操作介面。此項不改直接 datasource API。未發現 CLI 使用舊的整組 rule-groups、receiver test 或 /api/ruler 管理這些規則。

以下舊路徑相對於 `/api/v1/provisioning/`，新資源相對於 `/apis/{rules|notifications}.alerting.grafana.app/v1beta1/namespaces/{namespace}/`。新資源按 metadata.name 定位。

| 12／13 目前使用的舊方法與資料 | 新合約與限制 |
| --- | --- |
| alert-rules 集合 GET、POST，/{uid} GET、PUT、DELETE。record 區分錄製規則，data 陣列與 condition 表示查詢 | rules 下 alertrules、recordingrules 分開。spec.expressions 按 refId 索引，source 標記輸出。folderUID 對應 grafana.app/folder annotation，群組為 grafana.com/group label，週期為 spec.trigger.interval，排序需 rulesequences。 |
| contact-points 集合 GET、POST，/{uid} PUT、DELETE。單次一個 integration | notifications 下 receivers 以 spec.title 被引用，一個物件含全部 spec.integrations。不能逐筆覆蓋。 |
| policies GET、PUT、DELETE，單一 policy tree | routingtrees 需辨識使用者根樹與其他具名樹，不能將空清單當作刪除授權。 |
| templates GET，/{name} GET、PUT、DELETE。mute-timings GET、POST，/{name} PUT、DELETE | templategroups、timeintervals。舊版 version 與原生 metadata.resourceVersion 應各自處理。inhibitionrules 已可讀，沒有對應舊寫入操作。 |

- [x] Rust `status live` 在 project_status_live.rs 讀五項，規則 404 顯示 partial 及兩種原生查詢，選用的 policy 缺少仍只警告。401、403、5xx、壞格式列為讀取失敗。舊 `status resource list alert-rules`、alert inventory/export、diff/import、plan/apply 和 workspace 仍依賴 provisioning。sync_live_apply_alert.rs 的直接字串路由在 cfg(test)，實際由 SyncLiveClient 使用 typed client。不要把兩者算成兩組正式 API。
- [x] 合併直接 diff 與 plan 的規則、通知項目比對。規則或模板單筆 GET 404 後驗證集合，只有確認缺項才視為不存在。規則預覽、取代前查詢與 apply 複查共用判斷。集合 404、拒絕、伺服器錯誤、異常或矛盾清單停止。模板集合 null 沿用合法空清單。未將 singleton policies 套用同一判斷。每次單筆 404 額外 GET 一次集合，大量新規則的成本待量測。
- [x] 沿用 [原生資源工作紀錄](2026-12-26-resource-roadmap.md) 的 catalog、AppPlatformResourceClient、分頁與物件驗證。用 `status resource list app-alert-rules --api-mode v1beta1` 等既有命令。rules 三類提供 metadata 快照與離線 diff，遮蔽快照不可還原。另有完整單筆原生輸入的預覽、POST／PUT、備份與版本檢查。現有輸入限制不接受 metadata.labels，不能宣稱舊群組無損轉換。notifications 五類為 list/get。
- [x] Python 盤點。clients/alert_client.py 仍使用五類舊路由，alerts/provisioning.py 的規則預覽、規則及模板 diff 與 alerts/runtime.py 模板更新仍有直接判定 404 的分支。sync_cli.py 及 dashboards/import_support.py 仍讀舊規則或接收者。resource_cli.py 的原生讀取不等同新版還原。此次未改或執行 Python 版。
- [ ] 取得穩定 v1 正式合約後，集中在 catalog 和 App Platform client 按 group、namespace 與集合實際供應版本選擇。自動讀取只在首次集合 404 才考慮下一個已驗版本，不能因單筆缺少、後續分頁失敗或授權錯誤換版本。明確指定版本不降級。預覽與寫入鎖定同一版本、組織、namespace、UID 和 resourceVersion，寫入不跨版本重試。
- [ ] 14 正式版驗收舊路由移除、規則標籤與順序、群組往返、Receiver 多 integration 與 secret 保留、routing tree、provenance 和 RBAC。未建立一對一映射前，不以原生摘要補舊 inventory 或自動轉換通知寫入。Python 若仍需支援，另補同一缺項檢查。

### 本次驗收

提交前回歸通過 194 項 Rust 聚焦測試、fmt、Clippy、quality-ai-workflow 和 git diff --check。以實際 CLI 連 loopback 驗證 30 個異常規則案例均無寫入，另 3 個合法缺項案例維持原流程。明確指定政策的 plan 和 diff 遇到 404 都會失敗。測試資料沿用前一輪合成匯出，未重跑容器矩陣。

提交前以 AGY、Claude 官方 CLI 分別唯讀檢查去識別化 Rust 差異。兩者均指出單筆空回應、身分錯誤與政策 404 的風險。已用 CLI 重現 200 空白、204、空物件與錯誤 UID 在覆寫時送出 POST 或 PUT。修正後規則與模板須核對 uid 或 name，明確要求政策時 plan、diff 需要成功讀取政策物件。僅選用的 inventory 保留政策缺失語義。其他未知路徑不再把 404 視為不存在。現有呼叫只用 GET，沒有透過此 helper 變更 DELETE。模板集合 null 的既有契約保留。為避免套用過期資料，本輪不共用跨寫入的集合快取。

實際 grafana-util 在短效容器匯出 12.0.0 的合成暫停規則，依序搬至 12.4.18、13.4.1。兩站均先預覽建立、寫入、再預覽更新、覆寫、JSON diff 與 API 讀回，13.4.1 另成功列舉上述八種 v1beta1 集合。未驗證通知投遞、真實查詢、所有通知寫入或 Grafana 14。另以 loopback fixture 令規則單筆 404，集合依序為 404、401、403、500、200 異常物件，三種操作共 15 例均失敗且只有 GET。短期紀錄 `/tmp/codex/grafana-utils/review/20261229T011057Z-alert/live`。

基線為 `dev` 的 `14e6a0fa`，比 origin/dev 多 34 個提交。保留既有 `.serena/` 與提交。本次限 Rust CLI 與既有相容性 CI、測試和維護文件。沒有 UI 評審、外部 AI、部署、推送或存取既有 Grafana。所有寫入僅在一次性資料與容器執行。

## 來源和版本

[GitHub releases](https://github.com/grafana/grafana/releases) 最新正式版為 [13.4.1](https://github.com/grafana/grafana/releases/tag/v13.4.1)，12 系列為 [12.4.18](https://github.com/grafana/grafana/releases/tag/v12.4.18)，均於 2026-12-22 發布。檢查 releases/latest、最近 200 筆 releases 與 12/13 tag refs。查核範圍內沒有另外的 prerelease 可列為更新候選。API 名稱中的 alpha/beta 是介面成熟度。另比對舊 pin 13.2.1 (`56cd3e9288d8255fecebe5d05b48d191f50674b5`) 與 [main 快照](https://github.com/grafana/grafana/tree/135da22061b1e665b8e7871186b179b2923ca87d)，兩者均未跑本輪正式版矩陣。

使用 `git ls-remote` 解開 annotated tag，另建專案外的 Git 目錄，按 commit 使用 `git fetch --no-tags --depth=1 --filter=blob:none` 及 sparse checkout 擷取路由、handler、DTO、服務及 manifest。沒有合併上游或下載完整歷史。下表的「源碼」只核對相關檔案和版本差異。未逐一測試每個 patch、授權組合或 feature toggle。

| 官方 tag | Commit | dashboard 註冊重點 | 驗證 |
|---|---|---|---|
| [v12.0.0](https://github.com/grafana/grafana/tree/v12.0.0) | `4c0e7045f97f356716755b47183b22e7f12bb4bf` | v1beta1、v2alpha1 | 源碼、實機部分通過 |
| v12.0.10 | `8cd814a92c949904b5b9cb80fc1a738beba2852c` | 同上 | 源碼、實機 |
| v12.1.10+security-01 | `b54b53657127e3caa4506f71cb211a280b3d2b18` | 同上 | 源碼 |
| v12.2.10 | `ff679cbcc13d1e3b55c72af5b05b3303112d83d3` | 加入 v2beta1 | 源碼 |
| v12.3.11 | `32a78647076ea9987b2863aa6eb7cbc587f19058` | 同上 | 源碼 |
| v12.4.18 | `390d8a7a489f0e379d5a33445613fb5225f8a0f8` | 同上 | 源碼、實機 |
| v13.0.16 | `e49e3a288c7718391ccc887c9900be086cb1bd82` | 穩定 v1/v2 | 源碼 |
| v13.1.13 | `010505766bf14d22c5297fec5eb90e74ebc62398` | 同上 | 源碼 |
| v13.2.9 | `f90462b4df7762d4c6b5b2d7216dca927829c919` | 同上 | 源碼 |
| v13.3.4 | `e0196caa3523763c2951049ad9ee5fe74c2bae7e` | 同上 | 源碼 |
| v13.4.1 | `fe71560c5b99cec28dd57b2ebd72aae7bdd6212b` | 穩定 v1/v2、variables | 源碼、實機 |

實機使用官方 `grafana/grafana:<version>`。四個 /api/health 版本都與指定版本相符。12.0.0 和 12.0.10 回報的 commit 與 tag 相同。12.4.18 回報 `1f334e76636de5b8651255928ef746bd5a4c19b1`，13.4.1 回報 `25306c3ca1d6041a9bb335bc5f88594c99587a5f`。因此後兩者只確認對應版本的容器行為，沒有證明二進位與公開 tag 逐行相同。

## 真實 OSS 容器與最新資源

| 實際測試 | 12.0.0 | 12.0.10 | 12.4.18 | 13.4.1 |
|---|---|---|---|---|
| 12/28 Classic 建立後兩次相同內容重跑，修改文字後再重跑 | v1→1→1→2→2 | v1→1→1→2→2 | v1→1→1→2→2 | v1→1→1→2→2 |
| 12/28 只改頂層版本，預設 diff／加 --ignore-version 的退出碼 | 1／0 | 1／0 | 1／0 | 1／0 |
| 12/28 Classic 與 v2 明確對應 UID、讀回及重跑 | 未跑 | 未跑 | 未跑 | 兩者通過，v2 缺少 demo-panel 時警示 |
| 12/27 舊行為，Classic 建立、替換、相同內容重跑，保留目標 ID | v1→2→3 | v1→2→3 | v1→2→2 | 跨組織替換後 v3→3，Editor 再替換後 v5→5 |
| 12/27 Classic 折疊列與外掛、跨組織拒絕 | 未跑 | 未跑 | 未跑 | 正常面板讀回一致，缺少外掛與權限拒絕未寫入 |
| Rust 整套 live smoke，含 dashboard 操作、alert、workspace、datasource、access | 組織刪除 500，排除依賴項後其餘通過 | 通過 | 通過 | 通過 |
| Python datasource live smoke | 未跑 | 通過 | 未跑 | 通過 |
| status live、capabilities、profile add + validate --live | 通過 | 通過 | 通過 | 通過 |
| dashboard、folder、datasource、alert-rules、orgs list，team、service-account list | 通過 | 通過 | 通過 | 通過 |
| 無效 token 查 dashboard、Viewer token 查全域 orgs | 401、403 | 401、403 | 401、403 | 401、403 |
| dashboard page-size 1、巢狀 folder、Classic export 含 history、raw import dry-run | 通過 | 通過 | 通過 | 通過 |
| workspace 拒絕未核准及不合法刪除、已核准新增 | 通過 | 通過 | 通過 | 通過 |
| 發現的 group/version 數 | 9 | 9 | 16 | 27 |
| dashboard / folder 自動讀取 | Classic | Classic | Classic | v2 / v1 |
| datasource 依 UID / 依數字 ID（legacy）GET | 成功 / 成功 | 成功 / 成功 | 成功 / 成功 | 成功 / 404 |
| playlist v1 list | 404 | 404 | 通過 | 通過 |
| notification v1beta1 五種顯式 list | 404 | 404 | 404 | 通過 |
| secure-values v1beta1 | 404 | 404 | 404 | 404 |
| 原生 v2 建立、更新、重跑、三種 history | 無穩定 v2 | 無穩定 v2 | 無穩定 v2 | 通過 |

12.0.0 的 `POST /api/orgs` 成功，接著直接 `DELETE /api/orgs/2` 重現 HTTP 500，伺服器記錄 `namespace missmatch: got default but expected org-2`。可參考 [org.go](https://github.com/grafana/grafana/blob/v12.0.0/pkg/api/org.go#L290-L306)。完整腳本維持失敗。另一次只在暫存測試程序內設 `ORG_DELETE_UNAVAILABLE=1`，跳過 dashboard、datasource 缺組織重建與 access 刪除重放。原有 13.2.0/13.2.1 例外未擴大。其餘三版直接刪除測試組織成功。

依序查 `GET /apis`、`GET /apis/{group}/{version}`，對有 list 的穩定及 v1beta1 資源另查 `GET /apis/{group}/{version}/namespaces/default/{plural}?limit=1`。13.4.1 實測 22 條清單路由。以下區分 CLI 和直接 API。

- CLI 額外讀取 `playlist.grafana.app/v1/playlists`，以及 `notifications.alerting.grafana.app/v1beta1` 的 receivers、routingtrees、templategroups、timeintervals、inhibitionrules。後五項需明示 `--api-mode v1beta1`。這批 OSS 容器沒有 `secret.grafana.app/v1beta1/securevalues`，不能推論其他部署也沒有。
- 13.4.1 的 [dashboard v2 variables](https://github.com/grafana/grafana/blob/v13.4.1/apps/dashboard/kinds/manifest.cue#L276-L305) 為獨立資源。[schema](https://github.com/grafana/grafana/blob/v13.4.1/apps/dashboard/kinds/globalvariable.cue#L8-L25) 含變數名稱和資料夾關聯。不能由 dashboard JSON 內嵌變數推論全域變數已備份。dashboardpreferences 和 notebooks 僅見於 v2beta1 discovery。
- 另直接讀到 [rules.alerting.grafana.app/v1beta1](https://github.com/grafana/grafana/blob/v13.4.1/apps/alerting/rules/kinds/manifest.cue) 的 alertrules、recordingrules、rulesequences，以及 notifications 的 configs、preferences v1、shorturl v1beta1、provisioning v1beta1 的 connections、jobs、repositories 和 historicjobs。最後一項回傳 `items: null`，不能當成正常陣列。這些證據只涵蓋發現或讀清單，不代表已支援匯出、還原或寫入。

## Endpoint 與實作依據

參照 [官方 HTTP API 說明](https://grafana.com/docs/grafana/latest/developer-resources/api-reference/http-api/)，以 tag 內註冊路由、DTO 和實測為準。下列 Classic 路由比較基線為 12.0.0 至 13.4.1。方法列出 CLI 使用或需辨識的上游合約，註冊並不代表當前角色可執行。Workspace 和 profile 共用這些端點，沒有獨立的網路 apply 服務。

| 範圍 | 方法與路徑 | 差異、權限與缺口 |
|---|---|---|
| status、profile | GET `/api/health`，GET `/api/org`、`/api/orgs`，各領域讀取如下 | [http_server.go](https://github.com/grafana/grafana/blob/v13.4.1/pkg/api/http_server.go#L719-L836) 可隱藏版號。profile live 驗證 database 健康，未證明 token 具備寫入權限。status live 允許 discovery 部分失敗，需讀取錯誤欄位及各領域 nextActions。 |
| dashboard | GET `/api/search?type=dash-db&limit=…&page=…`、`/api/dashboards/uid/{uid}`，POST `/api/dashboards/db`，DELETE UID 路由，GET `/api/library-elements/{uid}`、`/api/plugins` | [search.go](https://github.com/grafana/grafana/blob/v13.4.1/pkg/api/search.go#L32-L80) 從 1 起算，limit 超過 5000 會 422。Classic 使用 dashboard、meta 與外層 folderUid，不能混用 App metadata.name 或 resourceVersion。 |
| history、permissions | GET `/api/dashboards/uid/{uid}/versions[/{version}]`，GET `/api/dashboards/uid/{uid}/permissions`、`/api/folders/{uid}/permissions` | 比對 [12.0 路由](https://github.com/grafana/grafana/blob/v12.0.0/pkg/api/api.go#L462-L478) 與 [13.4 路由](https://github.com/grafana/grafana/blob/v13.4.1/pkg/api/api.go#L464-L478)。history 要 dashboards:write，ACL 另有讀寫權限。上游 POST permissions 不代表匯入會自動還原 ACL。以 UID 查 history，數字 dashboard ID 路由已移除。[版本回應](https://github.com/grafana/grafana/blob/v13.4.1/pkg/api/dashboard.go#L809-L868) 有 versions、continueToken，另相容舊陣列。 |
| folder | GET、POST `/api/folders`，GET、PUT、DELETE `/api/folders/{uid}` | [12.0](https://github.com/grafana/grafana/blob/v12.0.0/pkg/api/folder.go#L79-L115) 可退回平面搜尋。[13.4](https://github.com/grafana/grafana/blob/v13.4.1/pkg/api/folder.go#L27-L90) 用 limit、page、parentUid 逐層讀取。[虛擬共享資料夾](https://github.com/grafana/grafana/blob/v13.4.1/pkg/services/folder/model.go#L123-L131) 需要展開但不應寫入 workspace。[共享清單](https://github.com/grafana/grafana/blob/v13.4.1/pkg/services/folder/folderimpl/folder.go#L160-L226) 沒有一般分頁。 |
| App Platform | GET `/apis/{group}/{version}/namespaces/{ns}/{plural}[/{name}]`，dashboard 原生匯入另用 POST collection、PUT item | dashboard.grafana.app 的 [12.0](https://github.com/grafana/grafana/blob/v12.0.0/pkg/registry/apis/dashboard/register.go#L149-L163)、[12.4](https://github.com/grafana/grafana/blob/v12.4.18/pkg/registry/apis/dashboard/register.go#L244-L262)、[13.0](https://github.com/grafana/grafana/blob/v13.0.16/pkg/registry/apis/dashboard/register.go#L235-L254)、[13.4](https://github.com/grafana/grafana/blob/v13.4.1/pkg/registry/apis/dashboard/register.go#L278-L286) 註冊差異見上表。自動清單 dashboard v2 → v1 → Classic，folder.grafana.app v1 → Classic。只有首請求 404 能降級。分頁用 items、metadata.continue。原生 history 用 get-history、metadata.name selector 與 resourceVersion。 |
| datasource | GET、POST `/api/datasources`，GET、PUT、DELETE `/api/datasources/uid/{uid}`，數字 selector 另有 GET `/api/datasources/{id}` | [13.4 路由](https://github.com/grafana/grafana/blob/v13.4.1/pkg/api/api.go#L398-L418) 的 ID 路由受 datasourceLegacyIdApi 控制，[12.4](https://github.com/grafana/grafana/blob/v12.4.18/pkg/api/api.go#L417-L421) 有反向開關。以 UID 優先。[datasources.go](https://github.com/grafana/grafana/blob/v13.4.1/pkg/api/datasources.go#L43-L74) 受 DataSourceLimit 與讀權限限制，沒有一般分頁。摘要缺 secureJsonFields、version 時需讀詳情。[更新](https://github.com/grafana/grafana/blob/v13.4.1/pkg/api/datasources.go#L541-L552) 有唯讀和版本衝突限制。 |
| alert | `/api/v1/provisioning` 下 GET alert-rules、contact-points、mute-timings、templates，前三項 POST，PUT、DELETE 個別 UID 或名稱，GET 單一 rule、template，GET、PUT、DELETE policies | [註冊與授權](https://github.com/grafana/grafana/blob/v13.4.1/pkg/services/ngalert/api/generated_base_api_provisioning.go#L239-L599)、[handler](https://github.com/grafana/grafana/blob/v13.4.1/pkg/services/ngalert/api/api_provisioning.go#L134-L437)。rule、contact 用 UID，mute、template 用名稱，policy 是整棵樹。依操作有 201、202、204 及衝突 409。202 需讀回確認，204 可以沒有 body。 |
| access | GET `/api/users`、`/api/users/{id}/teams`，GET、PUT `/api/users/{id}`，POST `/api/admin/users`，DELETE 個別 admin user，PUT password、permissions。GET、POST `/api/orgs`，GET、PUT、DELETE `/api/orgs/{id}`，GET、POST current 或指定 org 的 users，PATCH、DELETE 成員 | [API 路由](https://github.com/grafana/grafana/blob/v13.4.1/pkg/api/api.go#L311-L385)。全域管理使用具權限的 Basic 帳號，org token 有範圍限制。[org.go](https://github.com/grafana/grafana/blob/v13.4.1/pkg/api/org.go#L322-L337) 預設 1000，[store.go](https://github.com/grafana/grafana/blob/v13.4.1/pkg/services/org/orgimpl/store.go#L481) offset 為 page × limit。 |
| team、service account | GET `/api/teams/search`、`/api/serviceaccounts/search`，兩者 POST 集合，個別 GET、DELETE，team PUT，service account PATCH。team members GET、POST、PUT，DELETE 單一 member。service account tokens GET、POST，DELETE 指定 token | [team](https://github.com/grafana/grafana/blob/v13.4.1/pkg/services/team/teamapi/api.go#L90-L119)、[service account](https://github.com/grafana/grafana/blob/v13.4.1/pkg/services/serviceaccounts/api/api.go#L255-L279) 的 search 走 page、perpage，起始頁 1。不能套用 org 的頁碼規則。 |

## 已重現的問題、修正和回歸

先由四組分查上游、資源、workspace、client 與錯誤處理，再劃分檔案修正及交叉複審。以測試名稱片段定位回歸。風險等級依可能造成的誤寫、資料遺漏及可恢復性判斷。

| 等級 | 重現與影響 | 修正與驗證 |
|---|---|---|
| 高 | profile current 顯示內嵌密碼或 token，URL userinfo、query 或伺服器回顯可能進入診斷。重複 add 同名 profile 原可先改寫 store 再報錯。 | 共用遮蔽顯示和 URL 清理，先擋重名再寫入，保留 typed HTTP status。拒絕不一致 auth 和非健康 database。測試 `profile_regression_*`、`review_guard_*`、`upstream_guard_http_error_*`。 |
| 高 | 舊計畫缺 reviewRequired 時跳過審查，缺 allowPrune 仍含刪除，或先新增再遇禁止刪除。 | 預設要求 review，保留明示 false。核對 allowPrune、額外 folder delete 和 policy reset 授權及受管理 dashboard。先檢查整批再依原順序執行。測試 `workspace_guard_*` 及四版直接讀回，拒絕時未建立前項，原資料夾仍在。 |
| 高 | 計畫可缺失或誤報 alertAssessment，managedFields 可漏列實際 payload 的 annotations 或通知設定，UID 或名稱也可能不同。 | 寫入前從實際內容重算，對照 identity，先建置並驗證 payload。plan-only、缺必要欄位、目標不一致皆拒絕。複審補測 `workspace_guard_checks_plan_only_fields_in_the_actual_alert_body`。 |
| 高 | datasource 清單匹配 A，詳情回傳 B 或空 UID，replace 可能更新錯誤資源。 | import plan 和 mutation payload 兩處比對 UID，不再自行補成 A。測試 `resource_guard_datasource_*` 及真 CLI 模擬回應，只有讀取請求。 |
| 高 | alert 名稱 Ops team、Ops_team 在路徑正規化後相撞，或與 index.json 衝突。第二份 policies 或後續壞檔原可在前項寫入後才被發現。 | 匯出先規劃路徑、避開索引並拒絕碰撞。匯入先解析所有檔案及 policies 數。測試 `resource_guard_alert_*` 及模擬 CLI，衝突沒有輸出檔，重複政策沒有 HTTP 呼叫。 |
| 中 | org 超過 1000 遺漏，team、user、service account 及 dashboard 搜尋可能卡在同一頁，非陣列或缺 UID 可造成假空清單。 | org 由頁 0 開始，其餘按各自契約。共用對應讀取層，檢查無進展及異常 schema。測試 `upstream_guard_org_*`、`upstream_guard_access_*`、`resource_guard_dashboard_*`。大清單為模擬，真機另查 perpage=1。 |
| 中 | Classic folder 只回直接子層。原本會漏巢狀項目。複審另發現平面模式忽略 parentUid、虛擬共享項目可能被匯入。 | 分頁展開，排除 id=-1 且 uid=sharedwithme 的虛擬節點，首次子查詢精確重播平面根清單才接受。測試 `legacy_folder_inventory_*`、`upstream_guard_legacy_folders_*`，真機四版驗證父子。12.0.10 指定停用 nesting 後仍是巢狀回應，平面和共享案例只驗證源碼與 fixture。 |
| 中 | Classic history 只讀第一頁、把壞列當空清單。App 清單遇非字串 continue 或次頁 404 可錯誤結束或切換 API。 | Classic 追到指定 limit 或 token 結束，0 依伺服器預設頁，檢查格式與循環。App 共享 token 解析，次頁錯誤報不完整。測試 `history_live_contract_rust_tests`、`resource_paging_*`、`app_platform_list_rejects_*`。 |
| 中 | status live 吞下告警、組織和 dashboard 版本時間讀取錯誤。 | 保留其他領域資料，nextActions 加入診斷，告警部分失敗不能仍為 ready。補查版本與告警的選用 404 可缺席。測試 `upstream_guard_live_alert_*`、`upstream_guard_status_reports_*`，涵蓋 403、503、非預期物件和 404。 |
| 中 | dashboard server id、version 造成 workspace 重跑假差異。watch 等待穩定時第二次存檔可能永遠漏掉。 | 比對忽略頂層 id、version，保留 schemaVersion 和巢狀欄位。先訂閱再發布，等待最後一次變更穩定。測試 `workspace_guard_ignores_*`，實際 watcher 用破損輸入和緊接的有效儲存重現再驗證。 |
| 高，測試環境 | 兩個 smoke 腳本啟動前按名稱移除容器，可能碰到其他工作。 | 取消按名稱刪除，僅按本次 cidfile 清理，失敗也終止自己的 watcher。測試 `test_python_live_smoke_scripts`，五組 live smoke。 |

## 架構和操作邊界

- 共用 HTTP client 保留 HTTP 狀態和原始資料供內部判斷。診斷輸出移除 URL 帳密、query、fragment，限制回顯。任意第三方文字仍不能保證完全遮蔽。切勿把未清理的日誌當成公開材料。
- 將分頁、App envelope 與資源識別留在 `grafana/api`。命令層決定何時容許 404、如何組合部分結果及 exit code。status capabilities 分為 unauthorized、forbidden、not-served、failed、malformed-response，查詢某 namespace 的 404 不證明整台伺服器沒有該功能。單次 resource 失敗為 exit 1，彙總 status 成功輸出報告仍可能有細項錯誤。組織和時間補查失敗保留主清單原有狀態，需看 nextActions。
- 匯出物與預覽保留資料來源、folder UID、ownership 及審查脈絡。缺 title、folderUID、ruleGroup 等的部分告警規格無法直接 upsert，先補全並重新產生計畫。workspace 的 datasource 仍按 UID 優先、名稱次之的既有規則。若目標變更，應重新讀取和預覽。保留舊版明示 reviewRequired=false 的工作流。核准檔案未簽章，須置於可信任環境。
- 多資源呼叫沒有跨 API 交易。執行前保留可還原的目標匯出物及獨立密鑰來源。409、412、429、連線中斷或 5xx 時先查回實際狀態，重新 diff、preview 並核准剩餘項目，避免盲目重試非冪等 POST。需要回復時先預覽舊匯出物，另驗證權限和 secrets。這次沒有做完整災難回復演練。
- 邊界仍有成本。Classic folder 需按父層查詢，大型樹增加請求。超過 1000 個直接共享子資料夾未用真實大型 RBAC 資料驗證。沒有覆蓋 Enterprise、Cloud、不同資料庫、全部外掛或 feature flag。大型測試檔及重複的測試專用 HTTP adapter 可分期縮減，本次僅收斂實際出錯路徑。
- 待 Ken 決定是否另納入全域變數、rules 或 provisioning 的唯讀命令，是否收緊舊計畫明示略過審查與 datasource 名稱 fallback。新增資源寫入、把整體狀態改成嚴格非零退出、改變舊計畫合約都需另訂相容策略。本輪未更動這些預設。

## 驗證紀錄

使用本專案 Cargo 建立的 `grafana-util`，另設 CARGO_TARGET_DIR、TMPDIR、測試 HOME 及隨機產生的 lab 憑證。Rust build jobs 2，測試執行緒限制為 3。容器循序啟動，僅綁定 loopback，獨立容器檔案系統。矩陣啟動前檢查 43012–43016 空閒，額外探測採自動分配連接埠。未使用 3001，未將內部檔案送交外部服務。

| 命令或用例 | 實際結果 |
|---|---|
| `cd rust && cargo build --locked --bin grafana-util`、`make test`、`make quality-rust` | 通過。最後一輪 cargo test 2112 + 1 + 7 + 37 = 2157 通過，1 個 macOS Keychain 手動測試依原設定忽略。fmt、Clippy 所有 targets 的 -D warnings 通過。 |
| `cd rust && cargo check --locked --no-default-features --all-targets` | 通過，lib 16、lib test 3 項警告含重複，涉及停用功能的未使用程式碼。 |
| `make quality-python` | unittest discovery 1214 通過，Ruff、mypy 109 檔、Black 172 檔通過。原環境缺可選 HTTP/2 依賴會跳過兩例，依 poetry.lock 雜湊裝入本輪暫存 PYTHONPATH 後完整執行。改用 mock transport 驗證 TLS client 參數。單獨 `python -m unittest -v tests` 找到 0 例，沒有採計。 |
| `make quality-architecture quality-output-contracts quality-ai-workflow quality-docs-surface` | 通過。架構 0 硬錯誤，5 個檔案長度警告，涉及 dashboard export、import、resource runtime、API 測試。文件檢查 204 項。 |
| `make man html`、`make man-check html-check`、`git diff --check` | 重新產生並檢查通過。更新中英文 resource 說明，CLI 路徑與旗標未變。 |
| `make -j1 test-grafana-compatibility-matrix` | 首輪發現 watch 重存競態，修正後完整五組通過，複審再跑亦通過。最後的 status 時間診斷改動另以四版 CLI 探測、完整版 Rust 測試複驗。 |
| `bash "$R/matrix.sh" rust:12.0.0` 對應的單版測試、`python3 -u "$R/discover.py" 13.4.1 12.4.18 12.0.10 12.0.0` | 12.0.0 完整腳本如上失敗。獨立實機探測結果見上表。四版均以真 token 驗證 Viewer 被拒，以及假 token 401，兩者 exit 1。13.4.1 的 v2 可攜匯出後用新 metadata.name 建立，再改 spec.title，預覽依序為 create、update、no_change。讀回 folder 為 lab-sub，最後一次重跑 resourceVersion 不變，Classic、v1、v2 history 各顯示 2 版。 |
| `python3 -u "$R/wire.py"`、另加 `watch` | 短效 loopback mock 搭配真 CLI。401、403、429、500、503、壞 JSON、空 body、非預期物件、數字 token 均 exit 1，未降級，輸出無測試敏感標記。首請求 404 依序降級至空陣列 exit 0，次頁 404 exit 1。alert、datasource 拒絕與 watcher 回復均符合斷言。 |

本輪影像 `grafana/grafana` 的 RepoDigests 如下。

| 版本 | sha256 |
|---|---|
| 12.0.0 | `263cbefd5d9b179893c47c415daab4da5c1f3d6770154741eca4f45c81119884` |
| 12.0.10 | `a89f6c4aacc4123fec9a850dc4db0ddbcf9a729ac00021f672288f51ac0ea23c` |
| 12.4.18 | `89a5cff883122647a8e6bedd628d747264cc657c0bdedc04e9e281388bff8dcc` |
| 13.4.1 | `5733544633c2af3000acf7cb689848aaa9a87f8562d15e3f27b3f0f1341263a7` |

暫存證據 R 為 `/tmp/codex/grafana-utils/check/20261226T052224Z-upstream`。保留稀疏來源、refs、catalog、測試腳本和 logs。主要記錄為 matrix-verified、rust-12.0.0、partial12、discovery-reviewed、fixture-reviewed、quality-rust-reviewed、quality-reviewed、py-final、docs-reviewed。系統可清除暫存目錄。重跑臨時腳本須先重建 R/tmp 及 R/target/debug/grafana-util。已核對沒有本輪命名容器或 watcher 殘留，額外容器按啟動所得 ID 停止並自動移除。已移除本輪獨立建置與一次性資料，保留共享 Docker image cache。

## 修改檔案

依目錄列出，含新測試、AI 維護紀錄歸檔與本報告。沒有 staging、提交或版本發布。

- `.github/workflows/`　`ci.yml`
- `./`　`Makefile`
- `docs/`　`DEVELOPER.md`
- `docs/commands/en/`　`resource-get.md`、`resource.md`
- `docs/commands/zh-TW/`　`resource-get.md`、`resource.md`
- `docs/html/commands/en/`　`resource-get.html`、`resource.html`
- `docs/html/commands/zh-TW/`　`resource-get.html`、`resource.html`
- `docs/html/`　`developer.html`
- `docs/internal/`　`ai-changes.md`、`ai-status.md`
- `python/tests/`　`test_python_datasource_client.py`、`test_python_live_smoke_scripts.py`、`test_python_packaging.py`
- `rust/src/commands/access/`　`access_browse.rs`、`live_project_status.rs`、`live_project_status_read.rs`、`org.rs`、`service_account_workflows_support.rs`、`team_runtime.rs`、`user_browse_load.rs`、`user_read.rs`
- `rust/src/commands/alert/`　`export.rs`、`import_diff.rs`、`sync.rs`
- `rust/src/commands/alert/support/`　`paths.rs`
- `rust/src/commands/alert/tests/`　`contract.rs`
- `rust/src/commands/config/profile/`　`config.rs`、`connection.rs`、`render.rs`、`runtime.rs`、`tests.rs`
- `rust/src/commands/dashboard/authoring/`　`mod.rs`
- `rust/src/commands/dashboard/`　`export_resource.rs`、`history_live.rs`、`list.rs`、`live.rs`、`live_path_tests.rs`、`history_live_contract_rust_tests.rs`
- `rust/src/commands/datasource/import/`　`plan.rs`
- `rust/src/commands/datasource/mutation/`　`payload.rs`
- `rust/src/commands/resource/`　`runtime.rs`
- `rust/src/commands/status/`　`capabilities.rs`、`live_domains.rs`、`live_tests.rs`
- `rust/src/commands/sync/`　`apply_builder.rs`、`cli.rs`、`cli_apply_review_exec_apply_rust_tests.rs`、`live_rust_tests.rs`、`plan_builder.rs`、`rust_tests.rs`
- `rust/src/common/`　`error.rs`、`rust_tests.rs`
- `rust/src/grafana/api/`　`access.rs`、`alerting.rs`、`app_platform.rs`、`dashboard.rs`、`dashboard_resource_v2_tests.rs`、`datasource.rs`、`mod.rs`、`project_status_live.rs`、`project_status_live_tests.rs`、`resource_path_tests.rs`、`sync_live_apply.rs`、`sync_live_apply_alert.rs`、`sync_live_apply_dashboard.rs`、`sync_live_apply_execution.rs`、`sync_live_apply_folder.rs`、`sync_live_apply_phase.rs`、`sync_live_apply_request.rs`、`tests.rs`
- `scripts/`　`test-python-datasource-live-grafana.sh`、`test-rust-live-grafana.sh`
- `docs/internal/archive/`　`ai-changes-archive-2026-12-26.md`、`ai-status-archive-2026-12-26.md`
- `todo/`　`2026-12-26-upstream-review.md`
