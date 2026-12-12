use base64::{engine::general_purpose::STANDARD, Engine as _};

use crate::acp::error::AcpError;
use crate::acp::types::PromptInputBlock;
use crate::models::AgentType;

pub(crate) async fn normalize_prompt_images_for_agent(
    agent_type: AgentType,
    blocks: Vec<PromptInputBlock>,
) -> Result<Vec<PromptInputBlock>, AcpError> {
    let mut normalized = Vec::with_capacity(blocks.len());
    for block in blocks {
        normalized.push(normalize_prompt_block(agent_type, block).await?);
    }
    Ok(normalized)
}

async fn normalize_prompt_block(
    agent_type: AgentType,
    block: PromptInputBlock,
) -> Result<PromptInputBlock, AcpError> {
    let PromptInputBlock::Image {
        data,
        mime_type,
        uri,
        local_path,
    } = block
    else {
        return Ok(block);
    };
    let Some(uri) = uri.filter(|_| data.is_empty()) else {
        return Ok(PromptInputBlock::Image {
            data,
            mime_type,
            uri: None,
            local_path,
        });
    };
    if !uri.starts_with("https://") {
        return Err(AcpError::protocol(
            "Agent image input requires an HTTPS image URL.",
        ));
    }
    if agent_type == AgentType::ClaudeCode {
        // 远山支持原生 URL 图片；保留地址校验，避免下载后再次撑大 ACP 消息。
        validate_image_url(&uri).await?;
        return Ok(PromptInputBlock::Image {
            data: String::new(),
            mime_type,
            uri: Some(uri),
            local_path,
        });
    }
    download_image(uri, local_path).await
}

async fn validate_image_url(uri: &str) -> Result<(), AcpError> {
    let url = reqwest::Url::parse(uri)
        .map_err(|_| AcpError::protocol("The remote image URL is invalid."))?;
    crate::remote_image::network::validated_client(&url)
        .await
        .map_err(|_| AcpError::protocol("The remote image URL is not accessible."))?;
    Ok(())
}

async fn download_image(
    uri: String,
    local_path: Option<String>,
) -> Result<PromptInputBlock, AcpError> {
    let downloaded = crate::remote_image::network::download(
        &uri,
        crate::acp::delegation::image_loader::MAX_IMAGE_BYTES,
    )
    .await
    .map_err(|_| AcpError::protocol("The remote image could not be loaded."))?;
    let detected = crate::acp::delegation::image_format::detect_mime(&downloaded.bytes)
        .ok_or_else(|| AcpError::protocol("The remote image format is invalid."))?;
    Ok(PromptInputBlock::Image {
        data: STANDARD.encode(downloaded.bytes),
        mime_type: detected.to_string(),
        uri: None,
        local_path,
    })
}
