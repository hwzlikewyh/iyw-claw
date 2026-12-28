use base64::Engine;
use serde::Deserialize;
use std::{
    collections::BTreeMap,
    io::Read,
    path::{Path, PathBuf},
    sync::{atomic::AtomicBool, Arc},
};

const MAX_HTML_BYTES: u64 = 100 * 1024 * 1024;
const MAX_ASSET_BYTES: u64 = 64 * 1024 * 1024;
#[path = "html_document_cache.rs"]
mod cache;

const ORIGIN: &str = "iywhtml://localhost/";

pub(super) struct Source {
    pub(super) root: Option<PathBuf>,
    files: BTreeMap<String, Vec<u8>>,
    pub entries: Vec<String>,
    identity: Option<cache::Identity>,
}

impl Source {
    pub fn load(
        (path, root): (&Path, Option<&Path>),
        cancel: Arc<AtomicBool>,
        recent: Option<Arc<Self>>,
    ) -> Result<Arc<Self>, String> {
        let zip = path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("zip"));
        let input = path;
        let path = path.canonicalize().map_err(|e| e.to_string())?;
        let metadata = std::fs::metadata(&path).map_err(|e| e.to_string())?;
        let identity = cache::Identity::new(&path, &metadata);
        if zip {
            if let Some(source) = recent.filter(|s| s.unchanged(&identity, None)) {
                return Ok(source);
            }
            let mut bundle = Self::bundle(input, cancel)?;
            bundle.identity = identity;
            return Ok(Arc::new(bundle));
        }
        let directory = path.parent().ok_or("无法定位 HTML 所在文件夹")?.to_owned();
        if !metadata.is_file() || metadata.len() > MAX_HTML_BYTES {
            return Err("HTML 文件超过预览大小限制".into());
        }
        let root = root
            .and_then(|root| root.canonicalize().ok())
            .filter(|root| path.starts_with(root))
            .unwrap_or(directory);
        if let Some(source) = recent.filter(|s| s.unchanged(&identity, Some(&root))) {
            return Ok(source);
        }
        let entry = path
            .strip_prefix(&root)
            .map_err(|_| "HTML 文件不在预览范围内")?
            .to_string_lossy()
            .replace('\\', "/");
        // 两种模式共用同一份入口内容，关联的样式、脚本和图片仍按需读取。
        let mut files = BTreeMap::new();
        if metadata.len() <= super::reader::READING_LIMIT {
            let bytes = read(&path, super::reader::READING_LIMIT)?;
            files.insert(entry.clone(), bytes);
        }
        Ok(Arc::new(Self {
            root: Some(root),
            identity,
            files,
            entries: vec![entry],
        }))
    }

    fn bundle(path: &Path, cancel: Arc<AtomicBool>) -> Result<Self, String> {
        #[derive(Deserialize)]
        struct Entry {
            path: String,
            data: String,
        }
        #[derive(Deserialize)]
        struct Bundle {
            files: Vec<Entry>,
        }
        let request = serde_json::to_vec(&serde_json::json!({"path":path})).map_err(|e| e.to_string())?;
        let (status, bytes) = crate::preview_worker::run(
            (include_str!("html_bundle.ps1"), 96 * 1024 * 1024),
            &request,
            cancel,
        )?;
        if !status.success() {
            let error: serde_json::Value = serde_json::from_slice(&bytes).unwrap_or_default();
            return Err(error["error"].as_str().unwrap_or("无法读取 HTML 压缩包").into());
        }
        let bundle: Bundle = serde_json::from_slice(&bytes).map_err(|_| "压缩包预览结果无效")?;
        let mut files = BTreeMap::new();
        for entry in bundle.files {
            let value = base64::engine::general_purpose::STANDARD
                .decode(entry.data)
                .map_err(|_| "压缩包文件内容无效")?;
            files.insert(entry.path, value);
        }
        Self::from_bundle(files)
    }

    fn from_bundle(files: BTreeMap<String, Vec<u8>>) -> Result<Self, String> {
        let mut entries: Vec<_> = files.keys().filter(|name| is_html(name)).cloned().collect();
        if entries.is_empty() {
            return Err("压缩包中没有可预览的 HTML 文件".into());
        }
        entries.sort_by_key(|name| {
            (
                !name
                    .rsplit('/')
                    .next()
                    .is_some_and(|s| s.eq_ignore_ascii_case("index.html")),
                name.len(),
            )
        });
        Ok(Self {
            root: None,
            identity: None,
            files,
            entries,
        })
    }

    pub fn url(entry: &str) -> String {
        let mut url = url::Url::parse(ORIGIN).expect("constant preview origin");
        url.path_segments_mut()
            .expect("preview path")
            .extend(entry.split('/'));
        url.to_string()
    }

    pub(super) fn reader_available(&self, limit: u64) -> bool {
        self.reader_bytes(limit).is_some()
    }

    pub(super) fn reader_bytes(&self, limit: u64) -> Option<&[u8]> {
        let [entry] = self.entries.as_slice() else { return None };
        let bytes = self.files.get(entry)?;
        (bytes.len() as u64 <= limit).then_some(bytes.as_slice())
    }

    pub fn resource(&self, uri: &str) -> Result<(Vec<u8>, &'static str), String> {
        let url = url::Url::parse(uri).map_err(|_| "预览资源地址无效")?;
        let path = decode_path(url.path())?;
        let mime = mime(&path);
        if let Some(bytes) = self.files.get(&path) {
            return Ok((bytes.clone(), mime));
        }
        let bytes = match &self.root {
            Some(root) => {
                let target = root.join(&path).canonicalize().map_err(|e| e.to_string())?;
                if !target.starts_with(root) {
                    return Err("资源超出 HTML 所在文件夹".into());
                }
                read(
                    &target,
                    if is_html(&path) {
                        MAX_HTML_BYTES
                    } else {
                        MAX_ASSET_BYTES
                    },
                )?
            }
            None => return Err("压缩包中未找到资源".into()),
        };
        Ok((bytes, mime))
    }
}

