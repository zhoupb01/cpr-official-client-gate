pub mod claude;
pub mod codex;
pub mod signals;

use serde::Serialize;

use crate::{
    config::{AllowRule, DenyRule, GateSettings, Semver, SignalKind},
    envelope::RequestEnvelope,
};

const GENAI_OFFICIAL_UA_PREFIXES: &[&str] = &["geminicli/", "gemini-cli/", "antigravity/"];

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum GateReason {
    ProtocolBypassed,
    MatchedOfficialCodexUa,
    MatchedOfficialCodexTrailer,
    MatchedOfficialCodexOriginator,
    MatchedOfficialClaudeCode,
    MatchedOfficialGenAi,
    MatchedAllowlist,
    Denylisted,
    ChatCompletionsBlocked,
    NotOfficialClient,
    VersionUndetectable,
    VersionTooLow,
    VersionTooHigh,
    MissingEngineSignal,
    MissingClaudeHeaders,
    InvalidClaudeMetadata,
    MissingClaudeSystemSignature,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GateVerdict {
    pub allowed: bool,
    pub reason: GateReason,
    pub detected_version: Option<String>,
    pub detail: Option<String>,
    pub client_message: Option<String>,
}

impl GateVerdict {
    fn allow(reason: GateReason, detected_version: Option<String>) -> Self {
        Self {
            allowed: true,
            reason,
            detected_version,
            detail: None,
            client_message: None,
        }
    }

    fn reject(
        reason: GateReason,
        detected_version: Option<String>,
        detail: Option<String>,
        client_message: String,
    ) -> Self {
        Self {
            allowed: false,
            reason,
            detected_version,
            detail,
            client_message: Some(client_message),
        }
    }
}

#[must_use]
pub fn evaluate_request(settings: &GateSettings, envelope: &RequestEnvelope) -> GateVerdict {
    let protocol = envelope.protocol.trim().to_ascii_lowercase();

    match protocol.as_str() {
        "openai" => evaluate_openai(settings, envelope),
        "chat_completions" => evaluate_chat_completions(settings, envelope),
        "anthropic" => evaluate_anthropic(settings, envelope),
        "genai" => evaluate_genai(settings, envelope),
        _ => GateVerdict::allow(GateReason::ProtocolBypassed, None),
    }
}

fn evaluate_chat_completions(settings: &GateSettings, envelope: &RequestEnvelope) -> GateVerdict {
    if !settings.openai.enabled {
        return GateVerdict::allow(GateReason::ProtocolBypassed, None);
    }
    if matches_denylist(envelope, &settings.denylist) {
        return GateVerdict::reject(
            GateReason::Denylisted,
            None,
            None,
            settings.rejection_message.clone(),
        );
    }
    if settings.openai.reject_chat_completions {
        return GateVerdict::reject(
            GateReason::ChatCompletionsBlocked,
            None,
            Some("chat_completions endpoint blocked".to_owned()),
            settings.rejection_message.clone(),
        );
    }
    evaluate_openai(settings, envelope)
}

fn evaluate_openai(settings: &GateSettings, envelope: &RequestEnvelope) -> GateVerdict {
    if !settings.openai.enabled {
        return GateVerdict::allow(GateReason::ProtocolBypassed, None);
    }
    if matches_denylist(envelope, &settings.denylist) {
        return GateVerdict::reject(
            GateReason::Denylisted,
            None,
            None,
            settings.rejection_message.clone(),
        );
    }

    let official = codex::match_official_codex(envelope.user_agent(), envelope.originator());
    let (match_reason, is_official, bypass_signals) = match official {
        Some(codex::CodexIdentitySource::UserAgentPrefix) => {
            (GateReason::MatchedOfficialCodexUa, true, false)
        }
        Some(codex::CodexIdentitySource::UserAgentTrailer) => {
            (GateReason::MatchedOfficialCodexTrailer, true, false)
        }
        Some(codex::CodexIdentitySource::OriginatorHeader) => {
            (GateReason::MatchedOfficialCodexOriginator, true, false)
        }
        None => match match_allowlist(envelope, &settings.allowlist) {
            Some(rule) => (GateReason::MatchedAllowlist, false, rule.bypass_signal_gate),
            None => {
                return GateVerdict::reject(
                    GateReason::NotOfficialClient,
                    None,
                    None,
                    settings.rejection_message.clone(),
                );
            }
        },
    };

    let detected_version = codex::parse_codex_version(envelope.user_agent());
    let detected_str = detected_version.map(Semver::format_triple);

    if is_official {
        let Some(version) = detected_version else {
            if settings.openai.require_version
                || !settings.openai.min_version.is_empty()
                || !settings.openai.max_version.is_empty()
            {
                return GateVerdict::reject(
                    GateReason::VersionUndetectable,
                    None,
                    None,
                    settings.rejection_message.clone(),
                );
            }
            return verify_openai_signals(
                settings,
                envelope,
                bypass_signals,
                match_reason,
                detected_str,
            );
        };

        if !settings.openai.min_version.is_empty()
            && let Some(min_bound) = Semver::parse_strict(&settings.openai.min_version)
            && version < min_bound
        {
            let found = version.format_triple();
            let required = min_bound.format_triple();
            return GateVerdict::reject(
                GateReason::VersionTooLow,
                Some(found.clone()),
                Some(format!("min={required}")),
                format!(
                    "Your Codex client version ({found}) is below the minimum required version ({required}). Please update Codex."
                ),
            );
        }
        if !settings.openai.max_version.is_empty()
            && let Some(max_bound) = Semver::parse_strict(&settings.openai.max_version)
            && version > max_bound
        {
            let found = version.format_triple();
            let maximum = max_bound.format_triple();
            return GateVerdict::reject(
                GateReason::VersionTooHigh,
                Some(found.clone()),
                Some(format!("max={maximum}")),
                format!(
                    "Your Codex client version ({found}) exceeds the maximum allowed version ({maximum})."
                ),
            );
        }
    }

    verify_openai_signals(
        settings,
        envelope,
        bypass_signals,
        match_reason,
        detected_str,
    )
}

fn verify_openai_signals(
    settings: &GateSettings,
    envelope: &RequestEnvelope,
    bypass_signals: bool,
    match_reason: GateReason,
    detected_version: Option<String>,
) -> GateVerdict {
    if bypass_signals || envelope.is_query_operation() {
        return GateVerdict::allow(match_reason, detected_version);
    }
    let needs_body = settings
        .openai
        .signals
        .iter()
        .any(|rule| rule.required && rule.kind == SignalKind::JsonPath);
    let parsed_body = if needs_body {
        envelope.parsed_json_body()
    } else {
        None
    };
    if let Some(missing) =
        signals::find_missing_signal(envelope, parsed_body.as_ref(), &settings.openai.signals)
    {
        return GateVerdict::reject(
            GateReason::MissingEngineSignal,
            detected_version,
            Some(missing),
            settings.rejection_message.clone(),
        );
    }
    GateVerdict::allow(match_reason, detected_version)
}

fn evaluate_anthropic(settings: &GateSettings, envelope: &RequestEnvelope) -> GateVerdict {
    if !settings.anthropic.enabled {
        return GateVerdict::allow(GateReason::ProtocolBypassed, None);
    }
    if matches_denylist(envelope, &settings.denylist) {
        return GateVerdict::reject(
            GateReason::Denylisted,
            None,
            None,
            settings.rejection_message.clone(),
        );
    }
    if match_allowlist(envelope, &settings.allowlist).is_some() {
        return GateVerdict::allow(GateReason::MatchedAllowlist, None);
    }

    let parsed_body =
        if settings.anthropic.strict_headers_and_body && !envelope.is_query_operation() {
            envelope.parsed_json_body()
        } else {
            None
        };
    match claude::verify_claude_code(
        envelope,
        parsed_body.as_ref(),
        settings.anthropic.strict_headers_and_body,
        &settings.anthropic.min_version,
        &settings.anthropic.max_version,
    ) {
        Ok(version) => GateVerdict::allow(GateReason::MatchedOfficialClaudeCode, version),
        Err(claude::ClaudeRejection::NotOfficialUserAgent) => GateVerdict::reject(
            GateReason::NotOfficialClient,
            None,
            None,
            settings.rejection_message.clone(),
        ),
        Err(claude::ClaudeRejection::VersionTooLow { detected, min }) => GateVerdict::reject(
            GateReason::VersionTooLow,
            Some(detected.clone()),
            Some(format!("min={min}")),
            format!(
                "Your Claude Code version ({detected}) is below the minimum required version ({min}). Please update Claude Code."
            ),
        ),
        Err(claude::ClaudeRejection::VersionTooHigh { detected, max }) => GateVerdict::reject(
            GateReason::VersionTooHigh,
            Some(detected.clone()),
            Some(format!("max={max}")),
            format!(
                "Your Claude Code version ({detected}) exceeds the maximum allowed version ({max})."
            ),
        ),
        Err(claude::ClaudeRejection::MissingOfficialHeaders) => GateVerdict::reject(
            GateReason::MissingClaudeHeaders,
            None,
            None,
            settings.rejection_message.clone(),
        ),
        Err(claude::ClaudeRejection::InvalidUserIdMetadata) => GateVerdict::reject(
            GateReason::InvalidClaudeMetadata,
            None,
            None,
            settings.rejection_message.clone(),
        ),
        Err(claude::ClaudeRejection::MissingSystemSignature) => GateVerdict::reject(
            GateReason::MissingClaudeSystemSignature,
            None,
            None,
            settings.rejection_message.clone(),
        ),
    }
}

fn evaluate_genai(settings: &GateSettings, envelope: &RequestEnvelope) -> GateVerdict {
    if !settings.genai.enabled {
        return GateVerdict::allow(GateReason::ProtocolBypassed, None);
    }
    if matches_denylist(envelope, &settings.denylist) {
        return GateVerdict::reject(
            GateReason::Denylisted,
            None,
            None,
            settings.rejection_message.clone(),
        );
    }
    let ua_lower = envelope.user_agent().trim().to_ascii_lowercase();
    if !ua_lower.is_empty()
        && GENAI_OFFICIAL_UA_PREFIXES
            .iter()
            .any(|prefix| ua_lower.starts_with(prefix))
    {
        return GateVerdict::allow(GateReason::MatchedOfficialGenAi, None);
    }
    if match_allowlist(envelope, &settings.allowlist).is_some() {
        return GateVerdict::allow(GateReason::MatchedAllowlist, None);
    }
    GateVerdict::reject(
        GateReason::NotOfficialClient,
        None,
        None,
        settings.rejection_message.clone(),
    )
}

/// 放行白名单：双因子严格 AND（originator 精确匹配 且 所有 user_agent_terms 均命中）
fn match_allowlist<'a>(
    envelope: &RequestEnvelope,
    rules: &'a [AllowRule],
) -> Option<&'a AllowRule> {
    let originator = envelope.originator().trim().to_ascii_lowercase();
    let user_agent = envelope.user_agent().trim().to_ascii_lowercase();
    rules.iter().find(|rule| {
        let want_originator = rule.originator.trim().to_ascii_lowercase();
        if want_originator.is_empty() || originator != want_originator {
            return false;
        }
        if rule.user_agent_terms.is_empty() {
            return false;
        }
        rule.user_agent_terms.iter().all(|term| {
            let normalized = term.trim().to_ascii_lowercase();
            !normalized.is_empty() && user_agent.contains(&normalized)
        })
    })
}

/// 拦截黑名单：宽松 OR（originator 或任一 user_agent_terms 命中即拦截）
fn matches_denylist(envelope: &RequestEnvelope, rules: &[DenyRule]) -> bool {
    let originator = envelope.originator().trim().to_ascii_lowercase();
    let user_agent = envelope.user_agent().trim().to_ascii_lowercase();
    rules.iter().any(|rule| {
        let want_originator = rule.originator.trim().to_ascii_lowercase();
        if !want_originator.is_empty() && originator == want_originator {
            return true;
        }
        rule.user_agent_terms.iter().any(|term| {
            let normalized = term.trim().to_ascii_lowercase();
            !normalized.is_empty() && user_agent.contains(&normalized)
        })
    })
}
