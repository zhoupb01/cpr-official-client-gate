use cpr_official_client_gate::{
    config::{
        AllowRule, DenyRule, EnforcementMode, GateSettings, SignalKind, SignalRule,
        default_codex_signals,
    },
    envelope::RequestEnvelope,
    manifest, plugin,
    response::build_rejection_response,
    rules::{GateReason, evaluate_request},
    telemetry::{GateAction, TelemetryStore},
};
use serde_json::{Value, json};

fn envelope(
    protocol: &str,
    endpoint: &str,
    operation: &str,
    headers: &[(&str, &str)],
    body: Option<Value>,
) -> RequestEnvelope {
    RequestEnvelope {
        request_id: "req_test".to_owned(),
        protocol: protocol.to_owned(),
        endpoint: endpoint.to_owned(),
        operation: operation.to_owned(),
        transport: "http_json".to_owned(),
        headers: headers
            .iter()
            .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
            .collect(),
        body: body
            .map(|value| serde_json::to_vec(&value).unwrap())
            .unwrap_or_default(),
    }
}

fn valid_claude_user_id_legacy() -> String {
    format!(
        "user_{}_account_11111111-2222-3333-4444-555555555555_session_aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee",
        "a".repeat(64)
    )
}

fn valid_claude_user_id_json() -> String {
    json!({
        "device_id": "b".repeat(64),
        "account_uuid": "11111111-2222-3333-4444-555555555555",
        "session_id": "aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee"
    })
    .to_string()
}

#[test]
fn manifest_and_plugin_build_cleanly() {
    let manifest = manifest().expect("manifest should normalize");
    assert_eq!(manifest.plugin_id().unwrap(), "zhoupb.official-client-gate");
    let built = plugin(manifest, GateSettings::default());
    assert!(built.is_ok());
}

#[test]
fn codex_official_clients_are_allowed() {
    let settings = GateSettings::default();
    let cases = [
        (
            "codex_cli_rs/0.114.0 (Mac OS 15.3.0; arm64) ghostty",
            "codex_cli_rs",
            GateReason::MatchedOfficialCodexUa,
        ),
        (
            "codex-tui/0.118.0-alpha.4 (Ubuntu 24.04; x86_64)",
            "codex-tui",
            GateReason::MatchedOfficialCodexUa,
        ),
        (
            "codex_vscode/0.115.0 (Darwin; arm64)",
            "codex_vscode",
            GateReason::MatchedOfficialCodexUa,
        ),
        (
            "Codex Desktop/1.4.2 (macOS; arm64)",
            "codex_chatgpt_desktop",
            GateReason::MatchedOfficialCodexUa,
        ),
        (
            "custom_override/0.142.0 (Mac OS 15.0; arm64) (codex-tui; 0.142.0)",
            "custom_override",
            GateReason::MatchedOfficialCodexTrailer,
        ),
        (
            "internal-wrapper/0.120.0",
            "codex_exec",
            GateReason::MatchedOfficialCodexOriginator,
        ),
    ];

    for (ua, originator, expected_reason) in cases {
        let req = envelope(
            "openai",
            "/v1/responses",
            "generate",
            &[
                ("User-Agent", ua),
                ("originator", originator),
                ("x-codex-window-id", "win_123"),
            ],
            Some(json!({"model": "gpt-5", "input": "hi"})),
        );
        let verdict = evaluate_request(&settings, &req);
        assert!(
            verdict.allowed,
            "expected allow for ua={ua}, got {verdict:?}"
        );
        assert_eq!(verdict.reason, expected_reason);
    }
}

#[test]
fn codex_spoofed_and_non_official_clients_are_rejected() {
    let settings = GateSettings::default();
    let bad_uas = [
        "",
        "curl/8.7.1",
        "python-httpx/0.27.2",
        "OpenAI/JS 4.82.0",
        "Mozilla/5.0 codex_cli_rs/0.114.0",
        "codex/0.114.0",
        "codex_fake/0.114.0",
        "evil-codex_cli_rs/0.114.0",
    ];

    for ua in bad_uas {
        let req = envelope(
            "openai",
            "/v1/responses",
            "generate",
            &[("User-Agent", ua), ("x-codex-window-id", "win_123")],
            None,
        );
        let verdict = evaluate_request(&settings, &req);
        assert!(!verdict.allowed, "expected reject for ua={ua}");
        assert_eq!(verdict.reason, GateReason::NotOfficialClient);
        assert_eq!(
            verdict.client_message.as_deref(),
            Some("Only official clients are allowed.")
        );
    }
}