fn read(path: &Path, limit: u64) -> Result<Vec<u8>, String> {
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let info = file.metadata().map_err(|e| e.to_string())?;
    if !info.is_file() || info.len() > limit {
        return Err("文件超过预览大小限制".into());
    }
    let mut bytes = Vec::with_capacity(info.len() as usize);
    file.take(limit + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > limit {
        return Err("文件超过预览大小限制".into());
    }
    Ok(bytes)
}

fn decode_path(path: &str) -> Result<String, String> {
    let mut bytes = Vec::new();
    let mut input = path.trim_start_matches('/').bytes();
    while let Some(byte) = input.next() {
        if byte != b'%' {
            bytes.push(byte);
            continue;
        }
        let mut hex = || {
            input
                .next()
                .and_then(|c| (c as char).to_digit(16))
                .ok_or("资源路径编码无效")
        };
        bytes.push((hex()? * 16 + hex()?) as u8);
    }
    let path = String::from_utf8(bytes).map_err(|_| "资源路径编码无效")?;
    if path.contains(['\\', ':', '\0']) || path.split('/').any(|p| matches!(p, ".." | "." | "")) {
        return Err("资源路径无效".into());
    }
    Ok(path)
}

fn is_html(name: &str) -> bool {
    matches!(
        name.rsplit('.')
            .next()
            .unwrap_or("")
            .to_ascii_lowercase()
            .as_str(),
        "html" | "htm"
    )
}

fn mime(name: &str) -> &'static str {
    match name
        .rsplit('.')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase()
        .as_str()
    {
        "html" | "htm" => "text/html; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "json" => "application/json",
        "webmanifest" => "application/manifest+json",
        "wasm" => "application/wasm",
        "bmp" => "image/bmp",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "avif" => "image/avif",
        "ico" => "image/x-icon",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "ttf" => "font/ttf",
        "otf" => "font/otf",
        "eot" => "application/vnd.ms-fontobject",
        "mp4" => "video/mp4",
        "webm" => "video/webm",
        "ogv" => "video/ogg",
        "vtt" => "text/vtt; charset=utf-8",
        "ogg" | "oga" => "audio/ogg",
        "m4a" => "audio/mp4",
        "mp3" => "audio/mpeg",
        "wav" => "audio/wav",
        _ => "application/octet-stream",
    }
}
