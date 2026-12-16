use std::collections::BTreeMap;
use std::sync::Mutex;

use gateway_plugin_sdk::{
    PluginFault,
    call::host::LogLevel,
    client::{HostClient, MiddlewareResponse, RequestCall},
};
use serde_json::{Value, json};

use crate::{
    config::{DEFAULT_REJECTION_MESSAGE, EnforcementMode, GateSettings},
    envelope::RequestEnvelope,
    host_calls::{emit_log, load_persisted_settings, save_persisted_settings},
    response::build_rejection_response,
    rules::{GateReason, GateVerdict, evaluate_request},
    telemetry::{TelemetrySnapshot, TelemetryStore, reason_label, truncate_preview},
};

struct InnerState {
    settings: GateSettings,
    settings_loaded: bool,
    settings_version: Option<u64>,
    telemetry: TelemetryStore,
}

pub struct GateState {
    inner: Mutex<InnerState>,
    io_gate: tokio::sync::Mutex<()>,
}

impl GateState {
    #[must_use]
    pub fn new(settings: GateSettings) -> Self {
        Self {
            inner: Mutex::new(InnerState {
                settings,
                settings_loaded: false,
                settings_version: None,
                telemetry: TelemetryStore::default(),
            }),
            io_gate: tokio::sync::Mutex::new(()),
        }
    }

    pub async fn handle_middleware(
        &self,
        call: RequestCall,
    ) -> Result<MiddlewareResponse, PluginFault> {
        self.ensure_settings_loaded(&call.host).await;

        let envelope = RequestEnvelope::from_request_call(&call);
        let (mode, verdict) = {
            let mut inner = self
                .inner
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            let verdict = evaluate_request(&inner.settings, &envelope);
            let mode = inner.settings.enforcement_mode;
            inner.telemetry.record(mode, &envelope, &verdict);
            (mode, verdict)
        };

        if !verdict.allowed {
            let event = match mode {
                EnforcementMode::Enforce => "official_client_rejected",
                EnforcementMode::Audit => "official_client_audited",
            };
            let mut fields = BTreeMap::from([
                ("request_id".to_owned(), json!(envelope.request_id)),
                ("protocol".to_owned(), json!(envelope.protocol)),
                ("endpoint".to_owned(), json!(envelope.endpoint)),
                ("transport".to_owned(), json!(envelope.transport)),
                ("reason".to_owned(), json!(reason_label(&verdict.reason))),
                (
                    "user_agent".to_owned(),
                    json!(truncate_preview(envelope.user_agent(), 160)),
                ),
                (
                    "originator".to_owned(),
                    json!(truncate_preview(envelope.originator(), 128)),
                ),
            ]);
            if let Some(version) = &verdict.detected_version {
                fields.insert("detected_version".to_owned(), json!(version));
            }
            if let Some(detail) = &verdict.detail {
                fields.insert("detail".to_owned(), json!(detail));
            }
            emit_log(&call.host, LogLevel::Warn, event, fields).await;

            if mode == EnforcementMode::Enforce {
                let message = verdict
                    .client_message
                    .as_deref()
                    .unwrap_or(DEFAULT_REJECTION_MESSAGE);
                let code = match verdict.reason {
                    GateReason::AutoReviewBlocked => "auto_review_disabled",
                    _ => "official_client_required",
                };
                return Ok(build_rejection_response(
                    &call.request.head.protocol,
                    call.request.head.transport,
                    &call.request.head.request_id,
                    code,
                    message,
                ));
            }
        }

        call.next.run(call.request).await
    }

    pub async fn load_overview_for_management(
        &self,
        host: &HostClient,
    ) -> Result<(GateSettings, TelemetrySnapshot), String> {
        let _guard = self.io_gate.lock().await;
        let (version, loaded) = load_persisted_settings(host).await?;
        let mut inner = self
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        inner.settings_loaded = true;
        inner.settings_version = version;
        if let Some(saved) = loaded {
            inner.settings = saved;
        }
        Ok((inner.settings.clone(), inner.telemetry.snapshot()))
    }

    pub async fn save_settings_for_management(
        &self,
        host: &HostClient,
        settings: GateSettings,
    ) -> Result<GateSettings, String> {
        let normalized = settings.validate_and_normalize()?;
        let _guard = self.io_gate.lock().await;
        let expected_version = self
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .settings_version;
        let version = save_persisted_settings(host, &normalized, expected_version).await?;
        {
            let mut inner = self
                .inner
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            inner.settings = normalized.clone();
            inner.settings_version = Some(version);
            inner.settings_loaded = true;
        }
        emit_log(
            host,
            LogLevel::Info,
            "gate_settings_updated",
            BTreeMap::from([
                (
                    "enforcement_mode".to_owned(),
                    json!(normalized.enforcement_mode),
                ),
                (
                    "allowlist_count".to_owned(),
                    json!(normalized.allowlist.len()),
                ),
                (
                    "denylist_count".to_owned(),
                    json!(normalized.denylist.len()),
                ),
            ]),
        )
        .await;
        Ok(normalized)
    }

    #[must_use]
    pub fn reset_telemetry(&self) -> TelemetrySnapshot {
        let mut inner = self
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        inner.telemetry.reset();
        inner.telemetry.snapshot()
    }

    #[must_use]
    pub fn dry_run(&self, envelope: &RequestEnvelope) -> (EnforcementMode, GateVerdict) {
        let inner = self
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let verdict = evaluate_request(&inner.settings, envelope);
        (inner.settings.enforcement_mode, verdict)
    }

    pub fn apply_settings_for_test(&self, settings: GateSettings) {
        let mut inner = self
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        inner.settings = settings;
        inner.settings_loaded = true;
    }

    async fn ensure_settings_loaded(&self, host: &HostClient) {
        let already_loaded = self
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .settings_loaded;
        if already_loaded {
            return;
        }
        let _guard = self.io_gate.lock().await;
        let already_loaded = self
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .settings_loaded;
        if already_loaded {
            return;
        }
        match load_persisted_settings(host).await {
            Ok((version, saved)) => {
                let mut inner = self
                    .inner
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                inner.settings_loaded = true;
                inner.settings_version = version;
                if let Some(saved) = saved {
                    inner.settings = saved;
                }
            }
            Err(error) => {
                emit_log(
                    host,
                    LogLevel::Error,
                    "gate_settings_load_failed",
                    BTreeMap::from([("error".to_owned(), Value::String(error))]),
                )
                .await;
            }
        }
    }
}