#[test]
fn codex_signal_gate_rejects_missing_signal_on_generate_but_allows_query() {
    let settings = GateSettings::default();
    let missing_signal = envelope(
        "openai",
        "/v1/responses",
        "generate",
        &[("User-Agent", "codex_cli_rs/0.114.0 (Mac OS; arm64)")],
        Some(json!({"model": "gpt-5"})),
    );
    let verdict = evaluate_request(&settings, &missing_signal);
    assert!(!verdict.allowed);
    assert_eq!(verdict.reason, GateReason::MissingEngineSignal);

    let model_query = envelope(
        "openai",
        "/v1/models",
        "query",
        &[("User-Agent", "codex_cli_rs/0.114.0 (Mac OS; arm64)")],
        None,
    );
    let query_verdict = evaluate_request(&settings, &model_query);
    assert!(query_verdict.allowed);
    assert_eq!(query_verdict.reason, GateReason::MatchedOfficialCodexUa);
}

#[test]
fn codex_version_bounds_and_json_path_signal() {
    let mut settings = GateSettings::default();
    settings.openai.min_version = "0.100.0".to_owned();
    settings.openai.max_version = "0.150.0".to_owned();
    settings.openai.signals = vec![
        SignalRule {
            kind: SignalKind::HeaderPrefix,
            patterns: vec!["x-codex-".to_owned()],
            required: true,
        },
        SignalRule {
            kind: SignalKind::JsonPath,
            patterns: vec!["client_metadata.x-codex-window-id".to_owned()],
            required: true,
        },
    ];

    let too_low = envelope(
        "openai",
        "/v1/responses",
        "generate",
        &[
            ("User-Agent", "codex_cli_rs/0.99.9 (Linux; x86_64)"),
            ("x-codex-window-id", "w1"),
        ],
        Some(json!({"client_metadata": {"x-codex-window-id": "w1"}})),
    );
    let v_low = evaluate_request(&settings, &too_low);
    assert!(!v_low.allowed);
    assert_eq!(v_low.reason, GateReason::VersionTooLow);
    assert!(v_low.client_message.unwrap().contains("0.99.9"));

    let too_high = envelope(
        "openai",
        "/v1/responses",
        "generate",
        &[
            ("User-Agent", "codex_cli_rs/0.151.0 (Linux; x86_64)"),
            ("x-codex-window-id", "w1"),
        ],
        Some(json!({"client_metadata": {"x-codex-window-id": "w1"}})),
    );
    assert_eq!(
        evaluate_request(&settings, &too_high).reason,
        GateReason::VersionTooHigh
    );

    let missing_body_signal = envelope(
        "openai",
        "/v1/responses",
        "generate",
        &[
            ("User-Agent", "codex_cli_rs/0.120.0 (Linux; x86_64)"),
            ("x-codex-window-id", "w1"),
        ],
        Some(json!({"model": "gpt-5"})),
    );
    assert_eq!(
        evaluate_request(&settings, &missing_body_signal).reason,
        GateReason::MissingEngineSignal
    );

    let ok = envelope(
        "openai",
        "/v1/responses",
        "generate",
        &[
            ("User-Agent", "codex_cli_rs/0.120.0-beta.1 (Linux; x86_64)"),
            ("x-codex-window-id", "w1"),
        ],
        Some(json!({"client_metadata": {"x-codex-window-id": "w1"}})),
    );
    let v_ok = evaluate_request(&settings, &ok);
    assert!(v_ok.allowed);
    assert_eq!(v_ok.detected_version.as_deref(), Some("0.120.0"));
}

#[test]
fn chat_completions_is_blocked_by_default() {
    let mut settings = GateSettings::default();
    let req = envelope(
        "chat_completions",
        "/v1/chat/completions",
        "generate",
        &[
            ("User-Agent", "codex_cli_rs/0.120.0"),
            ("x-codex-window-id", "w1"),
        ],
        Some(json!({"model": "gpt-5", "messages": []})),
    );
    let blocked = evaluate_request(&settings, &req);
    assert!(!blocked.allowed);
    assert_eq!(blocked.reason, GateReason::ChatCompletionsBlocked);

    settings.openai.reject_chat_completions = false;
    assert!(evaluate_request(&settings, &req).allowed);
}

