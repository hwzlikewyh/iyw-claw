use std::sync::Arc;
use std::time::Duration;

use sea_orm::DatabaseConnection;
use serde_json::Value;

use crate::acp::delegation::listener::DelegationListener;

use super::authority::SessionContext;
use super::iyw_image::errors::{
    request_id, response_payload, transport_failure as image_transport_error, upstream_failure,
    UpstreamFailure,
};

const GATEWAY_ORIGIN: &str = "https://gateway.iyw.cn";
const FUSION_PREFIX: &str = "/iyw-fusion-api/v1";
const HTTP_TIMEOUT: Duration = Duration::from_secs(super::iyw_image::FUSION_TIMEOUT_SECONDS);
const CATALOG_TIMEOUT: Duration = Duration::from_secs(15);
const UPLOAD_TIMEOUT: Duration = Duration::from_secs(30 * 60);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(30);
/// 下载成品视频的传输超时。视频比图片大得多，单独给一个更宽的上限。
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(10 * 60);
/// 单个成品视频的大小上限，防止异常响应把内存吃满。
const MAX_VIDEO_BYTES: u64 = 512 * 1024 * 1024;
/// 落盘粒度：攒够这么多字节才写一次，避免每收到一个网络分片就切一次阻塞线程。
const VIDEO_FLUSH_BYTES: usize = 8 * 1024 * 1024;

mod image;

#[derive(Clone)]
pub(super) struct IywGatewayService {
    pub(super) conn: DatabaseConnection,
    listener: Arc<DelegationListener>,
    client: reqwest::Client,
    loopback_client: reqwest::Client,
    pub(super) upload_client: reqwest::Client,
    pub(super) remote: Arc<super::remote_mcp::RemoteGateway>,
    pub(super) image_timeout: Option<Duration>,
    pub(super) image_context: Option<Arc<super::iyw_image::context::ImageContext>>,
    pub(super) image_catalog: Arc<super::iyw_image_models::cache::CatalogCache>,
}

impl IywGatewayService {
    pub(super) fn new(
        conn: DatabaseConnection,
        listener: Arc<DelegationListener>,
    ) -> Result<Arc<Self>, String> {
        let client = reqwest::Client::builder()
            .timeout(HTTP_TIMEOUT)
            .user_agent("iyw-claw")
            .build()
            .map_err(|error| format!("failed to initialize IYW gateway client: {error}"))?;
        let loopback_client = reqwest::Client::builder()
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .retry(reqwest::retry::never())
            .user_agent("iyw-claw")
            .build()
            .map_err(|error| format!("failed to initialize local image gateway client: {error}"))?;
        let upload_client = reqwest::Client::builder()
            .timeout(UPLOAD_TIMEOUT)
            .connect_timeout(CONNECT_TIMEOUT)
            .redirect(reqwest::redirect::Policy::none())
            .retry(reqwest::retry::never())
            .build()
            .map_err(|error| format!("failed to initialize IYW upload client: {error}"))?;
        Ok(Arc::new(Self {
            remote: super::remote_mcp::RemoteGateway::new(conn.clone()),
            conn,
            listener,
            client,
            loopback_client,
            upload_client,
            image_timeout: None,
            image_context: None,
            image_catalog: Arc::default(),
        }))
    }

    pub(super) async fn list_image_models(
        &self,
        arguments: Value,
    ) -> Result<rmcp::model::CallToolResult, rmcp::ErrorData> {
        super::iyw_image_models::list(self, arguments).await
    }

    pub(super) async fn list_video_models(
        &self,
        arguments: Value,
    ) -> Result<rmcp::model::CallToolResult, rmcp::ErrorData> {
        super::iyw_video_models::list(self, arguments).await
    }

    pub(super) async fn search_knowledge(
        &self,
        authority: &SessionContext,
        arguments: Value,
    ) -> Result<rmcp::model::CallToolResult, rmcp::ErrorData> {
        super::iyw_knowledge::search(self, authority, arguments).await
    }

