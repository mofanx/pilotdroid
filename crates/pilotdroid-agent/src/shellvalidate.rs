//! Shell 拼接统一校验层(W3 内核,ledger §72)。
//!
//! 凡经 `adb shell` 拼接进远端 sh 命令行的外部输入,**必须**过本层
//! 对应校验器或登记豁免理由——adb shell 把 argv 拼成单行 sh 命令,
//! 未校验的 `;`/`$()`/反引号/空格是 confused-deputy 注入向量
//! (t3 复核华为活体实证 marker 落盘)。校验器按输入类型分类:
//!
//! - `valid_pkg`:包名 `[a-zA-Z0-9_.]` ≤256;
//! - `valid_activity`:activity/组件类名 `[a-zA-Z0-9_.$]` ≤512
//!   (内部类 `$` 合法,如 `com.app.MainActivity$Inner`);
//! - `valid_shell_token`:通用 shell 单 token——排除全部空白与
//!   shell 元字符后的安全子集,用于路径片段/标签类输入;
//! - `shell_single_quote`:必须保留任意字符集的自由文本兜底——
//!   单引号包裹+内部单引号 `'\''` 转义。优先级最低:能进白名单
//!   校验器的输入不要用 escaping(白名单失败模式是拒服务,escaping
//!   失败模式是注入)。
//!
//! 非 shell 输入族(威胁模型不同,同层收口便于审计一致性):
//!
//! - `valid_sync_path`:adb sync 文件路径。sync 是**二进制长度前缀
//!   帧协议**,不经 shell 拼接——注入面不存在,故 `valid_shell_token`
//!   不适用(它会拒空格/中文,而 unicode/空格路径是必须支持的合法
//!   输入)。校验目标是**协议完整性与日志安全**:NUL 会破坏 sync 帧
//!   的路径长度前缀语义;控制字符(含 `\x1b`)在错误回显/日志落盘时
//!   是终端转义注入面。unicode/空格/中文等一切合法文件名字符放行。
//!
//! 硬规则(AGENTS.md):新增 shell 触点必须过层;豁免需注释注明理由
//! (编译期常量/内部构造/regex 已约束字符集)。

use crate::AgentError;

type Result<T> = std::result::Result<T, AgentError>;

/// 包名校验:`[a-zA-Z0-9_.]` 非空 ≤256。
pub fn valid_pkg(pkg: &str) -> Result<&str> {
    if !pkg.is_empty()
        && pkg.len() <= 256
        && pkg
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '_')
    {
        Ok(pkg)
    } else {
        Err(AgentError::Args(format!("invalid package name: {pkg:?}")))
    }
}

/// activity/组件类名校验:`[a-zA-Z0-9_.$]` 非空 ≤512。
/// `$` 为内部类合法字符;`/`(组件分隔)由调用方拼接不进本校验。
pub fn valid_activity(act: &str) -> Result<&str> {
    if !act.is_empty()
        && act.len() <= 512
        && act
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '_' || c == '$')
    {
        Ok(act)
    } else {
        Err(AgentError::Args(format!("invalid activity name: {act:?}")))
    }
}

/// 通用 shell 单 token 校验:`[a-zA-Z0-9_./+@=-]` 非空 ≤1024——
/// 覆盖设备路径/标签/设备节点类输入,排除全部空白、引号、
/// `;|&$()<>` 重定向与替换元字符。`.` `/` 放行(路径必需),
/// 不放行 `..` 跨段由调用方语义自行把关(本层只管注入不管语义)。
pub fn valid_shell_token(tok: &str) -> Result<&str> {
    if !tok.is_empty()
        && tok.len() <= 1024
        && tok.chars().all(|c| {
            c.is_ascii_alphanumeric()
                || matches!(c, '_' | '.' | '/' | '+' | '@' | '=' | '-' | ':' | ',')
        })
    {
        Ok(tok)
    } else {
        Err(AgentError::Args(format!("unsafe shell token: {tok:?}")))
    }
}

