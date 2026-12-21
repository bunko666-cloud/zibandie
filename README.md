<p align="center">
  <img src="docs/images/zibandie-logo.png" alt="台灣紫斑蝶 zibandie Logo" width="180" />
</p>

# 台灣紫斑蝶（zibandie）v0.1.0

![台灣紫斑蝶 zibandie Hero](docs/images/zibandie-hero.jpg)

**台灣紫斑蝶（zibandie，前綴 `zbd_`）** 是「台灣野生動物 PostgreSQL 19 純 Rust 擴充家族」第 24 號成員，專為 **ISO 14064-1 組織碳盤查、ISO 14067 多階 BOM 產品碳足跡（PCF）、EU CBAM 與台灣碳費聯算、集團碳邊界與 LMDI 三因子歸因、以及 PCAF DQR 與 IPCC 95% 不確定度傳播** 所打造的純函式資料庫核心與獨立 CLI。

與第 23 號成員 **寬尾鳳蝶（kuanwei）** 共用相同的多階 BOM DAG 結構，組成「BOM 標準成本 × BOM 碳足跡 / CBAM」雙蝶連線。

## 核心工程保證

- **15 / 15 純函式**：全部 15 支 `zbd_*` SQL 函式均宣告為 `IMMUTABLE + PARALLEL SAFE + STRICT`，PostgreSQL 19.0 查詢最佳化器可直接下推至多核心並行掃描。
- **零浮點漂移（i128 定點毫克級計算）**：底層採用 `SCALE = 1,000,000`（10^-6 kgCO2e = 1 mgCO2e）定點整數運算與最大餘數法（Largest-Remainder），聯產品分攤與 LMDI 三因子拆解皆保證殘差為 0。
- **0 OpenSSL 與極小體積**：`zibandie.so`（4.0 MB）與 `zibandie` CLI（1.5 MB）僅動態連結 `libc` / `libm` / `libgcc_s`，完全不含 `libssl` 或 `libcrypto`。
- **PG 19.0 與 CLI 位元一致**：SQL 擴充與獨立 CLI 共用 `zibandie-core`，五大模組輸出 100% 位元一致 JSON。
- **嚴格參數驗證**：非法 JSON、負值活動數據、循環 BOM 或超界比例一律拋出標準 SQLSTATE `22023`（`invalid_parameter_value`）。

## 五大模組與 15 支 SQL 函式

| 模組 | 函式名稱 | 用途說明 |
| :--- | :--- | :--- |
| 1. 組織碳盤查（ISO 14064-1） | `zbd_gwp100(gas, mass_kg)` | IPCC AR6 GWP100 氣體換算（CO2 / CH4 / N2O / SF6 / HFC134a / R410A / NF3） |
| 1. 組織碳盤查（ISO 14064-1） | `zbd_scope1_calc(activities)` | Scope 1 固定、移動、逸散、製程排放明細與分類彙總 |
| 1. 組織碳盤查（ISO 14064-1） | `zbd_scope2_dual(electricity)` | Scope 2 地區別與市場別雙重報告，自動封頂 T-REC / PPA 綠電憑證 |
| 1. 組織碳盤查（ISO 14064-1） | `zbd_scope3_rollup(items)` | Scope 3 類別彙總（支援採購、運輸 t-km、廢棄物）與熱點占比 |
| 1. 組織碳盤查（ISO 14064-1） | `zbd_org_inventory(payload)` | 組織全範疇 S1 + S2 + S3 整合盤查、營收與單位碳強度、自動對帳 |
| 2. 多階 BOM 碳足跡（ISO 14067） | `zbd_bom_pcf(bom, factors)` | 與 `kuanwei` 相容之 DAG 多階 BOM 碳滾算，含 `1 / (1 - scrap_rate)` 良率損耗與環路偵測 |
| 2. 多階 BOM 碳足跡（ISO 14067） | `zbd_pcf_allocate(total_co2e, outputs, method)` | 聯產品／副產品質量法或經濟價值法分攤，零殘差對帳 |
| 2. 多階 BOM 碳足跡（ISO 14067） | `zbd_pcf_hotspots(pcf_result, top_n)` | 產品碳排熱點 Pareto 排序與累積占比 |
| 3. EU CBAM 與台灣碳費 | `zbd_cbam_calc(payload)` | 歐盟 CBAM 直接與間接隱含排放、EU ETS 免費配額退場與台灣已繳碳費折抵 |
| 3. EU CBAM 與台灣碳費 | `zbd_tw_carbon_fee(emissions, tier, k, threshold)` | 台灣氣候變遷因應法碳費試算（一般費率 300、自主減量計畫 B 100、計畫 A 50 TWD/tCO2e） |
| 4. 集團邊界與 LMDI 歸因 | `zbd_group_boundary(entities, method)` | 營運控制權法與股權比例法集團合併碳邊界（銜接 `shuita` 持股表） |
| 4. 集團邊界與 LMDI 歸因 | `zbd_lmdi_bridge(base_segments, curr_segments)` | 加法 LMDI-I 三因子拆解（規模 × 結構 × 強度），殘差恆為 0 |
| 5. 數據品質與不確定度 | `zbd_dqr_score(records)` | PCAF / ISO 排放加權 DQR（1.0 至 5.0）與第三方查證就緒分級 |
| 5. 數據品質與不確定度 | `zbd_uncertainty_95(sources)` | IPCC Approach 1 誤差傳播與 95% 信賴區間上下界 |
| 版本識別 | `zbd_version()` | 回傳 `zibandie 0.1.0` |

