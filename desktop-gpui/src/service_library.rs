use super::*;
use iyw_claw_lib::commands::knowledge::upload_models::MAX_FILE_BYTES;
use std::{io::Write, path::Path};

impl Service {
    // 兼容已运行的独立服务，流式复制到同目录临时文件，完成后复核当前账号范围。
    pub(crate) fn download_library_file(&self, input: Value, path: &Path) -> Result<(), String> {
        let parent = path.parent().ok_or("保存位置无效")?;
        let size = input["fileSize"].as_u64().unwrap_or_default();
        let scope = input["scope"].as_str().filter(|s| !s.is_empty()).ok_or("请重新打开知识库")?;
        let command = "knowledge_library_download";
        let mut response = self.client
            .post(format!("{}/api/{command}", self.origin))
            .header("Authorization", format!("Bearer {}", self.token))
            .config()
            .timeout_global(Some(Duration::from_secs(3600)))
            .build()
            .send_json(json!({"input": input}))
            .map_err(|_| "请求中断，请检查网络后重试")?;
        if !response.status().is_success() {
            let status = response.status().as_u16();
            let bytes = response.body_mut().read_to_vec().unwrap_or_default();
            return Err(Self::response_error(command, status, &bytes));
        }
        if response.headers().get("content-type").and_then(|h| h.to_str().ok()) != Some("application/octet-stream") {
            return Err("返回的文件格式无效".into());
        }
        let mut staged = tempfile::NamedTempFile::new_in(parent).map_err(|e| e.to_string())?;
        let mut reader = response.body_mut().as_reader().take(MAX_FILE_BYTES + 1);
        let received = std::io::copy(&mut reader, &mut staged).map_err(|_| "下载中断，请重新下载")?;
        if received == 0 || received > MAX_FILE_BYTES || (size > 0 && received != size) {
            return Err("文件大小异常，请重新下载".into());
        }
        staged.flush().map_err(|e| e.to_string())?;
        let selection: Value = self.call("knowledge_selection_get", json!({}))?;
        if selection["scope"] != scope {
            return Err("账号或企业空间已变更，请重新打开知识库".into());
        }
        staged.persist(path).map_err(|e| e.error.to_string())?;
        Ok(())
    }
}
