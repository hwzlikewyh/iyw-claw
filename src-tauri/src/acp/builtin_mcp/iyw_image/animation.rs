use image::{
    codecs::gif::{GifEncoder, Repeat},
    Delay, Frame, ImageReader, Limits,
};
use rmcp::{model::CallToolResult, ErrorData};
use serde_json::{json, Value};
use std::io::Cursor;
use tokio::sync::Semaphore;

use super::{input, inspection, invalid, ImageRequest, IywGatewayService, SessionContext};
use crate::acp::delegation::image_loader::MAX_IMAGE_BYTES;

const MAX_FRAMES: usize = 16;
const MAX_INPUT_BYTES: usize = 64 * 1024 * 1024;
const MAX_FRAME_PIXELS: u64 = 4_194_304;
const MAX_TOTAL_PIXELS: u64 = 32_000_000;
const MAX_FRAME_EDGE: u32 = 4096;
const DEFAULT_DELAY: u64 = 200;
const TICK_MS: u64 = 10;
const MAX_DELAY: u64 = u16::MAX as u64 * TICK_MS;
const PALETTE_SPEED: i32 = 10;
static ENCODERS: Semaphore = Semaphore::const_new(1);

pub(super) async fn assemble(
    service: &IywGatewayService,
    authority: &SessionContext,
    request: ImageRequest,
) -> Result<CallToolResult, ErrorData> {
    let delay = validate(&request)?;
    let count = request.images.len();
    let bytes = service
        .image_io(
            "assemble_gif",
            encode_sources((service, authority), &request, delay),
        )
        .await?;
    let url = service.upload_bytes(bytes, "image/gif", "gif").await?;
    let delivery = request.delivery.unwrap_or_default();
    let delivered = service
        .deliver(
            authority,
            std::slice::from_ref(&url),
            delivery.display,
            delivery.register_artifact,
        )
        .await;
    tracing::info!(
        frames = count,
        delay_ms = delay,
        "[iyw-image] GIF assembled from ordered frames"
    );
    Ok(CallToolResult::structured(json!({
        "operation":"assemble-gif","status":"succeeded","images":[url],
        "metadata":{"output_format":"gif","frame_count":count,"frame_duration_ms":delay},
        "delivery":delivered,
    })))
}

fn validate(request: &ImageRequest) -> Result<u32, ErrorData> {
    if !(2..=MAX_FRAMES).contains(&request.images.len())
        || request.images.iter().any(|v| v.role() == "mask")
    {
        return Err(invalid(
            "assemble-gif requires 2-16 ordered stills without masks",
        ));
    }
    if request.count.is_some()
        || request.id.is_some()
        || !request.fallbacks.is_empty()
        || request.prompt.is_some()
    {
        return Err(invalid(
            "assemble-gif accepts frames, not a prompt, count or fallbacks",
        ));
    }
    if request
        .parameters
        .keys()
        .any(|key| key != "frame_duration_ms")
    {
        return Err(invalid(
            "Only parameters.frame_duration_ms applies to assemble-gif",
        ));
    }
    let delay = match request.parameters.get("frame_duration_ms") {
        None | Some(Value::Null) => DEFAULT_DELAY,
        Some(value) => value
            .as_u64()
            .filter(|n| (TICK_MS..=MAX_DELAY).contains(n))
            .ok_or_else(|| invalid("GIF frame duration must be 10-655350 ms"))?,
    };
    Ok(((delay + TICK_MS / 2) / TICK_MS * TICK_MS) as u32)
}

async fn encode_sources(
    context: (&IywGatewayService, &SessionContext),
    request: &ImageRequest,
    delay: u32,
) -> Result<Vec<u8>, ErrorData> {
    let permit = ENCODERS
        .acquire()
        .await
        .map_err(|_| invalid("GIF encoder is unavailable"))?;
    let mut bytes = 0;
    let mut frames = Vec::with_capacity(request.images.len());
    let mut canvas = None;
    for (index, source) in request.images.iter().enumerate() {
        let frame = input::load_frame(context, source, index).await?;
        bytes += frame.len();
        if bytes > MAX_INPUT_BYTES {
            return Err(invalid("GIF source images exceed 64 MiB combined"));
        }
        let size = inspection::dimensions(&frame)
            .ok_or_else(|| invalid("Unreadable GIF frame dimensions"))?;
        validate_canvas(size, canvas, request.images.len())?;
        canvas = Some(size);
        frames.push(frame);
    }
    tokio::task::spawn_blocking(move || {
        let _permit = permit;
        encode(frames, delay)
    })
    .await
    .map_err(|_| invalid("GIF encoding interrupted"))?
}

fn validate_canvas(
    size: (u32, u32),
    previous: Option<(u32, u32)>,
    count: usize,
) -> Result<(), ErrorData> {
    if previous.is_some_and(|other| other != size) {
        return Err(invalid("GIF frames must share the same canvas size"));
    }
    let pixels = u64::from(size.0) * u64::from(size.1);
    if pixels == 0
        || size.0.max(size.1) > MAX_FRAME_EDGE
        || pixels > MAX_FRAME_PIXELS
        || pixels.saturating_mul(count as u64) > MAX_TOTAL_PIXELS
    {
        return Err(invalid("GIF exceeds the preview budget. Use up to 4096 per edge, 4 MP per frame and 32 MP total"));
    }
    Ok(())
}

fn encode(frames: Vec<Vec<u8>>, delay: u32) -> Result<Vec<u8>, ErrorData> {
    let delay = Delay::from_numer_denom_ms(delay, 1);
    let mut output = Vec::new();
    let mut encoder = GifEncoder::new_with_speed(&mut output, PALETTE_SPEED);
    encoder
        .set_repeat(Repeat::Infinite)
        .map_err(|_| invalid("Could not set GIF loop"))?;
    for bytes in frames {
        let mut reader = ImageReader::new(Cursor::new(bytes))
            .with_guessed_format()
            .map_err(|_| invalid("Unknown GIF frame format"))?;
        let mut limits = Limits::default();
        limits.max_image_width = Some(MAX_FRAME_EDGE);
        limits.max_image_height = Some(MAX_FRAME_EDGE);
        limits.max_alloc = Some(MAX_INPUT_BYTES as u64);
        reader.limits(limits);
        let pixels = reader
            .decode()
            .map_err(|_| invalid("Unreadable GIF frame"))?
            .into_rgba8();
        encoder
            .encode_frame(Frame::from_parts(pixels, 0, 0, delay))
            .map_err(|_| invalid("Could not encode GIF frame"))?;
    }
    drop(encoder);
    if output.len() > MAX_IMAGE_BYTES {
        return Err(invalid("GIF exceeds 20 MiB. Reduce frame size or count"));
    }
    Ok(output)
}
