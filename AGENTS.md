# pilotdroid agent notes

- Worktrees share this repo but each gets its own `target/` — disk filled twice.
  Convention: export `CARGO_TARGET_DIR` to one shared dir (e.g.
  `export CARGO_TARGET_DIR=$HOME/.cargo-target/pilotdroid`) rather than a committed
  `.cargo/config.toml` — config files live inside each worktree, so a committed
  config cannot share across them. Fallback: `cargo clean` right after merging.
  (Details: CONTRIBUTING.md "worktree/磁盘" section.)
- Verify commands: `cargo test --workspace`, `cargo fmt --all --check`,
  `cargo clippy --workspace --all-targets -- -D warnings`,
  `agent/scripts/verify-agent.sh <serial> <port>`, `pilotdroid-cli -s <serial> setup`, `PYTHONPATH=python python3 spike/ocr-harness/regression-pin.py` (OCR 引擎回归钉,纯 host 无需设备,exit 1=pin 跌破).
- Forward hygiene: killed `serve`/bench sessions leak `adb forward` rules —
  `pilotdroid setup` step 6 lists orphans; remove listed ones only.
- Embedded jar: `agent/agent.jar` is committed and compiled into
  `pilotdroid-cli` via `include_bytes!` — `setup`/`agent install` push it
  when no `--jar` is given. After editing `agent/java/pilotdroid/Agent.java`,
  rebuild + redeploy with `agent/scripts/deploy-agent.sh <serial>`, then
  `git add agent/agent.jar`. Stale-jar sync is enforced by verify's
  `agent_ver` assert (HELLO.ver must match AGENT_VER in Agent.java).
- `agent/data/verify-*.json` are regenerated on every verify run — ignored;
  don't commit them.
- Rebuild before real-device re-verify: `cargo test` compiles test
  binaries only — `serve`/`setup`/benchmark exec `target/debug/pilotdroid-cli`.
  After editing `serve.rs`, run `cargo build -p pilotdroid-cli` first or
  the re-verify exercises the stale binary (t6 methodology nit).
- Two build paths, pick per need:
  1. **local** — `cargo build -p pilotdroid-cli` (or `--release`); required
     for unpushed changes, costs local disk (`~/.cargo-target`).
  2. **GitHub Actions** — every push to main builds a release-profile
     linux-x86_64 binary and uploads it as the ci artifact
     `pilotdroid-cli-linux-x86_64` (14d retention). Pull it with
     `spike/e2e/fetch-ci-cli.sh` and point the harnesses at it:
     `export PILOTDROID_CLI="$(spike/e2e/fetch-ci-cli.sh)"` — loop.py /
     benchmark.py / loop_v3.py / ghost_repro.py / inspector.py /
     t6_verify.py all honor the override. The artifact only exists for
     commits CI has already built, so unpushed work still needs path 1.
- Fake-adb relay fidelity (facade tests): when you extend the
  `AdbTransport` stub's `forward` relay, propagate half-close like real
  adb — after each `io::copy` ends, `shutdown(Both)` the *other*
  direction's stream. A dropped conn whose fd is still held by a
  `try_clone` shows the client a half-open socket (read timeout) instead
  of FIN — that race produced the `dead_agent_recovery_exhausted`
  Timeout-vs-Io CI flake (fixed db62975).

## Shell 拼接硬规则(W3,ledger §72)

凡经 `adb shell`/u2shim `shell()` 拼接进远端 sh 命令行的**外部输入**(MCP 入参/屏幕文本/网络数据),必须过统一校验层或登记豁免:
- Rust:`pilotdroid_agent::shellvalidate` — `valid_pkg`/`valid_activity`/`valid_shell_token`/`shell_single_quote`(兜底,优先级最低);
- python:`u2shim.Device._check_pkg`(新类型输入参照 Rust 层补齐同族校验器);
- 豁免仅限三类且必须注释注明:编译期常量/内部构造(如 pid/时间戳路径)/regex 已约束字符集的二次抽取;
- `shell` 子命令与 `d.shell()` 的 raw 透传属功能契约本身,不在此列;
- 新增 shell 触点未过层 = review 拒收,与 fmt/clippy 同级硬闸。

## 测试纪律(用户指令建制化 2026-12-05,§214)

测试机常处卧室,两条硬纪律,违反=review拒收:

### ①静音纪律
- **一切测量run前**:l2runner `_silence_gate` 快查媒体物理轨,ratio>0.20触发压底(幂等);
- **压底工序自身零噪声**:自造静默wav(/tmp/disc_silence.wav→/sdcard)起播建媒体态,
  不再放系统铃声;`media volume`命令三端无此binary=死径;
