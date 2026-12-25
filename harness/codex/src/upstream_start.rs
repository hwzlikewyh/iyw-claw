//! Production construction of Codex's in-process App Server client.

use std::path::PathBuf;
use std::sync::Arc;

use codex_app_server_client::{
    EmbeddedNetworkPolicy, InProcessAppServerClient, InProcessClientStartArgs,
};
use codex_app_server_protocol::ConfigWarningNotification;
use codex_arg0::Arg0DispatchPaths;
use codex_config::{CloudConfigBundleLoader, LoaderOverrides};
use codex_core::config::{ConfigBuilder, ConfigOverrides};
use codex_exec_server::{EnvironmentManager, ExecServerRuntimeOptions};
use codex_feedback::CodexFeedback;
use codex_protocol::protocol::SessionSource;
use codex_utils_absolute_path::AbsolutePathBuf;

use crate::diagnostics::StartupStage;
use crate::{CapabilitySet, HarnessConfig, UpstreamError};

#[derive(Clone)]
pub struct UpstreamStartArgs {
    pub harness: HarnessConfig,
    pub runtime_fingerprint: String,
    pub capabilities: CapabilitySet,
    pub codex_home: PathBuf,
    pub cwd: PathBuf,
    pub workspace_roots: Vec<PathBuf>,
    /// Additional Skill roots exposed to the model as user-scope Skill roots.
    pub extra_skill_roots: Vec<PathBuf>,
    pub helper_executable: PathBuf,
    pub linux_sandbox_executable: Option<PathBuf>,
    pub main_execve_wrapper_executable: Option<PathBuf>,
    pub enable_codex_api_key_env: bool,
    pub api_key: Option<String>,
    pub config_json: Option<String>,
    pub runtime_environment: std::collections::HashMap<String, String>,
    pub builtin_mcp_transport: Option<crate::BuiltinMcpTransport>,
    pub mcp_server_openai_form_elicitation: bool,
    pub opt_out_notification_methods: Vec<String>,
}

impl UpstreamStartArgs {
    pub(crate) async fn build_client(self) -> Result<InProcessAppServerClient, UpstreamError> {
        let stage = StartupStage::new("validate_paths");
        let workspace_roots = stage.finish(validate_paths(&self)).map_err(start_error)?;
        let arg0_paths = Arg0DispatchPaths {
            codex_self_exe: Some(self.helper_executable.clone()),
            codex_linux_sandbox_exe: self.linux_sandbox_executable.clone(),
            main_execve_wrapper_exe: self.main_execve_wrapper_executable.clone(),
        };
        let launch_overrides = crate::launch_config::environment_overrides(
            self.config_json.as_deref(),
            (self.config_json.is_some() || self.enable_codex_api_key_env)
                .then_some(self.codex_home.as_path()),
        )?;
        let stage = StartupStage::new("load_config");
        let network_policy = EmbeddedNetworkPolicy::load(&loader_overrides(&self)).await;
        let mut config = stage
            .finish(build_config(&self, &arg0_paths, (workspace_roots, &launch_overrides)).await)
            .map_err(start_error)?;
        network_policy.activate(&mut config);
        codex_app_server_client::apply_host_environment(&mut config, &self.runtime_environment)
            .map_err(start_error)?;
        let args = self
            .client_start_args(config, (arg0_paths, launch_overrides, network_policy))
            .await?;
        StartupStage::new("app_server")
            .finish(InProcessAppServerClient::start(args).await)
            .map_err(start_error)
    }

    async fn client_start_args(
        &self,
        config: codex_core::config::Config,
        launch: (Arg0DispatchPaths, serde_json::Value, EmbeddedNetworkPolicy),
    ) -> Result<InProcessClientStartArgs, UpstreamError> {
        let (arg0_paths, launch_overrides, embedded_network_policy) = launch;
        let environment_manager = build_environment(&config, &arg0_paths).await?
            .with_in_process_mcp(self.builtin_mcp_transport.clone().map(|transport| transport.0));
        let stage = StartupStage::new("state_db");
        let state_db = stage
            .finish(
                codex_core::try_init_state_db(&config)
                    .await
                    .map_err(|error| format!("{}; {error:#}", error.root_cause())),
            )
            .map_err(start_error)?;
        eprintln!("[internal-codex-worker] stage=state_db available=true");
        let config_warnings = config
            .startup_warnings
            .iter()
            .map(|summary| ConfigWarningNotification {
                summary: summary.clone(),
                details: None,
                path: None,
                range: None,
            })
            .collect();
        Ok(InProcessClientStartArgs {
            // ACP 尚未实现 humanCommand 的一次性人工审批协商，保留上游拒绝路径。
            required_human_approval: false,
            arg0_paths,
            config: Arc::new(config),
            cli_overrides: serde_json::from_value(launch_overrides).map_err(|_| {
                crate::launch_config::invalid("CODEX_CONFIG has unsupported TOML values")
            })?,
            loader_overrides: loader_overrides(self),
            strict_config: true,
            cloud_config_bundle: CloudConfigBundleLoader::default(),
            embedded_network_policy,
            feedback: CodexFeedback::new(),
            log_db: None,
            state_db: Some(state_db),
            environment_manager: Arc::new(environment_manager),
            config_warnings,
            session_source: SessionSource::Custom("iyw-claw".to_string()),
            enable_codex_api_key_env: self.enable_codex_api_key_env,
            api_key: self.api_key.clone(),
            runtime_environment: self.runtime_environment.clone(),
            client_name: self.harness.client_name.clone(),
            client_version: self.harness.client_version.clone(),
            experimental_api: self.harness.experimental_api,
            mcp_server_openai_form_elicitation: self.mcp_server_openai_form_elicitation,
            opt_out_notification_methods: self.opt_out_notification_methods.clone(),
            channel_capacity: self.harness.channel_capacity,
        })
    }
}

