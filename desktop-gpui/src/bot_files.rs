use crate::attachment::Attachment;
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};
use std::{path::PathBuf, sync::Arc};
const MAX_FILE: u64 = 12 * 1024 * 1024;

pub(crate) fn prepare(path: PathBuf) -> Result<(Attachment, Option<Arc<Value>>), String> {
    let name = path.file_name().ok_or("文件名无效")?.to_string_lossy().into_owned();
    let source = path.to_string_lossy().into_owned();
    let mime = match path.extension().and_then(|s| s.to_str()).unwrap_or_default().to_ascii_lowercase().as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "gif" => "image/gif",
        "bmp" => "image/bmp",
        "txt" => "text/plain",
        "md" => "text/markdown",
        "csv" => "text/csv",
        "json" => "application/json",
        "pdf" => "application/pdf",
        _ => "application/octet-stream",
    };
    let bytes = read(&path)?;
    let image = mime.starts_with("image/");
    let block = if image {
        json!({"type":"image","mime_type":mime,"data":STANDARD.encode(bytes)})
    } else {
        resource(bytes, mime)
    };
    let file = Attachment {
        id: uuid::Uuid::new_v4().to_string(),
        name,
        path: source.clone(),
        source,
        image,
        directory: false,
    };
    Ok((file, Some(Arc::new(block))))
}
fn resource(bytes: Vec<u8>, mime: &str) -> Value {
    let mut block = json!({"type":"resource","uri":"iyw-claw://embedded/bot-group","mime_type":mime});
    if mime.starts_with("text/") || mime == "application/json" {
        if let Ok(text) = std::str::from_utf8(&bytes) {
            block["text"] = text.into();
            return block;
        }
    }
    block["blob"] = STANDARD.encode(bytes).into();
    block
}
fn read(path: &std::path::Path) -> Result<Vec<u8>, String> {
    use std::io::Read;
    let file = std::fs::File::open(path).map_err(|e| format!("无法打开附件：{e}"))?;
    if !file.metadata().is_ok_and(|m| m.is_file() && m.len() <= MAX_FILE) {
        return Err("请选择不超过 12 MiB 的普通文件。".into());
    }
    let mut bytes = Vec::new();
    file.take(MAX_FILE + 1).read_to_end(&mut bytes).map_err(|e| format!("读取附件失败：{e}"))?;
    if bytes.len() as u64 > MAX_FILE {
        return Err("附件超过 12 MiB。".into());
    }
    Ok(bytes)
}
