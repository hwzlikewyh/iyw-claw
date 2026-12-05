use super::*;
const MAX_FILE_BYTES: u64 = 100 * 1024 * 1024;

pub(super) fn prepare(
    api: &Service,
    path: &std::path::Path,
    context: &Value,
) -> Result<(String, Option<Arc<Value>>), String> {
    let metadata = path.metadata().map_err(|e| format!("无法读取附件：{e}"))?;
    if metadata.len() > MAX_FILE_BYTES {
        return Err("附件超过 100 MiB，请分批或压缩后添加".into());
    }
    let staged = api.upload_attachment(path)?;
    let local = staged["path"]
        .as_str()
        .filter(|s| !s.is_empty())
        .ok_or("附件返回路径缺失")?
        .to_owned();
    let mime = mime(path);
    let prepared: Option<String> = api.call(
        "prepare_conversation_file",
        json!({
            "path":local,"mimeType":mime,"resourceContext":context["resourceContext"]
        }),
    )?;
    let Some(id) = prepared else {
        return Ok((local, None));
    };
    let uri = format!("fusion-file:{id}");
    if crate::fusion_file::id(&uri).is_none() {
        return Err("附件接口返回了无效的文件引用，请重新添加".into());
    }
    let name = path.file_name().ok_or("文件名无效")?.to_string_lossy();
    let text = crate::fusion_file::markdown(&name, &uri);
    Ok((local, Some(Arc::new(json!({"type":"text","text":text})))))
}
fn mime(path: &std::path::Path) -> &'static str {
    match path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
        .as_str()
    {
        "pdf" => "application/pdf",
        "doc" => "application/msword",
        "docx" => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        "xls" => "application/vnd.ms-excel",
        "xlsx" => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        "ppt" => "application/vnd.ms-powerpoint",
        "pptx" => "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        "txt" | "log" => "text/plain",
        "md" | "markdown" => "text/markdown",
        "csv" => "text/csv",
        "json" | "jsonl" => "application/json",
        "html" | "htm" => "text/html",
        "mp3" => "audio/mpeg",
        "wav" => "audio/wav",
        "m4a" => "audio/mp4",
        "mp4" => "video/mp4",
        _ => "application/octet-stream",
    }
}
