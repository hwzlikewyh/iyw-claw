use serde::de::DeserializeOwned;
use serde::Deserialize;
use serde_json::{json, Value};
use std::{io::Read, sync::Arc, time::Duration};
use std::{collections::HashMap, sync::Mutex};

#[path = "service_library.rs"]
mod library;
#[path = "service_policy.rs"]
mod policy;
#[path = "service_local.rs"]
pub(crate) mod local;

const MAX_RESPONSE: u64 = 16 * 1024 * 1024;
#[path="service_backup.rs"] mod backup_transfer;

#[derive(Clone)]
pub struct Service {
    client: ureq::Agent,
    host: Option<Arc<iyw_claw_lib::server_runtime::Desktop>>,
    pub origin: String,
    token: Arc<str>,
    owned_connections: Arc<Mutex<HashMap<i32, String>>>,
    pub(super) confirmed_model: Arc<Mutex<std::collections::VecDeque<(String, String)>>>,
}

#[derive(Clone, Deserialize)]
pub struct Project {
    pub id: i32,
    pub name: String,
    pub path: String,
    pub parent_id: Option<i32>,
    pub git_branch: Option<String>,
    #[serde(default)]
    pub color: Option<String>,
    #[serde(default)]
    pub default_agent_type: Option<String>,
    #[serde(default)]
    pub kind: String,
}

#[derive(Clone, Deserialize)]
pub struct Conversation {
    #[serde(default)]
    pub status: String,
    pub id: i32,
    pub folder_id: i32,
    pub title: Option<String>,
    pub git_branch: Option<String>,
    #[serde(default)]
    pub kind: String,
    pub pinned_at: Option<String>,
    #[serde(default)]
    pub updated_at: String,
    #[serde(default)]
    pub created_at: String,
    pub agent_type: String,
    pub external_id: Option<String>,
    #[serde(default)]
    pub model: Option<String>,
}

#[derive(Clone, Deserialize)]
pub struct Agent {
    pub name: String,
    pub description: Option<String>,
    pub agent_type: String,
    pub enabled: bool,
    pub available: bool,
    #[serde(default)]
    pub sort_order: i32,
}

pub struct Catalog {
    pub projects: Vec<Project>,
    pub agents: Vec<Agent>,
}

impl Service {
    pub(crate) fn browser_socket(
        &self,
        endpoint: &'static str,
    ) -> Result<Option<tungstenite::WebSocket<std::net::TcpStream>>, String> {
        use tungstenite::client::IntoClientRequest;
        let url = url::Url::parse(&self.origin).map_err(|_| "本机服务地址无效")?;
        let port = url.port().ok_or("本机服务端口缺失")?;
        let timeout = Duration::from_secs(4);
        let address = std::net::SocketAddr::from(([127, 0, 0, 1], port));
        let stream =
            std::net::TcpStream::connect_timeout(&address, timeout).map_err(|e| e.to_string())?;
        stream
            .set_read_timeout(Some(timeout))
            .map_err(|e| e.to_string())?;
        stream
            .set_write_timeout(Some(timeout))
            .map_err(|e| e.to_string())?;
        let mut request = format!("ws://127.0.0.1:{port}/api/{endpoint}")
            .into_client_request()
            .map_err(|e| e.to_string())?;
        request.headers_mut().insert(
            "Authorization",
            format!("Bearer {}", self.token)
                .parse()
                .map_err(|_| "本机浏览器凭据无效")?,
        );
        match tungstenite::client(request, stream) {
            Ok((socket, _)) => {
                let stream = socket.get_ref();
                stream.set_nodelay(true).map_err(|e| e.to_string())?;
                let timeout = (endpoint == "browser_workspace_host").then(|| Duration::from_secs(90));
                stream.set_read_timeout(timeout).map_err(|e| e.to_string())?;
                Ok(Some(socket))
            },
            Err(tungstenite::HandshakeError::Failure(tungstenite::Error::Http(response)))
                if matches!(response.status().as_u16(), 404 | 501) =>
            {
                Ok(None)
            }
            Err(error) => Err(format!("连接本机浏览器服务失败：{error}")),
        }
    }
    pub fn web_login(&self) -> Result<String, String> {
        let origin = serde_json::to_string(&self.origin).map_err(|e| e.to_string())?;
        let token = serde_json::to_string(&*self.token).map_err(|e| e.to_string())?;
        Ok(format!("if(window===window.top && location.origin==={origin} && (location.pathname==='/workspace'||location.pathname==='/workspace/panel'||location.pathname==='/plugin-window'||location.pathname==='/native-market'||location.pathname.startsWith('/settings/')))localStorage.setItem('iyw-claw_token',{token});"))
    }
    pub fn local() -> Result<Self, String> {
        if let Some(host) = local::current() {
            let mut service = Self::connection(host.port, host.token.clone());
            service.host = Some(host);
            return Ok(service);
        }
        let port = std::env::var("IYW_GPUI_SERVICE_PORT")
            .ok()
            .and_then(|value| value.parse::<u16>().ok())
            .filter(|v| *v > 0)
            .ok_or("请通过工作台启动器连接本地后端")?;
        let token = std::env::var("IYW_GPUI_SERVICE_TOKEN")
            .ok()
            .filter(|value| !value.trim().is_empty())
            .ok_or("缺少本地服务凭据")?;
        Ok(Self::connection(port, token.into()))
    }

