# 開始使用

## 適用對象

第一次安裝這套工具，或準備從 v0.14.0 升級的工程師。

## 主要目標

安裝 `grafana-util` 後，先確認伺服器連線並列出帳號可讀取的面板。經常使用同一台伺服器時，可將網址和權杖變數名稱存入[連線設定](../../commands/zh-TW/profile.md)。

## 步驟 1：安裝

選擇一種安裝方式即可。[正式版下載頁](https://github.com/kenduest-brobridge/grafana-state-kit/releases/latest) 列出可下載的壓縮檔。標記版本的 CI 建置只發布 `tar.gz` 壓縮檔；只有在正式版同時發布 x86-64 RPM 和 SHA256SUMS 時，才能下載這兩個檔案。

### Linux x86-64 / macOS Apple Silicon

```bash
# 將安裝程式下載到目前目錄。
curl -fsSL https://raw.githubusercontent.com/kenduest-brobridge/grafana-state-kit/main/scripts/install.sh -o install-grafana-util.sh
# 先查看安裝選項。
sh install-grafana-util.sh --help
# 安裝最新正式版。
sh install-grafana-util.sh
```

安裝程式優先使用可寫入的 `/usr/local/bin`，否則改用 `$HOME/.local/bin`。請依提示設定 PATH。需要調整時，可將最後一行換成下列其中一種方式。

| 需求 | 指令 |
| --- | --- |
| 互動選擇目錄和指令補全 | `sh install-grafana-util.sh --interactive` |
| 安裝到個人目錄 | `BIN_DIR="$HOME/.local/bin" sh install-grafana-util.sh` |
| 啟用 [Bash 或 Zsh 指令補全](../../commands/zh-TW/completion.md) | `INSTALL_COMPLETION=auto sh install-grafana-util.sh` |

### 指定版本

安裝腳本和壓縮檔要使用相同版本。以下示範固定安裝 v0.14.0。

```bash
# 將安裝腳本和執行檔都固定在 v0.14.0。
curl -fsSL https://raw.githubusercontent.com/kenduest-brobridge/grafana-state-kit/v0.14.0/scripts/install.sh -o install-v0.14.0.sh &&
  VERSION=0.14.0 sh install-v0.14.0.sh
```

### Rocky Linux 9 x86-64 (RPM)

只有在該版本同時提供 RPM 和 SHA256SUMS 時才使用此方式。請從同一個版本下載這兩個檔案，並將範例檔名換成實際下載的檔名。RPM 會接管 `/usr/local/bin/grafana-util`，移除套件時也會刪除該路徑的執行檔。

```bash
# 核對檢查碼，成功後才安裝。
rpm_file=grafana-util-0.14.0-1.x86_64.rpm
grep -F " $rpm_file" SHA256SUMS | sha256sum -c - &&
  sudo dnf install "./$rpm_file"
```

## 採用前後對照

使用匯入範例前，先執行 `grafana-util --version` 與 `grafana-util dashboard import --help`。v0.14.0 預覽時務必加 `--dry-run`。本分支（預計納入 v0.15.0，尚未發布）預設預覽，新增面板須加 `--yes`，並支援 [`dashboard restore`](../../commands/zh-TW/dashboard-restore.md)。在本分支使用 `dashboard import --overwrite` 會直接寫入，預覽覆寫請加 `--dry-run`。

## 成功判準

終端機可以執行 `grafana-util` 並顯示預期版本。設定連線後，`grafana-util dashboard list --profile dev` 能列出可讀取的面板。

## 失敗時先檢查

執行 `command -v grafana-util` 確認目前使用哪個執行檔。若能連線卻讀不到面板，請檢查組織與權杖權限，詳見[疑難排解](troubleshooting.md)。

## 步驟 2：連線方式與 Profile 設定檔

Profile 這套流程是以「專案本地設定」為中心。`grafana-util config profile` 預設會讀寫目前工作目錄中的 `grafana-util.yaml`，若有設定 `GRAFANA_UTIL_CONFIG`，則會優先讀取該路徑。

同一個 profile 檔也可以管理匯出 artifact。若希望 dashboard、snapshot、datasource 與 access export 都落在固定 workspace，而不是每次重複指定 `--output-dir`，可以在 `profiles:` 同層加入 `artifact_root: .grafana-util/artifacts`。

相對路徑的 `artifact_root` 會以 `grafana-util.yaml` 所在目錄為基準，不會受目前 shell 執行目錄影響。如果沒有設定，預設就是設定檔旁邊的 `.grafana-util/artifacts`。設定檔不在目前目錄時，可用 root `--config <file>` 或 `GRAFANA_UTIL_CONFIG` 指定。

```yaml
artifact_root: .grafana-util/artifacts
profiles:
  prod:
    url: https://grafana.example.com
    token_env: GRAFANA_PROD_TOKEN
```

artifact-backed export 使用這個 run layout：

```text
<artifact_root>/<profile-or-default>/runs/<run-id>/
<artifact_root>/<profile-or-default>/latest-run.json
```

新匯出使用 `--run timestamp` 建立時間戳 run，需要穩定名稱時用 `--run-id nightly-2026-04-19`，後續 browse/list/review 要讀最新成功 run 時用 `--run latest`。

### 身分驗證模式概覽

`grafana-util` 可以從直接旗標、互動輸入、環境變數或專案本地的 profile 取得連線資訊。建議依序使用：

**直接基本驗證 (Basic Auth)**

適合本機引導、緊急接手 (break-glass) 與管理員作業。

```bash
# 執行這個範例指令。
grafana-util status live \
  --url http://localhost:3000 \
  --basic-user admin \
  --prompt-password \
  --output-format yaml
```

**`config profile`**

適合連線已確認後的日常維運、CI 與可重複執行工作流。

```bash
# 執行這個範例指令。
grafana-util status live \
  --profile prod \
  --output-format yaml
```

**直接 Token 驗證**

適合單一組織或權限受限的 API 自動化。

```bash
# 執行這個範例指令。
grafana-util status overview live \
  --url http://localhost:3000 \
  --token "$GRAFANA_API_TOKEN" \
  --output-format yaml
```

環境變數也可以直接提供同樣的驗證資訊：

- `GRAFANA_USERNAME`
- `GRAFANA_PASSWORD`
- `GRAFANA_API_TOKEN`

明確指定的 Basic 帳密（包含 `--prompt-password`）優先於
`GRAFANA_API_TOKEN`。未指定驗證資訊時，環境變數中的 Token 優先於環境中的帳密。

如果是重複執行的工作，建議把這些 reference 寫進 profile，例如 `password_env: GRAFANA_PROD_PASSWORD` 或 `token_env: GRAFANA_DEV_TOKEN`，這樣就不用在每條命令上重打敏感資訊。

### 建議的學習順序

第一次使用時，建議照這個順序：

1. 先用 `--url` 搭配 Basic auth 或 token，執行一個直接的唯讀命令
2. 連線成功後，再把重複的 URL、帳號與 secret 來源整理進 profile
3. 日常工作持續使用 `config profile`


### 1. 選一種建立 profile 的方式
```bash
# 先在目前 checkout 建立 profile 設定檔。
grafana-util config profile init
```

只有確定要取代既有的 `grafana-util.yaml` 時，才加上 `--overwrite`。

```bash
# 建立一個本機 dev profile，密碼由終端機互動輸入。
grafana-util config profile add dev \
  --url http://127.0.0.1:3000 \
  --basic-user admin \
  --prompt-password
```

```bash
# 建立一個給 CI 使用的 profile，token 從環境變數讀取。
grafana-util config profile add ci \
  --url https://grafana.example.com \
  --token-env GRAFANA_CI_TOKEN

```

```bash
# 印出完整註解版範本，適合拿來對照欄位。
grafana-util config profile example --mode full
```
`config profile init` 會產生一份最小可用的 `grafana-util.yaml`。`config profile add` 可以一步建立 Basic-auth 或 token-backed 的可用 profile，不用自己手改 YAML。`config profile example` 則會印出完整註解版範本，方便你拿去改。

如果你還在驗證基本連線，也可以先不碰 profile，直接跑：

```bash
# 還沒建立 profile 時，先用直接連線做一次唯讀檢查。
grafana-util status live \
  --url http://localhost:3000 \
  --basic-user admin \
  --prompt-password \
  --output-format yaml
```

確認沒問題後，再把同一組設定整理成可重複使用的 profile：

```bash
# 連線確認後，把同一組設定整理成 dev profile。
grafana-util config profile add dev \
  --url http://127.0.0.1:3000 \
  --basic-user admin \
  --prompt-password
```

```bash
# 之後用 profile 重跑同一種唯讀檢查。
grafana-util status live --profile dev --output-format yaml
```

如果你想自己確認這些檔案會放哪裡，規則很單純：

| 檔案 | 預設位置 | 用途 |
| :--- | :--- | :--- |
| `grafana-util.yaml` | 目前工作目錄，或 `GRAFANA_UTIL_CONFIG` 指定的路徑 | 專案本地的 profile 設定檔 |
| `.grafana-util.secrets.yaml` | 跟 `grafana-util.yaml` 放同一個目錄 | `encrypted-file` 模式用的加密秘密檔 |
| `.grafana-util.secrets.key` | 跟 `grafana-util.yaml` 放同一個目錄 | 沒有 passphrase 時的本機 key 檔 |

### 2. 列出設定檔中的 profile
```bash
# 列出目前設定檔裡可用的 profile 名稱。
grafana-util config profile list
```
**預期輸出：**
```text
dev
prod
```
在剛初始化完成的設定檔中，`config profile list` 會一行列出一個 profile 名稱。

若要看每個旗標背後的驗證規則，可再對照 [config profile](../../commands/zh-TW/profile.md) 指令頁。

### 3. 查看已解析的 profile
```bash
# 查看 prod profile 最後解析出的連線設定。
grafana-util config profile show --profile prod --output-format yaml
```
**預期輸出：**
```text
name: prod
source_path: grafana-util.yaml
profile:
  url: https://grafana.example.com
  username: admin
  password_env: GRAFANA_PROD_PASSWORD
  verify_ssl: true
```
要覆蓋預設選擇規則時，用 `config profile`；想人工確認最後採用的設定時，用 `yaml` 最直觀。

---

## 步驟 3：初步唯讀檢查

只要 Profile 設定檔已準備就緒，建議先用唯讀指令確認行為，再進行資料異動作業。

### 1. `status live` 入口
```bash
# 先看 status live 支援哪些唯讀檢查選項。
grafana-util status live -h
```
**預期輸出：**
```text
Render live Grafana aggregation/read status. Optional staged files only add desired-vs-live context.

Usage: grafana-util status live [OPTIONS]

Options:
      --profile <PROFILE>
          Load connection defaults from the selected repo-local profile in grafana-util.yaml.
      --url <URL>
          Grafana base URL. Required unless supplied by --profile or GRAFANA_URL.
```
`status live` 會直接查詢 Grafana，而且現在統一用 `--output-format` 來指定輸出格式。

### 2. `status overview` 入口
```bash
# 再看 status overview live 的人類導向入口。
grafana-util status overview -h
```
**預期輸出：**
```text
Render a live overview by delegating to the shared status live path.
...
Examples:
  grafana-util status overview live --url http://localhost:3000 --basic-user admin --basic-password admin --output-format interactive
  grafana-util status overview live --url http://localhost:3000 --basic-user admin --basic-password admin --output-format yaml
```
`status overview live` 是共用 status live 讀取路徑的人類導向包裝。要看 live 摘要可用 `--output-format yaml`，想進互動式工作台就用 `--output-format interactive`。

### 3. 用兩種常見驗證方式跑同一個唯讀檢查
```bash
# 日常工作用 profile 跑 overview。
grafana-util status overview live --profile prod --output-format yaml
```

```bash
# Bootstrap 或救援時，用直接 Basic auth 跑同一個檢查。
grafana-util status overview live --url http://localhost:3000 --basic-user admin --prompt-password --output-format interactive
```
平常可重複執行的工作優先用 profile。直接 Basic auth 則保留給 bootstrap、臨時救援或尚未建好 profile 的管理員流程。

如果 shell 已經有環境變數，也可以先不建 profile，直接這樣測：

```bash
# shell 已經有帳密時，可先用環境變數完成唯讀檢查。
export GRAFANA_USERNAME=admin
export GRAFANA_PASSWORD=admin
grafana-util status overview live --url http://localhost:3000 --output-format yaml
```

### 4. 先知道 token 的常見限制

Token 驗證足以處理單一 org 的讀取流程，但跨 org 或管理員範圍的操作常常還是需要使用者身分或具備較廣權限的 Basic auth。

- `--all-orgs` 相關的盤點與匯出流程，最穩妥的是使用管理員憑證支援的 `--profile` 或直接 Basic auth。
- org、user、team 與 service account 管理通常需要管理員等級權限，窄權限 token 可能無法完成。
- 如果 token 看不到所有目標 org，即使旗標要求更廣的範圍，輸出仍會被 token 權限限制。

---

## 互動模式 (TUI)

`grafana-util dashboard browse` 會在終端機中顯示 live dashboard tree；`status overview live --output-format interactive` 則會顯示互動式的整體總覽。

---
[🏠 回首頁](index.md) | [➡️ 下一章：系統架構與設計原則](architecture.md)
