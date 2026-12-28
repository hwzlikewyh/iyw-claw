#[path = "pdf_native.rs"]
mod native;
#[path = "pdf_worker.rs"]
mod worker;
pub(crate) use native::run_worker;
use serde::{Deserialize, Serialize};
use std::{
    path::Path,
    sync::{atomic::AtomicBool, Arc},
};
pub(super) use worker::Renderer;
const RENDER_WIDTH: u32 = 1600;
pub(super) const PASSWORD_REQUIRED: &str = "PDF 需要密码，请输入密码后重新加载";

pub(super) struct Page {
    pub pages: usize,
    pub sizes: Vec<[f32; 2]>,
    pub png: Vec<u8>,
}
#[derive(Deserialize, Serialize)]
struct Output {
    pages: usize,
    width: f32,
    height: f32,
    #[serde(rename = "pngBytes")]
    png_bytes: usize,
    #[serde(default)]
    sizes: Vec<[f32; 2]>,
}

impl Renderer {
    pub(super) fn shutdown(&self) {
        self.stop();
    }
    pub(super) fn render(
        &self,
        (path, identity): (&Path, Option<&super::cache::Identity>),
        (page, password, metadata): (usize, &str, bool),
        cancel: Arc<AtomicBool>,
    ) -> Result<Page, String> {
        let request = serde_json::to_vec(&serde_json::json!({
            "path":path, "page":page, "width":RENDER_WIDTH, "password":password, "metadata":metadata
        }))
        .map_err(|e| e.to_string())?;
        self.request(&request, cancel, identity)
    }
}

const MAX_PNG_BYTES: usize = 18 * 1024 * 1024;

fn decode_page(bytes: &[u8], reader: &mut impl std::io::Read) -> Result<Page, String> {
    let value: serde_json::Value = serde_json::from_slice(bytes).map_err(|_| "PDF 渲染结果无效")?;
    if value["error"].is_string() {
        if value["passwordRequired"] == true {
            return Err(PASSWORD_REQUIRED.into());
        }
        return Err(value["error"]
            .as_str()
            .unwrap_or("无法读取 PDF，请检查文件内容")
            .into());
    }
    let parsed: Output = serde_json::from_value(value).map_err(|_| "PDF 渲染结果无效")?;
    if parsed.pages == 0
        || !parsed.width.is_finite()
        || !parsed.height.is_finite()
        || parsed.width <= 0.
        || parsed.height <= 0.
    {
        return Err("PDF 页面尺寸无效".into());
    }
    if !parsed.sizes.is_empty()
        && (parsed.sizes.len() != parsed.pages
            || parsed
                .sizes
                .iter()
                .flatten()
                .any(|v| !v.is_finite() || *v <= 0.))
    {
        return Err("PDF 页面尺寸列表无效".into());
    }
    if !(1..=MAX_PNG_BYTES).contains(&parsed.png_bytes) {
        return Err("PDF 页面图片大小无效".into());
    }
    let mut png = vec![0; parsed.png_bytes];
    reader
        .read_exact(&mut png)
        .map_err(|_| "PDF 页面图片读取不完整")?;
    if !png.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Err("PDF 页面图片无效".into());
    }
    Ok(Page {
        pages: parsed.pages,
        sizes: parsed.sizes,
        png,
    })
}
