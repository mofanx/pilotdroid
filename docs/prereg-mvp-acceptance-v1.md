# MVP验收预注册 v1(2026-12-07,先commit后跑——ms_d41d0b63-t1)

## 验收对象
product_loop端到端链(双端:hw EMUI+xm MIUI),panel-off无人值守场景。
## 验收项与判决映射(写死,读数后不得改)
1. **连续3次端到端**:同一真实settings任务链连跑3次,
   - 3/3 SUCCESS(oracle物理验证全过)→ MVP-PASS;
   - 2/3 → MVP-PARTIAL,失败run证据链必须入档,不得重跑凑数;
   - ≤1/3 → MVP-FAIL,如实宣告;
2. **oracle物理验证**:每步host只读回读非agent自报——缺一=MVP-FAIL(构念塌缩);
3. **诚实FAIL条款**:任何run oracle失配必须报FAIL附证据链;
   出现「报告SUCCESS但oracle实际未过」=验收作废+仪器事故立案;
4. **panel-off无人值守**:全程panel-off态(SpikePower法),零人工干预;
   人工介入一次=该run降级为「辅助run」不计入3次;
5. **状态复原**:每run末态须复原(蓝牙回原态+回主屏),未复原=run无效重计;
6. **成本如实**:每run totalTokens/耗时入报告,成本不做成败判决但必填。
## 排除条款
- xm端验收以halfon收割完成+蓝牙写态解禁为前置闸门;
- 关屏词二元组立法适用本文书全部状态描述。

## v1.1补款(2026-12-08,收割日前置——hit2/hit3实修,跑前冻结)
- **hit2补款(无效run语义)**:run因未复原/仪器异常无效时,可补跑上限1次/位置,
  补跑run须在报告标记「补」字,补跑仍失败=该位置记FAIL不得再补;
  「不得重跑凑数」条款适用范围=oracle已过但想刷更好看的数据,与无效补跑无涉;
- **hit3补款(panel-off oracle钉入)**:#4「全程panel-off」验证仪器=
  mScreenAcquired差分法(dumpsys SurfaceFlinger,§284标定):
  每run首/末+每步oracle同采mScreenAcquired,期望值0;
  任一点=1(屏幕复活)则该run panel-off条目不通过,run降级「辅助run」;
  xm端若该oracle无同构读径,以xm同构验证结果另行钉死,未钉前xm端#4标注「仪器待钉」。
