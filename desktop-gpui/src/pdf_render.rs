#[path = "pdf_worker.rs"]
mod worker;
use base64::Engine;
use serde::Deserialize;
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
#[derive(Deserialize)]
struct Output {
    pages: usize,
    width: f32,
    height: f32,
    png: String,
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
        let bytes = self.request(&request, cancel, identity)?;
        decode_page(&bytes)
    }
}

fn decode_page(bytes: &[u8]) -> Result<Page, String> {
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
    let png = base64::engine::general_purpose::STANDARD
        .decode(parsed.png)
        .map_err(|_| "PDF 页面图片无效")?;
    Ok(Page {
        pages: parsed.pages,
        sizes: parsed.sizes,
        png,
    })
}
