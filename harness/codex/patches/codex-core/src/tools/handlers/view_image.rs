use codex_code_mode::CodeModeToolResult;
use codex_exec_server::GetMetadataOptions;
use codex_exec_server::ReadFileOptions;
use codex_protocol::items::ImageViewItem;
use codex_protocol::items::TurnItem;
use codex_protocol::models::DEFAULT_IMAGE_DETAIL;
use codex_protocol::models::FunctionCallOutputBody;
use codex_protocol::models::FunctionCallOutputContentItem;
use codex_protocol::models::FunctionCallOutputPayload;
use codex_protocol::models::ImageDetail;
use codex_protocol::models::ImageReference;
use codex_protocol::models::ResponseInputItem;
use codex_protocol::openai_models::InputModality;
use codex_utils_image::MAX_SANITIZED_IMAGE_BYTES;
use codex_utils_image::PromptImageDecoder;
use codex_utils_image::data_url_from_bytes;
use codex_utils_path_uri::PathUri;
use serde::Deserialize;

use crate::function_tool::FunctionCallError;
use crate::image_preparation::ImagePreparationMode;
use crate::image_preparation::resize_image;
use crate::original_image_detail::can_request_original_image_detail;
use crate::tools::context::ToolEnvironments;
use crate::tools::context::ToolInvocation;
use crate::tools::context::ToolOutput;
use crate::tools::context::ToolPayload;
use crate::tools::context::boxed_tool_output;
use crate::tools::handlers::ToolEnvironmentArgs;
use crate::tools::handlers::function_tool_environment;
use crate::tools::handlers::parse_arguments;
use crate::tools::handlers::selected_executor;
use crate::tools::handlers::view_image_spec::ViewImageToolOptions;
use crate::tools::handlers::view_image_spec::create_view_image_tool;
use crate::tools::registry::CoreToolRuntime;
use crate::tools::registry::ToolExecutor;
use codex_tools::ToolName;
use codex_tools::ToolSpec;

pub struct ViewImageHandler {
    options: ViewImageToolOptions,
}

#[path = "view_stored_image.rs"]
mod stored;

impl Default for ViewImageHandler {
    fn default() -> Self {
        Self {
            options: ViewImageToolOptions {
                can_request_original_image_detail: false,
                unified_image_budget: false,
                environment_id_description: None,
            },
        }
    }
}

impl ViewImageHandler {
    pub(crate) fn new(options: ViewImageToolOptions) -> Self {
        Self { options }
    }
}

const VIEW_IMAGE_UNSUPPORTED_MESSAGE: &str =
    "view_image is not allowed because you do not support image inputs";
const VIEW_IMAGE_INVALID_MESSAGE: &str =
    "unable to process image: invalid or unsupported image data";

#[derive(Deserialize)]
struct ViewImageArgs {
    path: String,
    detail: Option<String>,
}

struct ImageLoadContext<'a> {
    sanitize: bool,
    session: &'a crate::session::session::Session,
    environments: &'a ToolEnvironments,
    step_context: &'a crate::session::step_context::StepContext,
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum ViewImageDetail {
    High,
    Original,
}

impl ToolExecutor<ToolInvocation> for ViewImageHandler {
    fn tool_name(&self) -> ToolName {
        ToolName::plain("view_image")
    }

    fn spec(&self) -> ToolSpec {
        create_view_image_tool(self.options)
    }

    fn supports_parallel_tool_calls(&self) -> bool {
        true
    }

    fn handle(&self, invocation: ToolInvocation) -> codex_tools::ToolExecutorFuture<'_> {
        Box::pin(self.handle_call(invocation))
    }
}