    fn connection(port: u16, token: Arc<str>) -> Self {
        let config = ureq::Agent::config_builder()
            .proxy(None)
            .max_redirects(0)
            .http_status_as_error(false)
            .timeout_global(Some(policy::DEFAULT_TIMEOUT))
            .build();
        Self {
            client: config.into(),
            host: None,
            origin: format!("http://127.0.0.1:{port}"),
            token,
            owned_connections: Default::default(),
            confirmed_model: Default::default(),
        }
    }

    pub fn call<T: DeserializeOwned>(
        &self,
        command: &'static str,
        data: Value,
    ) -> Result<T, String> {
        if let Some(result) = self.host.as_ref().and_then(|host| local::read(host, command, &data)) {
            return serde_json::from_value(result?)
                .map_err(|_| format!("{command}：后端返回了无法读取的数据"));
        }
        let bytes = self.request_bytes(command, data)?;
        serde_json::from_slice(&bytes).map_err(|_| format!("{command}：后端返回了无法读取的数据"))
    }

    pub(crate) fn request_bytes(
        &self,
        command: &'static str,
        data: Value,
    ) -> Result<Vec<u8>, String> {
        let (status, bytes) = self.response_bytes(command, data)?;
        if !(200..300).contains(&status) {
            return Err(Self::response_error(command, status, &bytes));
        }
        Ok(bytes)
    }

    fn response_error(command: &str, status: u16, bytes: &[u8]) -> String {
        let error = serde_json::from_slice::<Value>(bytes).unwrap_or(Value::Null);
        if matches!(command, "get_user_memory_settings" | "account_memory")
            && error["i18n_key"] == "reconcile.restore_required"
        {
            return crate::workspace_settings::MEMORY_RESTORE_REQUIRED.into();
        }
        if command == "acp_prompt" && status == 409 && error["code"] == "turn_in_progress" {
            return "turn_in_progress".into();
        }
        let message: String = error["message"]
            .as_str()
            .unwrap_or("服务请求失败")
            .chars()
            .take(250)
            .collect();
        if let Some(code) = crate::fusion_error::code(&error) {
            return format!("{code}\n{message}");
        }
        if command.starts_with("iyw_account_") {
            return message;
        }
        format!("{command} · {status} · {message}")
    }

    pub(crate) fn response_bytes(
        &self,
        command: &'static str,
        data: Value,
    ) -> Result<(u16, Vec<u8>), String> {
        let timeout = policy::timeout(command, &data);
        let payload = serde_json::to_vec(&data).map_err(|_| format!("{command}：参数编码失败"))?;
        drop(data);
        if let Some(host) = &self.host {
            return local::route(host, command, (payload, timeout));
        }
        let mut response = self
            .client
            .post(format!("{}/api/{}", self.origin, command))
            .header("Authorization", format!("Bearer {}", self.token))
            .header("Content-Type", "application/json; charset=utf-8")
            .config()
            .timeout_global(Some(timeout))
            .build()
            .send(payload)
            .map_err(|e| format!("{command}：{e}"))?;
        let status = response.status().as_u16();
        let limit = policy::response_limit(command);
        // 已知长度的本机响应按需一次分配；分块响应仍逐段读取，并检查实际字节数。
        let capacity = response.body().content_length()
            .filter(|&size| size <= limit)
            .and_then(|size| usize::try_from(size).ok())
            .unwrap_or(0);
        let mut bytes = Vec::with_capacity(capacity);
        response
            .body_mut()
            .as_reader()
            .take(limit + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| format!("{command}：读取响应失败"))?;
        if bytes.len() as u64 > limit {
            return Err("数据较大，请缩小选择范围".into());
        }
        Ok((status, bytes))
    }