    pub(super) async fn token(&self) -> Result<String, rmcp::ErrorData> {
        if self.image_context.is_some() {
            return self.image_identity().await.map(|(token, _)| token);
        }
        let token = crate::commands::iyw_account::iyw_account_access_token_core(&self.conn)
            .await
            .map_err(|error| rmcp::ErrorData::internal_error(error.to_string(), None))?
            .map(|token| token.expose().to_string())
            .ok_or_else(|| {
                rmcp::ErrorData::invalid_request("Sign in to iyw-claw before using IYW tools", None)
            })?;
        Ok(token)
    }

    pub(super) async fn product_context(&self) -> Result<(String, String), rmcp::ErrorData> {
        crate::commands::iyw_account::iyw_account_product_context_core(&self.conn)
            .await
            .map_err(|error| rmcp::ErrorData::invalid_request(error.to_string(), None))
    }

    pub(super) async fn post_gateway(
        &self,
        prefix: &str,
        path: &str,
        body: Value,
    ) -> Result<Value, rmcp::ErrorData> {
        self.image_io(
            "gateway",
            self.post_enveloped(&format!("{prefix}/{path}"), body),
        )
        .await
    }

    pub(super) async fn post_fusion(
        &self,
        path: &str,
        body: Value,
    ) -> Result<Value, rmcp::ErrorData> {
        self.image_submission(self.image_io("submit", self.send_fusion(path, body)))
            .await
    }

    async fn send_fusion(&self, path: &str, body: Value) -> Result<Value, rmcp::ErrorData> {
        crate::commands::iyw_account::iyw_account_ensure_can_consume_core(&self.conn)
            .await
            .map_err(|error| rmcp::ErrorData::invalid_request(error.to_string(), None))?;
        let token = self.token().await?;
        let submission_id = uuid::Uuid::new_v4().to_string();
        let request = match crate::acp::model_gateway::endpoint(path) {
            Some(url) => self.loopback_client.post(url),
            None => self.client.post(self.url(FUSION_PREFIX, path)),
        };
        tracing::info!(target: "builtin_mcp", operation = path, request_id = %submission_id,
            "[iyw-image] submitting Fusion image request");
        let response = request
            .timeout(self.image_timeout.unwrap_or(HTTP_TIMEOUT))
            .header("x-request-id", &submission_id)
            .header("token", &token)
            .json(&body)
            .send()
            .await
            .map_err(|error| {
                image_transport_error("Fusion request", &error, Some(&submission_id))
            })?;
        let status = response.status();
        let request_id = request_id(&response).unwrap_or(submission_id);
        let mut payload = response_payload(response, "Fusion response", Some(&request_id)).await?;
        if !status.is_success() {
            return Err(upstream_failure(UpstreamFailure {
                source: "fusion",
                operation: path,
                status: status.as_u16(),
                payload: &payload,
                request_id: Some(request_id),
                token: &token,
            }));
        }
        if let Some(object) = payload.as_object_mut() {
            object.insert("_iyw_request_id".into(), serde_json::json!(request_id));
        }
        Ok(payload)
    }

    pub(super) async fn get_fusion(
        &self,
        path: &str,
        query: &[(&str, &str)],
    ) -> Result<Value, rmcp::ErrorData> {
        self.image_io("catalog", self.fetch_fusion(path, query))
            .await
    }

    async fn fetch_fusion(
        &self,
        path: &str,
        query: &[(&str, &str)],
    ) -> Result<Value, rmcp::ErrorData> {
        let token = self.token().await?;
        let response = self
            .client
            .get(self.url(FUSION_PREFIX, path))
            .timeout(CATALOG_TIMEOUT)
            .query(query)
            .header("token", &token)
            .send()
            .await
            .map_err(|error| image_transport_error("Fusion catalog request", &error, None))?;
        let status = response.status();
        let request_id = request_id(&response);
        let payload =
            response_payload(response, "Fusion catalog response", request_id.as_deref()).await?;
        if !status.is_success() {
            return Err(upstream_failure(UpstreamFailure {
                source: "catalog",
                operation: path,
                status: status.as_u16(),
                payload: &payload,
                request_id,
                token: &token,
            }));
        }
        Ok(payload)
    }