impl ViewImageHandler {
    async fn handle_call(
        &self,
        invocation: ToolInvocation,
    ) -> Result<Box<dyn crate::tools::context::ToolOutput>, FunctionCallError> {
        if !invocation
            .step_context
            .settings
            .model_info
            .input_modalities
            .contains(&InputModality::Image)
        {
            return Err(FunctionCallError::RespondToModel(
                VIEW_IMAGE_UNSUPPORTED_MESSAGE.to_string(),
            ));
        }

        let ToolInvocation {
            environments,
            session,
            step_context,
            payload,
            call_id,
            ..
        } = invocation;
        let turn = step_context.turn.clone();

        let arguments = match payload {
            ToolPayload::Function { arguments } => arguments,
            _ => {
                return Err(FunctionCallError::RespondToModel(
                    "view_image handler received unsupported payload".to_string(),
                ));
            }
        };

        let ViewImageArgs { path, detail } = parse_arguments(&arguments)?;
        // Keep accepting previously supported detail hints after they disappear from the schema.
        let detail = match detail.as_deref() {
            None => None,
            Some("high") => Some(ViewImageDetail::High),
            Some("original") => Some(ViewImageDetail::Original),
            Some(detail) => {
                return Err(FunctionCallError::RespondToModel(format!(
                    "view_image.detail only supports `high` or `original`; omit `detail` for default high resized behavior, got `{detail}`"
                )));
            }
        };

        if path.starts_with(crate::client::managed_images::IMAGE_ID_PREFIX) {
            let original = self.options.unified_image_budget ||
                can_request_original_image_detail(&step_context.settings.model_info)
                    && matches!(detail, Some(ViewImageDetail::Original));
            let request = stored::StoredImageRequest {
                image: ImageReference::File { file_id: path },
                detail: if original { ImageDetail::Original } else { DEFAULT_IMAGE_DETAIL },
                unified_image_budget: self.options.unified_image_budget,
            };
            return Ok(boxed_tool_output(stored::load(&session, request).await?));
        }
        let mode = ImagePreparationMode::for_model(
            &turn.config.features,
            &step_context.settings.model_info,
        );
        let sanitize = mode.decoder == PromptImageDecoder::Sanitizer;
        let invalid_image =
            || FunctionCallError::RespondToModel(VIEW_IMAGE_INVALID_MESSAGE.to_string());

        let (file_bytes, image_view_path) = load_image_source(
            ImageLoadContext {
                session: &session,
                sanitize,
                environments: &environments,
                step_context: &step_context,
            },
            &path,
        )
        .await?;
        // Validate before passing the image to Code Mode or history.
        if !sanitize {
            image::load_from_memory(&file_bytes).map_err(|_| invalid_image())?;
        } else if file_bytes.len() > MAX_SANITIZED_IMAGE_BYTES {
            return Err(invalid_image());
        }

        let can_request_original_detail =
            can_request_original_image_detail(&step_context.settings.model_info);
        let use_original_detail = self.options.unified_image_budget
            || can_request_original_detail && matches!(detail, Some(ViewImageDetail::Original));
        let image_detail = if use_original_detail {
            ImageDetail::Original
        } else {
            DEFAULT_IMAGE_DETAIL
        };

        // Return the original so history can resize it and report the change to the model.
        let image_url = data_url_from_bytes("application/octet-stream", &file_bytes);
        if sanitize {
            // Check the image now so view_image can report an error before returning it.
            resize_image(&image_url, &mut Some(image_detail), mode).map_err(|_| invalid_image())?;
        }

        if let Some(path) = image_view_path {
            let item = TurnItem::ImageView(ImageViewItem { id: call_id.into(), path });
            session.emit_turn_item_started(turn.as_ref(), &item).await;
            session.emit_turn_item_completed(turn.as_ref(), item).await;
        }

        Ok(boxed_tool_output(ViewImageOutput {
            image_url,
            image_detail,
            unified_image_budget: self.options.unified_image_budget,
        }))
    }
}

fn has_http_scheme(value: &str) -> bool {
    value.split_once(':').is_some_and(|(scheme, _)| {
        scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https")
    })
}

