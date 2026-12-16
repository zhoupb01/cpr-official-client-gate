use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

pub const DEFAULT_REJECTION_MESSAGE: &str = "Only official clients are allowed.";
pub const MAX_SIGNALS: usize = 32;
pub const MAX_RULES: usize = 64;
pub const MAX_PATTERNS_PER_RULE: usize = 16;
pub const MAX_PATTERN_BYTES: usize = 128;
pub const MAX_VERSION_BYTES: usize = 64;
pub const MAX_MESSAGE_BYTES: usize = 512;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EnforcementMode {
    Enforce,
    Audit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SignalKind {
    HeaderPrefix,
    HeaderPresent,
    JsonPath,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SignalRule {
    pub kind: SignalKind,
    pub patterns: Vec<String>,
    pub required: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OpenAiPolicy {
    pub enabled: bool,
    pub reject_chat_completions: bool,
    pub require_version: bool,
    pub min_version: String,
    pub max_version: String,
    pub signals: Vec<SignalRule>,
}

impl Default for OpenAiPolicy {
    fn default() -> Self {
        Self {
            enabled: true,
            reject_chat_completions: true,
            require_version: true,
            min_version: String::new(),
            max_version: String::new(),
            signals: default_codex_signals(),
        }
    }
}

#[must_use]
pub fn default_codex_signals() -> Vec<SignalRule> {
    vec![
        SignalRule {
            kind: SignalKind::HeaderPrefix,
            patterns: vec!["x-codex-".to_owned()],
            required: true,
        },
        SignalRule {
            kind: SignalKind::HeaderPresent,
            patterns: vec!["session-id".to_owned(), "session_id".to_owned()],
            required: false,
        },
        SignalRule {
            kind: SignalKind::HeaderPresent,
            patterns: vec!["thread-id".to_owned(), "thread_id".to_owned()],
            required: false,
        },
        SignalRule {
            kind: SignalKind::JsonPath,
            patterns: vec![
                "client_metadata.x-codex-window-id".to_owned(),
                "client_metadata.x-codex-installation-id".to_owned(),
            ],
            required: false,
        },
    ]
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AnthropicPolicy {
    pub enabled: bool,
    pub strict_headers_and_body: bool,
    pub min_version: String,
    pub max_version: String,
}

impl Default for AnthropicPolicy {
    fn default() -> Self {
        Self {
            enabled: true,
            strict_headers_and_body: true,
            min_version: String::new(),
            max_version: String::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct GenAiPolicy {
    pub enabled: bool,
}

impl Default for GenAiPolicy {
    fn default() -> Self {
        Self { enabled: true }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AllowRule {
    pub originator: String,
    pub user_agent_terms: Vec<String>,
    pub bypass_signal_gate: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DenyRule {
    pub originator: String,
    pub user_agent_terms: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct GateSettings {
    pub enforcement_mode: EnforcementMode,
    pub rejection_message: String,
    pub openai: OpenAiPolicy,
    pub anthropic: AnthropicPolicy,
    pub genai: GenAiPolicy,
    pub allowlist: Vec<AllowRule>,
    pub denylist: Vec<DenyRule>,
}

impl Default for GateSettings {
    fn default() -> Self {
        Self {
            enforcement_mode: EnforcementMode::Enforce,
            rejection_message: DEFAULT_REJECTION_MESSAGE.to_owned(),
            openai: OpenAiPolicy::default(),
            anthropic: AnthropicPolicy::default(),
            genai: GenAiPolicy::default(),
            allowlist: Vec::new(),
            denylist: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Semver {
    pub major: u32,
    pub minor: u32,
    pub patch: u32,
}

impl Semver {
    #[must_use]
    pub fn parse_strict(raw: &str) -> Option<Self> {
        let trimmed = raw.trim().strip_prefix('v').unwrap_or(raw.trim());
        let mut parts = trimmed.split('.');
        let major = parse_numeric_part(parts.next()?)?;
        let minor = parse_numeric_part(parts.next()?)?;
        let patch = parse_numeric_part(parts.next()?)?;
        if parts.next().is_some() {
            return None;
        }
        Some(Self {
            major,
            minor,
            patch,
        })
    }

    #[must_use]
    pub fn parse_prefix(raw: &str) -> Option<Self> {
        let trimmed = raw.trim().strip_prefix('v').unwrap_or(raw.trim());
        let core = trimmed
            .split(|ch: char| !ch.is_ascii_digit() && ch != '.')
            .next()?;
        Self::parse_strict(core)
    }

    #[must_use]
    pub fn format_triple(self) -> String {
        format!("{}.{}.{}", self.major, self.minor, self.patch)
    }
}

fn parse_numeric_part(part: &str) -> Option<u32> {
    if part.is_empty() || !part.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    part.parse().ok()
}

impl GateSettings {
    pub fn validate_and_normalize(mut self) -> Result<Self, String> {
        self.rejection_message = self.rejection_message.trim().to_owned();
        if self.rejection_message.is_empty() {
            self.rejection_message = DEFAULT_REJECTION_MESSAGE.to_owned();
        }
        if self.rejection_message.len() > MAX_MESSAGE_BYTES {
            return Err(format!("拒绝提示文案不能超过 {MAX_MESSAGE_BYTES} 字节"));
        }

        let (openai_min, openai_max) =
            normalize_version_bounds("Codex", &self.openai.min_version, &self.openai.max_version)?;
        self.openai.min_version = openai_min;
        self.openai.max_version = openai_max;

        let (claude_min, claude_max) = normalize_version_bounds(
            "Claude Code",
            &self.anthropic.min_version,
            &self.anthropic.max_version,
        )?;
        self.anthropic.min_version = claude_min;
        self.anthropic.max_version = claude_max;

        if self.openai.signals.len() > MAX_SIGNALS {
            return Err(format!("引擎信号最多配置 {MAX_SIGNALS} 条"));
        }
        for (index, signal) in self.openai.signals.iter_mut().enumerate() {
            signal.patterns = normalize_nonempty_list(
                &signal.patterns,
                &format!("引擎信号 #{}", index + 1),
                true,
            )?;
        }

        if self.allowlist.len() > MAX_RULES {
            return Err(format!("放行规则最多配置 {MAX_RULES} 条"));
        }
        for (index, rule) in self.allowlist.iter_mut().enumerate() {
            rule.originator = rule.originator.trim().to_owned();
            if rule.originator.is_empty() || rule.originator.len() > MAX_PATTERN_BYTES {
                return Err(format!(
                    "放行规则 #{} 必须填写非空 originator（不超过 {MAX_PATTERN_BYTES} 字节）",
                    index + 1
                ));
            }
            rule.user_agent_terms = normalize_nonempty_list(
                &rule.user_agent_terms,
                &format!("放行规则 #{} 的 User-Agent 特征", index + 1),
                true,
            )?;
        }

        if self.denylist.len() > MAX_RULES {
            return Err(format!("拦截规则最多配置 {MAX_RULES} 条"));
        }
        let mut normalized_denylist = Vec::with_capacity(self.denylist.len());
        for (index, mut rule) in self.denylist.into_iter().enumerate() {
            rule.originator = rule.originator.trim().to_owned();
            if rule.originator.len() > MAX_PATTERN_BYTES {
                return Err(format!(
                    "拦截规则 #{} 的 originator 长度不能超过 {MAX_PATTERN_BYTES} 字节",
                    index + 1
                ));
            }
            rule.user_agent_terms = normalize_nonempty_list(
                &rule.user_agent_terms,
                &format!("拦截规则 #{} 的 User-Agent 特征", index + 1),
                false,
            )?;
            if rule.originator.is_empty() && rule.user_agent_terms.is_empty() {
                return Err(format!(
                    "拦截规则 #{} 至少填写 originator 或一个 User-Agent 特征",
                    index + 1
                ));
            }
            normalized_denylist.push(rule);
        }
        self.denylist = normalized_denylist;

        Ok(self)
    }
}

fn normalize_version_bounds(
    label: &str,
    min_raw: &str,
    max_raw: &str,
) -> Result<(String, String), String> {
    let min_trimmed = min_raw.trim();
    let max_trimmed = max_raw.trim();
    if min_trimmed.len() > MAX_VERSION_BYTES || max_trimmed.len() > MAX_VERSION_BYTES {
        return Err(format!("{label} 版本号过长"));
    }
    let min_ver = if min_trimmed.is_empty() {
        None
    } else {
        Some(
            Semver::parse_strict(min_trimmed)
                .ok_or_else(|| format!("{label} 最低版本格式需为 X.Y.Z：{min_trimmed}"))?,
        )
    };
    let max_ver = if max_trimmed.is_empty() {
        None
    } else {
        Some(
            Semver::parse_strict(max_trimmed)
                .ok_or_else(|| format!("{label} 最高版本格式需为 X.Y.Z：{max_trimmed}"))?,
        )
    };
    if let (Some(min_v), Some(max_v)) = (min_ver, max_ver)
        && min_v > max_v
    {
        return Err(format!(
            "{label} 最低版本（{}）不能大于最高版本（{}）",
            min_v.format_triple(),
            max_v.format_triple()
        ));
    }
    Ok((
        min_ver.map(Semver::format_triple).unwrap_or_default(),
        max_ver.map(Semver::format_triple).unwrap_or_default(),
    ))
}

fn normalize_nonempty_list(
    raw: &[String],
    label: &str,
    require_at_least_one: bool,
) -> Result<Vec<String>, String> {
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    for item in raw {
        let trimmed = item.trim();
        if trimmed.is_empty() {
            continue;
        }
        if trimmed.len() > MAX_PATTERN_BYTES {
            return Err(format!("{label} 单项长度不能超过 {MAX_PATTERN_BYTES} 字节"));
        }
        if seen.insert(trimmed.to_ascii_lowercase()) {
            out.push(trimmed.to_owned());
        }
    }
    if require_at_least_one && out.is_empty() {
        return Err(format!("{label} 至少需要一项非空匹配值"));
    }
    if out.len() > MAX_PATTERNS_PER_RULE {
        return Err(format!("{label} 最多填写 {MAX_PATTERNS_PER_RULE} 项"));
    }
    Ok(out)
}