    pub(super) async fn deliver(
        &self,
        authority: &SessionContext,
        urls: &[String],
        display: bool,
        register_artifact: bool,
    ) -> Value {
        super::iyw_delivery::deliver(self, authority, urls, display, register_artifact).await
    }

    /// 提交视频任务。走 [`Self::post_fusion_remote`]：本机模型网关的白名单里没有
    /// `videos`，必须直连 Fusion，否则提交会被本地网关按「不支持的端点」挡掉。
    pub(super) async fn submit_video(&self, body: Value) -> Result<Value, rmcp::ErrorData> {
        self.image_submission(self.image_io("submit", self.send_fusion_remote("videos", body)))
            .await
    }

    /// 轮询视频任务。GET 是幂等的，慢一点也只是重试一次。
    pub(super) async fn query_video(&self, video_id: &str) -> Result<Value, rmcp::ErrorData> {
        self.image_io(
            "poll",
            self.fetch_fusion(&format!("videos/{video_id}"), &[]),
        )
        .await
    }

    /// 下载成品视频到本地文件。视频体积比图片大一个量级，所以边收边落盘：
    /// 内存里最多攒 [`VIDEO_FLUSH_BYTES`]，超过 [`MAX_VIDEO_BYTES`] 直接放弃并删掉半截文件。
    pub(super) async fn download_video(
        &self,
        video_id: &str,
        destination: &std::path::Path,
    ) -> Result<u64, rmcp::ErrorData> {
        let token = self.token().await?;
        let response = self
            .client
            .get(self.url(FUSION_PREFIX, &format!("videos/{video_id}/content")))
            .timeout(DOWNLOAD_TIMEOUT)
            .header("token", &token)
            .send()
            .await
            .map_err(|error| image_transport_error("Fusion video download", &error, None))?;
        let status = response.status();
        let request_id = request_id(&response);
        if !status.is_success() {
            let payload =
                response_payload(response, "Fusion video download", request_id.as_deref()).await?;
            return Err(upstream_failure(UpstreamFailure {
                source: "fusion",
                operation: "videos/content",
                status: status.as_u16(),
                payload: &payload,
                request_id,
                token: &token,
            }));
        }
        let mut file = create_video_file(destination).await?;
        let mut pending: Vec<u8> = Vec::new();
        let mut written: u64 = 0;
        let mut response = response;
        let outcome = async {
            while let Some(chunk) = response.chunk().await.map_err(|error| {
                image_transport_error("Fusion video download", &error, request_id.as_deref())
            })? {
                written += chunk.len() as u64;
                if written > MAX_VIDEO_BYTES {
                    return Err(super::iyw_image::invalid(
                        "the generated video exceeds the download size limit",
                    ));
                }
                pending.extend_from_slice(&chunk);
                if pending.len() >= VIDEO_FLUSH_BYTES {
                    flush_video_chunk(&mut file, &pending).await?;
                    pending.clear();
                }
            }
            if !pending.is_empty() {
                flush_video_chunk(&mut file, &pending).await?;
            }
            Ok::<(), rmcp::ErrorData>(())
        }
        .await;
        if let Err(error) = outcome {
            // 半截文件不能留在用户的视频目录里：它看起来像个能播放的成片。
            discard_video_file(file, destination).await;
            return Err(error);
        }
        Ok(written)
    }

    pub(super) fn listener(&self) -> &Arc<DelegationListener> {
        &self.listener
    }

