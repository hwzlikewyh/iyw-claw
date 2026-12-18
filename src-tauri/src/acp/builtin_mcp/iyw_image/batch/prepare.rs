use std::collections::HashSet;
use std::time::Instant;

use super::{ExecutionContext, PreparedTask};
use crate::acp::builtin_mcp::iyw_image::input::ImageValidation;
use crate::acp::builtin_mcp::iyw_image::{
    fusion, preflight_kind, prepare_images, recovery, select_kind, validate_request,
    ImageBatchRequest, ImageRequest, ImageSource, PreparedImage,
};
use crate::acp::builtin_mcp::iyw_tool_policy::ensure_image_enabled;

use super::super::limits::{MAX_BATCH_EXECUTIONS, MAX_BATCH_ITEMS};
const MAX_ID_CHARS: usize = 64;

pub(super) fn validate_batch(request: &ImageBatchRequest) -> Result<(), rmcp::ErrorData> {
    if !(1..=MAX_BATCH_ITEMS).contains(&request.requests.len()) {
        return Err(super::super::invalid(format!(
            "requests must contain between 1 and {MAX_BATCH_ITEMS} items"
        )));
    }
    let mut ids = HashSet::new();
    let mut executions: usize = 0;
    for item in &request.requests {
        ensure_image_enabled(item.kind.as_deref())?;
        validate_request(item)?;
        validate_batch_item(item, &mut ids)?;
        let kind = select_kind(item.kind.as_deref(), &item.prompt, item.images.len());
        let automatic_fallback = recovery::automatic_platform_kind(item, &kind).is_some();
        let candidates = item
            .fallbacks
            .len()
            .saturating_add(1)
            .saturating_add(usize::from(automatic_fallback));
        executions = executions.saturating_add(item.count().saturating_mul(candidates));
    }
    if executions > MAX_BATCH_EXECUTIONS {
        return Err(super::super::invalid(
            format!("planned candidate executions, including count and fallbacks but excluding automatic output retries, must not exceed {MAX_BATCH_EXECUTIONS}; split into multiple batches"),
        ));
    }
    Ok(())
}

pub(super) async fn prepare_single(
    context: ExecutionContext<'_>,
    request: ImageRequest,
) -> Result<PreparedTask, rmcp::ErrorData> {
    ensure_image_enabled(request.kind.as_deref())?;
    validate_request(&request)?;
    let mut task = plan_task(TaskSeed {
        index: 0,
        id: None,
        request,
    })?;
    recovery::validate_models(
        context.service,
        (&task.request, &task.kind),
        (&task.candidates, &placeholder_images(&task.request.images)),
    )
    .await?;
    prepare_task(context, &mut task).await?;
    Ok(task)
}

pub(super) fn plan_tasks(
    requests: Vec<ImageRequest>,
) -> Result<Vec<PreparedTask>, rmcp::ErrorData> {
    let mut tasks = Vec::with_capacity(requests.len());
    for (index, request) in requests.into_iter().enumerate() {
        let id = request.id.as_deref().map(str::trim).map(str::to_string);
        tasks.push(plan_task(TaskSeed { index, id, request })?);
    }
    Ok(tasks)
}

fn validate_batch_item(
    item: &ImageRequest,
    ids: &mut HashSet<String>,
) -> Result<(), rmcp::ErrorData> {
    if item.delivery.is_some() {
        return Err(super::super::invalid(
            "delivery must be provided once at the batch root",
        ));
    }
    if item.parameters.contains_key("n") || item.parameters.contains_key("batchSize") {
        return Err(super::super::invalid(
            "batch requests must use count instead of parameters.n or parameters.batchSize",
        ));
    }
    let Some(id) = item.id.as_deref() else {
        return Ok(());
    };
    let id = id.trim();
    if id.is_empty() || id.chars().count() > MAX_ID_CHARS {
        return Err(super::super::invalid(
            "request id must contain 1 to 64 characters",
        ));
    }
    if !ids.insert(id.to_string()) {
        return Err(super::super::invalid("request ids must be unique"));
    }
    Ok(())
}

