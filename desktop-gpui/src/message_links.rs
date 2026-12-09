use crate::workspace::Workspace;
use gpui_kit::{component::text::TextView, *};
use std::path::{Component, Path, PathBuf};
use url::Url;

pub(crate) fn attach(view: TextView, owner: WeakEntity<Workspace>) -> TextView {
    view.on_link_click(move |href, _, w, cx| {
        let _ = owner.update(cx, |s, cx| s.open_message_link(href, w, cx));
    })
}

impl Workspace {
    pub(crate) fn open_message_link(&mut self, href: &str, w: &mut Window, cx: &mut Context<Self>) {
        let href = href.trim();
        if let Ok(url) = Url::parse(href) {
            if matches!(url.scheme(), "http" | "https") && url.has_host() {
                self.open_browser_url(url.to_string(), w, cx);
                return;
            }
        }
        let Some(file) = file_target(href) else { return };
        let Some(project) = self.project.clone() else { return };
        let requested = Path::new(&project.path).join(&file);
        if self.open_registered_file(&requested, w, cx) { return; }
        let epoch = self.epoch;
        cx.spawn_in(w, async move |owner, cx| {
            let root = PathBuf::from(&project.path);
            let path = cx.background_executor().spawn(async move {
                let root = root.canonicalize().ok()?;
                let path = requested.canonicalize().ok()?;
                let relative = path.strip_prefix(root).ok()?;
                if relative.components().any(|c| !matches!(c, Component::Normal(_))) { return None; }
                Some((relative.to_string_lossy().into_owned(), path.is_dir()))
            }).await;
            let _ = owner.update_in(cx, |s, w, cx| {
                if s.epoch != epoch { return; }
                match path {
                    Some((relative, false)) => s.open_project_file(&project, &relative, w, cx),
                    Some((relative, true)) => s.open_artifact_in_workspace(Path::new(&project.path).join(relative).to_string_lossy().into_owned(), w, cx),
                    None => { s.status = "当前项目或本轮成果中找不到此文件。".into(); cx.notify(); }
                }
            });
        }).detach();
    }
}

fn file_target(href: &str) -> Option<PathBuf> {
    if href.is_empty() || href.starts_with('#') || href.starts_with("//") { return None; }
    if Path::new(href).is_absolute() { return Some(href.into()); }
    if let Some(raw) = href.strip_prefix("iyw-claw://workspace-file/") {
        return decode_path(raw.split(['?', '#']).next()?);
    }
    if let Ok(url) = Url::parse(href) {
        return (url.scheme() == "file").then(|| url.to_file_path().ok()).flatten();
    }
    decode_path(href.split(['?', '#']).next()?)
}

fn decode_path(value: &str) -> Option<PathBuf> {
    let mut bytes = Vec::with_capacity(value.len());
    let mut input = value.bytes();
    while let Some(b) = input.next() {
        if b != b'%' { bytes.push(b); continue; }
        let high = char::from(input.next()?).to_digit(16)?;
        let low = char::from(input.next()?).to_digit(16)?;
        bytes.push((high * 16 + low) as u8);
    }
    String::from_utf8(bytes).ok().map(PathBuf::from)
}
