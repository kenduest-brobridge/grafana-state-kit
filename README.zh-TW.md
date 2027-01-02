# grafana-state-kit

[![CI](https://img.shields.io/github/actions/workflow/status/kenduest-brobridge/grafana-state-kit/ci.yml?branch=main)](https://github.com/kenduest-brobridge/grafana-state-kit/actions)
[![License](https://img.shields.io/github/license/kenduest-brobridge/grafana-state-kit)](LICENSE)
[![Version](https://img.shields.io/github/v/release/kenduest-brobridge/grafana-state-kit)](https://github.com/kenduest-brobridge/grafana-state-kit/releases/latest)

[English](./README.md) | 繁體中文

**把 Grafana 面板從測試環境搬到正式環境，不必逐張修改資料來源。**

**`grafana-util`** 是用來備份、搬移與還原 Grafana 面板的 Rust 命令列工具，支援 Grafana **12.0+**。測試環境和正式環境使用不同的 Prometheus 時，只要指定一次資料來源對應，就能預覽整批面板在正式環境會有哪些變動。本分支的面板匯入指令會在覆寫前自動備份原有面板。

你可以只處理一張面板，也能跨組織備份。若批次作業需要先審查再執行（review-first），可用 [workspace 預覽](docs/commands/zh-TW/workspace-preview.md) 儲存變更計畫，確認內容後再用 [workspace 套用](docs/commands/zh-TW/workspace-apply.md) 執行。

[安裝](#安裝) · [第一次備份](#備份與比對面板) · [版本差異](#版本差異) · [操作手冊](docs/user-guide/zh-TW/index.md)

## 採用前後對照

| 工作情境 | 逐項處理時 | 使用 grafana-state-kit |
| --- | --- | --- |
| 備份整台 Grafana 的面板 | 逐張匯出，另外記錄資料夾位置。 | [依組織批次匯出](docs/commands/zh-TW/dashboard-export.md)，保留資料夾資訊，也能一起備份歷史版本。清單會列出沒有面板的組織。 |
| 從測試環境搬到正式環境 | 找出面板引用的資料來源，再逐一修改 JSON。 | [指定來源與目標的對應](docs/commands/zh-TW/dashboard-import.md)，整批套用。保留面板 UID、查詢內容和原始備份檔。 |
| 分享面板給其他團隊 | 先確認哪些環境設定需要抽換。 | [匯出分享檔](docs/commands/zh-TW/dashboard-export.md)，可選 Classic 或伺服器支援的 v2 格式，讓對方在 Grafana 匯入時自行選擇資料來源。 |
| 準備停用資料來源 | 逐一檢查圖表與變數是否還在使用。 | 從線上環境或本機備份[查出受影響的面板](docs/commands/zh-TW/dashboard-dependencies.md)，也能匯出相依關係圖。 |
| 追查線上面板被改了什麼 | 手動比對 JSON，再找可還原的舊檔。 | [比對備份與線上內容](docs/commands/zh-TW/dashboard-diff.md)，查看[歷史版本](docs/commands/zh-TW/dashboard-history.md)，只還原受影響的面板。 |

## 覆寫時有哪些保護？

以下介紹 **main 主線**的功能。寫入前請先[核對安裝版本](#版本差異)。

1. **先看影響範圍。** 預覽哪些面板會新增、更新或略過，也能在終端機逐張勾選。
2. **避免蓋掉剛完成的修改。** 選用 `--if-match` 後，若預覽過的來源或目標內容有變動，匯入就會停止。
3. **需要時分開復原。** 覆寫前自動備份原有面板。[還原](docs/commands/zh-TW/dashboard-restore.md)只更新 UID 相符的現有面板，已刪除的面板可另外選擇只補回缺少的項目。

## 除了面板，還能做什麼？

| 功能 | 實際用途 |
| --- | --- |
| [終端機瀏覽](docs/commands/zh-TW/dashboard-browse.md) | 搜尋線上資料夾與面板、查看歷史版本，也能離線瀏覽本機備份。 |
| [資料來源](docs/commands/zh-TW/datasource-import.md) | 跨組織比對設定，查出搬移時需要補哪些憑證。Grafana 不會回傳已儲存的密碼。 |
| [告警](docs/user-guide/zh-TW/alert.md) | 搬移告警規則與聯絡點、預覽通知會送到哪裡，並重新對應告警連結的面板。 |
| [存取權限](docs/commands/zh-TW/access.md) | 比對使用者、團隊和服務帳號，套用前先核對哪些成員會被移出團隊。 |
| [自動化報表](docs/commands/zh-TW/dashboard-summary.md) | 將查詢、變數和資料來源使用情況輸出成 JSON，供 CI 檢查或定期盤點。 |

## 安裝

Linux x86-64 或 Apple 晶片 Mac 可使用以下指令安裝 [GitHub 最新正式版](https://github.com/kenduest-brobridge/grafana-state-kit/releases/latest)。

```bash
# 下載並執行安裝程式。
curl -fsSL https://raw.githubusercontent.com/kenduest-brobridge/grafana-state-kit/main/scripts/install.sh -o install-grafana-util.sh &&
  sh install-grafana-util.sh
```

安裝程式會優先使用可寫入的 `/usr/local/bin`，否則使用 `$HOME/.local/bin`。依提示設定 PATH 後，執行 `grafana-util --version`。RPM、指定版本與指令補全請看[安裝說明](docs/user-guide/zh-TW/getting-started.md)。

## 備份與比對面板

換成自己的 Grafana 網址，先在 shell 設定 `GRAFANA_API_TOKEN`。設定檔只記錄環境變數名稱。每次備份請用新目錄，妥善保管匯出檔案。

```bash
# 首次使用時儲存連線設定。
grafana-util config profile add dev --url https://grafana.example.com --token-env GRAFANA_API_TOKEN
# 確認伺服器可連線。
grafana-util config profile validate --profile dev --live
# 匯出此帳號能讀取的面板。
grafana-util dashboard export --profile dev --output-dir ./dashboards
# 比對 Classic 備份與 Grafana 現況。
grafana-util dashboard diff --input-dir ./dashboards/raw --profile dev
# 預覽匯入，不寫入 Grafana。
grafana-util dashboard import --input-dir ./dashboards/raw --profile dev --dry-run
```

## 版本差異

**寫入前先看 `grafana-util dashboard import --help`。** 安裝程式下載已發布的版本。下表列出本分支（預計納入 v0.15.0，尚未發布）和 v0.14.0 的操作差異，升級注意事項請看[變更紀錄](CHANGELOG.md)。

| 操作 | v0.14.0 | 本分支 |
| --- | --- | --- |
| 預覽匯入 | 必須加 `--dry-run` | 預設預覽 |
| 新增面板 | 不加 `--dry-run` | 核對預覽後加 `--yes` |
| 預覽覆寫 | `--replace-existing --dry-run` | `--overwrite --dry-run` |
| 還原現有面板 | 使用備份目錄預覽匯入 | 用 `grafana-util dashboard restore ./before --profile dev` 預覽 |

本分支的 **`dashboard import --overwrite` 會直接寫入**，請先確認目標。還原時將 `./before` 換成覆寫前的實際備份路徑，核對預覽後加 `--yes` 執行。還原會略過已不存在的面板，可用 [`--missing-only` 匯入](docs/commands/zh-TW/dashboard-import.md) 補回。

## 文件

- [面板備份與搬移](docs/user-guide/zh-TW/dashboard.md) · [測試環境搬到正式環境](docs/user-guide/zh-TW/recipes.md#錦囊-1跨環境搬移面板) · [還原](docs/commands/zh-TW/dashboard-restore.md) · [疑難排解](docs/user-guide/zh-TW/troubleshooting.md)
- [資料來源](docs/commands/zh-TW/datasource.md) · [告警](docs/commands/zh-TW/alert-import.md) · [存取權限](docs/commands/zh-TW/access.md) · [連線設定](docs/commands/zh-TW/profile.md)
- [操作手冊](docs/user-guide/zh-TW/index.md) · [指令參考](docs/commands/zh-TW/index.md) · [線上文件](https://kenduest-brobridge.github.io/grafana-state-kit/) · [開發說明](docs/DEVELOPER.md)