#[test]
fn anthropic_claude_code_verification() {
    let settings = GateSettings::default();

    let ok_legacy = envelope(
        "anthropic",
        "/v1/messages",
        "generate",
        &[
            ("User-Agent", "claude-cli/2.1.40 (external, cli)"),
            ("anthropic-version", "2023-06-01"),
            ("anthropic-beta", "claude-code-20250219"),
            ("x-app", "cli"),
        ],
        Some(json!({
            "model": "claude-sonnet-4-5",
            "max_tokens": 1024,
            "metadata": { "user_id": valid_claude_user_id_legacy() },
            "system": [{
                "type": "text",
                "text": "You are Claude Code, Anthropic's official CLI for Claude."
            }]
        })),
    );
    let v_legacy = evaluate_request(&settings, &ok_legacy);
    assert!(v_legacy.allowed);
    assert_eq!(v_legacy.reason, GateReason::MatchedOfficialClaudeCode);
    assert_eq!(v_legacy.detected_version.as_deref(), Some("2.1.40"));

    let ok_json_billing = envelope(
        "anthropic",
        "/v1/messages",
        "generate",
        &[
            ("User-Agent", "claude-cli/2.2.0 (external, vscode)"),
            ("anthropic-version", "2023-06-01"),
            ("anthropic-beta", "prompt-caching-2024-07-31"),
            ("x-app", "vscode"),
        ],
        Some(json!({
            "model": "claude-sonnet-4-5",
            "max_tokens": 2048,
            "metadata": { "user_id": valid_claude_user_id_json() },
            "system": [{
                "type": "text",
                "text": "x-anthropic-billing-header: cc_version=2.2.0; cc_entrypoint=claude-vscode"
            }]
        })),
    );
    assert!(evaluate_request(&settings, &ok_json_billing).allowed);

    let probe = envelope(
        "anthropic",
        "/v1/messages",
        "generate",
        &[("User-Agent", "claude-cli/2.1.40")],
        Some(json!({"model": "claude-haiku-4-5", "max_tokens": 1})),
    );
    assert!(evaluate_request(&settings, &probe).allowed);

    let count_tokens = envelope(
        "anthropic",
        "/v1/messages/count_tokens",
        "count_tokens",
        &[("User-Agent", "claude-cli/2.1.40")],
        Some(json!({"model": "claude-sonnet-4-5", "messages": []})),
    );
    assert!(evaluate_request(&settings, &count_tokens).allowed);

    let missing_headers = envelope(
        "anthropic",
        "/v1/messages",
        "generate",
        &[("User-Agent", "claude-cli/2.1.40")],
        Some(json!({"model": "claude-sonnet-4-5", "max_tokens": 512})),
    );
    assert_eq!(
        evaluate_request(&settings, &missing_headers).reason,
        GateReason::MissingClaudeHeaders
    );

    let bad_user_id = envelope(
        "anthropic",
        "/v1/messages",
        "generate",
        &[
            ("User-Agent", "claude-cli/2.1.40"),
            ("anthropic-version", "2023-06-01"),
            ("anthropic-beta", "claude-code-20250219"),
            ("x-app", "cli"),
        ],
        Some(json!({
            "model": "claude-sonnet-4-5",
            "max_tokens": 512,
            "metadata": { "user_id": "fake-user" },
            "system": "You are Claude Code, Anthropic's official CLI for Claude."
        })),
    );
    assert_eq!(
        evaluate_request(&settings, &bad_user_id).reason,
        GateReason::InvalidClaudeMetadata
    );

    let bad_system = envelope(
        "anthropic",
        "/v1/messages",
        "generate",
        &[
            ("User-Agent", "claude-cli/2.1.40"),
            ("anthropic-version", "2023-06-01"),
            ("anthropic-beta", "claude-code-20250219"),
            ("x-app", "cli"),
        ],
        Some(json!({
            "model": "claude-sonnet-4-5",
            "max_tokens": 512,
            "metadata": { "user_id": valid_claude_user_id_legacy() },
            "system": "You are a generic assistant."
        })),
    );
    assert_eq!(
        evaluate_request(&settings, &bad_system).reason,
        GateReason::MissingClaudeSystemSignature
    );
}

#[test]
fn genai_official_and_non_official_clients() {
    let settings = GateSettings::default();
    let gemini = envelope(
        "genai",
        "/v1beta/models/gemini-2.5-pro:generateContent",
        "generate",
        &[("User-Agent", "GeminiCLI/0.8.0 (darwin; arm64)")],
        None,
    );
    assert_eq!(
        evaluate_request(&settings, &gemini).reason,
        GateReason::MatchedOfficialGenAi
    );

    let agy = envelope(
        "genai",
        "/v1beta/models/gemini-2.5-pro:generateContent",
        "generate",
        &[("User-Agent", "antigravity/1.15.0")],
        None,
    );
    assert!(evaluate_request(&settings, &agy).allowed);

    let sdk = envelope(
        "genai",
        "/v1beta/models/gemini-2.5-pro:generateContent",
        "generate",
        &[("User-Agent", "google-genai-sdk/1.5.0")],
        None,
    );
    assert!(!evaluate_request(&settings, &sdk).allowed);
}

