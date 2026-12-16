use serde_json::Value;

use crate::{
    config::{SignalKind, SignalRule},
    envelope::RequestEnvelope,
};

/// 校验所有 `required = true` 的信号：规则之间 AND，单条规则内多个 pattern 之间 OR。
/// 返回第一条未命中的信号描述；全部通过返回 `None`。
#[must_use]
pub fn find_missing_signal(
    envelope: &RequestEnvelope,
    parsed_body: Option<&Value>,
    signals: &[SignalRule],
) -> Option<String> {
    for rule in signals {
        if !rule.required {
            continue;
        }
        if !signal_matches(envelope, parsed_body, rule) {
            return Some(format_signal_label(rule));
        }
    }
    None
}

fn signal_matches(
    envelope: &RequestEnvelope,
    parsed_body: Option<&Value>,
    rule: &SignalRule,
) -> bool {
    match rule.kind {
        SignalKind::HeaderPrefix => rule.patterns.iter().any(|pattern| {
            let normalized = pattern.trim().to_ascii_lowercase();
            !normalized.is_empty() && envelope.has_header_prefix(&normalized)
        }),
        SignalKind::HeaderPresent => rule.patterns.iter().any(|pattern| {
            let normalized = pattern.trim();
            !normalized.is_empty() && envelope.has_nonempty_header(normalized)
        }),
        SignalKind::JsonPath => {
            let Some(body) = parsed_body else {
                return false;
            };
            rule.patterns
                .iter()
                .any(|path| json_path_present(body, path.trim()))
        }
    }
}

fn json_path_present(root: &Value, path: &str) -> bool {
    if path.is_empty() {
        return false;
    }
    let mut cursor = root;
    for segment in path.split('.') {
        if segment.is_empty() {
            return false;
        }
        let Some(next) = cursor.as_object().and_then(|map| map.get(segment)) else {
            return false;
        };
        cursor = next;
    }
    match cursor {
        Value::Null => false,
        Value::String(text) => !text.trim().is_empty(),
        _ => true,
    }
}

fn format_signal_label(rule: &SignalRule) -> String {
    let kind = match rule.kind {
        SignalKind::HeaderPrefix => "header_prefix",
        SignalKind::HeaderPresent => "header_present",
        SignalKind::JsonPath => "json_path",
    };
    format!("{kind}:{}", rule.patterns.join("|"))
}
