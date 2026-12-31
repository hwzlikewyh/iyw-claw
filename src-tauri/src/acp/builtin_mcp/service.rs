use std::io;
use std::net::Ipv4Addr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use axum::{middleware, Router};
use rmcp::transport::streamable_http_server::{StreamableHttpServerConfig, StreamableHttpService};
use tokio::sync::Mutex;
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;

use crate::acp::delegation::listener::DelegationListener;
use crate::acp::memory_turn::MemoryTurnTracker;

use super::authority::SessionAuthority;
use super::credential::SessionToken;
use super::handler::BuiltinMcpHandler;
use super::http::{authenticate_request, AuthHttpState};
use super::iyw_service::IywGatewayService;
use super::lease::{BuiltinMcpIssueError, LeaseManager, LeaseShutdownReport};

mod shutdown;
mod tasks;

use tasks::spawn_tasks;

pub(super) const SERVER_INSTRUCTIONS: &str = "Call advertised tools by their exact callable identity and schema. Direct tools need no catalog read. generate_iyw_image has no capability_id. With references use edit or auto, preserve the exact existing image paths, and omit parameters.model unless a current model_ref was selected. Default to low-cost video generation. For commerce/videoGenerator use modelChannel=4 and videoModel=low. Never auto-upgrade. The host requires confirmation for each premium task. If unapproved, stop. generate_iyw_video submits one asynchronous Fusion task, polls it and returns the downloaded file. Omit parameters.model for low-cost selection. After a timeout or cancellation check the original task id before resubmitting. For a single Fusion request put n inside parameters. For a batch put count on each requests item. Use files for present_task_files and notification_message for its notification. A member ID belongs in read_iyw_capability, only a group ID in search group_id. After remote_catalog_expired refresh discovery once in the current account before an unstarted operation. Call manage_iyw_memory recall, append, propose, retire and documents.read directly without metadata, Skill or policy reads. The host runs policy preflight. Use manage_iyw_extensions for installed Skills and plugins, manage_iyw_connectors for MCP configurations, selection and independent checks. Read back host state and verify actual session tool availability separately. The host confirms installation, removal, global changes, publishing and migration from Agent global MCP settings. Never pass credentials or OAuth tokens. Copy opaque capability IDs from current results or advertised memory mappings. For invoke_iyw_capability and maintenance without inline schemas, read full instructions and schema once and reuse them. Summaries never suffice. Use declared business fields in arguments or parameters. The host does not enforce read history. For capability_not_found follow the lookup hint. Backend rejection or timeout does not invalidate discovery. Check existing alternatives before repeating a safe read. If the server cannot resolve an advertised gateway tool, stop using that server for this turn. Never try name variants. A lookup's not_started status says nothing about earlier calls. Verify their actual outcomes before any replay.";

#[derive(Clone)]
pub struct BuiltinMcpClient {
    endpoint: Arc<str>,
    ready: Arc<AtomicBool>,
    pub(super) leases: Arc<LeaseManager>,
    pub(super) handler: BuiltinMcpHandler,
    remote: Arc<super::remote_mcp::RemoteGateway>,
    advertised_tools: Arc<[String]>,
    capability_tools: Arc<[String]>,
}

impl BuiltinMcpClient {
    pub(crate) async fn read_social_page(
        &self,
        request: serde_json::Value,
        scope: &str,
    ) -> Result<serde_json::Value, (&'static str, bool)> {
        self.remote.social_page(request, scope).await
    }

    pub fn endpoint(&self) -> &str {
        &self.endpoint
    }

    pub fn is_ready(&self) -> bool {
        self.ready.load(Ordering::Acquire)
    }

    pub fn advertised_tools(&self) -> &[String] {
        &self.advertised_tools
    }

    pub fn capability_tools(&self) -> &[String] {
        &self.capability_tools
    }

    pub(crate) async fn remote_tool_display(&self, id: &str) -> Option<serde_json::Value> {
        self.remote.tool_display(id).await
    }

    pub async fn issue(
        &self,
        authority: SessionAuthority,
        turn_tracker: Arc<MemoryTurnTracker>,
    ) -> Result<SessionToken, BuiltinMcpIssueError> {
        if !self.is_ready() {
            authority.cancellation().cancel();
            return Err(BuiltinMcpIssueError::ServiceUnavailable);
        }
        let token = self.leases
            .issue(authority, turn_tracker, self.ready.as_ref()).await?;
        self.remote.prewarm();
        Ok(token)
    }

    pub async fn revoke_parent(&self, connection_id: &str) -> usize {
        self.leases.revoke_parent(connection_id).await
    }

    pub(crate) async fn reset_transport(&self, connection_id: &str) -> Result<(), String> {
        self.leases.reset_transport(connection_id).await
    }

    async fn revoke_all(&self) -> LeaseShutdownReport {
        self.leases.revoke_all().await
    }

