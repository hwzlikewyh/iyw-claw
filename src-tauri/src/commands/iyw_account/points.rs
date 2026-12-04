use super::{AppCommandError, FUSION_API_BASE_URL};
use serde::Deserialize;
use serde_json::Value;

const POINTS_URL: &str = "https://gateway.iyw.cn/user-service/employeePoints/getAiPoints";
const USE_FUSION_BALANCE: f64 = -1.0;
const BALANCE_DECIMAL_FACTOR: f64 = 100.0;

#[derive(Deserialize)]
struct PointsEnvelope {
    code: i32,
    #[serde(default)]
    data: Value,
}

pub(super) async fn fetch(client: &reqwest::Client, token: &str) -> Result<f64, AppCommandError> {
    let request = client
        .post(POINTS_URL)
        .header("Origin", "https://ai.iyw.cn")
        .header("Referer", "https://ai.iyw.cn/")
        .header(reqwest::header::CONTENT_LENGTH, "0");
    let mut amount = request_points(request, token, "availablePoints").await?;
    if amount == USE_FUSION_BALANCE {
        tracing::debug!("[iyw-account] employee points returned -1; querying Fusion balance");
        let request = client.get(format!("{FUSION_API_BASE_URL}/v1/account/points"));
        amount = request_points(request, token, "available_points").await?;
    }
    let rounded = (amount * BALANCE_DECIMAL_FACTOR).round() / BALANCE_DECIMAL_FACTOR;
    if amount < 0.0 || !rounded.is_finite() {
        return Err(unavailable().with_detail("stage=balance_decode invalid balance"));
    }
    Ok(rounded)
}

async fn request_points(
    request: reqwest::RequestBuilder,
    token: &str,
    balance_field: &str,
) -> Result<f64, AppCommandError> {
    let response = request
        .header("Accept", "application/json")
        .header("token", token)
        .send()
        .await
        .map_err(|error| {
            unavailable().with_detail(format!(
                "stage=request field={balance_field} error={}",
                error.without_url()
            ))
        })?;
    let status = response.status();
    if !status.is_success() {
        let stage = match status {
            reqwest::StatusCode::UNAUTHORIZED | reqwest::StatusCode::FORBIDDEN => "authentication",
            _ => "response",
        };
        return Err(unavailable().with_detail(format!(
            "stage={stage} field={balance_field} http_status={status}"
        )));
    }
    let result = response.json::<PointsEnvelope>().await.map_err(|_| {
        unavailable().with_detail(format!(
            "stage=response_decode field={balance_field} http_status={status}"
        ))
    })?;
    let error_code = result.data["errorCode"].as_str();
    if error_code == Some("authentication_failed") || result.code != 1 {
        let error_code = match error_code {
            Some("authentication_failed") => "authentication_failed",
            Some("points_balance_unavailable") => "points_balance_unavailable",
            _ => "unexpected_business_error",
        };
        return Err(unavailable().with_detail(format!(
            "stage=response field={balance_field} http_status={status} business_code={} error_code={error_code}",
            result.code
        )));
    }
    result.data[balance_field].as_f64().ok_or_else(|| {
        unavailable().with_detail(format!(
            "stage=balance_decode missing or invalid {balance_field}"
        ))
    })
}

fn unavailable() -> AppCommandError {
    AppCommandError::network("Failed to load iyw available points")
}
