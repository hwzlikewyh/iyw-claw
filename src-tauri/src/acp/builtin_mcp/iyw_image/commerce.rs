use std::time::Instant;

use serde_json::{json, Map, Value};

use super::super::iyw_video_policy::{self, Charge};
use super::input::PreparedImage;
use super::result::{find_task_id, is_layer_operation, layer_result, result_from_value, TERMINAL};
use super::validation::validate_payload;
use super::{invalid, ImageExecution, ImageRequest, ImageResult, IywGatewayService};

pub(super) async fn generate(
    service: &IywGatewayService,
    execution: ImageExecution<'_>,
) -> Result<ImageResult, rmcp::ErrorData> {
    let operation = operation_for(execution.kind)?;
    let (payload, charge) = prepare_payload(execution.request, execution.kind, execution.images)?;
    if let Some(charge) = charge {
        let approval = service
            .image_context
            .as_ref()
            .and_then(|context| context.video_approval.as_ref())
            .ok_or_else(iyw_video_policy::not_approved)?
            .lock()
            .await;
        Box::pin(approval.confirm(charge)).await?;
    }
    let requested_channel = payload.get("modelChannel").cloned();
    tracing::info!(
        image_type = execution.kind,
        model_channel = requested_channel.as_ref().and_then(|value| value.as_u64()),
        explicit_channel = execution.request.parameters.contains_key("modelChannel"),
        "[iyw-image] platform image request channel selected"
    );
    let created = service
        .post_image_gateway(
            "/ai-application/api/commerce",
            &operation,
            Value::Object(payload),
        )
        .await?;
    let mut result = wait_for_task(
        service,
        (execution.kind, &operation),
        (created, &execution.request.wait),
    )
    .await?;
    if let Some(channel) = requested_channel {
        result.metadata["requested_model_channel"] = channel;
    }
    Ok(result)
}

pub(super) fn validate_request(
    request: &ImageRequest,
    kind: &str,
    images: &[PreparedImage],
) -> Result<(), rmcp::ErrorData> {
    prepare_payload(request, kind, images).map(|_| ())
}

fn prepare_payload(
    request: &ImageRequest,
    kind: &str,
    images: &[PreparedImage],
) -> Result<(Map<String, Value>, Option<Charge>), rmcp::ErrorData> {
    operation_for(kind)?;
    let mut payload = request.parameters.clone();
    if is_layer_operation(kind) {
        validate_layer_inputs(kind, &payload, images)?;
    }
    inject_prompt(&mut payload, request.prompt.as_deref());
    inject_images(&mut payload, kind, images);
    validate_payload(kind, &mut payload)?;
    let charge = if kind == "video" {
        iyw_video_policy::prepare_commerce(&mut payload)?
    } else {
        None
    };
    Ok((payload, charge))
}

fn validate_layer_inputs(
    kind: &str,
    payload: &Map<String, Value>,
    images: &[PreparedImage],
) -> Result<(), rmcp::ErrorData> {
    let input_count = images.len()
        + usize::from(payload.contains_key("reference"))
        + usize::from(payload.contains_key("imageUrls"));
    if input_count != 1 {
        return Err(invalid(
            "Layer separation requires one source image. Use a separate request for each source.",
        ));
    }
    if payload.contains_key("n") || payload.contains_key("batchSize") {
        return Err(invalid(
            "n and batchSize are candidate counts, not layer counts",
        ));
    }
    if kind == "separate-layers" && payload.contains_key("model") {
        return Err(invalid(
            "separate-layers uses the platform tool and does not take a model reference",
        ));
    }
    Ok(())
}

fn operation_for(kind: &str) -> Result<String, rmcp::ErrorData> {
    let operation = match kind {
        "variation" | "extend" | "mix" | "pattern-apply" | "material-product" | "ip-apply"
        | "extract-pattern" | "repeat-horizontal" | "separate-layers" | "color-transfer" => {
            "g_tools_generate_image"
        }
        "free-imitation" => "fission",
        "outpaint" => "outpainting",
        "super-resolution" => "SuperResolution",
        "split-layers" => "f_tools",
        "enhance" => "EnhanceImage",
        "convert" => "convert",
        "line-extraction" => "lineExtraction",
        "image-to-3d" => "ImageTo3D",
        "video" => "videoGenerator",
        "model-scene" | "background" => "modelScene",
        _ => return Err(invalid(format!("unsupported image type: {kind}"))),
    };
    Ok(operation.to_string())
}