/// adb sync 文件路径校验(非 shell 族——见文件头威胁模型):非空、
/// ≤4096 字节、拒绝 NUL 与全部控制字符(`char::is_control` 覆盖
/// 0x00-0x1f/0x7f 及 C1 0x80-0x9f——C1 在合法文件名中近乎不存在,
/// 且同为终端转义面,一并拒)。unicode/空格/中文放行。
/// 错误回显用 `{p:?}` debug 转义——拒绝原因本身不能成为日志注入面。
pub fn valid_sync_path(p: &str) -> Result<&str> {
    if !p.is_empty() && p.len() <= 4096 && !p.chars().any(char::is_control) {
        Ok(p)
    } else {
        Err(AgentError::Args(format!("unsafe sync path: {p:?}")))
    }
}

/// 自由文本兜底:单引号包裹,内部 `'` 转义为 `'\''`。
/// 仅在输入**语义上必须**保留空格/任意字符时使用(如 input text)。
pub fn shell_single_quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', "'\\''"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pkg_accepts_normal() {
        assert!(valid_pkg("com.example.app").is_ok());
        assert!(valid_pkg("a_b.c1").is_ok());
    }

    #[test]
    fn pkg_rejects_injection() {
        for bad in [
            "a;id",
            "a$(id)",
            "a`id`",
            "a b",
            "a|id",
            "a'id",
            "",
            &"a".repeat(257),
        ] {
            assert!(valid_pkg(bad).is_err(), "should reject: {bad:?}");
        }
    }

    #[test]
    fn activity_inner_class_ok() {
        assert!(valid_activity("com.app.MainActivity$Inner").is_ok());
        assert!(valid_activity(".ui.Main").is_ok());
    }

    #[test]
    fn activity_rejects_injection() {
        for bad in ["a;id", "a b", "a$(id)", "a/id", "", &"a".repeat(513)] {
            assert!(valid_activity(bad).is_err(), "should reject: {bad:?}");
        }
    }

    #[test]
    fn shell_token_charset() {
        assert!(valid_shell_token("/data/local/tmp/x.apk").is_ok());
        assert!(valid_shell_token("tcp:17932").is_ok());
        assert!(valid_shell_token("key=val,tag@host").is_ok());
    }

    #[test]
    fn shell_token_rejects_meta() {
        for bad in ["a;id", "a b", "a$(id)", "a`id`", "a|id", "a&b", "a>b", ""] {
            assert!(valid_shell_token(bad).is_err(), "should reject: {bad:?}");
        }
    }

    #[test]
    fn sync_path_accepts_unicode_space_chinese() {
        // sync 帧是二进制协议——空格/中文/unicode 全为合法输入,必须放行
        // (valid_shell_token 的白名单口径在此不适用)。
        assert!(valid_sync_path("/sdcard/我的 文件.txt").is_ok());
        assert!(valid_sync_path("/data/local/tmp/with space/apk file.apk").is_ok());
        assert!(valid_sync_path("/sdcard/日本語/ファイル").is_ok());
        assert!(valid_sync_path("relative/path.txt").is_ok());
        assert!(valid_sync_path("/sdcard/emoji-🚀.bin").is_ok());
        // shell 元字符在 sync 语境无害——不拒(协议不解析它们)
        assert!(valid_sync_path("/sdcard/a;b|c$d.txt").is_ok());
    }

    #[test]
    fn sync_path_rejects_nul_control_empty_overlong() {
        assert!(
            valid_sync_path("/sdcard/a\0b").is_err(),
            "NUL breaks sync frame semantics"
        );
        for bad in [
            "/sdcard/a\x01b",
            "/sdcard/a\x1fb",
            "/sdcard/a\x7fb",
            "/sdcard/a\x1b[31mred", // ANSI escape — terminal injection via logs
            "/sdcard/a\nb",
            "/sdcard/a\tb",
            "/sdcard/a\rb",
            "",
        ] {
            assert!(valid_sync_path(bad).is_err(), "should reject: {bad:?}");
        }
        // C1 control (U+0080-U+009F) — same rejection family
        assert!(valid_sync_path("/sdcard/a\u{85}b").is_err());
        // 4096 bytes exactly passes; 4097 rejects
        assert!(valid_sync_path(&"a".repeat(4096)).is_ok());
        assert!(valid_sync_path(&"a".repeat(4097)).is_err());
    }

    #[test]
    fn single_quote_escapes() {
        assert_eq!(shell_single_quote("abc"), "'abc'");
        assert_eq!(shell_single_quote("a'b"), "'a'\\''b'");
        assert_eq!(shell_single_quote(""), "''");
    }
}