    /// 直连 Fusion 的提交（不经过本机模型网关）。目前只有视频用：视频端点不在
    /// `model_gateway::target` 的白名单里，绕开本地网关才能提交成功。
    async fn send_fusion_remote(&self, path: &str, body: Value) -> Result<Value, rmcp::ErrorData> {
        crate::commands::iyw_account::iyw_account_ensure_can_consume_core(&self.conn)
            .await
            .map_err(|error| rmcp::ErrorData::invalid_request(error.to_string(), None))?;
        let token = self.token().await?;
        let submission_id = uuid::Uuid::new_v4().to_string();
        tracing::info!(target: "builtin_mcp", operation = path, request_id = %submission_id,
            "[iyw-video] submitting Fusion video request");
        let response = self
            .client
            .post(self.url(FUSION_PREFIX, path))
            .timeout(self.image_timeout.unwrap_or(HTTP_TIMEOUT))
            .header("x-request-id", &submission_id)
            .header("token", &token)
            .json(&body)
            .send()
            .await
            .map_err(|error| {
                image_transport_error("Fusion video request", &error, Some(&submission_id))
            })?;
        let status = response.status();
        let request_id = request_id(&response).unwrap_or(submission_id);
        let mut payload =
            response_payload(response, "Fusion video response", Some(&request_id)).await?;
        if !status.is_success() {
            return Err(upstream_failure(UpstreamFailure {
                source: "fusion",
                operation: path,
                status: status.as_u16(),
                payload: &payload,
                request_id: Some(request_id),
                token: &token,
            }));
        }
        if let Some(object) = payload.as_object_mut() {
            object.insert("_iyw_request_id".into(), serde_json::json!(request_id));
        }
        Ok(payload)
    }

    async fn post_enveloped(&self, url_path: &str, body: Value) -> Result<Value, rmcp::ErrorData> {
        let token = self.token().await?;
        let response = self
            .client
            .post(self.url("", url_path))
            .timeout(self.image_timeout.unwrap_or(HTTP_TIMEOUT))
            .header("token", &token)
            .json(&body)
            .send()
            .await
            .map_err(|error| image_transport_error("gateway request", &error, None))?;
        let status = response.status();
        let request_id = request_id(&response);
        let payload = response_payload(response, "gateway response", request_id.as_deref()).await?;
        let accepted =
            status.is_success() && payload.get("code").and_then(Value::as_i64) == Some(1);
        if !accepted {
            return Err(upstream_failure(UpstreamFailure {
                source: "gateway",
                operation: url_path,
                status: status.as_u16(),
                payload: &payload,
                request_id,
                token: &token,
            }));
        }
        Ok(payload.get("data").cloned().unwrap_or(payload))
    }

    fn url(&self, prefix: &str, path: &str) -> String {
        let prefix = prefix.trim_matches('/');
        let path = path.trim_matches('/');
        if prefix.is_empty() {
            format!("{GATEWAY_ORIGIN}/{path}")
        } else {
            format!("{GATEWAY_ORIGIN}/{prefix}/{path}")
        }
    }
}

async fn create_video_file(path: &std::path::Path) -> Result<tokio::fs::File, rmcp::ErrorData> {
    let failure = |error: std::io::Error| {
        rmcp::ErrorData::internal_error(format!("cannot create the video file: {error}"), None)
    };
    if let Some(parent) = path.parent() {
        tokio::fs::create_dir_all(parent).await.map_err(failure)?;
    }
    tokio::fs::File::create(path).await.map_err(failure)
}

async fn flush_video_chunk(
    file: &mut tokio::fs::File,
    chunk: &[u8],
) -> Result<(), rmcp::ErrorData> {
    use tokio::io::AsyncWriteExt;
    file.write_all(chunk).await.map_err(|error| {
        rmcp::ErrorData::internal_error(format!("cannot write the video file: {error}"), None)
    })
}

/// 丢弃下载到一半的文件。只关心删掉它：删除失败不能盖掉导致放弃的那个错误。
/// 必须先关掉句柄再删，Windows 上还开着句柄的文件删不掉。
async fn discard_video_file(file: tokio::fs::File, path: &std::path::Path) {
    drop(file);
    if let Err(error) = tokio::fs::remove_file(path).await {
        tracing::warn!(
            target: "builtin_mcp",
            "[iyw-video] could not remove the partial video file: {error}"
        );
    }
}