fn inject_prompt(payload: &mut Map<String, Value>, prompt: Option<&str>) {
    if !payload.contains_key("prompt") {
        if let Some(prompt) = prompt.filter(|value| !value.trim().is_empty()) {
            payload.insert(
                "prompt".to_string(),
                Value::String(prompt.trim().to_string()),
            );
        }
    }
}

fn inject_images(payload: &mut Map<String, Value>, kind: &str, images: &[PreparedImage]) {
    if images.is_empty() {
        return;
    }
    let urls = images
        .iter()
        .map(|image| Value::String(image.url.clone()))
        .collect::<Vec<_>>();
    if matches!(kind, "variation" | "extend") {
        payload
            .entry("imageUrls")
            .or_insert_with(|| urls[0].clone());
    } else if kind == "mix" {
        payload.entry("imageUrls").or_insert(Value::Array(urls));
    } else if let Some(field) = first_image_field(kind) {
        payload
            .entry(field.to_string())
            .or_insert_with(|| urls[0].clone());
    } else if !payload.contains_key("imageUrls") {
        payload.insert("imageUrls".to_string(), Value::Array(urls));
    }
}

fn first_image_field(kind: &str) -> Option<&'static str> {
    match kind {
        "free-imitation" | "super-resolution" | "split-layers" | "line-extraction" | "video" => {
            Some("reference")
        }
        "outpaint" | "enhance" | "convert" | "image-to-3d" => Some("image"),
        _ => None,
    }
}

pub(super) async fn wait_for_task(
    service: &IywGatewayService,
    (kind, operation): (&str, &str),
    (created, wait): (Value, &super::WaitOptions),
) -> Result<ImageResult, rmcp::ErrorData> {
    let layered = is_layer_operation(kind);
    let parse = |value, id| {
        if layered {
            layer_result(operation, value, id)
        } else {
            result_from_value(operation, value, id)
        }
    };
    let task_id = find_task_id(&created);
    if task_id.is_none() || wait.timeout_seconds == Some(0) {
        return Ok(parse(created, task_id));
    }
    let task_id = task_id.expect("checked above");
    let deadline = Instant::now() + wait.platform_timeout();
    let mut result = parse(created, Some(task_id.clone()));
    let done =
        |r: &ImageResult| TERMINAL.contains(&r.status.as_str()) || layered && r.status == "partial";
    while !done(&result) && Instant::now() < deadline {
        let task = match query_task(service, &task_id, deadline).await {
            Ok(task) => task,
            Err(error) => {
                result.metadata["poll_error"] = error;
                break;
            }
        };
        let mut current = parse(task, Some(task_id.clone()));
        merge_outputs(layered, &result, &mut current);
        result = current;
        if done(&result) || !super::poll::pause(service, wait, deadline).await {
            break;
        }
    }
    Ok(result)
}

async fn query_task(
    service: &IywGatewayService,
    task_id: &String,
    deadline: Instant,
) -> Result<Value, Value> {
    super::poll::query(
        service,
        ("/ai-application/api/commerce", "getCommerceTaskDetail"),
        (json!({"taskId": task_id}), deadline),
    )
    .await
    .map_err(|error| {
        super::errors::details(&super::errors::query_failure(
            error,
            std::slice::from_ref(task_id),
            "/ai-application/api/commerce/getCommerceTaskDetail",
        ))
    })
}

fn merge_outputs(layered: bool, previous: &ImageResult, current: &mut ImageResult) {
    if !layered {
        super::result::preserve_images(&previous.images, &mut current.images);
        return;
    }
    // 最后一次明确返回的图层列表优先，阶段性的合成预览不能替换它。
    if previous.metadata["explicit_layers"] == true && current.metadata["explicit_layers"] != true {
        current.images.clone_from(&previous.images);
        current.metadata["explicit_layers"] = Value::Bool(true);
    } else if current.images.is_empty() {
        current.images.clone_from(&previous.images);
    }
}
