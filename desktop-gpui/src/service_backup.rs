use super::*;
use std::{
    fs::File,
    io::{Cursor, Write},
    path::Path,
};
const TRANSFER_TIMEOUT: Duration = Duration::from_secs(3600);
impl Service {
    pub(crate) fn upload_backup(
        &self,
        path: &Path,
        progress: impl FnMut(u64, u64),
    ) -> Result<String, String> {
        let file = File::open(path).map_err(|e| format!("无法读取备份：{e}"))?;
        let size = file.metadata().map_err(|e| e.to_string())?.len();
        if size == 0 {
            return Err("备份文件为空".into());
        }
        let filename = path
            .file_name()
            .ok_or("文件名无效")?
            .to_string_lossy()
            .replace(['\r', '\n', '"'], "_");
        let boundary = format!("iyw-backup-{}", uuid::Uuid::new_v4());
        let prefix=format!("--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{filename}\"\r\nContent-Type: application/octet-stream\r\n\r\n");
        let suffix = format!("\r\n--{boundary}--\r\n");
        let length = prefix.len() as u64 + size + suffix.len() as u64;
        let mut body = Cursor::new(prefix.into_bytes())
            .chain(UploadReader::new(file, size, progress))
            .chain(Cursor::new(suffix.into_bytes()));
        let mut reply = self
            .client
            .post(format!("{}/api/backup_upload", self.origin))
            .header("Authorization", format!("Bearer {}", self.token))
            .header(
                "Content-Type",
                format!("multipart/form-data; boundary={boundary}"),
            )
            .header("Content-Length", length.to_string())
            .config()
            .timeout_global(Some(TRANSFER_TIMEOUT))
            .build()
            .send(ureq::SendBody::from_reader(&mut body))
            .map_err(|e| format!("上传备份失败：{e}"))?;
        let status = reply.status().as_u16();
        let value: Value = reply.body_mut().read_json().map_err(|e| e.to_string())?;
        if !(200..300).contains(&status) {
            return Err(value["message"].as_str().unwrap_or("上传备份失败").into());
        }
        value["uploadId"]
            .as_str()
            .map(str::to_owned)
            .ok_or_else(|| "备份接口未返回文件编号".into())
    }
    pub(crate) fn download_backup(&self, ticket: &str, path: &Path) -> Result<(), String> {
        let url = url::Url::parse(&self.origin)
            .and_then(|base| base.join(ticket))
            .map_err(|e| e.to_string())?;
        if url.origin().ascii_serialization() != self.origin
            || !url.path().starts_with("/api/backup_download/")
        {
            return Err("备份下载地址无效".into());
        }
        let mut reply = self
            .client
            .get(url.as_str())
            .header("Authorization", format!("Bearer {}", self.token))
            .config()
            .timeout_global(Some(TRANSFER_TIMEOUT))
            .build()
            .call()
            .map_err(|e| e.to_string())?;
        if !reply.status().is_success() {
            return Err(format!("备份下载失败：{}", reply.status()));
        }
        let temp = path.with_extension(format!("{}.partial", uuid::Uuid::new_v4()));
        let result = (|| {
            let mut out = File::create_new(&temp)?;
            std::io::copy(&mut reply.body_mut().as_reader(), &mut out)?;
            out.flush()?;
            out.sync_all()?;
            std::fs::rename(&temp, path)
        })();
        if result.is_err() {
            let _ = std::fs::remove_file(&temp);
        }
        result.map_err(|e: std::io::Error| e.to_string())
    }
}

struct UploadReader<F> {
    file: File,
    total: u64,
    sent: u64,
    last: std::time::Instant,
    report: F,
}
impl<F: FnMut(u64, u64)> UploadReader<F> {
    fn new(file: File, total: u64, mut report: F) -> Self {
        report(0, total);
        Self {
            file,
            total,
            sent: 0,
            last: std::time::Instant::now(),
            report,
        }
    }
}
impl<F: FnMut(u64, u64)> Read for UploadReader<F> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let read = self.file.read(buf)?;
        self.sent += read as u64;
        if read > 0
            && (self.sent == self.total || self.last.elapsed() >= Duration::from_millis(150))
        {
            (self.report)(self.sent, self.total);
            self.last = std::time::Instant::now();
        }
        Ok(read)
    }
}
