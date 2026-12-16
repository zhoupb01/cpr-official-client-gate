use gateway_plugin_sdk::{
    call::middleware::{MiddlewareBodyFrame, MiddlewareBodyFraming, MiddlewareHeader},
    client::{MiddlewareBody, MiddlewareResponse},
};
use serde_json::json;

/// 构造 OpenAI 风格 HTTP 403 短路响应，不消费 `next` 也不触碰上游账号
#[must_use]
pub fn build_rejection_response(protocol: &str, message: &str) -> MiddlewareResponse {
    let payload = json!({
        "error": {
            "message": message,
            "type": "invalid_request_error",
            "code": "official_client_required",
        }
    });

    let bytes = serde_json::to_vec(&payload).unwrap_or_else(|_| {
        br#"{"error":{"message":"Only official Codex clients are allowed.","type":"invalid_request_error","code":"official_client_required"}}"#.to_vec()
    });
    let headers = vec![MiddlewareHeader {
        name: "content-type".to_owned(),
        value: b"application/json; charset=utf-8".to_vec(),
    }];
    let body = MiddlewareBody::from_frames(
        MiddlewareBodyFraming::JsonDocument,
        vec![MiddlewareBodyFrame::new(bytes, true)],
    );
    MiddlewareResponse::direct(protocol.to_owned(), 403, headers, body)
}
