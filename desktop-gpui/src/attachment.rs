use crate::service::Service;
use gpui_kit::component::input::InlineToken;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{collections::HashMap, path::PathBuf, sync::Arc};

pub(crate) type Payloads = HashMap<String, Arc<Value>>;
const PREFIX: &str = "attachment:";
const CLIPBOARD_PREFIX: &str = "iyw-gpui-clipboard-";
#[path="attachment_file.rs"] mod file;
#[derive(Clone, Deserialize, Serialize)]
pub(crate) struct Attachment {
    pub id: String,
    pub name: String,
    pub path: String,
    pub source: String,
    pub image: bool,
    #[serde(default)]
    pub directory: bool,
}

#[derive(Default)]
pub(crate) struct ClipboardImages(Vec<PathBuf>);

impl ClipboardImages {
    pub(crate) fn save(&mut self, image: &gpui_kit::Image) -> Result<PathBuf, String> {
        use std::io::Write;
        if image.bytes.is_empty() {
            return Err("剪贴板图片为空".into());
        }
        let path = std::env::temp_dir().join(format!(
            "{CLIPBOARD_PREFIX}{}.{}", uuid::Uuid::new_v4(), image.format.extension()
        ));
        let error = |e| format!("暂存剪贴板图片失败：{e}");
        let mut file = std::fs::File::create_new(&path).map_err(error)?;
        self.0.push(path.clone());
        file.write_all(&image.bytes).map_err(error)?;
        Ok(path)
    }
}

impl Drop for ClipboardImages {
    fn drop(&mut self) {
        for path in &self.0 {
            let _ = std::fs::remove_file(path);
        }
    }
}
impl Attachment {
    pub fn read(token: &InlineToken) -> Option<Self> {
        serde_json::from_str(token.id().strip_prefix(PREFIX)?).ok()
    }
    pub fn token(&self) -> Result<InlineToken, String> {
        let id = serde_json::to_string(self).map_err(|e| e.to_string())?;
        Ok(
            InlineToken::new(format!("{PREFIX}{id}"), format!("[{}]", self.name))
                .with_label(self.name.clone()),
        )
    }
    pub fn prompt(&self) -> String {
        let mut path = self.path.replace(['\r', '\n'], " ");
        if self.directory && !path.ends_with(['/', '\\']) {
            path.push(std::path::MAIN_SEPARATOR);
        }
        let fence = "`".repeat(path.split(|c| c != '`').map(str::len).max().unwrap_or(0) + 1);
        let pad = if path.starts_with(['`', ' ']) || path.ends_with(['`', ' ']) {
            " "
        } else {
            ""
        };
        let kind = if self.directory { "directory" } else { "file" };
        format!("Local {kind} path (use filesystem tools, not MCP resources): {fence}{pad}{path}{pad}{fence}")
    }
}
pub(crate) fn prepare(
    api: &Service,
    path: PathBuf,
    context: &Value,
) -> Result<(Attachment, Option<Arc<Value>>), String> {
    if !path.is_file() {
        return Err("请选择文件，文件夹不能作为上传附件".into());
    }
    let original = path.to_string_lossy().into_owned();
    let extension = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let image = matches!(
        extension.as_str(),
        "png" | "jpg" | "jpeg" | "webp" | "gif" | "bmp" | "tiff" | "tif" | "avif"
    );
    let (prepared, file_payload) = if image {
        (api.call::<Value>(
            "prepare_chat_image",
            json!({"path":original,"chatDir":null,"sessionId":context["sessionId"],"resourceContext":context["resourceContext"]}),
        )?, None)
    } else {
        let (local,payload)=file::prepare(api,&path,context)?;
        (json!({"path":local}),payload)
    };
    let name = path
        .file_name()
        .ok_or("文件名无效")?
        .to_string_lossy()
        .into_owned();
    let stored_image_path = image.then(|| prepared["localPath"].as_str()
        .filter(|path| !path.is_empty())
        .map(PathBuf::from)).flatten();
    let attachment_path = stored_image_path.as_ref().map_or_else(
        || original.clone(), |path| path.to_string_lossy().into_owned());
    let attachment = Attachment {
        id: uuid::Uuid::new_v4().to_string(),
        name,
        source: attachment_path.clone(),
        directory: false,
        image,
        path: if image {
            attachment_path
        } else {
            prepared["path"].as_str().ok_or("附件返回路径缺失")?.into()
        },
    };
    let payload = if image {
        let local = prepared["localPath"]
            .as_str()
            .filter(|p| !p.is_empty())
            .ok_or("图片缺少已准备的本地文件")?;
        let data = prepared["data"].as_str().unwrap_or("");
        let uri = prepared["url"].as_str();
        if data.is_empty() && uri.is_none() {
            return Err("图片准备未返回可发送的数据".into());
        }
        Some(Arc::new(
            json!({"type":"image","uri":uri,"mime_type":prepared["mimeType"],"local_path":local}),
        ))
    } else {
        file_payload
    };
    Ok((attachment, payload))
}

// 已准备的图片由后端落盘。草稿和重试保存引用，仅在发送边界读取内联字节。
pub(crate) const MAX_IMAGE_BYTES: u64 = 32 * 1024 * 1024;

pub(crate) fn wire_blocks(api: &Service, mut blocks: Vec<Value>) -> Result<Vec<Value>, String> {
    for block in &mut blocks {
        if block["type"] != "image" {
            continue;
        }
        // 编辑重发的失败回执可以直接携带原图，不依赖本机临时路径。
        if block["data"].as_str().is_some_and(|data| !data.is_empty()) {
            continue;
        }
        let data = if block["uri"].is_string() {
            String::new()
        } else {
            let encoded: String = api.call(
                "read_file_base64",
                json!({
                    "path":block["local_path"], "maxBytes":MAX_IMAGE_BYTES
                }),
            )?;
            if encoded.is_empty() {
                return Err("图片附件已失效，请重新添加".into());
            }
            encoded
        };
        block["data"] = data.into();
    }
    Ok(blocks)
}
