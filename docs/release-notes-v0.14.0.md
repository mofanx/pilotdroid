# pilotdroid v0.14.0

## `push`/`pull` 文件推拉工具(第 40/41 个 MCP 工具)

与 CLI `push`/`pull` 子命令对齐,作用于 `select_device` 绑定的当前设备:

- **adb sync 二进制长度前缀帧协议直通**——不经 shell 拼接(注入面结构性
  不存在)、**不需要 agent 存活**(纯 adb 通路,与 `list_devices` 同族,
  agent 未装/已停仍可推拉);
- **unicode/空格/中文路径合法**——跨语言文件名单字节 verbatim 传输,
  双机(小米 MIUI/API34 + 华为 HarmonyOS/API31)实证回环逐字节一致,
  且经 `adb shell sha256sum` 独立通道绕过 pilotdroid 印证(防自证);
- **W3 校验层新族 `valid_sync_path`**——非空/≤4096B/拒 NUL 与控制字符。
  威胁模型非注入(sync 无 shell 面)而是协议完整性(NUL 破坏帧语义)与
  日志安全(控制字符=终端转义注入面);
- **诚实失败语义**——本地不可读/非 regular file/远端缺失/传输层失败一律
  isError 原样上抛,绝不包装成功;`pull` 的 `local` 为已存在目录时按 adb
  语义写入该目录下远端同名文件。

## 验证链加固(测试基建,无 agent 行为变更)

- OCR harness 命中横幅 2.5s 自动过期(此前永驻——连跑验证的残留假阳性
  窗口,复核链猎获);blinddrive 靶场态 reset+确定性启动链
  (monkey→`am start`+pidof 起立验证+menu 出现轮询),校正版连跑
  **15/15 零偶发失败**钉入 ledger §80;
- `clickable` 过滤选靶方法论入档:HarmonyOS 设置页「整行容器
  clickable=false+真 hitbox」双 Switch 结构实证——朴素首元素选择
  会点空(§84)。

## 兼容性

Rust/CLI/MCP/python 四面版本同步;agent.jar 零改动(agent_ver 不变,
老 agent 无需重装)。`pip install -U pilotdroid` / `brew upgrade
pilotdroid` / MCP registry `io.github.mofanx/pilotdroid` 0.14.0。