fn plan_task(seed: TaskSeed) -> Result<PreparedTask, rmcp::ErrorData> {
    let routing_prompt = seed
        .request
        .parameters
        .get("prompt")
        .and_then(|value| value.as_str())
        .map(str::to_owned)
        .or_else(|| seed.request.prompt.clone());
    let kind = select_kind(
        seed.request.kind.as_deref(),
        &routing_prompt,
        seed.request.images.len(),
    );
    let placeholders = placeholder_images(&seed.request.images);
    preflight_kind(&seed.request, &kind, &placeholders)?;
    let candidates = recovery::prepare_candidates(&seed.request, &kind, &placeholders)?;
    Ok(PreparedTask {
        index: seed.index,
        id: seed.id,
        kind,
        request: seed.request,
        images: Vec::new(),
        candidates,
    })
}

pub(super) async fn prepare_task(
    context: ExecutionContext<'_>,
    task: &mut PreparedTask,
) -> Result<(), rmcp::ErrorData> {
    let started = Instant::now();
    task.images = prepare_inputs(context, &task.request, (&task.kind, &task.candidates)).await?;
    bind_auto_models(context, task).await?;
    task.request.images.clear();
    if task.kind == "edit" {
        task.request.parameters.remove("mask");
    }
    tracing::info!(
        selected_type = %task.kind, image_count = task.images.len(), batch_index = task.index,
        preparation_ms = started.elapsed().as_millis(),
        "[iyw-image] image route prepared; generation can start"
    );
    Ok(())
}

async fn bind_auto_models(
    context: ExecutionContext<'_>,
    task: &mut PreparedTask,
) -> Result<(), rmcp::ErrorData> {
    let mut used = HashSet::new();
    for (index, request) in std::iter::once(&mut task.request)
        .chain(task.candidates.iter_mut())
        .enumerate()
    {
        let kind = if index == 0 {
            task.kind.clone()
        } else {
            request.kind.clone().unwrap_or_default()
        };
        if !matches!(kind.as_str(), "generate" | "edit") {
            continue;
        }
        if let Some(selection) =
            fusion::auto_model(context.service, (request, &kind), &task.images).await?
        {
            selection.apply(request);
            tracing::info!(selected_type=%kind,"[iyw-image] automatic image model selected");
        }
        let mut params = request.parameters.clone();
        params.remove("prompt");
        if !used.insert((kind, serde_json::Value::Object(params))) {
            return Err(super::super::invalid(
                "Duplicate fallback after image model selection",
            ));
        }
    }
    Ok(())
}

async fn prepare_inputs(
    context: ExecutionContext<'_>,
    request: &ImageRequest,
    (kind, candidates): (&str, &[ImageRequest]),
) -> Result<Vec<PreparedImage>, rmcp::ErrorData> {
    let image_context = (context.service, context.authority);
    let images = if kind == "edit"
        || candidates
            .iter()
            .any(|request| request.kind.as_deref() == Some("edit"))
    {
        fusion::prepare_edit_images(image_context, (request, kind)).await?
    } else {
        prepare_images(image_context, &request.images, ImageValidation::Platform).await?
    };
    preflight_kind(request, kind, &images)?;
    recovery::validate_models(context.service, (request, kind), (candidates, &images)).await?;
    for candidate in candidates {
        preflight_kind(
            candidate,
            candidate.kind.as_deref().expect("candidate type validated"),
            &images,
        )?;
    }
    Ok(images)
}

struct TaskSeed {
    index: usize,
    id: Option<String>,
    request: ImageRequest,
}

pub(super) fn placeholder_images(sources: &[ImageSource]) -> Vec<PreparedImage> {
    sources
        .iter()
        .map(|source| PreparedImage {
            url: "https://preflight.invalid/image.png".to_string(),
            role: source.role().to_string(),
            mime_type: Some("image/png".to_string()),
            dimensions: None,
            byte_size: None,
        })
        .collect()
}
