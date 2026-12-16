pub mod config;
pub mod envelope;
pub mod host_calls;
mod management;
pub mod response;
pub mod rules;
pub mod state;
pub mod telemetry;

use std::sync::Arc;

use config::GateSettings;
use gateway_plugin_sdk::{
    ErrorCode, Manifest, ManifestError, PluginFault,
    call::host::{StateMigrationChange, StateMigrationRequest, StateMigrationResult},
    client::{
        AuthorError, ComposedPlugin, PluginBuilder, RequestCall, TypedCall, TypedReply, methods,
    },
};
use host_calls::SETTINGS_NAMESPACE;
use serde_json::Value;
use state::GateState;

pub fn manifest() -> Result<Manifest, ManifestError> {
    Manifest::from_author_slice(include_bytes!("../../plugin.json"))
}

pub fn plugin(manifest: Manifest, settings: GateSettings) -> Result<ComposedPlugin, AuthorError> {
    let registration = management::registration(&manifest);
    let state = Arc::new(GateState::new(settings));
    let middleware_state = Arc::clone(&state);
    let management_state = Arc::clone(&state);

    PluginBuilder::from_manifest(manifest)?
        .on(methods::STATE_MIGRATE, |call| async move {
            handle_state_migrate(call)
        })?
        .middleware(move |call: RequestCall| {
            let state = Arc::clone(&middleware_state);
            async move { state.handle_middleware(call).await }
        })?
        .management(registration, move |call| {
            let state = Arc::clone(&management_state);
            async move { management::handle(&state, call).await }
        })?
        .build()
}

fn handle_state_migrate(
    call: TypedCall<StateMigrationRequest>,
) -> Result<TypedReply<StateMigrationResult>, PluginFault> {
    if call.request.namespace != SETTINGS_NAMESPACE
        || call.request.from_schema_version != 1
        || call.request.to_schema_version != 2
    {
        return Err(PluginFault::new(
            ErrorCode::InvalidInput,
            "不支持的状态迁移版本",
        ));
    }
    let mut changes = Vec::with_capacity(call.request.records.len());
    for record in call.request.records {
        let mut value = record.value;
        if let Some(object) = value.as_object_mut() {
            object
                .entry("rejectAutoReview".to_owned())
                .or_insert(Value::Bool(true));
        }
        changes.push(StateMigrationChange::Replace {
            key: record.key,
            value,
        });
    }
    Ok(TypedReply::new(StateMigrationResult { changes }))
}
