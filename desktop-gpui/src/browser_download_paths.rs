use super::*;

pub(super) fn download_root() -> PathBuf {
    if let Some(root) = dirs::download_dir() {
        return root.join(crate::desktop_brand::name());
    }
    std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join(".iyw-claw")
        .join("browser")
        .join("downloads")
}

pub(super) fn safe_filename(filename: &str) -> String {
    let safe = filename
        .chars()
        .map(|character| match character {
            '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
            value if value == char::from(92) || value.is_control() => '_',
            value => value,
        })
        .collect::<String>()
        .trim_matches([' ', '.'])
        .to_owned();
    if safe.is_empty() {
        "download".into()
    } else {
        safe
    }
}

pub(super) fn unique_path(
    root: &Path,
    filename: &str,
    id: u64,
    records: &HashMap<u64, Item>,
) -> PathBuf {
    let name = Path::new(filename);
    let stem = name
        .file_stem()
        .and_then(|value| value.to_str())
        .unwrap_or("download");
    let extension = name
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or_default();
    let suffix = if extension.is_empty() {
        String::new()
    } else {
        format!(".{extension}")
    };
    let busy = |path: &Path| path.exists() || records.values().any(|item| item.path == path);
    let first = root.join(filename);
    if !busy(&first) {
        return first;
    }
    for attempt in 1..=MAX_UNIQUE_PATH_ATTEMPTS {
        let candidate = root.join(format!("{stem}-{id}-{attempt}{suffix}"));
        if !busy(&candidate) {
            return candidate;
        }
    }
    root.join(format!("{stem}-{}{suffix}", uuid::Uuid::new_v4()))
}
