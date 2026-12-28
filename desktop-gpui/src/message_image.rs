use crate::{
    account_data::{decode_image, raster_image},
    service::Service,
};
use gpui_kit::{Image, ImageFormat, RenderImage, SvgRenderer};
use serde_json::{json, Value};
use std::sync::Arc;
use url::Url;

#[path = "message_image_tile.rs"]
mod tile;
pub(crate) use tile::{picture_tile, PictureHost};

#[path = "message_image_live.rs"]
mod live;
pub(crate) use live::output as tool_output;
#[path = "message_image_metadata.rs"]
mod metadata;
#[path = "message_image_save.rs"]
mod save;
#[cfg(windows)]
pub(crate) use save::write_image;

#[path = "message_image_viewer.rs"]
mod viewer;

#[derive(Clone)]
pub(super) struct LoadedPicture {
    original: Arc<Image>,
    pub(crate) render: Arc<RenderImage>,
}

const CARD_RADIUS: f32 = 8.;

const ASSET_PREFIX: &str = "iyw-claw://display-assets/";

#[derive(PartialEq)]
enum Source {
    Attachment(std::path::PathBuf),
    Asset(String),
    Remote(String),
    Inline(String),
    Archived(Arc<Image>),
    Missing,
}

#[derive(PartialEq)]
pub(crate) struct Picture {
    source: Source,
    pub name: String,
    pub caption: String,
    pub generated: bool,
    pub pending: bool,
    mime: String,
}

impl Picture {
    pub(crate) fn attachment(path: std::path::PathBuf, name: String, mime: String) -> Arc<Self> {
        Arc::new(Self { source: Source::Attachment(path), name, mime,
            caption: String::new(), generated: false, pending: false })
    }

    pub(crate) fn inline_bytes(&self) -> usize {
        match &self.source {
            Source::Inline(data) => data.len(),
            Source::Archived(image) => image.bytes.len(),
            _ => 0,
        }
    }

    // 仅在归档页的后台读取阶段调用，保留原始压缩图像，像素仍由可见卡片按需加载。
    pub(crate) fn compact_inline(
        &mut self,
        originals: &mut std::collections::HashMap<u64, Arc<Image>>,
    ) -> usize {
        use base64::{engine::general_purpose::STANDARD, Engine};
        let Source::Inline(data) = &self.source else { return 0 };
        let Ok(bytes) = STANDARD.decode(data) else { return 0 };
        let mut saved = data.len().saturating_sub(bytes.capacity());
        let Ok(mut original) = self.original(bytes) else { return 0 };
        let previous = originals.entry(original.id()).or_insert_with(|| original.clone());
        // ID 仅作索引。格式和字节完全一致才共享内容，图库中各自的图片位置仍然独立。
        if !Arc::ptr_eq(previous, &original) && *previous == original {
            saved = data.len();
            original = previous.clone();
        }
        self.source = Source::Archived(original);
        saved
    }

    pub(crate) fn has_content(&self) -> bool {
        !self.pending && !matches!(self.source, Source::Missing)
    }

    pub fn read(block: &Value) -> Arc<Self> {
        let generated = block["type"] == "image_generation";
        let image = if generated { &block["image"] } else { block };
        Self::from_image(
            image,
            (
                generated,
                block["revised_prompt"].as_str().unwrap_or_default(),
                image.is_null()
                    && matches!(block["status"].as_str(), Some("pending" | "in_progress")),
            ),
        )
    }

