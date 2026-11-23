use serde_json::Value;

#[derive(Clone)]
pub(super) struct Row {
    pub old: Option<usize>,
    pub new: Option<usize>,
    pub sign: char,
    pub text: String,
}
#[derive(Clone)]
pub(super) struct File {
    pub path: String,
    pub mode: &'static str,
    pub rows: Vec<Row>,
}
pub(super) fn parse(source: &str) -> Vec<File> {
    let source = source
        .replace("\\r\\n", "\n")
        .replace("\\n", "\n")
        .replace("\\t", "\t")
        .replace("\r\n", "\n");
    if !source.lines().any(|line| {
        line.starts_with("diff --git ")
            || line.starts_with("*** ")
            || line.starts_with("@@")
            || line.starts_with("--- ")
    }) {
        return Vec::new();
    }
    let mut parser = Parser {
        files: vec![],
        old: 1,
        new: 1,
    };
    for line in source.lines() {
        parser.line(line);
    }
    parser.files.retain(|f| !f.rows.is_empty());
    parser.files
}
struct Parser {
    files: Vec<File>,
    old: usize,
    new: usize,
}
impl Parser {
    fn file(&mut self) -> &mut File {
        if self.files.is_empty() {
            self.start("Diff #1", "修改");
        }
        self.files.last_mut().expect("diff file")
    }
    fn start(&mut self, path: &str, mode: &'static str) {
        self.files.push(File {
            path: normalize(path),
            mode,
            rows: vec![],
        });
        self.old = 1;
        self.new = 1;
    }
    fn line(&mut self, line: &str) {
        if let Some(path) = line.strip_prefix("diff --git ") {
            self.start(path.split_whitespace().last().unwrap_or(path), "修改");
            return;
        }
        for (prefix, mode) in [
            ("*** Update File: ", "修改"),
            ("*** Add File: ", "WRITE"),
            ("*** Delete File: ", "删除"),
        ] {
            if let Some(path) = line.strip_prefix(prefix) {
                self.start(path, mode);
                return;
            }
        }
        if let Some(path) = line.strip_prefix("*** Move to: ") {
            self.file().path = normalize(path);
            self.file().mode = "重命名";
            return;
        }
        if self.header(line) {
            return;
        }
        if line.starts_with("@@") {
            let parts: Vec<_> = line.split_whitespace().collect();
            self.old = parts.get(1).and_then(|v| number(v)).unwrap_or(self.old);
            self.new = parts.get(2).and_then(|v| number(v)).unwrap_or(self.new);
            if !self.file().rows.is_empty() {
                self.file().rows.push(Row {
                    old: None,
                    new: None,
                    sign: '@',
                    text: line.into(),
                });
            }
            return;
        }
        let Some(sign @ ('+' | '-' | ' ')) = line.chars().next() else {
            return;
        };
        let row = Row {
            old: (sign != '+').then_some(self.old),
            new: (sign != '-').then_some(self.new),
            sign,
            text: line[1..].into(),
        };
        self.old += usize::from(sign != '+');
        self.new += usize::from(sign != '-');
        self.file().rows.push(row);
    }
    fn header(&mut self, line: &str) -> bool {
        if let Some(path) = line.strip_prefix("--- ") {
            if path == "/dev/null" {
                self.file().mode = "WRITE";
            } else {
                self.file().path = normalize(path);
            }
            return true;
        }
        if let Some(path) = line.strip_prefix("+++ ") {
            if path == "/dev/null" {
                self.file().mode = "删除";
            } else {
                self.file().path = normalize(path);
            }
            return true;
        }
        false
    }
}
fn normalize(path: &str) -> String {
    let path = path.trim().trim_matches('"');
    path.strip_prefix("a/")
        .or_else(|| path.strip_prefix("b/"))
        .unwrap_or(path)
        .replace('\\', "/")
}
fn number(source: &str) -> Option<usize> {
    source
        .trim_start_matches(['+', '-'])
        .split(',')
        .next()?
        .parse()
        .ok()
}
fn text<'a>(value: &'a Value, keys: &[&str]) -> &'a str {
    keys.iter()
        .find_map(|key| value[*key].as_str())
        .unwrap_or("")
}
pub(super) fn changes(tool: &Value, input: &Value) -> Vec<File> {
    for value in [
        input.as_str(),
        input["patch"].as_str(),
        input["diff"].as_str(),
        input["unified_diff"].as_str(),
        input["unifiedDiff"].as_str(),
    ]
    .into_iter()
    .flatten()
    {
        let files = parse(value);
        if !files.is_empty() {
            return files;
        }
    }
    let mut files = Vec::new();
    if let Some(changes) = input["changes"].as_object() {
        for (path, change) in changes {
            append_change(&mut files, path, change);
        }
    }
    let path = text(
        input,
        &[
            "file_path",
            "filePath",
            "path",
            "notebook_path",
            "target_file",
            "targetFile",
        ],
    );
    if !path.is_empty() {
        append_change(&mut files, path, input);
    }
    for part in tool["content"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|p| p["type"] == "diff")
    {
        append_change(&mut files, text(part, &["path"]), part);
    }
    files
}
fn append_change(files: &mut Vec<File>, path: &str, change: &Value) {
    if path.is_empty() || files.iter().any(|f| f.path == normalize(path)) {
        return;
    }
    let explicit = text(change, &["unifiedDiff", "unified_diff", "diff", "patch"]);
    if !explicit.is_empty() {
        files.extend(parse(explicit));
        return;
    }
    let old = text(
        change,
        &[
            "old_string",
            "oldString",
            "old_text",
            "oldText",
            "old",
            "before",
        ],
    );
    let new = change.as_str().unwrap_or_else(|| {
        text(
            change,
            &[
                "new_string",
                "newString",
                "new_text",
                "newText",
                "new",
                "after",
                "content",
                "text",
                "new_source",
                "newSource",
            ],
        )
    });
    let start = change["_start_line"]
        .as_u64()
        .or_else(|| change["start_line"].as_u64())
        .filter(|n| *n > 0)
        .unwrap_or(1) as usize;
    if let Some(file) = texts::compact((path, old, new), start) {
        files.push(file);
    }
}
#[path = "permission_diff_text.rs"]
mod texts;
