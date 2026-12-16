use gateway_plugin_sdk::{
    call::middleware::{MiddlewareBodyFrame, MiddlewareBodyFraming, MiddlewareHeader},
    client::{MiddlewareBody, MiddlewareResponse},
};
use serde_json::json;

/// 构造按协议对齐的 HTTP 403 短路响应，不消费 `next` 也不触碰上游账号
#[must_use]
pub fn build_rejection_response(protocol: &str, message: &str) -> MiddlewareResponse {
    let normalized = protocol.trim().to_ascii_lowercase();
    let payload = match normalized.as_str() {
        "anthropic" => json!({
            "type": "error",
            "error": {
                "type": "permission_error",
                "message": message,
            }
        }),
        "genai" => json!({
            "error": {
                "code": 403,
                "message": message,
                "status": "PERMISSION_DENIED",
            }
        }),
        _ => json!({
            "error": {
                "message": message,
                "type": "invalid_request_error",
                "code": "official_client_required",
            }
        }),
    };

    let bytes = serde_json::to_vec(&payload).unwrap_or_else(|_| {
        br#"{"error":{"message":"Only official clients are allowed.","type":"invalid_request_error","code":"official_client_required"}}"#.to_vec()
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
