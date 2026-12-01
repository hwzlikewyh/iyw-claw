use super::assets::Asset;

pub(super) fn valid_asset(asset: &Asset) -> bool {
    let Some(identity) = asset.image_id.strip_prefix("iyw-image-v1-") else {
        return false;
    };
    let parts: Vec<_> = identity.split('.').collect();
    if parts.len() != 3 || !digest(parts[0]) || !digest(parts[1]) {
        return false;
    }
    let extension = match asset.mime_type.as_str() {
        "image/png" => "png",
        "image/jpeg" => "jpg",
        "image/webp" => "webp",
        "image/gif" => "gif",
        _ => return false,
    };
    let url = reqwest::Url::parse(&asset.image_url).ok();
    asset.supported
        && asset.found
        && parts[2] == extension
        && parts[1] == asset.sha256
        && asset.size_bytes > 0
        && asset.size_bytes <= super::limits::MAX_IMAGE_BYTES
        && url.is_some_and(|url| {
            url.scheme() == "https"
                && url.host_str().is_some()
                && url.username().is_empty()
                && url.password().is_none()
                && url.fragment().is_none()
        })
}

fn digest(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
}
