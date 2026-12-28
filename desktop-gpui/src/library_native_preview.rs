use super::*;
use std::io::{Read, Write};

pub(super) const CASE_TEXT_LIMIT: u64 = 2 * 1024 * 1024;
const COPY_CHUNK: usize = 64 * 1024;
const MAX_PDF_BYTES: u64 = 256 * 1024 * 1024;
const MAX_IMAGE_BYTES: u64 = 20 * 1024 * 1024;
const TIMEOUT: Duration = Duration::from_secs(110);
const READ_TIMEOUT: Duration = Duration::from_secs(15);

pub(super) enum Loaded {
    Text(crate::preview::Document),
    Pixels(Arc<RenderImage>),
    File(tempfile::TempPath),
}

pub(super) fn fetch(
    api: Service,
    (url, ext, title): (url::Url, String, String),
    (cancelled, renderer, text_limit): (Arc<AtomicBool>, SvgRenderer, u64),
) -> Result<Loaded, String> {
    check(&cancelled)?;
    if ext == "pdf" {
        return pdf(api, url, &cancelled);
    }
    let mut reply = response(url)?;
    let mut reader = reply.body_mut().as_reader();
    match ext.as_str() {
        "txt" | "md" | "markdown" | "csv" | "tsv" => {
            let mut bytes = Vec::new();
            copy(&mut reader, &mut bytes, (&cancelled, text_limit))?;
            let source = String::from_utf8(bytes).map_err(|_| "文件需要使用 UTF-8 编码")?;
            crate::preview::Document::from_text(title.into(), ext, source).map(Loaded::Text)
        }
        "png" | "jpg" | "jpeg" | "webp" => {
            let mut bytes = Vec::new();
            copy(&mut reader, &mut bytes, (&cancelled, MAX_IMAGE_BYTES))?;
            let original = crate::account_data::raster_image(bytes).ok_or("图片格式无法预览")?;
            original
                .to_image_data(renderer)
                .map(Loaded::Pixels)
                .map_err(|_| "图片数据无法解码".into())
        }
        _ => stage(&mut reader, &ext, (&cancelled, MAX_IMAGE_BYTES)),
    }
}

fn pdf(api: Service, url: url::Url, cancelled: &AtomicBool) -> Result<Loaded, String> {
    use iyw_claw_lib::preview_resources::PreviewResource;
    let lease: PreviewResource =
        api.call("open_url_preview_resource", json!({"url":url.as_str()}))?;
    let result = (|| {
        check(cancelled)?;
        if lease.size > MAX_PDF_BYTES
            || lease.url != format!("/api/preview_resource/{}/file", lease.id)
        {
            return Err("PDF 超过预览上限或地址无效".into());
        }
        let address = url::Url::parse(&api.origin)
            .and_then(|base| base.join(&lease.url))
            .map_err(|_| "文件预览地址无效")?;
        let mut reply = response(address)?;
        let limit = if lease.size > 0 {
            lease.size
        } else {
            MAX_PDF_BYTES
        };
        stage(&mut reply.body_mut().as_reader(), "pdf", (cancelled, limit)).and_then(|file| {
            if let Loaded::File(path) = &file {
                let size = std::fs::metadata(path).map_err(|e| e.to_string())?.len();
                if size == 0 || (lease.size > 0 && size != lease.size) {
                    return Err("PDF 未完整下载，请重试".into());
                }
            }
            Ok(file)
        })
    })();
    // 系统 PDF 阅读器只依赖本地文件，流结束或取消后立即交还后端租约。
    if api
        .call::<Value>("close_preview_resource", json!({"id":lease.id}))
        .is_err()
    {
        eprintln!("知识库预览释放失败，等待租约到期");
    }
    result
}

fn response(url: url::Url) -> Result<ureq::http::Response<ureq::Body>, String> {
    let reply = ureq::get(url.as_str())
        .header("Accept-Encoding", "identity")
        .config()
        .max_redirects(0)
        .timeout_global(Some(TIMEOUT))
        .timeout_per_read(Some(READ_TIMEOUT))
        .build()
        .call()
        .map_err(|e| match e {
            ureq::Error::StatusCode(code) => format!("下载预览失败，HTTP {code}"),
            _ => "下载预览文件失败，请重试".into(),
        })?;
    if reply.status().as_u16() != 200 {
        return Err(format!("下载预览失败，HTTP {}", reply.status().as_u16()));
    }
    Ok(reply)
}

fn check(cancelled: &AtomicBool) -> Result<(), String> {
    if cancelled.load(Ordering::Acquire) {
        return Err("预览已关闭".into());
    }
    Ok(())
}

fn stage(input: &mut impl Read, ext: &str, limits: (&AtomicBool, u64)) -> Result<Loaded, String> {
    let mut file = tempfile::Builder::new()
        .prefix("iyw-library-")
        .suffix(&format!(".{ext}"))
        .tempfile()
        .map_err(|e| e.to_string())?;
    copy(input, &mut file, limits)?;
    Ok(Loaded::File(file.into_temp_path()))
}

fn copy(
    input: &mut impl Read,
    out: &mut impl Write,
    (cancelled, limit): (&AtomicBool, u64),
) -> Result<(), String> {
    let mut buffer = vec![0; COPY_CHUNK];
    let mut total = 0;
    loop {
        check(cancelled)?;
        let count = input
            .read(&mut buffer)
            .map_err(|_| "读取预览内容失败，请重试")?;
        if count == 0 {
            break;
        }
        total += count as u64;
        if total > limit {
            return Err(format!("预览上限为 {} KiB", limit / 1024));
        }
        out.write_all(&buffer[..count]).map_err(|e| e.to_string())?;
    }
    check(cancelled)
}

impl Document {
    pub(super) fn mount(
        &mut self,
        data: Loaded,
        w: &mut Window,
        cx: &mut App,
    ) -> Result<Body, String> {
        match data {
            Loaded::Text(doc) => doc.mount(w, cx).map(Body::Text),
            Loaded::Pixels(image) => Ok(Body::Pixels(image)),
            Loaded::File(file) => {
                let path = file.to_path_buf();
                self.copy = Some(file);
                #[cfg(windows)]
                if path.extension().is_some_and(|ext| ext == "pdf") {
                    return Ok(Body::Pdf(crate::native_pdf::Pdf::open(path, w, cx)));
                }
                Ok(Body::Image(path, RetainAllImageCache::new(cx)))
            }
        }
    }

    pub(super) fn release_pixels(&mut self, cx: &mut App) {
        if let Body::Pixels(image) = &self.body {
            cx.drop_image(image.clone(), None);
        }
    }
}
