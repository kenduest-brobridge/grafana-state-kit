# `grafana-util access service-account`

匯入預設只預覽。請用 `--overwrite --dry-run` 核對變更，移除 `--dry-run` 就會直接寫入。只加 `--yes` 會報錯並停止。

## 目的

列出 live 或本機的 Grafana service account、建立、匯出、匯入、比對或刪除 Grafana service account，並管理其 token。

## 使用時機

- 檢視 service-account 清單。
- 從 live Grafana 或本機匯出套件中檢視 service account。
- 建立或更新 service-account 套件。
- 產生或刪除 service-account token。

## 採用前後對照

- **採用前**：service-account 工作常常先從 UI 手動找，再臨時做一次 token 動作。
- **採用後**：同一個命名空間可以處理 service-account inventory、套件管理、token 建立與刪除，而且輸入方式可重複。

## 成功判準

- service-account 變更會明確綁定到一個命名識別，而不是依賴一個模糊的 UI 點擊路徑
- token 操作足夠明確，可以被審查或腳本化
- inventory 與套件輸出能不費力地交給後續 access 或 workspace 工作流程

## 失敗時先檢查

- 如果 token add 或 delete 失敗，先確認 service account 名稱或 ID 是否對應到正確的目標環境
- 如果 token 建立因 expiration 設定失敗，先確認目標 Grafana server 的 token lifetime 設定，再用 `--seconds-to-live` 重試
- 如果 inventory 看起來不完整，先核對認證範圍與 org context，再判斷是不是 service account 不存在
- 如果輸出要接給下一步，請先選好明確的 `--output-format`，不要依賴預設值

## 匯入說明

- Service-account import 會在寫入前驗證 role。支援的 role 是 `None`、`Viewer`、`Editor` 與 `Admin`。
- `--overwrite --dry-run --output-format table` 或 `--overwrite --dry-run --json` 會在 live write 前回報 `status`、blocked invalid role 與 target service-account evidence。
- `Admin` role plan 會附上 operator warning，因為 Grafana apply 時仍會依 caller 的 org role 與 RBAC 權限做最終判斷。

## 覆寫與備份

匯出時，`--overwrite` 只取代本機檔案。匯入時，它會直接寫入 Grafana。覆寫前，CLI 會把符合的既有記錄存入輸入目錄旁的私人備份目錄 `before-*`，檔名為 `service-accounts.json`。可用 `--backup-dir NEW` 指定輸入目錄外尚未存在的目錄。

若要在輸入或目標變動時停止寫入，請將 JSON 預覽存到輸入目錄外。核對後，把 `--dry-run --json > preview.json` 換成 `--if-match @preview.json`，保留 `--overwrite` 寫入。

```bash
# 預覽服務帳號的變更。
grafana-util access service-account import --profile admin --input-dir ./access-service-accounts --overwrite --dry-run --json > preview.json
```

若已確認要直接寫入，可省略預覽檔和指紋檢查。

```bash
# 立即寫入服務帳號的變更。
grafana-util access service-account import --profile admin --input-dir ./access-service-accounts --overwrite
```

## 復原服務帳戶狀態

在原組織重新匯入服務帳戶備份。寫入前核對角色與停用狀態。識別資料缺漏或不符會中止復原。復原保留新增的帳戶，無法從備份取回權杖。若指紋不再相符，先檢查輸入和線上帳戶，再重新預覽。

請將 `./before` 換成實際備份目錄。`diff` 會列出備份範圍外的線上資料（`extra-live`），重新匯入會保留這些資料。

```bash
# 比對線上服務帳號與備份的差異。
grafana-util access service-account diff --profile admin --diff-dir ./before
```

```bash
# 預覽服務帳號的還原結果。
grafana-util access service-account import --input-dir ./before --profile admin --overwrite --dry-run --json > recovery.json
# 先核對預覽再寫入。
grafana-util access service-account import --input-dir ./before --profile admin --overwrite --if-match @recovery.json
```

## 主要旗標

- `list`: `--input-dir`, `--query`, `--output-columns`, `--list-columns`, `--page`, `--per-page`, `--table`, `--csv`, `--json`, `--yaml`, `--output-format`
- `add`: `--name`, `--role`, `--disabled`, `--json`
- `export` 與 `diff`: `--output-dir` 或 `--diff-dir`, `--local`, `--run`, `--run-id`, `--overwrite`, `--dry-run`
- `import`: `--input-dir`, `--local`, `--run`, `--run-id`, `--overwrite`, `--backup-dir`, `--if-match`, `--dry-run`, `--table`, `--json`, `--output-format`
- `delete`: `--name`, `--service-account-id`, `--prompt`, `--yes`, `--json`
- `token add`: `--service-account-id` 或 `--name`, `--token-name`, `--seconds-to-live`, `--json`
- `token delete`: `--service-account-id` 或 `--name`, `--token-id` 或 `--token-name`, `--prompt`, `--yes`, `--json`

## 範例

如果沒有指定 `--output-dir`，`access service-account export` 會寫到 profile artifact workspace 的 `access/service-accounts/`。新匯出建議用 `--run timestamp`，需要固定 run 名稱時用 `--run-id <name>`。後續本機讀取、匯入與比對都可用 `--local`、`--run latest` 或 `--run-id <name>`。

```bash
# 在建立或刪除 token 前，先看清楚 service account。
grafana-util access service-account list --profile prod --output-format text
```

```bash
# 先看本機存好的 service-account 套件。
grafana-util access service-account list --input-dir ./access-service-accounts --output-format table
```

```bash
# 使用時間戳 run id，將 service accounts 匯出到 profile artifact workspace。
grafana-util access service-account export --profile prod --run timestamp --overwrite
```

```bash
# 從最新的 profile artifact workspace service-account run 做 dry-run import。
grafana-util access service-account import --profile prod --local --overwrite --dry-run --output-format table
```

```bash
# 建立一個可重複使用在部署自動化裡的 service account。
grafana-util access service-account add --url http://localhost:3000 --basic-user admin --basic-password admin --name deploy-bot --role Editor --json
```

```bash
# 替單一 service account 建立一個有名稱的 token。
grafana-util access service-account token add --url http://localhost:3000 --token "$GRAFANA_API_TOKEN" --name deploy-bot --token-name nightly
```

```bash
# 在終端機中選一個 service account、確認目標，然後刪除。
grafana-util access service-account delete --url http://localhost:3000 --token "$GRAFANA_API_TOKEN" --prompt
```

## 相關命令

- [access](./access.md)
- [access service-account token](./access-service-account-token.md)
- [access user](./access-user.md)