    pub(crate) fn read_async<T: DeserializeOwned + Send + 'static>(
        &self,
        executor: &gpui_kit::BackgroundExecutor,
        command: &'static str,
        input: Value,
    ) -> gpui_kit::Task<Result<T, String>> {
        let api = self.clone();
        executor.spawn(async move { api.call(command, input) })
    }

    pub async fn catalog(&self, executor: &gpui_kit::BackgroundExecutor) -> Result<Catalog, String> {
        let projects = self.read_async(executor, "list_open_folder_details", json!({}));
        let agents = self.read_async(executor, "acp_list_agents", json!({}));
        let projects = projects.await?;
        let mut agents: Vec<Agent> = agents.await?;
        agents.retain(|agent| agent.enabled && agent.available);
        agents.sort_by(|a, b| a.sort_order.cmp(&b.sort_order).then(a.name.cmp(&b.name)));
        Ok(Catalog { projects, agents })
    }

    pub fn history(&self, id: i32, page: (Option<usize>, bool)) -> Result<Value, String> {
        self.history_sized(id, page).map(|(value, _)| value)
    }

    pub(crate) fn history_sized(
        &self,
        id: i32,
        page: (Option<usize>, bool),
    ) -> Result<(Value, usize), String> {
        if let Some(host) = &self.host {
            return local::history(host, (id, page.0, page.1), local::HistoryContent::Messages);
        }
        let bytes = self.request_bytes(
            "get_folder_conversation",
            json!({"conversationId":id,"before":page.0,"forceRefresh":page.1}),
        )?;
        serde_json::from_slice(&bytes)
            .map(|data| (data, bytes.len()))
            .map_err(|_| "get_folder_conversation：后端返回了无法读取的数据".into())
    }

    pub(crate) fn snapshot(&self, binding: String) -> Result<Option<Value>, String> {
        let command = "acp_get_session_snapshot";
        let params = json!({"connectionId":binding});
        if let Some(result) = self.host.as_ref().and_then(|host| local::read(host, command, &params)) {
            return result.map(|value| (!value.is_null()).then_some(value));
        }
        self.call(command, params)
    }

    pub fn find(&self, conversation: &Conversation) -> Result<Option<String>, String> {
        let binding: Option<Value> = self.call("acp_find_connection_for_conversation",json!({
            "conversationId":conversation.id, "agentType":conversation.agent_type,"sessionId":conversation.external_id
        }))?;
        Ok(binding.and_then(|v| v["connection_id"].as_str().map(str::to_string)))
    }

    pub fn connect(
        &self,
        (project, conversation, prepared): (&Project, &Conversation, bool),
        choice: &crate::selector_data::Selection,
    ) -> Result<String, String> {
        if project.id != conversation.folder_id {
            return Err("工作区已切换，请重新选择会话".into());
        }
        if let Some(binding) = self.find(conversation)? {
            self.apply_selection((&binding, &conversation.agent_type), choice)?;
            return Ok(binding);
        }
        let mut config = choice.values.clone();
        if !choice.connect_response_style.is_empty() {
            config.insert(
                "__iyw_response_style".into(),
                choice.connect_response_style.clone(),
            );
        }
        let binding: String = self.call(
            "acp_connect",
            json!({"agentType":conversation.agent_type,"workingDir":project.path,
            "conversationId":(!prepared || conversation.external_id.is_some()).then_some(conversation.id),"sessionId":conversation.external_id,
            "preferredModeId":choice.mode,"preferredConfigValues":config}),
        )?;
        if let Ok(mut owned) = self.owned_connections.lock() {
            owned.insert(conversation.id, binding.clone());
        }
        Ok(binding)
    }

    pub(crate) fn owns_connection(&self, conversation: i32, binding: &str) -> bool {
        self.owned_connections.lock().is_ok_and(|owned|
            owned.get(&conversation).is_some_and(|id| id == binding))
    }

    pub(crate) fn forget_connection(&self, conversation: i32) {
        if let Ok(mut owned) = self.owned_connections.lock() {
            owned.remove(&conversation);
        }
    }
}

impl Service {
    pub fn require_account(&self) -> Result<(), String> {
        let profile: Value = self.call("iyw_account_get_profile", json!({}))?;
        if profile["logged_in"] != true {
            return Err("请点击左下角账户登录，再发送消息".into());
        }
        if profile["workspace_pending"] == true {
            return Err("请先完成账户工作空间选择".into());
        }
        Ok(())
    }

    pub fn prepare_conversation(
        &self,
        (project, existing_dir): (Option<Project>, Option<String>),
        session: Option<Conversation>,
        agent: String,
    ) -> Result<(Project, Conversation), String> {
        if let Some(item) = session {
            let folder = project.ok_or("请重新选择会话")?;
            return Ok((folder, item));
        }
        let independent = project.is_none();
        let (folder, id) = if let Some(folder) = project {
            let id = self.call(
                "create_conversation",
                json!({"folderId":folder.id,"agentType":agent}),
            )?;
            (folder, id)
        } else {
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct Chat {
                conversation_id: i32,
                folder: Project,
            }
            let chat: Chat = self.call(
                "create_chat_conversation",
                json!({"agentType":agent,"existingDir":existing_dir}),
            )?;
            (chat.folder, chat.conversation_id)
        };
        let item = Conversation {
            id,
            folder_id: folder.id,
            title: None,
            git_branch: None,
            kind: if independent { "chat" } else { "regular" }.into(),
            pinned_at: None,
            updated_at: String::new(),
            created_at: String::new(),
            agent_type: agent,
            external_id: None,
            model: None,
            status: String::new(),
        };
        Ok((folder, item))
    }
}

#[path = "service_events.rs"]
mod events;
pub(crate) use events::Notifications;
#[path = "service_upload.rs"]
mod upload;
