use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::app_error::AppCommandError;

const API_PATH: &str = "/app-updates/v1/releases";

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReleaseHistory {
    pub items: Vec<ReleaseHistoryItem>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReleaseHistoryItem {
    pub version: String,
    pub title: String,
    pub notes: String,
    pub published_at: Option<String>,
    pub channel: String,
}

#[derive(Deserialize)]
struct FusionEnvelope {
    code: i32,
    data: Value,
    message: String,
}

pub async fn fetch(channel: &str, brand_id: &str) -> Result<ReleaseHistory, AppCommandError> {
    if channel != "stable" && channel != "beta" {
        return Err(AppCommandError::invalid_input(
            "Update channel must be stable or beta",
        ));
    }
    let url = format!(
        "{}{API_PATH}",
        crate::update::release::configured_base_url()
    );
    let response = crate::update::version::manifest_client()?
        .get(url)
        .query(&[
            ("product", crate::brand::PRODUCT),
            ("brandId", brand_id),
            ("channel", channel),
        ])
        .send()
        .await
        .map_err(|error| {
            AppCommandError::network("Failed to fetch application release history")
                .with_detail(error.to_string())
        })?;
    if !response.status().is_success() {
        return Err(AppCommandError::network(format!(
            "Application release history returned status {}",
            response.status()
        )));
    }
    let envelope = response.json::<FusionEnvelope>().await.map_err(|error| {
        AppCommandError::network("Failed to parse application release history")
            .with_detail(error.to_string())
    })?;
    if envelope.code != 1 {
        return Err(
            AppCommandError::network("Application release history is unavailable")
                .with_detail(envelope.message),
        );
    }
    serde_json::from_value(envelope.data).map_err(|error| {
        AppCommandError::network("Application release history has an invalid response")
            .with_detail(error.to_string())
    })
}
