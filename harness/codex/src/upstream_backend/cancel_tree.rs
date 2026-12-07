use serde_json::{json, Value};

use super::{UpstreamClient, UpstreamError};

// 宿主取消请求的等待窗口为 8 秒，留出 ACP 回复和退出清理时间。
const CANCEL_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(6);

impl UpstreamClient {
    /// UI 的停止按钮只暂停当前目标并中断主线程。子线程由定向停止或会话关闭回收。
    pub(crate) async fn cancel_main_turn(&self, root: &str) -> Result<(), UpstreamError> {
        tokio::time::timeout(CANCEL_TIMEOUT, async {
            self.pause_active_goal(root).await?;
            self.interrupt_if_running(root).await.map(|_| ())
        })
        .await
        .map_err(|_| UpstreamError::Io("星河停止当前回合超时".into()))?
    }

    async fn interrupt_if_running(&self, thread: &str) -> Result<bool, UpstreamError> {
        let Some(turn) = self.active_turn_for(thread).await else {
            return Ok(false);
        };
        match self.interrupt_turn_for_thread(thread).await {
            Ok(_) => {}
            Err(UpstreamError::Rpc {
                code: -32600,
                message,
            }) if message == "no active turn to interrupt" => {}
            Err(error) => return Err(error),
        }
        // 有 ID 的 interrupt 仅在 TurnAborted 后回复；此时可退役迟到事件。
        self.complete_turn_for_thread(thread, &turn.turn_id).await?;
        Ok(true)
    }

    async fn pause_active_goal(&self, thread: &str) -> Result<(), UpstreamError> {
        let response = match self.request_json_for_thread(thread, json!({
            "method": "thread/goal/get", "params": {"threadId": thread}
        })).await {
            Err(UpstreamError::Rpc {message, ..}) if message == "goals feature is disabled" => return Ok(()),
            result => result?,
        };
        if response.pointer("/goal/status").and_then(Value::as_str) == Some("active") {
            self.request_json_for_thread(thread, json!({
                "method": "thread/goal/set", "params": {"threadId": thread, "status": "paused"}
            })).await?;
        }
        Ok(())
    }
}
