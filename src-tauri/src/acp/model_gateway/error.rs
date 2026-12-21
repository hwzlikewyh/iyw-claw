use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};

pub(crate) struct GatewayError {
    pub status: StatusCode,
    pub code: &'static str,
    pub message: &'static str,
}

impl GatewayError {
    pub fn cloud(error: reqwest::Error) -> Self {
        // 只保留错误类别；reqwest 原文可能包含带签名的地址。
        use std::error::Error;
        let mut source = error.source();
        let mut cause = "";
        while let Some(inner) = source {
            let category = super::diagnostics::cause_class(inner);
            if matches!(category, "certificate" | "tls" | "dns") {
                cause = category;
                break;
            }
            source = inner.source();
        }
        let (status, code, message) = if error.is_timeout() {
            (StatusCode::GATEWAY_TIMEOUT, "cloud_gateway_timeout", "Cloud model gateway request timed out")
        } else if matches!(cause, "certificate" | "tls") {
            (StatusCode::BAD_GATEWAY, "cloud_gateway_tls", "Cloud model gateway TLS connection failed")
        } else if cause == "dns" {
            (StatusCode::BAD_GATEWAY, "cloud_gateway_dns", "Cloud model gateway address could not be resolved")
        } else if error.is_connect() {
            (StatusCode::BAD_GATEWAY, "cloud_gateway_connect", "Cloud model gateway connection failed")
        } else {
            (StatusCode::BAD_GATEWAY, "cloud_gateway_transport", "Cloud model gateway transport failed")
        };
        Self { status, code, message }
    }

    pub fn unauthorized() -> Self {
        Self {
            status: StatusCode::UNAUTHORIZED,
            code: "invalid_fusion_token",
            message: "A valid current account Fusion token is required",
        }
    }

    pub fn input(message: &'static str) -> Self {
        Self {
            status: StatusCode::BAD_REQUEST,
            code: "invalid_request",
            message,
        }
    }

    pub fn unavailable(message: &'static str) -> Self {
        Self {
            status: StatusCode::BAD_GATEWAY,
            code: "local_gateway_unavailable",
            message,
        }
    }
}

impl From<std::io::Error> for GatewayError {
    fn from(error: std::io::Error) -> Self {
        use std::io::ErrorKind;
        let (code, message) = match error.kind() {
            ErrorKind::StorageFull => ("local_gateway_disk_full", "Local request storage is full"),
            ErrorKind::QuotaExceeded => ("local_gateway_disk_quota", "Local request storage quota exceeded"),
            ErrorKind::PermissionDenied => ("local_gateway_disk_denied", "Local request storage access denied"),
            ErrorKind::ReadOnlyFilesystem => ("local_gateway_disk_readonly", "Local request storage is read-only"),
            ErrorKind::OutOfMemory => ("local_gateway_memory", "Local request memory allocation failed"),
            _ => ("local_gateway_io", "Local request storage could not be accessed"),
        };
        tracing::warn!(target: "model_gateway", code, os_code = error.raw_os_error(),
            io_kind = ?error.kind(), "local request I/O failed");
        Self { status: StatusCode::BAD_GATEWAY, code, message }
    }
}

impl IntoResponse for GatewayError {
    fn into_response(self) -> Response {
        tracing::warn!(target: "model_gateway", code = self.code,
            status = self.status.as_u16(), reason = self.message, "local model request failed");
        let error_type = if self.status == StatusCode::UNAUTHORIZED {
            "authentication_error"
        } else {
            "local_gateway_error"
        };
        let mut response = (
            self.status,
            axum::Json(serde_json::json!({"error": {
                "type": error_type, "code": self.code, "message": self.message
            }})),
        )
            .into_response();
        if self.code == "image_recovery_unconfirmed" {
            super::error_response::stop_sdk_retry(response.headers_mut());
        }
        if self.status == StatusCode::UNAUTHORIZED {
            response.headers_mut().insert(
                axum::http::header::WWW_AUTHENTICATE,
                axum::http::HeaderValue::from_static("Bearer"),
            );
        }
        response
    }
}
