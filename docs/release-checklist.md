# 发件执行 checklist(自动化模板,v0.16.6 首航固化)

## sha nit 处置流程(§158/§165 双重口径根治)

**核心不变量**:电池验证对象=commit 内容字节;tag/release 引用=同一 sha。
执行顺序刚性:**先 commit 后 tag 再 push**——commit 仅赋名不改字节,
故「验证 sha==发件 sha」语义闭合,不存在双重口径。

### 刚性顺序(违者 nit 复发)
1. 电池全绿(frozen双机并行+verify+u2suite+touchstone+pin+fmt/clippy/test)
   ——验证的是 worktree 内容
2. 电池通过后**发件窗冻结**:严禁 pull 他人改动/严禁新功能混入
3. 电池内容 commit(可分§段,保可追溯)——commit 只赋名
4. 版本号起舞——**多面对账(v0.16.6首航翻车实学)**:release guard
   verify-tag 强制 tag==workspace==python 三面一致,起舞清单:
   `Cargo.toml`+`python/pyproject.toml`双面 sed,`cargo build`刷 lock。
   漏面后果:CI verify-tag fail,tag须重打(删远端+retag)——
   首航已实踩一次,此条即修复固化。版本串非逻辑面电池不因此失效,
   但须 fmt 快速复验(rc=0)
5. 版本 commit→立刻 tag→立刻 push(三点一线,窗内无他人插入风险)
6. `git ls-remote --tags` 双侧验证:tag对象 sha一致+`^{}`解引用==commit sha

### 四面链(v0.16.6 实证模板)
| 面 | 机制 | 验证 |
|---|---|---|
| GitHub release | tag push→release.yml自动建draft(notes=docs/release-notes-<tag>.md) | gh release view |
| PyPI | tag push→pypi.yml自动 | pip index/网页 |
| homebrew tap | 手工:hb-tap Formula sha+url更新 | brew 审计 |
| MCP registry | (若面及) | — |

### 发件后验证基线复验
新 sha 上快照复验:fmt/clippy/test host 三件套+frozen 单机抽验,
确认 commit 内容字节级=电池验证对象(语义闭合实证)。

## 首航记录(v0.16.6,2026-06-04)
- release sha: 7706e7990184733bc65eb093f44f015a4ed6d234
- tag object: c31a3563b64208cf374924e524e8b1949081dfc1
- 链:commit(7706e79)→tag(v0.16.6)→push main+tag→CI release/pypi 自动
- 硬闸:u2suite断链修复实跑rc=0后方准发车(§165)
