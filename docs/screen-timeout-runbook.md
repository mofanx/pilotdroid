# 屏幕超时管制配方 runbook(2026-12-06 t8 decisive test 实证)

## 实测结论(xm/MIUI,零 quota)

**超时时点边界断裂=真致命**。decisive test 时序:
- T0 末次输入后,timeout=120000ms 到点触发 → `Wakefulness=Dozing`
- Dozing 下主屏 a11y **感知+注入双死**:DUMP 返回 0 节点、tree_pkg 被
  `com.android.systemui` 接管(mDreamingLockscreen=true,即便无安全锁)、TAP 全 MISS
- 一致性闸**正确拒止**(consistent=False)——仪器闸在这场景下证明了自身价值
- **亮度0跨wake回写污染活捉**:timeout 触发瞬间 bright 0→120 被 MIUI 回写,
  非仅跨 wake,跨任何 screen-state 迁移都可能发生

## 恢复路径(实证 pass)

`KEYCODE_WAKEUP` + `wm dismiss-keyguard` + 重启目标前台 → a11y 完全恢复
(gate consistent=True, TAP 命中)。**discipline.sh 的 disc_wake_unlock 前置工序
价值获实证**:它能从 Dozing 断裂完整修复注入通道。但断裂期间的 run 已污染,
恢复≠免死——配方目标是**防止断裂发生**,不是事后修复。

## 配方裁决(孰优实测对比)

| 配方 | 裁决 | 理由 |
|---|---|---|
| **stay_on_while_plugged_in=15** | **首选(建制化)** | USB 常插测试机天然免疫自然超时;本 bench 全部历史实验其实一直隐式运行在它之下(mStayOn=true 实证)。零进程零维护 |
| screen_off_timeout 拉大 | 备选 | 有上限且 MIUI 可能 cap;只延迟不消除断裂 |
| wakelock 持锁 | 淘汰 | 需常驻持锁进程,复杂度不配收益,stay_on 严格更简 |

## 纪律条款(新增)

1. 测量 run 前置检查 `settings get global stay_on_while_plugged_in`=15(且设备 USB 供电),
   不满足=不得点火——**它是隐式依赖,本次起显式化**;
2. 亮度0形态实验:每次 screen-state 迁移(wake/sleep/timeout)后必须重设
   brightness=0 并读回验证——MIUI 回写不只在跨 wake;
3. 断电/拔电池场景(无 USB 供电)stay_on 失效:此时方用 timeout 拉大备选,
   且 runbook 化「run 时长预算 < timeout」硬约束;
4. 前置 wake_unlock 工序**不得省略**——它是从意外断裂恢复的唯一实证路径。
