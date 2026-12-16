mod registration;
pub(crate) use registration::registration;

use gateway_plugin_sdk::{
    PluginFault,
    call::management::{ManagementRequest, ManagementResponse},
    client::{TypedCall, TypedReply},
};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use crate::{config::GateSettings, envelope::RequestEnvelope, state::GateState};

const JSON: &str = "application/json";
type ApiError = (u16, String);
const GET_OVERVIEW: (&str, &str) = ("GET", "api/overview");
const SAVE_SETTINGS: (&str, &str) = ("POST", "api/settings");
const RESET_STATS: (&str, &str) = ("POST", "api/stats/reset");
const DRY_RUN_TEST: (&str, &str) = ("POST", "api/test");

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct DryRunHeader {
    name: String,
    value: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct DryRunInput {
    protocol: String,
    #[serde(default)]
    endpoint: String,
    #[serde(default)]
    operation: String,
    #[serde(default)]
    user_agent: String,
    #[serde(default)]
    originator: String,
    #[serde(default)]
    headers: Vec<DryRunHeader>,
    #[serde(default)]
    body: String,
}

pub(crate) async fn handle(
    state: &GateState,
    call: TypedCall<ManagementRequest>,
) -> Result<TypedReply<ManagementResponse>, PluginFault> {
    let (status, body) = match route(state, call).await {
        Ok(body) => (200, body),
        Err((status, message)) => (status, json!({ "error": message })),
    };
    Ok(TypedReply::new(ManagementResponse {
        status,
        content_type: JSON.into(),
        headers: vec![],
    })
    .with_payload(body.to_string().into_bytes()))
}

async fn route(state: &GateState, call: TypedCall<ManagementRequest>) -> Result<Value, ApiError> {
    match (call.request.method.as_str(), call.request.path.as_str()) {
        GET_OVERVIEW => {
            if !call.payload.is_empty() {
                return Err((400, "此接口不接受请求正文".into()));
            }
            let (settings, stats) = state
                .load_overview_for_management(&call.host)
                .await
                .map_err(|err| (502, format!("读取插件状态失败：{err}")))?;
            Ok(json!({
                "settings": settings,
                "stats": stats,
            }))
        }
        SAVE_SETTINGS => {
            let input: GateSettings = decode(&call)?;
            let normalized = input.validate_and_normalize().map_err(|err| (400, err))?;
            let saved = state
                .save_settings_for_management(&call.host, normalized)
                .await
                .map_err(|err| (502, format!("保存插件设置失败：{err}")))?;
            Ok(json!({ "settings": saved }))
        }
        RESET_STATS => {
            let stats = state.reset_telemetry();
            Ok(json!({ "stats": stats }))
        }
        DRY_RUN_TEST => {
            let input: DryRunInput = decode(&call)?;
            let mut headers = Vec::with_capacity(input.headers.len() + 2);
            if !input.user_agent.trim().is_empty() {
                headers.push(("user-agent".to_owned(), input.user_agent.trim().to_owned()));
            }
            if !input.originator.trim().is_empty() {
                headers.push(("originator".to_owned(), input.originator.trim().to_owned()));
            }
            for item in input.headers {
                let name = item.name.trim();
                if !name.is_empty() {
                    headers.push((name.to_owned(), item.value.trim().to_owned()));
                }
            }
            let endpoint = if input.endpoint.trim().is_empty() {
                default_endpoint_for_protocol(&input.protocol).to_owned()
            } else {
                input.endpoint.trim().to_owned()
            };
            let operation = if input.operation.trim().is_empty() {
                "generate".to_owned()
            } else {
                input.operation.trim().to_owned()
            };
            let envelope = RequestEnvelope {
                request_id: "dry-run".to_owned(),
                protocol: input.protocol.trim().to_owned(),
                endpoint,
                operation,
                transport: "http_json".to_owned(),
                headers,
                body: input.body.into_bytes(),
            };
            let (mode, verdict) = state.dry_run(&envelope);
            Ok(json!({
                "enforcementMode": mode,
                "verdict": verdict,
            }))
        }
        _ => Err((404, "未找到管理接口".into())),
    }
}

fn default_endpoint_for_protocol(protocol: &str) -> &'static str {
    match protocol.trim().to_ascii_lowercase().as_str() {
        "anthropic" => "/v1/messages",
        "chat_completions" => "/v1/chat/completions",
        "genai" => "/v1beta/models/gemini-2.5-pro:generateContent",
        _ => "/v1/responses",
    }
}

fn decode<T: DeserializeOwned>(call: &TypedCall<ManagementRequest>) -> Result<T, ApiError> {
    if !call
        .request
        .content_type
        .as_deref()
        .and_then(|value| value.split(';').next())
        .is_some_and(|mime| mime.trim().eq_ignore_ascii_case(JSON))
    {
        return Err((400, "请求正文需要 JSON 格式".into()));
    }
    if !call.payload.trim_ascii_start().starts_with(b"{") {
        return Err((400, "请求正文需要 JSON 对象".into()));
    }
    serde_json::from_slice(&call.payload).map_err(|_| (400, "请求正文或字段有误".into()))
}
