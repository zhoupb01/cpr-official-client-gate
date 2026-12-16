use gateway_plugin_sdk::{
    call::middleware::{
        MiddlewareBodyFrame, MiddlewareBodyFraming, MiddlewareHeader, MiddlewareTransport,
    },
    client::{MiddlewareBody, MiddlewareResponse},
};
use serde_json::{Value, json};

const REJECTION_STATUS: u16 = 403;

/// 构造 OpenAI 风格 403 短路响应，不消费 `next` 也不触碰上游账号
#[must_use]
pub fn build_rejection_response(
    protocol: &str,
    transport: MiddlewareTransport,
    request_id: &str,
    code: &str,
    message: &str,
) -> MiddlewareResponse {
    let headers = vec![MiddlewareHeader {
        name: "content-type".to_owned(),
        value: b"application/json; charset=utf-8".to_vec(),
    }];
    let (framing, documents) = rejection_documents(transport, request_id, code, message);
    let last = documents.len() - 1;
    let frames = documents
        .iter()
        .enumerate()
        .map(|(index, document)| {
            MiddlewareBodyFrame::new(document.to_string().into_bytes(), index == last)
        })
        .collect();
    MiddlewareResponse::direct(
        protocol.to_owned(),
        REJECTION_STATUS,
        headers,
        MiddlewareBody::from_frames(framing, frames),
    )
}

/// 宿主按传输方式校验短路正文，不符合时客户端只会收到 502
///
/// - HTTP 的非 2xx 响应必须是 `RawBytes`
/// - WebSocket 必须是 `JsonDocument`，且失败事件之前要有同一 ID 的 `response.created`
#[must_use]
pub fn rejection_documents(
    transport: MiddlewareTransport,
    request_id: &str,
    code: &str,
    message: &str,
) -> (MiddlewareBodyFraming, Vec<Value>) {
    let error = json!({
        "message": message,
        "type": "invalid_request_error",
        "code": code,
    });
    match transport {
        MiddlewareTransport::WebSocket => {
            let id = format!("resp_{request_id}");
            (
                MiddlewareBodyFraming::JsonDocument,
                vec![
                    json!({
                        "type": "response.created",
                        "response": {"id": id, "object": "response", "status": "in_progress"},
                    }),
                    json!({
                        "type": "response.failed",
                        "response": {
                            "id": id,
                            "object": "response",
                            "status": "failed",
                            "error": error,
                        },
                    }),
                ],
            )
        }
        MiddlewareTransport::HttpJson
        | MiddlewareTransport::HttpSse
        | MiddlewareTransport::Internal => (
            MiddlewareBodyFraming::RawBytes,
            vec![json!({"error": error})],
        ),
    }
}
