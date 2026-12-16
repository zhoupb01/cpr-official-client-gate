use std::collections::BTreeMap;

use gateway_plugin_sdk::{
    ErrorCode,
    call::host::{
        self, LogLevel, LogRequest, StateGetRequest, StateGetResult, StatePutRequest,
        StatePutResult,
    },
    client::HostClient,
};
use serde::{Serialize, de::DeserializeOwned};
use serde_json::Value;

use crate::config::GateSettings;

pub const SETTINGS_NAMESPACE: &str = "gate_settings";
const SETTINGS_KEY: &str = "settings";

pub async fn load_persisted_settings(
    host: &HostClient,
) -> Result<(Option<u64>, Option<GateSettings>), String> {
    load_state_record(host, SETTINGS_NAMESPACE, SETTINGS_KEY).await
}

pub async fn save_persisted_settings(
    host: &HostClient,
    settings: &GateSettings,
    expected_version: Option<u64>,
) -> Result<u64, String> {
    save_state_record(
        host,
        SETTINGS_NAMESPACE,
        SETTINGS_KEY,
        settings,
        expected_version,
    )
    .await
}

pub async fn emit_log(
    host: &HostClient,
    level: LogLevel,
    event: &str,
    fields: BTreeMap<String, Value>,
) {
    let request = LogRequest {
        event: event.to_owned(),
        level,
        fields,
    };
    let _ = call_metadata::<_, Value>(host, host::LOG, &request).await;
}

enum ConflictOrError {
    Conflict,
    Other(String),
}

async fn load_state_record<T: DeserializeOwned>(
    host: &HostClient,
    namespace: &str,
    key: &str,
) -> Result<(Option<u64>, Option<T>), String> {
    let response: StateGetResult = call_metadata(
        host,
        host::STATE_GET,
        &StateGetRequest {
            namespace: namespace.to_owned(),
            key: key.to_owned(),
        },
    )
    .await?;
    let Some(record) = response.record else {
        return Ok((None, None));
    };
    let parsed = serde_json::from_value::<T>(record.value).map_err(|err| err.to_string())?;
    Ok((Some(record.version), Some(parsed)))
}

async fn save_state_record<T: Serialize>(
    host: &HostClient,
    namespace: &str,
    key: &str,
    record: &T,
    expected_version: Option<u64>,
) -> Result<u64, String> {
    let value = serde_json::to_value(record).map_err(|err| err.to_string())?;
    match put_once(host, namespace, key, value.clone(), expected_version).await {
        Ok(version) => Ok(version),
        Err(ConflictOrError::Conflict) => {
            let (latest_version, _) = load_state_record::<Value>(host, namespace, key).await?;
            put_once(host, namespace, key, value, latest_version)
                .await
                .map_err(|err| match err {
                    ConflictOrError::Conflict => "状态保存冲突，请重试".to_owned(),
                    ConflictOrError::Other(msg) => msg,
                })
        }
        Err(ConflictOrError::Other(msg)) => Err(msg),
    }
}

async fn put_once(
    host: &HostClient,
    namespace: &str,
    key: &str,
    value: Value,
    expected_version: Option<u64>,
) -> Result<u64, ConflictOrError> {
    let params = serde_json::to_value(StatePutRequest {
        namespace: namespace.to_owned(),
        key: key.to_owned(),
        value,
        expected_version,
    })
    .map_err(|err| ConflictOrError::Other(err.to_string()))?;
    let reply = host
        .call(host::STATE_PUT, params, Vec::new())
        .await
        .map_err(|err| {
            let fault = err.into_plugin_fault();
            if fault.code == ErrorCode::Conflict {
                ConflictOrError::Conflict
            } else {
                ConflictOrError::Other(fault.message)
            }
        })?;
    let parsed: StatePutResult = serde_json::from_value(reply.result)
        .map_err(|err| ConflictOrError::Other(err.to_string()))?;
    Ok(parsed.version)
}

async fn call_metadata<I, O>(host: &HostClient, method: &str, input: &I) -> Result<O, String>
where
    I: Serialize,
    O: DeserializeOwned,
{
    let params = serde_json::to_value(input).map_err(|err| err.to_string())?;
    let reply = host
        .call(method, params, Vec::new())
        .await
        .map_err(|err| err.into_plugin_fault().message)?;
    serde_json::from_value(reply.result).map_err(|err| err.to_string())
}
