use serde_json::Value;
use url::Url;

#[derive(Clone, Default, PartialEq)]
pub struct Sources {
    pub links: Vec<(String, String)>,
    pub excerpt: String,
}

impl Sources {
    pub fn read(&mut self, text: &str, fetch: bool) {
        let value = serde_json::from_str(text).unwrap_or_else(|_| Value::String(text.into()));
        self.collect(&value, 0);
        if fetch {
            let mut excerpt = String::new();
            output_text(&value, 0, &mut excerpt);
            self.excerpt = excerpt.chars().take(4000).collect();
        }
    }

    pub fn link(&mut self, title: &str, raw: &str) {
        if self.links.len() >= 10 {
            return;
        }
        let Ok(url) = Url::parse(raw) else { return };
        if !matches!(url.scheme(), "http" | "https")
            || !url.username().is_empty()
            || url.password().is_some()
        {
            return;
        }
        if self.links.iter().any(|(_, link)| link == url.as_str()) {
            return;
        }
        let title = if title.trim().is_empty() {
            url.host_str().unwrap_or("")
        } else {
            title.trim()
        };
        self.links.push((title.to_owned(), url.to_string()));
    }

    fn collect(&mut self, value: &Value, depth: usize) {
        if depth > 4 || self.links.len() >= 10 {
            return;
        }
        match value {
            Value::Array(items) => {
                for item in items {
                    self.collect(item, depth + 1);
                }
            }
            Value::Object(_) => {
                let field =
                    |keys: &[&str]| keys.iter().find_map(|k| value[*k].as_str()).unwrap_or("");
                self.link(field(&["title", "name"]), field(&["url", "href", "link"]));
                for key in ["sources", "results", "links", "content", "text", "data"] {
                    self.collect(&value[key], depth + 1);
                }
            }
            Value::String(text) => {
                for part in text.split('[').skip(1) {
                    if let Some((title, rest)) = part.split_once("](") {
                        if let Some((href, _)) = rest.split_once(')') {
                            self.link(title, href);
                        }
                    }
                }
            }
            _ => {}
        }
    }
}

fn output_text(value: &Value, depth: usize, out: &mut String) {
    if depth > 4 || out.len() >= 16000 {
        return;
    }
    match value {
        Value::String(text) => {
            if !out.is_empty() {
                out.push_str("\n\n");
            }
            out.extend(text.chars().take(4000));
        }
        Value::Array(items) => {
            for item in items {
                output_text(item, depth + 1, out);
            }
        }
        Value::Object(_) => {
            if let Some(inner) = value.get("text").or_else(|| value.get("content")) {
                output_text(inner, depth + 1, out);
            }
        }
        _ => {}
    }
}
