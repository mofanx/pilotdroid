# 覆盖扩展 APK 预囤+通道核验报告(t2,host-only,零设备触达,2026-12-16 22:30)

裁决书三行「待核验」的扫雷产物。staging 目录 `/tmp/setup-staging/`(**不入 git**;重启蒸发风险在案——重建一行命令见§5,成本 2 分钟)。

## ① Markor——已预囤,通道全绿

| 项 | 值 |
|---|---|
| 文件 | `/tmp/setup-staging/net.gsantner.markor_146.apk`(11067299 bytes,与 GCS `x-goog-stored-content-length` 权威值精确一致) |
| sha256 | `1a328c5324b3b33d6cb4d55085637707252569d98c0ffe1cb7089aebbd903256` |
| 来源 | `https://storage.googleapis.com/gresearch/android_world/net.gsantner.markor_146.apk`——**androidworld 上游 pin 的精确版本 146**(非 F-Droid 最新 164) |
| 签名证据 | `META-INF/7AABE639.RSA` 证书主体 **fdroid.org/FDroid**——上游桶镜像的是 F-Droid 官方构建(从源码可复现构建链),非二次打包 |
| zip 完整性 | testzip 零坏块,2296 entries |
| F-Droid 直连 | HTTP 200 可达(2.1s),API 在场——备用通道成立 |

**版本决策记录(重要)**:上游 `apps.py:238` pin `net.gsantner.markor_146.apk`——validator 语义对该版本校准过(文件布局/intent 行为)。**明早施工必须装 146 不装 F-Droid 最新版**,否则题面适配引入版本 confound。

## ② clipper——已预囤,来源考证如实登记

| 项 | 值 |
|---|---|
| 文件 | `/tmp/setup-staging/clipper.apk`(10143 bytes——微型 helper 体型正常非截断,zip 完整) |
| sha256 | `c5f7a1e4fd78d1141164759a099cdcfb0a7b84aaf4c06a63f52e1aa4f1278539` |
| 来源 | 同桶 `…/android_world/clipper.apk`——上游唯一定义来源,**无独立上游项目**(非 F-Droid/Play 发布物) |
| 签名证据 | `META-INF/CERT.RSA` = **Android Debug 调试证书**——即 androidworld 团队自构建测试工具,证书不绑定任何法人身份 |

**信任链如实判词**:clipper 的信任根=「Google Research 的 GCS 桶本身」一层,无第二层背书。风险定界:10KB 微型 helper+装专用测试机+裁决书已授权的通道性质——风险可接受;但**「开源」一词在仓内无证据维持原判**(裁决书⑤复核已改中性表述),施工报告不得称其开源。裁决书②待核验行(clipper 意图链接不接得上 upstream clipboard validator)**仍在待核验状态**——本任务只解决「拿得到」,「接得上」是明早首题施工内容。

## ③ Chrome——通道报告(按派工不下实装结论,未预囤)

**事实矩阵**:
| 渠道 | 可达性实证 | 评估 |
|---|---|---|
| androidworld GCS 桶 | 404(穷举 chrome.apk/com.android.chrome.apk/chrome-stable.apk 全灭) | **死路**——上游假定 emulator 带 Play 镜像预装 Chrome,从未镜像 |
| APKMirror | curl HTTP **403**(Cloudflare 人机闸) | 信誉最强(官方核验 Google 签名)但**需浏览器自动化**(dp-cli 建制在场)或人工下载,纯 curl 死路 |
| APKPure | curl HTTP **403** | 同构受阻 |
| Aurora Store | auroraoss.com HTTP 200 | **技术上最通**:开源 Play 客户端+匿名 token,无 Google 账号拉真 Play 字节;但它是 Android app——需在 xm 上先装 Aurora 再装 Chrome(设备侧两步) |
| Play 直连 | — | 不可行(账号+设备注册+协议逆向),登记排除 |

**关键工程事实(明早必读)**:现代 Chrome 是 **split APK**(base+config.arm64_v8a+config.xxhdpi+可能的动态模块),单 apk 安装必失败——须 `adb install-multiple`;xm 为 arm64-v8a(HELLO abi 在案)。

**签名核验方案(工具链已点验在场)**:`apksigner`(SDK 34.0.0+/usr/bin 双备份)+keytool 在场。流程:①下载后 `apksigner verify --print-certs` 取 cert SHA-256;②与**两个独立公开来源**的 Google Android 签名 cert pin 对照(不引单一来源);③加强选项:APKMirror+Aurora 双通道各拉一份,cert 一致=交叉背书;④**cert continuity 不适用 xm**——MIUI 中国 ROM 无预装 Google app 可对照(与带 GMS 设备不同,如实登记)。

## ④ 环境/成本登记

- GCS 下载速率实测 ~60-90KB/s(11MB≈2 分钟)——明早若重拉 Chrome(~100-200MB split 合计)**预算 30-60 分钟下载时间**,尽早开工;
- 网络抖动截断教训:zip 核验必须等 curl 进程退出——本报告全部核验在进程死亡后执行;
- `/tmp/setup-staging/upstream-apps.py`=上游 apps.py 快照(溯源证据)。

## ⑤ 灾难重建一行命令

```bash
mkdir -p /tmp/setup-staging && cd /tmp/setup-staging && \
curl -sS -o net.gsantner.markor_146.apk https://storage.googleapis.com/gresearch/android_world/net.gsantner.markor_146.apk & \
curl -sS -o clipper.apk https://storage.googleapis.com/gresearch/android_world/clipper.apk & wait; \
sha256sum *.apk  # 对照: markor=1a328c53…3256 clipper=c5f7a1e4…8539
```