## PostgreSQL 19.0 並行查詢實測效能

![PostgreSQL 19.0 並行查詢實測加速比](docs/images/zibandie-bench-chart.png)

| 測試項目 | 資料規模 | 單一 Worker（ms） | 4-Worker 並行（ms） | 實測加速比 | 吞吐量 |
| :--- | :---: | :---: | :---: | :---: | :---: |
| `zbd_bom_pcf` 多階 BOM 碳足跡 | 50,000 SKUs | 2,214.120 | 477.195 | 4.64× | 104,779 SKUs/sec |
| `zbd_cbam_calc` 歐盟 CBAM 聯算 | 50,000 筆出口 | 461.702 | 99.914 | 4.62× | 500,430 筆/sec |
| `zbd_lmdi_bridge` LMDI 三因子歸因 | 10,000 組 | 230.422 | 48.726 | 4.73× | 205,229 組/sec |

## 雙蝶連線與四擴充單一 SQL CTE 整合

![雙蝶連線 EV-PACK 碳排熱點與 CBAM 毛利衝擊](docs/images/zibandie-integration-chart.png)

以同一張 `EV-PACK` 多階 BOM 在單一 SQL CTE 內同時串接 **寬尾鳳蝶（`kuanwei` #23）× 台灣紫斑蝶（`zibandie` #24）× 黃喉貂（`huanghoudiao` #18）× 水獺（`shuita` #19）**：

- 單位標準成本：5,478 TWD（售價 7,500 TWD，CBAM 前毛利率 26.96%）
- 單位搖籃到大門碳足跡：518.43 kgCO2e（第一大熱點 `CELL-LFP` 材料占 80.31%）
- 出口歐盟 10,000 台（2,500 公噸）之淨 CBAM 負債：162,988.75 EUR（已折抵台灣碳費 6,455.00 EUR，約 5,704,606.24 TWD，每台 570.46 TWD）
- 毛利率衝擊：26.96% 壓縮至 19.35%（減損 7.61 個百分點）
- 集團股權比例合併碳排：123,400 tCO2e

## 快速上手（PostgreSQL 19.0 SQL）

```sql
CREATE EXTENSION zibandie;

SELECT zbd_bom_pcf(
  '[
    {"parent":"EV-PACK","child":"MOD-CELL","qty":4,"scrap_rate":0},
    {"parent":"MOD-CELL","child":"CELL-LFP","qty":12,"scrap_rate":0.02},
    {"parent":"MOD-CELL","child":"WIRE-CU","qty":0.5,"scrap_rate":0.05}
  ]'::jsonb,
  '[
    {"item":"CELL-LFP","material_ef":8.5,"process_kwh":1.2,"grid_ef":0.494},
    {"item":"WIRE-CU","material_ef":3.2},
    {"item":"MOD-CELL","process_kwh":4.0,"grid_ef":0.494,"process_co2e":1.5},
    {"item":"EV-PACK","material_ef":42.0,"process_kwh":12.0,"grid_ef":0.494,"process_co2e":4.5}
  ]'::jsonb
)->'items'->'EV-PACK'->>'unit_pcf_kg_co2e';
```

## 獨立 CLI 使用範例

```bash
zibandie version
zibandie gwp100 --gas CH4_fossil --mass-kg 10
zibandie tw-carbon-fee --emissions-tco2e 60000 --plan-tier plan_b --k-factor 1 --threshold-tco2e 25000
```

## 授權條款

Apache-2.0