#[test]
fn denylist_overrides_official_and_allowlist_requires_both_factors() {
    let mut settings = GateSettings::default();
    settings.denylist.push(DenyRule {
        originator: String::new(),
        user_agent_terms: vec!["blocked-bot".to_owned()],
    });
    settings.allowlist.push(AllowRule {
        originator: "team_ide".to_owned(),
        user_agent_terms: vec!["TeamIDE/".to_owned(), "internal".to_owned()],
        bypass_signal_gate: false,
    });
    settings.allowlist.push(AllowRule {
        originator: "trusted_ci".to_owned(),
        user_agent_terms: vec!["TrustedCI/".to_owned()],
        bypass_signal_gate: true,
    });

    let denied_official = envelope(
        "openai",
        "/v1/responses",
        "generate",
        &[
            ("User-Agent", "codex_cli_rs/0.120.0 blocked-bot"),
            ("x-codex-window-id", "w1"),
        ],
        None,
    );
    assert_eq!(
        evaluate_request(&settings, &denied_official).reason,
        GateReason::Denylisted
    );

    // 仅匹配 originator 而不满足全部 UA 特征 -> 拒绝
    let partial_allow = envelope(
        "openai",
        "/v1/responses",
        "generate",
        &[
            ("originator", "team_ide"),
            ("User-Agent", "TeamIDE/1.0"),
            ("x-codex-window-id", "w1"),
        ],
        None,
    );
    assert!(!evaluate_request(&settings, &partial_allow).allowed);

    // 满足双因子但未勾选 bypass_signal_gate 且缺信号 -> 拒绝
    let allow_missing_signal = envelope(
        "openai",
        "/v1/responses",
        "generate",
        &[
            ("originator", "team_ide"),
            ("User-Agent", "TeamIDE/1.0 (internal)"),
        ],
        None,
    );
    assert_eq!(
        evaluate_request(&settings, &allow_missing_signal).reason,
        GateReason::MissingEngineSignal
    );

    // 满足双因子且携带信号 -> 放行
    let allow_with_signal = envelope(
        "openai",
        "/v1/responses",
        "generate",
        &[
            ("originator", "team_ide"),
            ("User-Agent", "TeamIDE/1.0 (internal)"),
            ("x-codex-window-id", "w1"),
        ],
        None,
    );
    assert_eq!(
        evaluate_request(&settings, &allow_with_signal).reason,
        GateReason::MatchedAllowlist
    );

    // bypass_signal_gate = true 时无需信号即可放行
    let allow_bypass = envelope(
        "openai",
        "/v1/responses",
        "generate",
        &[
            ("originator", "trusted_ci"),
            ("User-Agent", "TrustedCI/2.0"),
        ],
        None,
    );
    assert!(evaluate_request(&settings, &allow_bypass).allowed);
}

#[test]
fn settings_validation_rejects_invalid_rules_and_bounds() {
    let mut bad_bounds = GateSettings::default();
    bad_bounds.openai.min_version = "0.200.0".to_owned();
    bad_bounds.openai.max_version = "0.100.0".to_owned();
    assert!(bad_bounds.validate_and_normalize().is_err());

    let mut bad_allow = GateSettings::default();
    bad_allow.allowlist.push(AllowRule {
        originator: "only_originator".to_owned(),
        user_agent_terms: vec!["   ".to_owned()],
        bypass_signal_gate: false,
    });
    assert!(bad_allow.validate_and_normalize().is_err());

    let mut bad_deny = GateSettings::default();
    bad_deny.denylist.push(DenyRule {
        originator: "  ".to_owned(),
        user_agent_terms: vec![],
    });
    assert!(bad_deny.validate_and_normalize().is_err());

    let mut ok = GateSettings::default();
    ok.openai.signals = default_codex_signals();
    ok.openai.min_version = " v0.100.0 ".to_owned();
    let normalized = ok.validate_and_normalize().expect("should normalize");
    assert_eq!(normalized.openai.min_version, "0.100.0");
}

#[test]
fn rejection_response_and_telemetry_work_across_protocols() {
    let resp = build_rejection_response("anthropic", "Only official clients are allowed.");
    assert_eq!(resp.status, 403);
    assert_eq!(resp.protocol, "anthropic");

    let mut store = TelemetryStore::default();
    let settings = GateSettings::default();
    let req = envelope(
        "openai",
        "/v1/responses",
        "generate",
        &[("User-Agent", "curl/8.7.1\n\tinjected")],
        None,
    );
    let verdict = evaluate_request(&settings, &req);
    store.record(EnforcementMode::Enforce, &req, &verdict);
    store.record(EnforcementMode::Audit, &req, &verdict);

    let snap = store.snapshot();
    assert_eq!(snap.rejected_total, 1);
    assert_eq!(snap.audited_total, 1);
    assert_eq!(snap.recent_blocked.len(), 2);
    assert_eq!(snap.recent_blocked[0].action, GateAction::Audited);
    assert_eq!(snap.recent_blocked[1].action, GateAction::Rejected);
    assert!(!snap.recent_blocked[0].user_agent.contains('\n'));

    store.reset();
    assert_eq!(store.snapshot().rejected_total, 0);
    assert!(store.snapshot().recent_blocked.is_empty());
}
