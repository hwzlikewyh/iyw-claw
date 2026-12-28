use super::{policy, Service, Value, MAX_RESPONSE};
use axum::{
    body::{to_bytes, Body},
    http::{header, Request},
    response::{IntoResponse, Response},
    Extension, Json,
};
use iyw_claw_lib::{
    server_runtime::Desktop,
    web::handlers::{acp, conversations, performance},
};
use serde::Serialize;
use std::{
    future::Future,
    io::{self, Write},
    sync::{mpsc, Arc, OnceLock, Weak},
    time::Duration,
};
use tower::ServiceExt;

static HOST: OnceLock<Weak<Desktop>> = OnceLock::new();
const TOO_LARGE: &str = "数据较大，请缩小选择范围";
const HISTORY: &str = "get_folder_conversation";

pub(crate) fn open(desktop: Desktop, run: impl FnOnce()) {
    let desktop = Arc::new(desktop);
    assert!(HOST.set(Arc::downgrade(&desktop)).is_ok());
    run();
}

pub(crate) fn current() -> Option<Arc<Desktop>> {
    HOST.get().and_then(Weak::upgrade)
}

// 现有同步 Service 由 GPUI 后台执行器调用。业务 future 只在服务自己的 Tokio 线程上运行。
pub(crate) fn invoke<T: Send + 'static>(
    host: &Desktop,
    (command, timeout): (&'static str, Duration),
    work: impl Future<Output = Result<T, String>> + Send + 'static,
) -> Result<T, String> {
    let (send, receive) = mpsc::sync_channel(1);
    let task = host.runtime.spawn(async move {
        let _ = send.send(work.await);
    });
    receive.recv_timeout(timeout).unwrap_or_else(|error| {
        task.abort();
        Err(match error {
            mpsc::RecvTimeoutError::Timeout => format!("{command}：本地请求超时"),
            mpsc::RecvTimeoutError::Disconnected => format!("{command}：本地任务已停止"),
        })
    })
}

async fn read_response(command: &str, response: Response) -> Result<(u16, Vec<u8>), String> {
    let status = response.status().as_u16();
    let limit = policy::response_limit(command) as usize;
    let bytes = to_bytes(response.into_body(), limit)
        .await
        .map_err(|_| TOO_LARGE.to_owned())?;
    Ok((status, bytes.into()))
}

// 普通命令经过与 Web 客户端相同的鉴权、中间件与处理器。进程内不建立 TCP 连接。
pub(super) fn route(
    host: &Desktop,
    command: &'static str,
    (payload, timeout): (Vec<u8>, Duration),
) -> Result<(u16, Vec<u8>), String> {
    let router = host.router.clone();
    let request = Request::post(format!("/api/{command}"))
        .header(header::AUTHORIZATION, format!("Bearer {}", host.token))
        .header(header::HOST, format!("127.0.0.1:{}", host.port))
        .header(header::CONTENT_TYPE, "application/json")
        .header(header::CONTENT_LENGTH, payload.len())
        .body(Body::from(payload))
        .map_err(|_| format!("{command}：构造本地请求失败"))?;
    invoke(host, (command, timeout), async move {
        let response = router
            .oneshot(request)
            .await
            .unwrap_or_else(|never| match never {});
        read_response(command, response).await
    })
}

#[derive(Clone, Copy)]
pub(super) enum HistoryContent {
    Messages,
    Summary,
    Consumption,
}

pub(super) fn history(
    host: &Desktop,
    (id, before, force): (i32, Option<usize>, bool),
    content: HistoryContent,
) -> Result<(Value, usize), String> {
    let state = Extension(host.state.clone());
    let params = Json(conversations::GetFolderConversationParams {
        conversation_id: id,
        before,
        force_refresh: Some(force),
    });
    invoke(host, (HISTORY, policy::DEFAULT_TIMEOUT), async move {
        let result = conversations::get_folder_conversation(state, params).await;
        let Ok(Json(mut detail)) = result else {
            return converted(HISTORY, result).await;
        };
        if matches!(content, HistoryContent::Messages) {
            return history_value(detail);
        }
        // 用量和详情仍走同一份身份核对，只转换界面需要的字段。
        if detail.summary.model.is_none() {
            detail.summary.model = detail
                .turns
                .iter()
                .rev()
                .filter_map(|turn| turn.model.as_ref())
                .find(|model| !model.is_empty())
                .cloned();
        }
        drop(std::mem::take(&mut detail.turns));
        if let Some(ledger) = &mut detail.backend_consumption {
            ledger.own = None;
            ledger.scopes.clear();
            if matches!(content, HistoryContent::Summary) {
                ledger.session.records.clear();
            }
            if matches!(content, HistoryContent::Summary) || ledger.session.state != "confirmed" {
                ledger.turns.clear();
            }
        }
        bounded_value(HISTORY, detail)
    })
}

