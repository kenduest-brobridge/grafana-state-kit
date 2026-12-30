# 終端產品設計與驗收

## 商業產品複評後的八項改善

AGY 以 28 個文字畫面評為 7.3/10。保留操作、確認與唯讀限制，只調整呈現。以同一批大小與操作重驗，檢查真實隔離 Datasource 及本機資料，完成後獨立複評。

- [x] P0 Datasource 壓縮 Review、保留筆數與捲動提示。
- [x] P1 搜尋不破壞外框，統一提示。
- [x] P1 詳情欄位、焦點名稱與導覽鍵一致。
- [x] P1 Overview 在窄版顯示視圖位置。
- [x] P2 調整雙欄比例、狀態列資訊。
- [x] P2 統一標題、焦點與資訊層級。
- [x] P2 說明局部結果，清楚標記唯讀、錯誤與警告。
- [x] P2 將共用規則集中於 TUI shell，補足回歸測試。
原始畫面在 80 欄截掉退出提示，100 欄的本機 Team 同時提示可編輯和唯讀，110 欄 Overview 四欄截字。AGY 依去識別畫面描述建議縮小頁首頁尾、優先保留退出與焦點、使用單一強調色、唯讀時隱藏無效動作、搜尋置中。採用這些原則，保留既有按鍵、操作流程與寫入防護。範圍是 Dashboard、Team、User、Datasource 瀏覽器、Status Overview 及共用呈現。

- [x] 共用視覺、寬度預算、鍵盤提示和置中搜尋，保留狀態與安全警示。
- [x] Dashboard 和 Datasource 改善重複欄位、唯讀操作和窄視窗。
- [x] Team、User 瀏覽器統一唯讀與焦點提示。
- [x] Overview 精簡重複摘要與四欄布局，修正 status help 的無效 staged 路徑。
- [x] 以正式 CLI 在 60×18、80×24、100×28、110×26、145×36 測試，檢查切換、搜尋、唯讀，以及 Rust 和文件回歸。

## 複審與驗收結果

- AGY 依去識別終端擷取複審後，統一搜尋、重複搜尋、更新提示，調整 Overview 焦點與切換鍵順序，搜尋時移除重複快捷鍵並清空彈窗兩側殘字。長 Team 名稱保留人數，補中文名稱測試。結構化詳情保留對齊欄位，Overview 保留可換行文字。
- 以 grafana-util 在獨立 tmux 驗收 Dashboard、Team、User、Overview 的本機測試資料。五種尺寸共 20 個主畫面均有唯讀、焦點及退出提示，另驗 Tab、中文搜尋和取消提示。Datasource 以隔離 Grafana 13.4.1 驗收 100×28、60×18、Tab、搜尋與取消。未對實際環境操作，未驗證寫入或跨版本差異。
- Rust 全套測試 2462 通過、1 忽略。複審調整後再跑 build、lib（2392 通過、1 忽略）、Clippy 全目標、長名稱單測及格式檢查。修正測試 HTTP socket 的非阻塞讀取競態，正式 HTTP 行為不變。
- make man html quality-docs-surface quality-ai-workflow man-check html-check 通過。

### 第二輪驗收

- Dashboard、Team、User、Overview 以正式 CLI、合成資料和獨立 tmux 驗證 60×18、80×24、100×28、110×26、145×36，另驗窄版 Tab 與中文搜尋。20 個主畫面都有唯讀、焦點及退出提示。Overview 顯示 View 1/3 和 Domains 1/6，Dashboard 145 欄可完整顯示測試長標題。
- 隔離 Grafana 13.4.1 的 Datasource 在 100×28 顯示完整 prometheus，在 60×18 顯示全部 10 個欄位。End、Home、搜尋及取消已驗，五個搜尋畫面均保留外框。容器與合成資料已回收。
- 在 rust/ 執行 cargo build --quiet --bin grafana-util、cargo test --quiet --no-fail-fast（2471 通過、0 失敗、1 忽略）、cargo clippy --quiet --all-targets -- -D warnings、cargo fmt --check，另驗 git diff --check。未變更遠端寫入、CLI 參數或匯出格式。
- [ ] AGY 以相同量表複評。官方 CLI 回報額度不足（429），未取得新版分數。28 幅去識別終端文字擷取保留在本機暫存 /tmp/codex/grafana-utils/review/20261230T045058Z-polish/screens，可能隨系統清理移除。未實測不同終端配色或真人使用。
