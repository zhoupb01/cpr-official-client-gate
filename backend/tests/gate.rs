use cpr_official_client_gate::{
    config::{
        AllowRule, DenyRule, EnforcementMode, GateSettings, SignalKind, SignalRule,
        default_codex_signals,
    },
    envelope::RequestEnvelope,
    manifest, plugin,
    response::{build_rejection_response, rejection_documents},
    rules::{GateReason, evaluate_request},
    telemetry::{GateAction, TelemetryStore},
};
use gateway_plugin_sdk::call::middleware::{MiddlewareBodyFraming, MiddlewareTransport};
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

#[test]
fn manifest_and_plugin_build_cleanly() {
    let manifest = manifest().expect("manifest should normalize");
    assert_eq!(manifest.plugin_id().unwrap(), "zhoupb.official-client-gate");
    assert!(plugin(manifest, GateSettings::default()).is_ok());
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
            Some("Only official Codex clients are allowed.")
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
    let settings = GateSettings {
        min_version: "0.100.0".to_owned(),
        max_version: "0.150.0".to_owned(),
        signals: vec![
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
        ],
        ..Default::default()
    };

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
fn chat_completions_is_blocked_by_default_and_other_protocols_pass_through() {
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

    settings.reject_chat_completions = false;
    assert!(evaluate_request(&settings, &req).allowed);

    let other_protocol = envelope(
        "anthropic",
        "/v1/messages",
        "generate",
        &[("User-Agent", "curl/8.7.1")],
        None,
    );
    assert_eq!(
        evaluate_request(&settings, &other_protocol).reason,
        GateReason::ProtocolBypassed
    );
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
    let bad_bounds = GateSettings {
        min_version: "0.200.0".to_owned(),
        max_version: "0.100.0".to_owned(),
        ..Default::default()
    };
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

    let ok = GateSettings {
        signals: default_codex_signals(),
        min_version: " v0.100.0 ".to_owned(),
        ..Default::default()
    };
    let normalized = ok.validate_and_normalize().expect("should normalize");
    assert_eq!(normalized.min_version, "0.100.0");
}

#[test]
fn rejection_response_and_telemetry_work() {
    let resp = build_rejection_response(
        "openai",
        MiddlewareTransport::HttpJson,
        "req_test",
        "official_client_required",
        "Only official Codex clients are allowed.",
    );
    assert_eq!(resp.status, 403);
    assert_eq!(resp.protocol, "openai");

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

#[test]
fn http_rejection_is_one_raw_openai_error() {
    for transport in [
        MiddlewareTransport::HttpJson,
        MiddlewareTransport::HttpSse,
        MiddlewareTransport::Internal,
    ] {
        let (framing, documents) =
            rejection_documents(transport, "req_test", "auto_review_disabled", "blocked");
        assert_eq!(framing, MiddlewareBodyFraming::RawBytes);
        assert_eq!(
            documents,
            [json!({"error": {
                "message": "blocked",
                "type": "invalid_request_error",
                "code": "auto_review_disabled",
            }})]
        );
    }
}

#[test]
fn websocket_rejection_creates_then_fails_the_same_response() {
    let (framing, documents) = rejection_documents(
        MiddlewareTransport::WebSocket,
        "req_test",
        "auto_review_disabled",
        "blocked",
    );
    assert_eq!(framing, MiddlewareBodyFraming::JsonDocument);
    let [created, failed] = documents.as_slice() else {
        panic!("expected two events, got {documents:?}");
    };
    assert_eq!(created["type"], "response.created");
    assert_eq!(failed["type"], "response.failed");
    assert_eq!(created["response"]["id"], "resp_req_test");
    assert_eq!(failed["response"]["id"], created["response"]["id"]);
    assert_eq!(failed["response"]["status"], "failed");
    assert_eq!(failed["response"]["error"]["code"], "auto_review_disabled");
    assert_eq!(failed["response"]["error"]["message"], "blocked");
}

#[test]
fn auto_review_and_guardian_requests_are_blocked_by_default_and_configurable() {
    let mut settings = GateSettings::default();

    // 1. HTTP header x-openai-subagent: guardian (even with normal model gpt-6.3-astra)
    let subagent_hdr = envelope(
        "openai",
        "/v1/responses",
        "generate",
        &[
            ("User-Agent", "codex_cli_rs/0.120.0 (Mac OS; arm64)"),
            ("x-codex-window-id", "w1"),
            ("x-openai-subagent", "guardian"),
        ],
        Some(json!({"model": "gpt-6.3-astra", "input": []})),
    );
    let v1 = evaluate_request(&settings, &subagent_hdr);
    assert!(!v1.allowed);
    assert_eq!(v1.reason, GateReason::AutoReviewBlocked);
    assert_eq!(
        v1.detail.as_deref(),
        Some("header:x-openai-subagent=guardian")
    );

    // 2. HTTP header x-codex-guardian
    let guardian_hdr = envelope(
        "openai",
        "/v1/responses",
        "generate",
        &[
            ("User-Agent", "codex_cli_rs/0.120.0 (Mac OS; arm64)"),
            ("x-codex-window-id", "w1"),
            ("x-codex-guardian", "reviewer"),
        ],
        Some(json!({"model": "gpt-6.3-astra"})),
    );
    assert_eq!(
        evaluate_request(&settings, &guardian_hdr).reason,
        GateReason::AutoReviewBlocked
    );

    // 3. HTTP header x-codex-turn-metadata with thread_source=guardian_review
    let turn_meta_hdr = envelope(
        "openai",
        "/v1/responses",
        "generate",
        &[
            ("User-Agent", "codex_cli_rs/0.120.0 (Mac OS; arm64)"),
            (
                "x-codex-turn-metadata",
                r#"{"thread_source":"guardian_review","workspaces":{}}"#,
            ),
        ],
        Some(json!({"model": "gpt-6.3-astra"})),
    );
    assert_eq!(
        evaluate_request(&settings, &turn_meta_hdr).reason,
        GateReason::AutoReviewBlocked
    );

    // 4. Explicit body model: codex-auto-review
    let explicit_model = envelope(
        "openai",
        "/v1/responses",
        "generate",
        &[
            ("User-Agent", "codex_cli_rs/0.120.0 (Mac OS; arm64)"),
            ("x-codex-window-id", "w1"),
        ],
        Some(json!({"model": "codex-auto-review", "input": []})),
    );
    let v4 = evaluate_request(&settings, &explicit_model);
    assert_eq!(v4.reason, GateReason::AutoReviewBlocked);
    assert_eq!(v4.detail.as_deref(), Some("body:model=codex-auto-review"));

    // 5. WebSocket frame client_metadata carrying guardian subagent / turn metadata
    let ws_frame = envelope(
        "openai",
        "/v1/responses",
        "generate",
        &[
            ("User-Agent", "codex_cli_rs/0.120.0 (Mac OS; arm64)"),
            ("x-codex-window-id", "w1"),
        ],
        Some(json!({
            "model": "gpt-6.3-astra",
            "client_metadata": {
                "x-openai-subagent": "guardian",
                "x-codex-turn-metadata": "{\"turn_trigger\":\"guardian_housekeeper\"}"
            }
        })),
    );
    let v5 = evaluate_request(&settings, &ws_frame);
    assert_eq!(v5.reason, GateReason::AutoReviewBlocked);
    assert_eq!(
        v5.detail.as_deref(),
        Some("body:client_metadata.x-openai-subagent=guardian")
    );

    // 6. Normal Codex turn and normal review subagent are NOT falsely blocked
    let normal_turn = envelope(
        "openai",
        "/v1/responses",
        "generate",
        &[
            ("User-Agent", "codex_cli_rs/0.120.0 (Mac OS; arm64)"),
            ("x-codex-window-id", "w1"),
            ("x-openai-subagent", "review"),
            (
                "x-codex-turn-metadata",
                r#"{"thread_source":"user","workspaces":{}}"#,
            ),
        ],
        Some(json!({"model": "gpt-6.3-astra", "input": []})),
    );
    assert!(evaluate_request(&settings, &normal_turn).allowed);

    // 7. Disabling reject_auto_review allows guardian requests through
    settings.reject_auto_review = false;
    assert!(evaluate_request(&settings, &subagent_hdr).allowed);
    assert!(evaluate_request(&settings, &explicit_model).allowed);
    assert!(evaluate_request(&settings, &ws_frame).allowed);
}
