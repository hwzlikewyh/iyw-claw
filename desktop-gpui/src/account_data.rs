use crate::service::Service;
use gpui_kit::{Image, ImageFormat};
use serde::Deserialize;
use serde_json::{json, Value};
use std::sync::Arc;

#[derive(Clone, Default, Deserialize)]
#[serde(default)]
pub struct Profile {
    pub logged_in: bool,
    pub nick_name: Option<String>,
    pub name: Option<String>,
    pub phone: Option<String>,
    pub avatar_url: Option<String>,
    pub user_id: Option<String>,
    pub org_name: Option<String>,
    pub org_code: Option<String>,
    pub org_list: Vec<AccountSpace>,
    pub business_credentials_pending: bool,
    pub balance_points: Option<f64>,
    pub balance_expiry_time: Option<String>,
    pub points_stale: bool,
    pub workspace_pending: bool,
}
#[derive(Clone, Default, Deserialize)]
#[serde(default)]
pub struct AccountSpace {
    pub org_code: String,
    pub name: String,
    pub org_flag: i32,
    pub enabled: bool,
    pub is_own_create: bool,
}
impl Profile {
    pub fn display(&self) -> &str {
        if !self.logged_in {
            return "未登录";
        }
        [&self.nick_name, &self.name, &self.phone]
            .into_iter()
            .flatten()
            .map(|s| s.trim())
            .find(|s| !s.is_empty())
            .unwrap_or("已登录")
    }
    pub fn points(&self) -> String {
        self.balance_points
            .map_or_else(|| "未知".into(), |n| format!("{n:.2}"))
    }
    pub fn avatar(&self) -> Option<&str> {
        if !self.logged_in {
            return None;
        }
        let url = self.avatar_url.as_deref().unwrap_or("").trim();
        let path = url
            .split('?')
            .next()
            .unwrap_or("")
            .trim_start_matches("https://account.iyw.cn/")
            .trim_start_matches('/');
        if url.is_empty() || path == "static/avatar/default.png" {
            Some("https://chdesign.oss-cn-shanghai.aliyuncs.com/static/avatar/default.png?x-oss-process=image/resize,m_mfit,h_35")
        } else {
            Some(url)
        }
    }
}

#[derive(Deserialize)]
pub struct Scan {
    pub qrcode_url: String,
    pub qr_token: String,
}

impl Service {
    pub fn profile(&self) -> Result<Profile, String> {
        let (status, body) = self.response_bytes("iyw_account_get_profile", json!({}))?;
        if (200..300).contains(&status) {
            return serde_json::from_slice(&body).map_err(|_| "无法读取账户资料".into());
        }
        let error = serde_json::from_slice::<Value>(&body).unwrap_or_default();
        if error["code"] == "authentication_failed" {
            return Ok(Profile::default());
        }
        Err(error["message"]
            .as_str()
            .unwrap_or("无法加载账户资料")
            .chars()
            .take(250)
            .collect())
    }
    pub fn auth(&self, action: &str, data: Value) -> Result<Value, String> {
        self.call(
            "iyw_account_auth",
            json!({"request":{"action":action,"data":data}}),
        )
    }
    pub(crate) fn catalog_icon(&self, url: &str) -> Result<Arc<Image>, String> {
        self.account_image(url).map(crate::market_thumbnail::contained)
    }
    pub fn account_image(&self, url: &str) -> Result<Arc<Image>, String> {
        let bytes = if url.starts_with("data:image/") {
            let (prefix, data) = url.split_once(',').ok_or("图片数据无效")?;
            if !prefix.ends_with(";base64") {
                return Err("图片编码无效".into());
            }
            decode_image(data)?
        } else {
            self.request_bytes("fetch_remote_image", json!({"url":url}))?
        };
        raster_image(bytes).ok_or_else(|| "不支持的账户图片格式".into())
    }
}

pub(crate) fn raster_image(bytes: Vec<u8>) -> Option<Arc<Image>> {
    let format = if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        ImageFormat::Png
    } else if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
        ImageFormat::Jpeg
    } else if bytes.get(8..12) == Some(b"WEBP") {
        ImageFormat::Webp
    } else if bytes.starts_with(b"GIF8") {
        ImageFormat::Gif
    } else {
        return None;
    };
    Some(Arc::new(Image::from_bytes(format, bytes)))
}

// 只处理服务返回的标准 base64 图片，分配量与接口响应大小一致。
pub(crate) fn decode_image(source: &str) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::with_capacity(source.len() / 4 * 3);
    let (mut acc, mut bits) = (0u32, 0u8);
    for c in source.bytes().take_while(|c| *c != b'=') {
        let value = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ if c.is_ascii_whitespace() => continue,
            _ => return Err("图片编码无效".into()),
        };
        acc = (acc << 6) | u32::from(value);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            bytes.push((acc >> bits) as u8);
        }
    }
    Ok(bytes)
}
