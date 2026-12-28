use gpui_kit::assets::IconName;
use std::path::Path;

fn extension(path: &str) -> Option<&str> {
    Path::new(path).extension()?.to_str()
}

pub(crate) fn visual(kind: &str, path: &str, title: &str) -> (&'static str, IconName, u32) {
    if kind == "directory" {
        return ("文件夹", IconName::Folder, 0xf59e0b);
    }
    let url = (kind == "url")
        .then(|| url::Url::parse(path).ok())
        .flatten();
    let path = url.as_ref().map(|u| u.path()).unwrap_or(path);
    let ext = extension(path)
        .or_else(|| extension(title))
        .unwrap_or_default()
        .to_ascii_lowercase();
    classify((kind, path), &ext)
}

fn classify((kind, path): (&str, &str), ext: &str) -> (&'static str, IconName, u32) {
    match ext {
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "svg" | "bmp" | "avif" | "ico" => {
            ("图片", IconName::FileImage, 0x0ea5e9)
        }
        _ if kind == "url" => ("链接", IconName::Link2, 0x3b82f6),
        "pdf" | "doc" | "docx" | "txt" | "md" | "ppt" | "pptx" | "epub" | "odt" | "rtf" | "rst"
        | "markdown" => ("文档", IconName::FileText, 0x8b5cf6),
        "xls" | "xlsx" | "ods" | "csv" | "tsv" => ("表格", IconName::FileSpreadsheet, 0x10b981),
        "zip" | "7z" | "rar" | "gz" | "xz" | "tar" | "bz2" | "zst" | "tgz" | "iso" | "cab"
        | "lz" | "lzma" => ("压缩包", IconName::FileArchive, 0xf97316),
        "mp4" | "mov" | "avi" | "webm" | "mkv" | "3gp" | "m4v" | "ogv" => {
            ("视频", IconName::FileVideoCamera, 0xf43f5e)
        }
        "mp3" | "wav" | "ogg" | "m4a" | "aac" | "flac" | "opus" | "oga" | "wma" => {
            ("音频", IconName::FileMusic, 0xd946ef)
        }
        "db" | "sqlite" | "sqlite3" | "duckdb" | "pgsql" | "sql" => {
            ("数据库", IconName::Database, 0x0284c7)
        }
        "woff" | "woff2" | "ttf" | "otf" | "eot" => ("字体", IconName::Type, 0x14b8a6),
        "json" | "jsonl" | "json5" | "jsonc" | "toml" | "yaml" | "yml" | "xml" | "ini" | "cfg"
        | "env" | "conf" | "gql" | "graphql" | "xsd" | "xsl" | "ndjson" | "plist"
        | "properties" | "hcl" | "tf" | "tfvars" | "proto" => {
            ("数据", IconName::FileBraces, 0x06b6d4)
        }
        _ if code(path, ext) => ("代码", IconName::FileCode, 0x6366f1),
        _ => ("文件", IconName::File, 0x64748b),
    }
}

#[rustfmt::skip]
const CODE_EXTENSIONS: &[&str] = &[
    "ts", "tsx", "mts", "cts", "js", "mjs", "cjs", "jsx", "rs", "go",
    "c", "h", "cc", "cpp", "cxx", "hh", "hpp", "hxx", "cs", "fs",
    "fsx", "fsi", "vb", "java", "kt", "kts", "scala", "sc", "clj", "cljs",
    "cljc", "py", "pyw", "pyi", "rb", "rake", "php", "pl", "pm", "lua",
    "r", "jl", "dart", "swift", "m", "mm", "ex", "exs", "sh", "bash",
    "zsh", "fish", "ps1", "psm1", "psd1", "bat", "cmd", "mdx", "html", "htm",
    "vue", "svelte", "hbs", "handlebars", "twig", "pug", "jade", "liquid", "razor", "cshtml",
    "css", "scss", "sass", "less", "mysql", "redis", "dockerfile", "sol", "cypher", "cql",
    "wgsl", "abap", "apex", "bicep",
];
#[rustfmt::skip]
const CODE_NAMES: &[&str] = &[
    "dockerfile", "containerfile", "gemfile", "rakefile", "podfile", "brewfile", "vagrantfile", ".bashrc", ".bash_profile", ".bash_login",
    ".bash_logout", ".zshrc", ".zshenv", ".zprofile", ".zlogin", ".zlogout", ".profile", ".inputrc",
];

fn code(path: &str, ext: &str) -> bool {
    if CODE_EXTENSIONS.contains(&ext) {
        return true;
    }
    let name = Path::new(path)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or_default();
    let name = name.to_ascii_lowercase();
    CODE_NAMES.contains(&name.as_str()) || name.starts_with("dockerfile.")
}

pub(crate) fn metadata(
    (kind, path, status): (&str, &str, &str),
    created_at: &str,
    root: Option<&Path>,
) -> String {
    let mut label = if kind == "url" {
        url::Url::parse(path)
            .ok()
            .and_then(|url| url.host_str().map(str::to_owned))
            .unwrap_or_else(|| "链接".into())
    } else {
        let path = std::path::Path::new(path);
        let path = root
            .and_then(|root| path.strip_prefix(root).ok())
            .unwrap_or(path);
        if path.is_absolute() {
            "外部位置".into()
        } else {
            path.parent()
                .and_then(|p| p.to_str())
                .filter(|s| !s.is_empty())
                .unwrap_or("工作区根目录")
                .replace('\\', "/")
        }
    };
    if let Some(time) = crate::relative_time::local_date_text(created_at, "%m/%d %H:%M") {
        label.push_str(&format!(" · {time}"));
    }
    match status {
        "missing" => label.push_str(" · 成果已不存在"),
        "inaccessible" => label.push_str(" · 无法访问成果"),
        _ => {}
    }
    label
}