async fn build_environment(
    config: &codex_core::config::Config,
    arg0_paths: &Arg0DispatchPaths,
) -> Result<EnvironmentManager, UpstreamError> {
    StartupStage::new("environment_manager")
        .finish(
            async {
                let runtime_paths = ExecServerRuntimeOptions::from_optional_paths(
                    arg0_paths.codex_self_exe.clone(),
                    arg0_paths.codex_linux_sandbox_exe.clone(),
                )
                .map_err(start_error)?;
                #[cfg(target_os = "macos")]
                let runtime_paths = runtime_paths.with_allowed_symlinked_codex_home(
                    codex_config::allowed_symlinked_codex_home(
                        &config.config_layer_stack,
                        &config.codex_home,
                    ),
                );
                EnvironmentManager::from_codex_home(
                    config.codex_home.clone(),
                    Some(runtime_paths),
                    config.http_client_factory(),
                )
                .await
                .map_err(start_error)
            }
            .await,
        )
        .map_err(start_error)
}

async fn build_config(
    args: &UpstreamStartArgs,
    arg0_paths: &Arg0DispatchPaths,
    launch: (Vec<AbsolutePathBuf>, &serde_json::Value),
) -> Result<codex_core::config::Config, UpstreamError> {
    let (workspace_roots, overrides_json) = launch;
    let overrides = ConfigOverrides {
        cwd: Some(canonical_cwd(args)?),
        codex_self_exe: arg0_paths.codex_self_exe.clone(),
        codex_linux_sandbox_exe: arg0_paths.codex_linux_sandbox_exe.clone(),
        main_execve_wrapper_exe: arg0_paths.main_execve_wrapper_exe.clone(),
        workspace_roots: Some(workspace_roots),
        extra_skill_roots: args
            .extra_skill_roots
            .iter()
            .filter_map(|path| AbsolutePathBuf::from_absolute_path_checked(path).ok())
            .collect(),
        ..Default::default()
    };
    ConfigBuilder::default()
        .cli_overrides(serde_json::from_value(overrides_json.clone()).map_err(|_| {
            crate::launch_config::invalid("CODEX_CONFIG has unsupported TOML values")
        })?)
        .codex_home(args.codex_home.clone())
        .fallback_cwd(Some(args.cwd.clone()))
        .harness_overrides(overrides)
        .loader_overrides(loader_overrides(args))
        .strict_config(true)
        .cloud_config_bundle(CloudConfigBundleLoader::default())
        .build()
        .await
        .map_err(start_error)
}

fn loader_overrides(args: &UpstreamStartArgs) -> LoaderOverrides {
    LoaderOverrides {
        ignore_user_config: args.config_json.is_some() || args.enable_codex_api_key_env,
        ..LoaderOverrides::default()
    }
}

fn validate_paths(args: &UpstreamStartArgs) -> Result<Vec<AbsolutePathBuf>, UpstreamError> {
    for (name, path) in [
        ("星河 home", &args.codex_home),
        ("working directory", &args.cwd),
        ("helper executable", &args.helper_executable),
    ] {
        if !path.is_absolute() {
            return Err(UpstreamError::Start(format!(
                "{name} must be an absolute path"
            )));
        }
    }
    if !args.helper_executable.is_file() {
        return Err(UpstreamError::Start(
            "helper executable does not exist".to_string(),
        ));
    }
    validate_optional_helper(
        "Linux sandbox helper",
        args.linux_sandbox_executable.as_deref(),
    )?;
    validate_optional_helper(
        "execve wrapper helper",
        args.main_execve_wrapper_executable.as_deref(),
    )?;
    workspace_roots(args)
}

fn validate_optional_helper(
    name: &str,
    path: Option<&std::path::Path>,
) -> Result<(), UpstreamError> {
    let Some(path) = path else {
        return Ok(());
    };
    if path.is_absolute() && path.is_file() {
        return Ok(());
    }
    Err(UpstreamError::Start(format!(
        "{name} must be an existing absolute file"
    )))
}

fn workspace_roots(args: &UpstreamStartArgs) -> Result<Vec<AbsolutePathBuf>, UpstreamError> {
    let cwd = canonical_cwd(args)?;
    if args.workspace_roots.is_empty() {
        return Err(UpstreamError::Start(
            "at least one workspace root is required".to_string(),
        ));
    }
    let roots = args
        .workspace_roots
        .iter()
        .map(|root| canonical_directory(root, "workspace root"))
        .collect::<Result<Vec<_>, _>>()?;
    if !roots.iter().any(|root| cwd.starts_with(root)) {
        return Err(UpstreamError::Start(
            "working directory must be contained by an existing workspace root".to_string(),
        ));
    }
    roots
        .into_iter()
        .map(AbsolutePathBuf::from_absolute_path_checked)
        .collect::<Result<Vec<_>, _>>()
        .map_err(start_error)
}

fn canonical_cwd(args: &UpstreamStartArgs) -> Result<PathBuf, UpstreamError> {
    canonical_directory(&args.cwd, "working directory")
}

fn canonical_directory(path: &std::path::Path, name: &str) -> Result<PathBuf, UpstreamError> {
    let directory = std::fs::canonicalize(path)
        .map_err(|error| start_error(format!("{name} cannot be resolved: {error}")))?;
    if directory.is_dir() {
        Ok(directory)
    } else {
        Err(UpstreamError::Start(format!(
            "{name} must be an existing directory"
        )))
    }
}

fn start_error(error: impl std::fmt::Display) -> UpstreamError {
    UpstreamError::Start(crate::diagnostics::safe_detail(&error.to_string()))
}
