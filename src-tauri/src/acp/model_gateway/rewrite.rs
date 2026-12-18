use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::sync::Arc;

use super::{
    assets::{Asset, AssetCache, AssetKey},
    error::GatewayError,
    json_scan::{self, ImageFormat, ImageSlot},
    media,
    spool::Spool,
    Runtime,
};

pub(super) enum Output {
    Request(Spool),
    Prepared(Asset),
}

pub(super) type RequestContext<'a> = (
    &'a str,
    &'a str,
    super::auth::AccountScope,
    Option<&'a super::routing::ModelRoute>,
);

struct Replacement {
    bytes: Vec<u8>,
    copy_fields: Vec<std::ops::Range<u64>>,
}

impl Replacement {
    fn literal(bytes: impl Into<Vec<u8>>) -> Self {
        Self {
            bytes: bytes.into(),
            copy_fields: Vec::new(),
        }
    }
}

pub(super) async fn prepare(
    runtime: &Arc<Runtime>,
    body: Spool,
    (path, token, scope, route): RequestContext<'_>,
) -> Result<Output, GatewayError> {
    scope.check(token)?;
    let editing = path.ends_with("/images/edits");
    let scan_required = route.is_some()
        || editing
        || path.ends_with("/images/generations")
        || path.ends_with("/images/input/prepare");
    let scan_path = path.to_owned();
    let route = route.cloned();
    let (body, scan) = super::work::blocking(runtime, move || {
        let mut scan = if scan_required || body.may_contain_images()? {
            json_scan::scan(body.reader()?, &scan_path)?
        } else {
            Default::default()
        };
        if let Some(route) = route {
            if let Some(rewritten) = scan.route_model(&route, &body)? {
                return Ok((rewritten, scan));
            }
        }
        Ok::<_, GatewayError>((body, scan))
    })
    .await?;
    super::reference_access::validate(runtime, &scan, (token, scope)).await?;
    if scan.images.is_empty() && scan.edit_fields.is_empty() {
        return Ok(Output::Request(body));
    }
    let inline = scan.images.iter().any(|image| image.managed_id.is_none());
    let _permit = if inline {
        Some(
            runtime
                .images
                .acquire()
                .await
                .map_err(|_| GatewayError::unavailable("Image queue closed"))?,
        )
    } else {
        None
    };
    prepare_images(runtime, body, (scan, token, scope)).await
}

