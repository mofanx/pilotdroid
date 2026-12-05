# 决策包(ms_ce70bab1 修订版)——三项各一字可裁决

## 决策① verify-hw 间歇坍塌:从产品决策改判 harness 工程【已实装待验收】
- **背景**:verify-hw 中段 socket 坍塌(stream/watch 族连环"agent closed the socket")经 §192/§193 归因终审为连接层环境失稳(间歇性+agent存活+时序中段断+历史同型),非产品回归。
- **本波改判**:这不是产品决策而是 harness 工程——python 层自愈已实装:连接层失败→指数退避重连+重放(INJECT 类非幂等 op 永不重放守双 tap 红线),**重连/重试计数哨兵预算 4**——超预算响亮 fail 防静默吞错。serve 层零改动。
- **您的一字裁决**:认可此 harness 语义(Y)/要求拆除回纯尸化契约(N)。
- 不裁决的默认:随下次产品代码变更电池验证自然滚动验收。

## 决策② VD 伴生 a11y 授权意愿【2026-12-05 按 t4/t5 新证据修订】
- **事实底座(修订后)**:xm 真机 VD touch 派发前丢弃(死)/**key 径生产力 proof 已成**(DPAD 方向键+CENTER+BACK 全键面命中,导航链墙钟 16.9s,独立复现分毫不差)/a11y 是全能力唯一径。
- **成本结构关键修正(三枚新证据)**:
  1. 安装闸=**user-in-loop 非 ROM 级不可能**:MIUI 弹 `AdbInstallActivity` 确认窗但倒计时自动取消+`adb_install_need_user_confirm=0` 写入不粘——即用户**手动点一次确认**即可装,无需 root/破解;
  2. **授权层曙光**:`accessibility_enabled=1` 与 `enabled_accessibility_services` 写读全通不粘锅——"必须用户手动进设置授权"的旧推断被削弱,**装包之后或全自动化**;
  3. `GestureDescription.Builder.setDisplayId(int)` **公开 API 方法级实证**(android-35 jar)——displayId 定向无需反射黑科技。
- **修正后的成本模型**:用户手动装包一次(点一下确认)+之后或全自动 vs 此前估的"每用户授权仪式"——吸引力实质上调。
- **待答问题**:值不值得做 spike 验证?(一发 dispatchGesture 命中证法即定生死,APK 已建好在 /tmp/gprobe,成本=用户手动装一次+15 分钟)
  - **Y**→您手动装一次 gprobe.apk(或授权我们引导您点确认),dispatchGesture 命中证法立即执行;
  - **N**→VD 真机面终局归档 emulator-only+xm key 受限径(已证生产力),精力全转测量主线。

## 决策③ push 授权请求
- **现状**:main 领先 origin 若干 commit(含本波 ledger §187-193 收官 395dbad 及后续),全部未推送。
- **待答问题**:授权 push 到 origin/main?
  - **Y**→立即执行 git push(仅推送已 commit 内容,无新写操作);
  - **N**→继续本地积压,风险是窗口关闭/机器故障时工作丢失。