    async fn begin_revoke_all(&self) -> (usize, bool) {
        self.leases.begin_revoke_all().await
    }
}

pub struct BuiltinMcpService {
    client: BuiltinMcpClient,
    shutdown: CancellationToken,
    joins: Mutex<Vec<JoinHandle<()>>>,
    model_gateway: crate::acp::model_gateway::ModelGateway,
}

impl BuiltinMcpService {
    pub async fn start(
        listener: Arc<DelegationListener>,
        db: sea_orm::DatabaseConnection,
        connections: crate::acp::manager::ConnectionManager,
    ) -> io::Result<Arc<Self>> {
        super::capability::CapabilityCatalog::load()
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
        let advertised_tools = gateway_tool_names()?;
        let capability_tools = embedded_tool_names()?;
        crate::commands::iyw_account::initialize_model_gateway_auth(&db)
            .await
            .map_err(|_| io::Error::other("Unable to initialize local model authentication"))?;
        let iyw = IywGatewayService::new(db, listener.clone())
            .map_err(|error| io::Error::new(io::ErrorKind::Other, error))?;
        let tcp = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await?;
        crate::web::socket_inherit::mark_listener_non_inheritable(&tcp)?;
        let authority = tcp.local_addr()?.to_string();
        let endpoint: Arc<str> = format!("http://{authority}/mcp").into();
        let model_gateway = crate::acp::model_gateway::ModelGateway::start(connections).await?;
        let shutdown = CancellationToken::new();
        let (router, client) = build_runtime(
            listener,
            authority,
            endpoint,
            advertised_tools,
            capability_tools,
            iyw,
            &shutdown,
        );
        client.remote.prewarm();
        let joins = spawn_tasks(tcp, router, client.clone(), shutdown.clone());
        tracing::info!(
            target: "builtin_mcp",
            endpoint = %client.endpoint(),
            "process HTTP MCP service ready"
        );
        Ok(Arc::new(Self {
            client,
            shutdown,
            joins: Mutex::new(joins),
            model_gateway,
        }))
    }

    pub fn client(&self) -> BuiltinMcpClient {
        self.client.clone()
    }

    pub fn quiesce(&self) {
        self.client.ready.store(false, Ordering::Release);
    }
}

fn build_runtime(
    listener: Arc<DelegationListener>,
    authority: String,
    endpoint: Arc<str>,
    advertised_tools: Arc<[String]>,
    capability_tools: Arc<[String]>,
    iyw: Arc<IywGatewayService>,
    shutdown: &CancellationToken,
) -> (Router, BuiltinMcpClient) {
    let leases = LeaseManager::new(Arc::clone(&listener));
    let handler_runtimes = leases.runtimes();
    let handler_receipts = leases.receipts();
    let handler_lifecycle = leases.lifecycle();
    let protocol_sessions = leases.protocol_sessions();
    let remote = Arc::clone(&iyw.remote);
    let handler = BuiltinMcpHandler::new(
        listener, handler_runtimes, handler_receipts, handler_lifecycle, iyw,
    );
    let http_handler = handler.clone();
    let protocol = StreamableHttpService::new(
        move || Ok(http_handler.fresh_connection()),
        Arc::clone(&protocol_sessions),
        StreamableHttpServerConfig::default().with_cancellation_token(shutdown.child_token()),
    );
    let ready = Arc::new(AtomicBool::new(true));
    let auth = AuthHttpState::new(
        authority,
        leases.sessions(),
        leases.bindings(),
        protocol_sessions,
        Arc::clone(&ready),
    );
    let router = Router::new()
        .route_service("/mcp", protocol)
        .layer(middleware::from_fn_with_state(auth, authenticate_request));
    let client = BuiltinMcpClient {
        endpoint,
        ready,
        leases,
        handler,
        advertised_tools,
        capability_tools,
        remote,
    };
    (router, client)
}

fn gateway_tool_names() -> io::Result<Arc<[String]>> {
    let tools = super::gateway::tools()
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
    let names = tools
        .iter()
        .map(|tool| tool.name.to_string())
        .collect::<Vec<_>>();
    if names.len() != super::gateway_tools::TOOL_COUNT {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "HTTP MCP gateway tool identities are inconsistent",
        ));
    }
    Ok(names.into())
}

fn embedded_tool_names() -> io::Result<Arc<[String]>> {
    let catalog = crate::acp::delegation::companion::filtered_tools(
        crate::acp::delegation::companion::CompanionFeatures::all_enabled(),
    )
    .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
    let tools = catalog.as_array().ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            "embedded MCP tool catalog is not an array",
        )
    })?;
    let names = tools
        .iter()
        .filter_map(|tool| tool.get("name").and_then(serde_json::Value::as_str))
        .map(str::to_string)
        .collect::<Vec<_>>();
    if names.is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "embedded MCP tool catalog is empty",
        ));
    }
    Ok(names.into())
}
