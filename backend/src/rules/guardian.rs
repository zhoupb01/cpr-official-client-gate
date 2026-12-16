use serde_json::Value;

use crate::envelope::RequestEnvelope;

pub const AUTO_REVIEW_MODEL: &str = "codex-auto-review";
pub const DEFAULT_AUTO_REVIEW_MESSAGE: &str = "Auto-review (Guardian / codex-auto-review) is disabled on this gateway. Please disable auto-review or approve actions manually.";

/// 识别 Codex Guardian 自动审批与 `codex-auto-review` 调用（覆盖 HTTP 头与 WebSocket 帧正文）
#[must_use]
pub fn detect_auto_review(
    envelope: &RequestEnvelope,
    parsed_body: Option<&Value>,
) -> Option<&'static str> {
    if envelope.has_nonempty_header("x-codex-guardian") {
        return Some("header:x-codex-guardian");
    }
    if envelope
        .header("x-openai-subagent")
        .trim()
        .eq_ignore_ascii_case("guardian")
    {
        return Some("header:x-openai-subagent=guardian");
    }
    if turn_metadata_is_guardian(envelope.header("x-codex-turn-metadata")) {
        return Some("header:x-codex-turn-metadata");
    }

    let body = parsed_body?.as_object()?;
    if body
        .get("model")
        .and_then(Value::as_str)
        .is_some_and(|model| model.trim().eq_ignore_ascii_case(AUTO_REVIEW_MODEL))
    {
        return Some("body:model=codex-auto-review");
    }

    let metadata = body.get("client_metadata").and_then(Value::as_object)?;
    if metadata
        .get("x-openai-subagent")
        .and_then(Value::as_str)
        .is_some_and(|subagent| subagent.trim().eq_ignore_ascii_case("guardian"))
    {
        return Some("body:client_metadata.x-openai-subagent=guardian");
    }
    if metadata
        .get("x-codex-turn-metadata")
        .and_then(Value::as_str)
        .is_some_and(turn_metadata_is_guardian)
    {
        return Some("body:client_metadata.x-codex-turn-metadata");
    }

    None
}

fn turn_metadata_is_guardian(raw: &str) -> bool {
    let trimmed = raw.trim();
    if !trimmed.starts_with('{') {
        return false;
    }
    let Ok(Value::Object(map)) = serde_json::from_str::<Value>(trimmed) else {
        return false;
    };
    let is_guardian_role = |value: &str| {
        matches!(
            value.trim(),
            "guardian_review" | "guardian_classifier" | "guardian_housekeeper"
        )
    };
    map.get("thread_source")
        .and_then(Value::as_str)
        .is_some_and(is_guardian_role)
        || map
            .get("turn_trigger")
            .and_then(Value::as_str)
            .is_some_and(is_guardian_role)
}
