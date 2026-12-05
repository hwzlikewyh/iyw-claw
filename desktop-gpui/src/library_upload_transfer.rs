use super::*;
use base64::{engine::general_purpose::STANDARD, Engine};
use std::{
    fs::File,
    io::{Read, Seek, SeekFrom},
    path::Path,
};
const CHUNK: usize = 512 * 1024;

pub(super) fn validate(path: PathBuf) -> UploadFile {
    let info = std::fs::metadata(&path);
    let size = info.as_ref().map_or(0, |v| v.len());
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy())
        .unwrap_or_default();
    let error = if !info.as_ref().is_ok_and(|m| m.is_file()) {
        "请选择普通文件".into()
    } else if size == 0 {
        "不支持空文件。".into()
    } else if name.chars().count() > 180
        || name
            .chars()
            .any(|c| c.is_control() || matches!(c, '/' | '\\'))
    {
        "文件名不能超过 180 个字符。".into()
    } else {
        match limit(&path) {
            None => "不支持此文件格式。".into(),
            Some(max) if size > max => format!("文件超过 {} MB 限制。", max / (1024 * 1024)),
            _ => image_rule(&path),
        }
    };
    UploadFile {
        id: uuid::Uuid::new_v4().to_string(),
        path,
        size,
        modified: info.ok().and_then(|m| m.modified().ok()),
        phase: if error.is_empty() { "ready" } else { "invalid" }.into(),
        progress: 0,
        error,
        cancel: Default::default(),
    }
}
fn image_rule(path: &Path) -> String {
    #[cfg(target_os = "windows")]
    if let Ok((w, h)) = image::ImageReader::open(path)
        .and_then(|r| r.with_guessed_format())
        .map_err(|_| ())
        .and_then(|r| r.into_dimensions().map_err(|_| ()))
    {
        let ratio = w as f64 / h as f64;
        if w < 10 || h < 10 || w > 6000 || h > 6000 || !(0.01..=100.).contains(&ratio) {
            return "图片宽高需在 10–6000 像素，宽高比需在 1:100–100:1。".into();
        }
    }
    String::new()
}
pub(super) fn run(
    api: &Service,
    target: &Value,
    (row, send): (&UploadFile, async_channel::Sender<Value>),
) -> Result<(), String> {
    let reference = json!({"scope":target["scope"],"uploadId":row.id});
    let file = File::open(&row.path).map_err(|e| e.to_string())?;
    let metadata = file.metadata().map_err(|e| e.to_string())?;
    if metadata.len() != row.size || metadata.modified().ok() != row.modified {
        return Err("文件已变化，请重新选择".into());
    }
    let status = resume(api, target, (row, &reference))?;
    let result = transfer(api, (&reference, row, send), (file, status));
    if result.is_ok() || row.cancel.load(Ordering::Acquire) {
        if let Err(e) = api.call::<Value>("knowledge_upload_abort", json!({"input":reference})) {
            eprintln!("释放知识库上传会话失败：{e}");
        }
    }
    result
}
fn resume(
    api: &Service,
    target: &Value,
    (row, reference): (&UploadFile, &Value),
) -> Result<Value, String> {
    if row.cancel.load(Ordering::Acquire) {
        return Err("上传已取消".into());
    }
    let (status, bytes) =
        api.response_bytes("knowledge_upload_status", json!({"input":reference}))?;
    if status == 200 {
        return serde_json::from_slice(&bytes).map_err(|_| "上传状态格式无效".into());
    }
    if status != 404 {
        return Err(format!("读取上传状态失败，HTTP {status}"));
    }
    let input = json!({"scope":target["scope"],"category":target["category"],"folderId":target["folderId"],
        "uploadId":row.id,"fileName":row.path.file_name().unwrap_or_default().to_string_lossy(),"mimeType":"","expectedBytes":row.size});
    api.call("knowledge_upload_begin", json!({"input":input}))
}
fn transfer(
    api: &Service,
    (reference, row, send): (&Value, &UploadFile, async_channel::Sender<Value>),
    (mut file, mut status): (File, Value),
) -> Result<(), String> {
    if status["phase"] == "receiving" {
        let mut offset = status["receivedBytes"].as_u64().unwrap_or(0);
        if offset > row.size {
            return Err("上传偏移超出文件长度".into());
        }
        file.seek(SeekFrom::Start(offset))
            .map_err(|e| e.to_string())?;
        let mut buffer = vec![0; CHUNK];
        while offset < row.size {
            if row.cancel.load(Ordering::Acquire) {
                return Err("上传已取消".into());
            }
            let n = file.read(&mut buffer).map_err(|e| e.to_string())?;
            if n == 0 {
                return Err("读取文件时提前到达结尾".into());
            }
            let mut input = reference.clone();
            input["offset"] = json!(offset);
            input["dataBase64"] = json!(STANDARD.encode(&buffer[..n]));
            status = api.call("knowledge_upload_append", json!({"input":input}))?;
            offset += n as u64;
            if status["receivedBytes"].as_u64() != Some(offset) {
                return Err("上传进度和后端不一致".into());
            }
            let _ = send.try_send(status.clone());
        }
    }
    if row.cancel.load(Ordering::Acquire) {
        return Err("上传已取消".into());
    }
    if matches!(status["phase"].as_str(), Some("receiving" | "failed")) {
        status = api.call("knowledge_upload_start", json!({"input":reference}))?;
    }
    loop {
        if row.cancel.load(Ordering::Acquire) {
            return Err("上传已取消".into());
        }
        let _ = send.try_send(status.clone());
        match status["phase"].as_str() {
            Some("complete") => return Ok(()),
            Some("uploading" | "registering") => {}
            _ => return Err(status["error"].as_str().unwrap_or("上传未完成").into()),
        }
        std::thread::sleep(Duration::from_secs(1));
        status = api.call("knowledge_upload_status", json!({"input":reference}))?;
    }
}
pub(super) fn limit(path: &Path) -> Option<u64> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    let mib = match ext.as_str() {
        "pdf" | "csv" | "xlsx" | "jsonl" | "bitable" => 1024,
        "doc" | "docx" | "epub" | "html" | "htm" => 350,
        "ppt" | "pptx" => 200,
        "md" | "markdown" | "txt" | "vtt" => 10,
        "mp4" | "mkv" | "avi" | "mov" | "wmv" => 512,
        "jpg" | "jpeg" | "png" | "webp" | "bmp" | "tiff" | "ico" | "dib" | "icns" | "sgi"
        | "jp2" => 8,
        _ => return None,
    };
    Some(mib * 1024 * 1024)
}