async fn prepare_images(
    runtime: &Arc<Runtime>,
    mut body: Spool,
    (scan, token, scope): (json_scan::Scan, &str, super::auth::AccountScope),
) -> Result<Output, GatewayError> {
    let mut replacements = scan
        .edit_fields
        .into_iter()
        .map(|(range, bytes)| (range, Replacement::literal(bytes)))
        .collect::<Vec<_>>();
    let (original_bytes, image_count) = (body.len(), scan.images.len());
    let mut prepared_images = 0;
    for slot in scan.images {
        if let Some(id) = &slot.managed_id {
            // 旧签名 URL 转回受管引用，继续由 Fusion 校验并签发可用地址。
            replacements.push((slot.replace.clone(),
                reference_replacement(&slot, &format!("iyw-image:{id}"))?));
            if let Some(range) = &slot.rename {
                replacements.push((range.clone(),
                    Replacement::literal(br#""image_url""#.as_slice())));
            }
            continue;
        }
        let (returned, slot, asset) = prepare_inline(runtime, body, (slot, token, scope)).await?;
        body = returned;
        if scan.operation == "upload" && !matches!(slot.format, ImageFormat::Edit) {
            return Ok(Output::Prepared(asset));
        }
        push_replacement(&mut replacements, &slot, &asset)?;
        prepared_images += 1;
    }
    if replacements.is_empty() {
        return Ok(Output::Request(body));
    }
    let rewritten = super::work::blocking(runtime, move || apply(body, replacements)).await?;
    tracing::debug!(target: "model_gateway", model=scan.model, image_count, prepared_images,
        deferred_images=image_count-prepared_images,
        original_bytes, final_bytes=rewritten.len(), "local model request preparation complete");
    Ok(Output::Request(rewritten))
}

async fn prepare_inline(
    runtime: &Runtime,
    body: Spool,
    (slot, token, scope): (ImageSlot, &str, super::auth::AccountScope),
) -> Result<(Spool, ImageSlot, Asset), GatewayError> {
    let (body, slot, hash) = super::work::blocking(runtime, move || {
        let mut hash = media::encoded_digest(&body, &slot)?;
        if let Some(file) = &slot.file {
            let mut scoped = Sha256::new();
            scoped.update(hash);
            scoped.update(file.filename.as_bytes());
            scoped.update([0]);
            scoped.update(slot.mime.as_deref().unwrap_or_default().as_bytes());
            hash = scoped.finalize().into();
        }
        Ok::<_, GatewayError>((body, slot, hash))
    })
    .await?;
    let key = AssetCache::key(scope, &hash);
    let _same_asset = runtime.asset_locks[usize::from(key.digest[0]) % runtime.asset_locks.len()]
        .lock()
        .await;
    key.scope.check(token)?;
    if let Some(asset) = runtime.cache.get(&key) {
        validate_cached(&slot, &asset)?;
        return Ok((body, slot, asset));
    }
    if slot.file.is_some() {
        return prepare_file(runtime, body, (slot, token, key)).await;
    }
    let (body, slot, decoded) = super::work::blocking(runtime, move || {
        let prepared = media::decode(&body, &slot, hash)?;
        Ok::<_, GatewayError>((body, slot, prepared))
    })
    .await?;
    let asset = runtime.upload((token, key), decoded).await?;
    Ok((body, slot, asset))
}

fn validate_cached(slot: &ImageSlot, asset: &Asset) -> Result<(), GatewayError> {
    if slot
        .mime
        .as_deref()
        .is_some_and(|mime| mime != asset.mime_type)
    {
        return Err(GatewayError::input(
            "Image MIME type does not match cached bytes",
        ));
    }
    Ok(())
}

async fn prepare_file(
    runtime: &Runtime,
    body: Spool,
    (slot, token, key): (ImageSlot, &str, AssetKey),
) -> Result<(Spool, ImageSlot, Asset), GatewayError> {
    let (body, slot, descriptor, file) = super::work::blocking(runtime, move || {
        let (descriptor, file) = super::file_input::decode(&body, &slot)?;
        Ok::<_, GatewayError>((body, slot, descriptor, file))
    })
    .await?;
    let api_url = super::target::resolve(&runtime.upstream, "/v1/files")?;
    let result = super::file_upload::FileTransfer {
        client: &runtime.client,
        api_url: &api_url,
        token,
        scope: key.scope,
    }
    .upload(&descriptor, file)
    .await?;
    let asset = Asset::from(result);
    key.scope.check(token)?;
    runtime.cache.insert(key, asset.clone());
    Ok((body, slot, asset))
}

fn replacement(slot: &ImageSlot, asset: &Asset) -> Result<Replacement, GatewayError> {
    if let Some(file) = &slot.file {
        let value = serde_json::json!({"type":file.text_type,"text":format!("fusion-file:{}",asset.image_id)});
        return serde_json::to_vec(&value)
            .map(Replacement::literal)
            .map_err(|_| GatewayError::unavailable("File reference encoding failed"));
    }
    reference_replacement(slot, &asset.image_url)
}

fn reference_replacement(slot: &ImageSlot, reference: &str) -> Result<Replacement, GatewayError> {
    let value = match slot.format {
        ImageFormat::Messages => {
            serde_json::json!({"type":"url", "url":reference})
        }
        ImageFormat::Responses | ImageFormat::Chat => {
            serde_json::json!(reference)
        }
        ImageFormat::Edit => serde_json::json!(reference),
    };
    let mut bytes = serde_json::to_vec(&value)
        .map_err(|_| GatewayError::unavailable("Image reference encoding failed"))?;
    let copy_fields = if matches!(slot.format, ImageFormat::Messages) {
        slot.source_extra.clone()
    } else {
        Vec::new()
    };
    if !copy_fields.is_empty() {
        bytes.pop();
    }
    Ok(Replacement { bytes, copy_fields })
}

fn push_replacement(
    replacements: &mut Vec<(std::ops::Range<u64>, Replacement)>,
    slot: &ImageSlot,
    asset: &Asset,
) -> Result<(), GatewayError> {
    replacements.push((slot.replace.clone(), replacement(slot, asset)?));
    if let Some(range) = &slot.rename {
        replacements.push((
            range.clone(),
            Replacement::literal(br#""image_url""#.as_slice()),
        ));
    }
    Ok(())
}

fn apply(
    body: Spool,
    mut replacements: Vec<(std::ops::Range<u64>, Replacement)>,
) -> Result<Spool, GatewayError> {
    replacements.sort_by_key(|(range, _)| (range.start, range.end));
    let mut reader = body.reader()?;
    let mut file = super::spool_budget::SpoolWriter::new()?;
    let mut offset = 0;
    for (range, value) in replacements {
        if range.start < offset {
            return Err(GatewayError::input("Overlapping request fields"));
        }
        std::io::copy(&mut reader.by_ref().take(range.start - offset), &mut file)?;
        std::io::copy(
            &mut reader.by_ref().take(range.end - range.start),
            &mut std::io::sink(),
        )?;
        file.write_all(&value.bytes)?;
        for field in &value.copy_fields {
            file.write_all(b",")?;
            let mut source = body.reader_at(field.start)?.take(field.end - field.start);
            std::io::copy(&mut source, &mut file)?;
        }
        if !value.copy_fields.is_empty() {
            file.write_all(b"}")?;
            // try_clone 的文件句柄共享游标，复制额外字段后恢复主读取位置。
            reader = body.reader_at(range.end)?;
        }
        offset = range.end;
    }
    std::io::copy(&mut reader, &mut file)?;
    Spool::from_file(file)
}
