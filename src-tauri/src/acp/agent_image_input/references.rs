use std::path::Path;

use base64::{engine::general_purpose::STANDARD, Engine as _};
use serde_json::{json, Value};

use super::{
    access, image_error, prepare_scope, user_facing_path, AcpError, CodexImageScope, PreparedScope,
};
use crate::acp::types::PromptInputBlock;
use crate::commands::chat_image::{
    inspect_input_image_mime, stage_chat_image_bytes_core, StageChatImageBytes,
    CHAT_IMAGE_INPUT_MAX_BYTES,
};

pub(crate) fn context(sources: &[Value]) -> Option<String> {
    if sources.is_empty() {
        return None;
    }
    let sources = json!(sources).to_string().replace('<', "\\u003c");
    let start = crate::user_memory::USER_CONTEXT_START;
    let end = crate::user_memory::USER_CONTEXT_END;
    Some(format!(
        "{start}\n本轮图片附件，按用户发送顺序排列（null 表示该图无工具引用）：\n{sources}\n\
         本地技能或脚本使用对应的 path。只有 url 时，可通过该地址读取用户提供的原图。\
         使用 generate_iyw_image 时，将对应对象原样传入 images。\
         null 表示主机没有准备好工具引用，不能声称工具可处理该图。\
         依据实际错误说明原因，不要猜路径或反复要求重传。\n{end}"
    ))
}

pub(crate) async fn for_images(
    data_dir: Option<&Path>,
    session: CodexImageScope,
    blocks: &[PromptInputBlock],
) -> Option<String> {
    let scope = match data_dir {
        Some(data_dir) => prepare_scope(data_dir, session).await.ok(),
        None => None,
    };
    let mut sources = Vec::new();
    for block in blocks {
        if let PromptInputBlock::Image {
            local_path,
            uri,
            data,
            mime_type,
        } = block
        {
            let source = source_for_image(
                scope.as_ref(),
                local_path.as_deref(),
                (data, mime_type, uri.as_deref()),
            )
            .await;
            sources.push(source.unwrap_or(Value::Null));
        }
    }
    let referenced = sources.iter().filter(|source| !source.is_null()).count();
    if referenced < sources.len() {
        tracing::warn!(target: "acp.image", images = sources.len(), referenced, "some image inputs have no tool reference");
    }
    context(&sources)
}

async fn source_for_image(
    scope: Option<&PreparedScope>,
    local_path: Option<&str>,
    (data, mime, uri): (&str, &str, Option<&str>),
) -> Option<Value> {
    if let (Some(scope), Some(source)) = (scope, local_path) {
        if let Ok(path) = access::scoped_path(scope, Path::new(source)).await {
            if tokio::fs::metadata(&path)
                .await
                .is_ok_and(|meta| meta.is_file())
            {
                return Some(json!({"path": user_facing_path(&path)}));
            }
        }
    }
    // 旧草稿及插件输入可以只有字节或 URL，沿用用户实际附上的图片。
    if !data.is_empty() {
        let path = stage_inline(scope?, data, mime).await.ok()?;
        return Some(json!({"path": path}));
    }
    let uri = uri?;
    let url = reqwest::Url::parse(uri).ok().filter(|url| {
        url.scheme() == "https"
            && url.host_str().is_some()
            && url.username().is_empty()
            && url.password().is_none()
    })?;
    // 带临时签名的旧附件只向模型提供本地文件，避免查询参数进入提示文本。
    if url.query().is_some() || url.fragment().is_some() {
        let scope = scope?;
        let monitor = crate::acp::capability_policy::monitor_file_upload(None)
            .await
            .ok()?;
        let image = monitor
            .run_until_revoked(crate::remote_image::network::download(
                uri,
                CHAT_IMAGE_INPUT_MAX_BYTES,
            ))
            .await
            .ok()?
            .ok()?;
        let path = stage_bytes(scope, &image.bytes, mime).await.ok()?;
        return Some(json!({"path": path}));
    }
    Some(json!({"url": uri}))
}

pub(super) async fn stage_inline(
    scope: &PreparedScope,
    data: &str,
    mime: &str,
) -> Result<String, AcpError> {
    let max_encoded = base64::encoded_len(CHAT_IMAGE_INPUT_MAX_BYTES, true)
        .expect("the configured chat image limit fits in usize");
    if data.len() > max_encoded {
        return Err(image_error("图片附件超过大小限制"));
    }
    let bytes = STANDARD
        .decode(data)
        .map_err(|_| image_error("图片附件编码无效"))?;
    stage_bytes(scope, &bytes, mime).await
}

async fn stage_bytes(scope: &PreparedScope, bytes: &[u8], mime: &str) -> Result<String, AcpError> {
    if bytes.len() > CHAT_IMAGE_INPUT_MAX_BYTES
        || inspect_input_image_mime(bytes).ok() != Some(mime)
    {
        return Err(image_error("图片附件内容与声明的格式或大小不符"));
    }
    let staged = stage_chat_image_bytes_core(
        &scope.data_dir,
        StageChatImageBytes {
            chat_dir: None,
            session_id: Some(&scope.destination_bucket),
            file_name: "image",
            mime_type: mime,
            bytes,
        },
    )
    .await
    .map_err(|error| image_error(error.to_string()))?;
    Ok(staged.path)
}