async fn load_image_source(
    context: ImageLoadContext<'_>,
    path: &str,
) -> Result<(Vec<u8>, Option<PathUri>), FunctionCallError> {
    if path.trim().is_empty() {
        return Err(FunctionCallError::RespondToModel(
            "Provide the exact path or managed ID of an existing image.".into(),
        ));
    }
    if has_http_scheme(path) {
        let bytes = context
            .session
            .services
            .model_client
            .download_remote_image(path)
            .await
            .map_err(|error| FunctionCallError::RespondToModel(error.to_string()))?;
        return Ok((bytes, None));
    }
    let turn_environment =
        selected_executor(context.environments, &context.step_context.environments)?;
    let path_uri = turn_environment.cwd().join(path).map_err(|err| {
        FunctionCallError::RespondToModel(format!(
            "unable to resolve image path `{path}` against environment cwd `{}`: {err}",
            turn_environment.cwd(),
        ))
    })?;
    let model_visible_path = path_uri.inferred_native_path_string();
    let sandbox = turn_environment.sandbox_context(/*additional_permissions*/ None);
    let fs = turn_environment.environment().get_filesystem();
    let metadata = || fs.get_metadata(&path_uri, GetMetadataOptions::default(), Some(&sandbox));
    let result = match metadata().await {
        // 生成工具刚返回时，允许本机文件有一次短暂的落盘延迟。
        Err(error)
            if error.kind() == std::io::ErrorKind::NotFound
                && !turn_environment.environment().is_remote() =>
        {
            const IMAGE_READY_DELAY: std::time::Duration = std::time::Duration::from_millis(200);
            tokio::time::sleep(IMAGE_READY_DELAY).await;
            metadata().await
        }
        other => other,
    };
    let metadata = result.map_err(|error| {
        FunctionCallError::RespondToModel(format!(
            "unable to locate image at `{model_visible_path}`: {error}. Check the producer's exit status and list the output directory. Use the exact existing filename or supplied attachment path."
        ))
    })?;
    if !metadata.is_file {
        return Err(FunctionCallError::RespondToModel(format!(
            "image path `{model_visible_path}` is not a file"
        )));
    }
    if context.sanitize && metadata.size > MAX_SANITIZED_IMAGE_BYTES as u64 {
        return Err(FunctionCallError::RespondToModel(VIEW_IMAGE_INVALID_MESSAGE.to_string()));
    }
    let bytes = fs
        .read_file(&path_uri, ReadFileOptions::default(), Some(&sandbox))
        .await
        .map_err(|error| {
            FunctionCallError::RespondToModel(format!(
                "unable to read image at `{model_visible_path}`: {error}"
            ))
        })?;
    Ok((bytes, Some(path_uri)))
}

impl CoreToolRuntime for ViewImageHandler {
    fn environments_for_input(
        &self,
        invocation: &ToolInvocation,
    ) -> Result<ToolEnvironments, FunctionCallError> {
        function_tool_environment(invocation, |args: ToolEnvironmentArgs| args.environment_id)
    }

    fn is_builtin_control_tool(&self) -> bool {
        true
    }
}

pub struct ViewImageOutput {
    image_url: String,
    image_detail: ImageDetail,
    unified_image_budget: bool,
}

impl ToolOutput for ViewImageOutput {
    fn log_output(&self) -> String {
        format!("<image data URL omitted: {} bytes>", self.image_url.len())
    }

    fn success_for_logging(&self) -> bool {
        true
    }

    fn to_response_item(&self, call_id: &str, _payload: &ToolPayload) -> ResponseInputItem {
        let body =
            FunctionCallOutputBody::ContentItems(vec![FunctionCallOutputContentItem::InputImage {
                image: ImageReference::Inline {
                    image_url: self.image_url.clone(),
                },
                detail: Some(self.image_detail),
            }]);
        let output = FunctionCallOutputPayload {
            body,
            success: Some(true),
        };

        ResponseInputItem::FunctionCallOutput {
            call_id: call_id.to_string(),
            output,
        }
    }

    fn code_mode_result(&self, _payload: &ToolPayload) -> CodeModeToolResult {
        let value = if self.unified_image_budget {
            serde_json::json!({ "image_url": self.image_url })
        } else {
            serde_json::json!({
                "image_url": self.image_url,
                "detail": self.image_detail
            })
        };
        CodeModeToolResult::from(value)
    }
}