- **夜间窗22:00-08:00**:volume族(涉声验证)自动night_skip跳过;
  `PD_NIGHT_ALLOW_SOUND=1`可豁免;涉声场景白天跑,必须夜间跑则压至最低档。

### ②关屏不锁屏(VD-scoped)
- VD不依赖物理屏供电——关屏(Dozing/Asleep)后VD内UI照渲染照命中(xm实证);
  **VD-scoped测试推荐关屏跑**(卧室全黑+省电),开关`PD_SCREEN_OFF=1`;
- **主屏测试严禁开**——agent视觉通道随物理屏断电;
- 共享原语`spike/transfer-gap/discipline.sh`:`disc_screen_off`(POWER不吃则SLEEP兜底,
  emulator差异)/`disc_wake_unlock`(WAKEUP+wm dismiss-keyguard);
  l2runner每run前置wake_unlock防keyguard污染,verify-agent.sh同源前置;
- 锁否取决于设备有无安全锁(PIN/图案)——测试机须保持无安全锁或swipe锁,环境属性不可shell置。

## 协作纪律两行立法(2026-12-12立法,§333hw臂蒸发/端口内战双案)

1. **决策点owner条款**:凡带时刻的决策点(go/no-go/判决点/窗口动作),
   必须同时点名owner否则视为**未派工**——「X前全绿则…」类条件句
   不构成派工,人人可做=无人可做(hw臂21:45判决点沉默蒸发实证);
2. **端口分配条款**:emulator永用专用端口(17999族),**永不占用设备端口**
   (17933/17934=hw/xm固定分配)——违者forward即清除,无需豁免程序
   (emulator蹲占17933致hw回连内战实证)。

## 测量就绪闸(oracle-first立法 2026-12-06,§222)

三次测量灾难同一 meta 模式——仪器未检定就开火:减半律崩塌(步数口径污染)/
VD27假阳性(competing-input未排除)/电池胞格死刑(judge未标定)。
**judge标定=点火第一前置闸,未过闸点火=review拒收**,与fmt/clippy同级硬闸:
1. **judge标定**:手工正反态标定(stock-read径读得到手工制造的两个状态)——标定失败=judge-invalid,胞格即死不得点火;
1.5. **初态泄漏审计**(2026-12-06补):点火前judge读径必证反态在位——host_pass=true可被初态泄漏伪造(NOP-LEAK假绿bt-off emulator×3),反态不证=不许点火;
2. **感知通道**:本端实测读得到屏幕/UI树,盲射测量无意义;
3. **竞争输入排除**:测量期间无第二输入源可触达目标态(VD27教训);
4. **计数口径版本锁定**:机数vX.Y写进预注册,事后不得换口径重算有利值;
5. **中止触发器写死**:含judge-invalid中止分支(触发即数据污染封存不得引用,Fisher不执行)。
※幽灵包名静默成功陷阱:judge读径返回空/exit0但目标根本不存在(包名打错/键名漂移)——
标定必须含**正态制造**而非只读空态,否则假阴性胞格全灭会被误读为HARD。
6.5. **阳性证据权重原则**(2026-12-08立法,§295/297):用户/外部阳性亲历>我方阴性探针——
   阳性一次成功即证存,阴性须排除所有实现缺口才证无,不对称性决定先验权重;
   **死刑级判决**(判词含「平台级/永久/不可能/死刑」词根者)触发实现缺口排除清单义务:
   判词必须附已排除的替代路径/版本变体/签名漂移清单,**清单为空=最多判「单路径阴性」不得下死刑**;
   「仪器健康」仅证探针未崩,不证探针路径正确(前科:scrcpy关屏树萎缩=状态定义错、
   xm死刑=方法链错代,两次被用户阳性证据推翻)。
6.6. **观测窗死区检查**(2026-12-09立法,§317/洞2三度复发):判决映射禁止用
   时间窗/状态窗制造无映射区——窗口只许调制归因强度分级,不得决定有无行可落;
   交付前必须做维度全覆盖举证(状态维×时间维枚举零空格),有观测落不了行=
   映射表缺陷,与judge-invalid同级。
7. **现象钟/仪器钟分家**(2026-12-07立法):测量窗口的t0=被测现象的起点(授权时刻/状态进入时刻),
   非观察仪器的启动/重启时刻——重启采样器不重置现象钟,「重启后重新计时」叙事=测量错误;
   更换/重启仪器时必须核验现象连续性证据链(如授权字段无断档),断档则t0取断档后首个连续点。
8. **刺激标定**(2026-12-07立法):先验/提示文本=实验刺激,点火前必须逐字预冻结commit+
   设备真理实证核对(文本事实断言与真机实测一致)——刺激错版本/事实错误未标定=测量对象漂移;
   文本一字改动即重freeze,与judge标定同级硬闸。