pub(super) fn read(
    host: &Desktop,
    command: &'static str,
    data: &Value,
) -> Option<Result<Value, String>> {
    let state = Extension(host.state.clone());
    let wait = (command, policy::DEFAULT_TIMEOUT);
    let result = match command {
        "get_idle_agent_settings" => invoke(host, wait, async move {
            converted(command, performance::get_idle_agent_settings(state).await).await
        }),
        "acp_get_session_snapshot" => {
            let params = serde_json::from_value(data.clone()).ok()?;
            invoke(host, wait, async move {
                converted(
                    command,
                    acp::acp_get_session_snapshot(state, Json(params)).await,
                )
                .await
            })
        }
        "acp_get_session_snapshot_by_conversation" => {
            let params = serde_json::from_value(data.clone()).ok()?;
            invoke(host, wait, async move {
                let result =
                    acp::acp_get_session_snapshot_by_conversation(state, Json(params)).await;
                converted(command, result).await
            })
        }
        "acp_find_connection_for_conversation" => {
            let params = serde_json::from_value(data.clone()).ok()?;
            invoke(host, wait, async move {
                converted(
                    command,
                    acp::acp_find_connection_for_conversation(state, Json(params)).await,
                )
                .await
            })
        }
        _ => return None,
    };
    Some(result.map(|(value, _)| value))
}

async fn converted<T: Serialize>(
    command: &str,
    result: Result<Json<T>, impl IntoResponse>,
) -> Result<(Value, usize), String> {
    let Json(data) = match result {
        Ok(data) => data,
        Err(error) => {
            let (status, body) = read_response(command, error.into_response()).await?;
            return Err(Service::response_error(command, status, &body));
        }
    };
    bounded_value(command, data)
}

fn history_value(
    mut data: iyw_claw_lib::models::conversation::DbConversationDetail,
) -> Result<(Value, usize), String> {
    let bytes = encoded_size(&data)?;
    if let Some(ledger) = &mut data.backend_consumption {
        // 详情页只显示会话和逐轮账单，任务分组及自己的副本无需转成 JSON。
        ledger.own = None;
        ledger.scopes.clear();
    }
    let turns = std::mem::take(&mut data.turns);
    let invalid = |_| format!("{HISTORY}：返回数据编码失败");
    let mut page = serde_json::to_value(data).map_err(invalid)?;
    // 逐条交接并释放原始消息。长会话仅当前一条的图片和工具文本需要短暂共存。
    let rows = turns
        .into_iter()
        .map(serde_json::to_value)
        .collect::<Result<Vec<_>, _>>()
        .map_err(invalid)?;
    page["turns"] = Value::Array(rows);
    Ok((page, bytes))
}

pub(super) fn bounded_value(command: &str, data: impl Serialize) -> Result<(Value, usize), String> {
    let bytes = encoded_size(&data)?;
    let value = serde_json::to_value(data).map_err(|_| format!("{command}：返回数据编码失败"))?;
    Ok((value, bytes))
}

fn encoded_size(data: &impl Serialize) -> Result<usize, String> {
    // 保留精确字节预算，不额外保存一份大页面的 JSON 字节串。
    let mut length = Length::default();
    serde_json::to_writer(&mut length, data).map_err(|_| TOO_LARGE.to_owned())?;
    Ok(length.0)
}

impl Service {
    // 准备发送只需要本轮游标、队列状态、错误和模型。避免克隆上一轮回复、工具输出和附件。
    pub(crate) fn prompt_baseline(&self, binding: &str) -> Result<Option<Value>, String> {
        let Some(host) = &self.host else {
            return self.snapshot(binding.to_owned());
        };
        let state = host.state.clone();
        let binding = binding.to_owned();
        let command = "acp_get_session_snapshot";
        invoke(host, (command, policy::DEFAULT_TIMEOUT), async move {
            let Some(session) = state.connection_manager.get_state(&binding).await else {
                return Ok(None);
            };
            let session = session.read().await;
            let inputs = session.agent_inputs.iter().map(|input| {
                serde_json::json!({"id": input.id, "status": input.status, "strategy": input.strategy})
            }).collect::<Vec<_>>();
            let data = serde_json::json!({
                "connection_id": session.connection_id,
                "status": session.status,
                "config_options": session.config_options,
                "config_stale": session.config_stale,
                "agent_inputs": inputs,
                "pending_user_message": session.pending_user_message.as_ref().map(|message| {
                    serde_json::json!({"message_id": message.message_id})
                }),
                "last_error": session.last_error,
                "session_failures": session.session_failures.snapshot(),
                "event_seq": session.event_seq,
                "turn_generation": session.turn_generation,
            });
            drop(session);
            encoded_size(&data)?;
            Ok(Some(data))
        })
    }

    pub(crate) fn session_header(
        &self,
        id: i32,
        (refresh, usage): (bool, bool),
    ) -> Result<Value, String> {
        let Some(host) = &self.host else {
            return self.history(id, (None, refresh));
        };
        let content = if usage {
            HistoryContent::Consumption
        } else {
            HistoryContent::Summary
        };
        history(host, (id, None, refresh), content).map(|(page, _)| page)
    }
}

#[derive(Default)]
struct Length(usize);

impl Write for Length {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0 = self.0.saturating_add(bytes.len());
        if self.0 > MAX_RESPONSE as usize {
            return Err(io::ErrorKind::FileTooLarge.into());
        }
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
