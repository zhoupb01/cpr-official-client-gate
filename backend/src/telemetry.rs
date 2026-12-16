use std::collections::{BTreeMap, VecDeque};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Serialize;

use crate::{
    config::EnforcementMode,
    envelope::RequestEnvelope,
    rules::{GateReason, GateVerdict},
};

const MAX_RECENT_EVENTS: usize = 50;
const MAX_HEADER_PREVIEW_CHARS: usize = 160;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum GateAction {
    Rejected,
    Audited,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BlockedEvent {
    pub timestamp_ms: u64,
    pub action: GateAction,
    pub protocol: String,
    pub endpoint: String,
    pub transport: String,
    pub user_agent: String,
    pub originator: String,
    pub detected_version: Option<String>,
    pub reason: GateReason,
    pub detail: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TelemetrySnapshot {
    pub allowed_total: u64,
    pub rejected_total: u64,
    pub audited_total: u64,
    pub by_protocol: BTreeMap<String, u64>,
    pub by_reason: BTreeMap<String, u64>,
    pub recent_blocked: Vec<BlockedEvent>,
}

#[derive(Debug, Default)]
pub struct TelemetryStore {
    allowed_total: u64,
    rejected_total: u64,
    audited_total: u64,
    by_protocol: BTreeMap<String, u64>,
    by_reason: BTreeMap<String, u64>,
    recent_blocked: VecDeque<BlockedEvent>,
}

impl TelemetryStore {
    pub fn record(
        &mut self,
        mode: EnforcementMode,
        envelope: &RequestEnvelope,
        verdict: &GateVerdict,
    ) {
        if verdict.allowed {
            self.allowed_total = self.allowed_total.saturating_add(1);
            return;
        }
        let action = match mode {
            EnforcementMode::Enforce => {
                self.rejected_total = self.rejected_total.saturating_add(1);
                GateAction::Rejected
            }
            EnforcementMode::Audit => {
                self.audited_total = self.audited_total.saturating_add(1);
                GateAction::Audited
            }
        };

        let protocol_key = if envelope.protocol.trim().is_empty() {
            "unknown".to_owned()
        } else {
            envelope.protocol.trim().to_ascii_lowercase()
        };
        *self.by_protocol.entry(protocol_key.clone()).or_insert(0) += 1;

        let reason_key = reason_label(&verdict.reason).to_owned();
        *self.by_reason.entry(reason_key).or_insert(0) += 1;

        if self.recent_blocked.len() >= MAX_RECENT_EVENTS {
            self.recent_blocked.pop_back();
        }
        self.recent_blocked.push_front(BlockedEvent {
            timestamp_ms: unix_now_ms(),
            action,
            protocol: protocol_key,
            endpoint: truncate_preview(&envelope.endpoint, MAX_HEADER_PREVIEW_CHARS),
            transport: envelope.transport.clone(),
            user_agent: truncate_preview(envelope.user_agent(), MAX_HEADER_PREVIEW_CHARS),
            originator: truncate_preview(envelope.originator(), MAX_HEADER_PREVIEW_CHARS),
            detected_version: verdict.detected_version.clone(),
            reason: verdict.reason.clone(),
            detail: verdict.detail.clone(),
        });
    }

    #[must_use]
    pub fn snapshot(&self) -> TelemetrySnapshot {
        TelemetrySnapshot {
            allowed_total: self.allowed_total,
            rejected_total: self.rejected_total,
            audited_total: self.audited_total,
            by_protocol: self.by_protocol.clone(),
            by_reason: self.by_reason.clone(),
            recent_blocked: self.recent_blocked.iter().cloned().collect(),
        }
    }

    pub fn reset(&mut self) {
        self.allowed_total = 0;
        self.rejected_total = 0;
        self.audited_total = 0;
        self.by_protocol.clear();
        self.by_reason.clear();
        self.recent_blocked.clear();
    }
}

#[must_use]
pub fn reason_label(reason: &GateReason) -> &'static str {
    match reason {
        GateReason::ProtocolBypassed => "protocol_bypassed",
        GateReason::MatchedOfficialCodexUa => "matched_official_codex_ua",
        GateReason::MatchedOfficialCodexTrailer => "matched_official_codex_trailer",
        GateReason::MatchedOfficialCodexOriginator => "matched_official_codex_originator",
        GateReason::MatchedOfficialClaudeCode => "matched_official_claude_code",
        GateReason::MatchedOfficialGenAi => "matched_official_genai",
        GateReason::MatchedAllowlist => "matched_allowlist",
        GateReason::Denylisted => "denylisted",
        GateReason::ChatCompletionsBlocked => "chat_completions_blocked",
        GateReason::NotOfficialClient => "not_official_client",
        GateReason::VersionUndetectable => "version_undetectable",
        GateReason::VersionTooLow => "version_too_low",
        GateReason::VersionTooHigh => "version_too_high",
        GateReason::MissingEngineSignal => "missing_engine_signal",
        GateReason::MissingClaudeHeaders => "missing_claude_headers",
        GateReason::InvalidClaudeMetadata => "invalid_claude_metadata",
        GateReason::MissingClaudeSystemSignature => "missing_claude_system_signature",
    }
}

pub fn truncate_preview(raw: &str, max_chars: usize) -> String {
    let sanitized: String = raw
        .trim()
        .chars()
        .map(|ch| if ch.is_control() { ' ' } else { ch })
        .take(max_chars)
        .collect();
    sanitized
}

fn unix_now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|duration| u64::try_from(duration.as_millis()).ok())
        .unwrap_or(0)
}
