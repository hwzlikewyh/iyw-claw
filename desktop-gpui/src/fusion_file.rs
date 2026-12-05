// 与主前端 fusion-file-reference 的白名单格式保持一致。
const HASH_LENGTH: usize = 64;
pub(crate) fn id(uri: &str) -> Option<&str> {
    let id = uri.strip_prefix("fusion-file:")?;
    let identity = id
        .strip_prefix("iyw-file-v1-")
        .or_else(|| id.strip_prefix("iyw-image-v1-"))?;
    let mut parts = identity.split('.');
    let (scope, digest, extension) = (parts.next()?, parts.next()?, parts.next()?);
    let hex = |s: &str| {
        s.len() == HASH_LENGTH
            && s.bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    };
    if !hex(scope)
        || !hex(digest)
        || extension.is_empty()
        || extension.len() > 16
        || parts.next().is_some()
        || !extension
            .bytes()
            .all(|b| b.is_ascii_digit() || b.is_ascii_lowercase())
    {
        return None;
    }
    Some(id)
}
pub(crate) fn markdown(name: &str, uri: &str) -> String {
    let mut label = String::new();
    for ch in name.chars() {
        if matches!(ch, '\\' | '[' | ']' | '(' | ')' | '`' | '*' | '_' | '~' | '<' | '>') {
            label.push('\\');
        }
        label.push(if matches!(ch, '\r' | '\n') { ' ' } else { ch });
    }
    format!("[{label}]({uri})")
}
