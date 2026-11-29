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
    fn single_quote_escapes() {
        assert_eq!(shell_single_quote("abc"), "'abc'");
        assert_eq!(shell_single_quote("a'b"), "'a'\\''b'");
        assert_eq!(shell_single_quote(""), "''");
    }
}
