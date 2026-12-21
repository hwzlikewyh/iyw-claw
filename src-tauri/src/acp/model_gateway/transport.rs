use super::assets::Asset;

pub(super) fn valid_asset(asset: &Asset) -> bool {
    let Some((hash, mime)) = image_identity(&asset.image_id) else {
        return false;
    };
    asset.supported
        && asset.found
        && mime == asset.mime_type
        && hash == asset.sha256
        && asset.size_bytes > 0
        && asset.size_bytes <= super::limits::MAX_IMAGE_BYTES
        && resource_url(&asset.image_url).is_some()
}

pub(super) fn resource_url(raw: &str) -> Option<reqwest::Url> {
    let mut url = reqwest::Url::parse(raw).ok()?;
    if url.scheme() != "https"
        || url.host_str().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.fragment().is_some()
    {
        return None;
    }
    url.set_query(None);
    Some(url)
}

pub(super) fn image_identity(id: &str) -> Option<(&str, &'static str)> {
    let (scope, file) = id.strip_prefix("iyw-image-v1-")?.split_once('.')?;
    let (hash, extension) = file.split_once('.')?;
    let mime = match extension {
        "png" => "image/png",
        "jpg" => "image/jpeg",
        "webp" => "image/webp",
        "gif" => "image/gif",
        _ => return None,
    };
    (digest(scope) && digest(hash)).then_some((hash, mime))
}

fn digest(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
}