    fn from_image(image: &Value, (generated, caption, pending): (bool, &str, bool)) -> Arc<Self> {
        let uri = image["uri"].as_str().unwrap_or_default().trim();
        let mime = image["mime_type"].as_str().unwrap_or_default();
        let data = image["data"].as_str().unwrap_or_default();
        let source = Source::read(uri, data);
        let extension = mime
            .strip_prefix("image/")
            .unwrap_or("png")
            .split('+')
            .next()
            .unwrap_or("png");
        let name = Url::parse(uri)
            .ok()
            .filter(|url| matches!(url.scheme(), "http" | "https" | "file"))
            .and_then(|url| {
                url.path_segments()?
                    .next_back()
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned)
            })
            .unwrap_or_else(|| format!("image.{extension}"));
        Arc::new(Self {
            source,
            name,
            mime: mime.into(),
            generated,
            pending,
            caption: caption.into(),
        })
    }

    pub(crate) fn load(&self, api: Option<&Service>, renderer: SvgRenderer) -> Result<LoadedPicture, String> {
        let original = self.read_image(api)?;
        let render = original
            .to_image_data(renderer)
            .map_err(|_| "图片数据无法解码")?;
        Ok(LoadedPicture { original, render })
    }

    fn read_image(&self, api: Option<&Service>) -> Result<Arc<Image>, String> {
        let service = || api.ok_or("本地服务尚未连接");
        let bytes = match &self.source {
            Source::Attachment(path) => std::fs::read(path).map_err(|e| format!("读取图片失败：{e}"))?,
            Source::Asset(hash) => {
                service()?.request_bytes("read_display_asset", json!({"hash":hash}))?
            }
            Source::Remote(uri) => {
                service()?.request_bytes("fetch_remote_image", json!({"url":uri}))?
            }
            Source::Inline(data) => decode_image(data)?,
            Source::Archived(original) => return Ok(original.clone()),
            Source::Missing => return Err("图片内容不可用".into()),
        };
        self.original(bytes)
    }

    fn original(&self, bytes: Vec<u8>) -> Result<Arc<Image>, String> {
        if bytes.is_empty() {
            return Err("图片内容为空".into());
        }
        match self.mime.as_str() {
            "image/svg+xml" => Ok(Arc::new(Image::from_bytes(ImageFormat::Svg, bytes))),
            "image/bmp" => Ok(Arc::new(Image::from_bytes(ImageFormat::Bmp, bytes))),
            "image/ico" => Ok(Arc::new(Image::from_bytes(ImageFormat::Ico, bytes))),
            _ => raster_image(bytes).ok_or_else(|| String::from("图片格式无法预览")),
        }
    }
}
impl Source {
    fn read(uri: &str, data: &str) -> Self {
        if let Some(hash) = uri.strip_prefix(ASSET_PREFIX) {
            if hash.len() == 64
                && hash
                    .bytes()
                    .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
            {
                Source::Asset(hash.into())
            } else {
                Source::Missing
            }
        } else if Url::parse(uri).is_ok_and(|url| matches!(url.scheme(), "https" | "http")) {
            Source::Remote(uri.into())
        } else if let Some((_, encoded)) = uri
            .strip_prefix("data:image/")
            .and_then(|s| s.split_once(";base64,"))
        {
            Source::Inline(encoded.into())
        } else if !data.is_empty() {
            Source::Inline(data.into())
        } else {
            Source::Missing
        }
    }
}

impl Picture {
    pub(crate) fn artifact(kind:&str, path:&str, title:&str) -> Arc<Self> {
        let mime=match std::path::Path::new(title).extension().and_then(|e|e.to_str())
            .unwrap_or_default().to_ascii_lowercase().as_str() {
            "svg" => "image/svg+xml",
            "bmp" => "image/bmp",
            "ico" => "image/ico",
            _ => "",
        };
        let source=if kind=="url" { Source::read(path, "") }
            else { Source::Attachment(path.into()) };
        Arc::new(Self { source, name: title.to_owned(), mime:mime.into(),
            caption:String::new(), generated:false, pending:false })
    }
}

pub(crate) fn open_viewer(
    host:&PictureHost,
    picture:(Arc<Picture>,LoadedPicture),
    (w,cx):(&mut gpui_kit::Window, &mut gpui_kit::App)
) {
    viewer::open(host,picture,w,cx)
}

pub(crate) fn preview_attachment(
    owner: &gpui_kit::WeakEntity<crate::workspace::Workspace>,
    file: &crate::attachment::Attachment,
    path: &std::path::Path,
    w: &mut gpui_kit::Window,
    cx: &mut gpui_kit::App,
) {
    let Some(workspace) = owner.upgrade() else { return };
    let epoch = workspace.read(cx).epoch;
    let id = file.id.clone();
    let mime = workspace.read(cx).attachments.get(&id)
        .and_then(|p| p["mime_type"].as_str()).unwrap_or_default().to_owned();
    let source = Picture::attachment(path.into(), file.name.clone(), mime);
    let host = PictureHost { reading: false, api: workspace.read(cx).api.clone(),
        workspace: owner.clone(), gallery: Default::default() };
    let renderer = cx.svg_renderer().clone();
    let load = source.clone();
    let task = cx.background_executor().spawn(async move { load.load(None, renderer) });
    w.to_async(cx).spawn(async move |cx| {
        let result = task.await;
        let _ = cx.update(|w, cx| {
            let ws = workspace.read(cx);
            if ws.epoch != epoch || ws.dialog_count > 0 || !ws.draft.read(cx).tokens().iter().any(|span|
                crate::attachment::Attachment::read(span.token()).is_some_and(|f| f.id == id)) { return; }
            match result {
                Ok(image) => viewer::open(&host, (source,image), w, cx),
                Err(error) => workspace.update(cx, |s,cx| {s.status=error;cx.notify();}),
            }
        });
    }).detach();
}

pub(crate) fn annotate_browser(
    host: &PictureHost,
    picture: (Arc<Image>, Arc<RenderImage>),
    (w,cx): (&mut gpui_kit::Window,&mut gpui_kit::App),
) {
    let (original, render) = picture;
    let source = Arc::new(Picture {
        source: Source::Inline(String::new()),
        name: "browser-screenshot.png".into(),
        caption: String::new(),
        generated: false,
        pending: false,
        mime: "image/png".into(),
    });
    viewer::open_mode(host, (source, LoadedPicture {original,render}), (true,w,cx));
}
