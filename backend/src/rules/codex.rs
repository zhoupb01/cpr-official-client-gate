use crate::config::Semver;

const OFFICIAL_UA_PREFIXES: &[&str] = &[
    "codex_cli_rs/",
    "codex-tui/",
    "codex_vscode/",
    "codex_vscode_copilot/",
    "codex_app/",
    "codex_chatgpt_desktop/",
    "codex_atlas/",
    "codex_exec/",
    "codex_sdk_ts/",
];

/// 保留尾随空格，覆盖 `Codex Desktop/...` 等第一方桌面客户端，防止退化为裸 `codex`
const OFFICIAL_FAMILY_PREFIX: &str = "codex ";

const OFFICIAL_ORIGINATORS: &[&str] = &[
    "codex_cli_rs",
    "codex-tui",
    "codex_vscode",
    "codex_vscode_copilot",
    "codex_app",
    "codex_chatgpt_desktop",
    "codex_atlas",
    "codex_exec",
    "codex_sdk_ts",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CodexIdentitySource {
    UserAgentPrefix,
    UserAgentTrailer,
    OriginatorHeader,
}

#[must_use]
pub fn match_official_codex(user_agent: &str, originator: &str) -> Option<CodexIdentitySource> {
    let ua_trimmed = user_agent.trim();
    if !ua_trimmed.is_empty() {
        let ua_lower = ua_trimmed.to_ascii_lowercase();
        if OFFICIAL_UA_PREFIXES
            .iter()
            .any(|prefix| ua_lower.starts_with(prefix))
            || ua_lower.starts_with(OFFICIAL_FAMILY_PREFIX)
        {
            return Some(CodexIdentitySource::UserAgentPrefix);
        }
        if let Some(trailer) = extract_trailer_originator(ua_trimmed)
            && is_official_originator(&trailer)
        {
            return Some(CodexIdentitySource::UserAgentTrailer);
        }
    }

    if is_official_originator(originator) {
        return Some(CodexIdentitySource::OriginatorHeader);
    }
    None
}

#[must_use]
pub fn is_official_originator(raw: &str) -> bool {
    let normalized = raw.trim().to_ascii_lowercase();
    !normalized.is_empty() && OFFICIAL_ORIGINATORS.contains(&normalized.as_str())
}

/// 从 `{client}/{major}.{minor}.{patch}...` 中提取三段语义版本号
#[must_use]
pub fn parse_codex_version(user_agent: &str) -> Option<Semver> {
    let trimmed = user_agent.trim();
    let (_, after_slash) = trimmed.split_once('/')?;
    let version_token = after_slash
        .split(|ch: char| ch.is_ascii_whitespace() || ch == '(')
        .next()?;
    Semver::parse_prefix(version_token)
}

/// 提取末尾括号客户端标记 `(...; <version>)`，用于识别 `ORIGINATOR_OVERRIDE` 后的真实官方客户端
fn extract_trailer_originator(user_agent: &str) -> Option<String> {
    let open = user_agent.rfind('(')?;
    let rest = &user_agent[open + 1..];
    let close = rest.find(')')?;
    let inner = &rest[..close];
    let (name, version_part) = inner.split_once(';')?;
    let version_trimmed = version_part.trim();
    if version_trimmed.is_empty() || !version_trimmed.bytes().next()?.is_ascii_digit() {
        return None;
    }
    let name_trimmed = name.trim();
    if name_trimmed.is_empty() {
        None
    } else {
        Some(name_trimmed.to_owned())
    }
}
