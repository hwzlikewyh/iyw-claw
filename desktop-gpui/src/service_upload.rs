use super::*;
use std::{fs::File, io::Cursor, path::Path};

impl Service {
    pub(crate) fn upload_attachment(&self, path: &Path) -> Result<Value, String> {
        let file = File::open(path).map_err(|e| format!("无法读取附件：{e}"))?;
        let size = file.metadata().map_err(|e| e.to_string())?.len();
        if size == 0 {
            return Err("文件为空，未添加附件".into());
        }
        let boundary = format!("iyw-gpui-{}", uuid::Uuid::new_v4());
        let filename = path
            .file_name()
            .ok_or("文件名无效")?
            .to_string_lossy()
            .replace(['\r', '\n', '"'], "_");
        let prefix = format!("--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{filename}\"\r\nContent-Type: application/octet-stream\r\n\r\n");
        let suffix = format!("\r\n--{boundary}--\r\n");
        let length = prefix.len() as u64 + size + suffix.len() as u64;
        let mut stream = Cursor::new(prefix.into_bytes())
            .chain(file)
            .chain(Cursor::new(suffix.into_bytes()));
        let mut response = self
            .client
            .post(format!("{}/api/upload_attachment", self.origin))
            .header("Authorization", format!("Bearer {}", self.token))
            .header(
                "Content-Type",
                format!("multipart/form-data; boundary={boundary}"),
            )
            .header("Content-Length", length.to_string())
            .send(ureq::SendBody::from_reader(&mut stream))
            .map_err(|e| format!("附件上传失败：{e}"))?;
        let status = response.status().as_u16();
        let value: Value = response
            .body_mut()
            .read_json()
            .map_err(|_| "附件接口返回了无法读取的数据")?;
        if !(200..300).contains(&status) {
            let message=value["message"].as_str().unwrap_or("附件上传失败");
            return Err(crate::fusion_error::code(&value).map_or_else(||message.to_owned(),|code|format!("{code}\n{message}")));
        }
        Ok(value)
    }
}
