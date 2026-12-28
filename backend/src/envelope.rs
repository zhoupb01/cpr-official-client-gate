use gateway_plugin_sdk::{
    call::middleware::{MiddlewareHeader, MiddlewareTransport},
    client::RequestCall,
};
use serde_json::Value;

/// 归一化后的单次请求视图，解耦网关 RPC 细节与规则判定
#[derive(Debug, Clone)]
pub struct RequestEnvelope {
    pub request_id: String,
    pub protocol: String,
    pub endpoint: String,
    pub operation: String,
    pub transport: String,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl RequestEnvelope {
    #[must_use]
    pub fn from_request_call(call: &RequestCall) -> Self {
        let mut headers = Vec::new();
        if let Some(raw_request) = call.context.request.as_deref() {
            push_headers(&mut headers, &raw_request.headers);
        }
        for header in &call.request.head.headers {
            let value = String::from_utf8_lossy(&header.value).trim().to_owned();
            if !headers
                .iter()
                .any(|(name, _)| name.eq_ignore_ascii_case(&header.name))
            {
                headers.push((header.name.clone(), value));
            }
        }
        Self {
            request_id: call.request.head.request_id.clone(),
            protocol: call.request.head.protocol.clone(),
            endpoint: call.request.head.endpoint.clone(),
            operation: call.request.head.operation.clone(),
            transport: transport_label(call.request.head.transport).to_owned(),
            headers,
            body: call.request.body.as_ref().clone(),
        }
    }

    #[must_use]
    pub fn header(&self, target: &str) -> &str {
        self.headers
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case(target))
            .map_or("", |(_, value)| value.as_str())
    }

    #[must_use]
    pub fn has_header_prefix(&self, prefix_lower: &str) -> bool {
        self.headers.iter().any(|(name, value)| {
            !value.trim().is_empty() && name.to_ascii_lowercase().starts_with(prefix_lower)
        })
    }

    #[must_use]
    pub fn has_nonempty_header(&self, target: &str) -> bool {
        self.headers
            .iter()
            .any(|(name, value)| name.eq_ignore_ascii_case(target) && !value.trim().is_empty())
    }

    #[must_use]
    pub fn user_agent(&self) -> &str {
        self.header("user-agent")
    }

    #[must_use]
    pub fn originator(&self) -> &str {
        self.header("originator")
    }

    #[must_use]
    pub fn is_query_operation(&self) -> bool {
        self.operation.eq_ignore_ascii_case("query")
    }

    #[must_use]
    pub fn parsed_json_body(&self) -> Option<Value> {
        if self.body.is_empty() {
            return None;
        }
        serde_json::from_slice(&self.body).ok()
    }
}

fn push_headers(dest: &mut Vec<(String, String)>, source: &[MiddlewareHeader]) {
    for header in source {
        let value = String::from_utf8_lossy(&header.value).trim().to_owned();
        dest.push((header.name.clone(), value));
    }
}

fn transport_label(transport: MiddlewareTransport) -> &'static str {
    match transport {
        MiddlewareTransport::HttpJson => "http_json",
        MiddlewareTransport::HttpSse => "http_sse",
        MiddlewareTransport::WebSocket => "websocket",
        MiddlewareTransport::Internal => "internal",
    }
}
