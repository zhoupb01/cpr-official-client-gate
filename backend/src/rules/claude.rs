use serde_json::Value;

use crate::{config::Semver, envelope::RequestEnvelope};

const CLAUDE_CLI_PREFIX: &str = "claude-cli/";
const BILLING_HEADER_MARKER: &str = "x-anthropic-billing-header";
const ENTRYPOINT_MARKER: &str = "cc_entrypoint=";

const SYSTEM_IDENTITY_MARKERS: &[&str] = &[
    "You are Claude Code, Anthropic's official CLI for Claude.",
    "You are a Claude agent, built on Anthropic's Claude Agent SDK.",
    "You are a file search specialist for Claude Code",
    "You are a helpful AI assistant tasked with summarizing conversations.",
    "You are an interactive CLI tool that helps users",
    "You are a security monitor for autonomous AI coding agents.",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClaudeRejection {
    NotOfficialUserAgent,
    VersionTooLow { detected: String, min: String },
    VersionTooHigh { detected: String, max: String },
    MissingOfficialHeaders,
    InvalidUserIdMetadata,
    MissingSystemSignature,
}

pub fn verify_claude_code(
    envelope: &RequestEnvelope,
    parsed_body: Option<&Value>,
    strict_headers_and_body: bool,
    min_version: &str,
    max_version: &str,
) -> Result<Option<String>, ClaudeRejection> {
    let version = parse_claude_cli_version(envelope.user_agent())
        .ok_or(ClaudeRejection::NotOfficialUserAgent)?;
    let detected = version.format_triple();

    if !min_version.is_empty()
        && let Some(min_bound) = Semver::parse_strict(min_version)
        && version < min_bound
    {
        return Err(ClaudeRejection::VersionTooLow {
            detected,
            min: min_bound.format_triple(),
        });
    }
    if !max_version.is_empty()
        && let Some(max_bound) = Semver::parse_strict(max_version)
        && version > max_bound
    {
        return Err(ClaudeRejection::VersionTooHigh {
            detected,
            max: max_bound.format_triple(),
        });
    }

    if !strict_headers_and_body
        || envelope.is_query_operation()
        || is_auxiliary_endpoint(&envelope.endpoint)
        || is_single_token_probe(parsed_body)
    {
        return Ok(Some(detected));
    }

    if !has_required_claude_headers(envelope) {
        return Err(ClaudeRejection::MissingOfficialHeaders);
    }

    let body = parsed_body.ok_or(ClaudeRejection::MissingSystemSignature)?;
    if !has_valid_user_id_metadata(body) {
        return Err(ClaudeRejection::InvalidUserIdMetadata);
    }
    if !has_official_system_signature(body) {
        return Err(ClaudeRejection::MissingSystemSignature);
    }

    Ok(Some(detected))
}

#[must_use]
pub fn parse_claude_cli_version(user_agent: &str) -> Option<Semver> {
    let trimmed = user_agent.trim();
    if trimmed.len() <= CLAUDE_CLI_PREFIX.len()
        || !trimmed[..CLAUDE_CLI_PREFIX.len()].eq_ignore_ascii_case(CLAUDE_CLI_PREFIX)
    {
        return None;
    }
    let after = &trimmed[CLAUDE_CLI_PREFIX.len()..];
    let token = after
        .split(|ch: char| ch.is_ascii_whitespace() || ch == '(')
        .next()?;
    Semver::parse_prefix(token)
}

fn is_auxiliary_endpoint(endpoint: &str) -> bool {
    let lower = endpoint.to_ascii_lowercase();
    !lower.contains("messages") || lower.contains("count_tokens")
}

fn is_single_token_probe(body: Option<&Value>) -> bool {
    body.and_then(|value| value.get("max_tokens"))
        .and_then(Value::as_u64)
        == Some(1)
}

fn has_required_claude_headers(envelope: &RequestEnvelope) -> bool {
    envelope.has_nonempty_header("anthropic-version")
        && envelope.has_nonempty_header("anthropic-beta")
        && envelope.has_nonempty_header("x-app")
}

fn has_valid_user_id_metadata(body: &Value) -> bool {
    let Some(user_id) = body
        .get("metadata")
        .and_then(|meta| meta.get("user_id"))
        .and_then(Value::as_str)
    else {
        return false;
    };
    let trimmed = user_id.trim();
    is_legacy_claude_user_id(trimmed) || is_json_claude_user_id(trimmed)
}

/// 传统格式：`user_<64位hex>_account_<可选UUID>_session_<UUID>`
fn is_legacy_claude_user_id(value: &str) -> bool {
    let Some(rest) = value.strip_prefix("user_") else {
        return false;
    };
    let Some((device_hex, after_account)) = rest.split_once("_account_") else {
        return false;
    };
    let Some((account_part, session_part)) = after_account.split_once("_session_") else {
        return false;
    };
    is_hex_len(device_hex, 64)
        && (account_part.is_empty() || is_uuid(account_part))
        && is_uuid(session_part)
}

/// 新版 JSON 串格式：`{"device_id":"<64位hex>","account_uuid":"...","session_id":"<UUID>"}`
fn is_json_claude_user_id(value: &str) -> bool {
    if !value.starts_with('{') {
        return false;
    }
    let Ok(Value::Object(map)) = serde_json::from_str::<Value>(value) else {
        return false;
    };
    let device_ok = map
        .get("device_id")
        .and_then(Value::as_str)
        .is_some_and(|hex| is_hex_len(hex, 64));
    let session_ok = map
        .get("session_id")
        .and_then(Value::as_str)
        .is_some_and(is_uuid);
    let account_ok = match map.get("account_uuid") {
        None | Some(Value::Null) => true,
        Some(Value::String(id)) => id.is_empty() || is_uuid(id),
        _ => false,
    };
    device_ok && session_ok && account_ok
}

fn has_official_system_signature(body: &Value) -> bool {
    let Some(system) = body.get("system") else {
        return false;
    };
    match system {
        Value::String(text) => matches_system_text(text),
        Value::Array(blocks) => blocks.iter().any(|block| {
            block
                .get("text")
                .and_then(Value::as_str)
                .is_some_and(matches_system_text)
        }),
        _ => false,
    }
}

fn matches_system_text(text: &str) -> bool {
    let trimmed = text.trim();
    if trimmed.contains(BILLING_HEADER_MARKER) && trimmed.contains(ENTRYPOINT_MARKER) {
        return true;
    }
    SYSTEM_IDENTITY_MARKERS
        .iter()
        .any(|marker| trimmed.starts_with(marker) || trimmed.contains(marker))
}

fn is_hex_len(value: &str, expected_len: usize) -> bool {
    value.len() == expected_len && value.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn is_uuid(value: &str) -> bool {
    let bytes = value.as_bytes();
    if bytes.len() != 36 {
        return false;
    }
    for (index, &byte) in bytes.iter().enumerate() {
        if matches!(index, 8 | 13 | 18 | 23) {
            if byte != b'-' {
                return false;
            }
        } else if !byte.is_ascii_hexdigit() {
            return false;
        }
    }
    true
}
