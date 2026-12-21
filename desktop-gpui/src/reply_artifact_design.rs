use super::*;
use crate::workspace_pages::artwork;

impl Workspace {
    pub(crate) fn preview_design_item(
        &mut self,
        item: &crate::search::Artifact,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.dialog_count != 0 || self.page_view.is_some() || self.selected.is_none() {
            return false;
        }
        let Some(source) = source(&item.clone().into()) else { return false };
        self.show_design_file(source, w, cx);
        true
    }
}

pub(super) fn source(item: &Artifact) -> Option<Value> {
    if item.status != "available" {
        return None;
    }
    let kind = artwork::format(&item.path).or_else(|| artwork::format(&item.display_name))?;
    let title = &item.display_name;
    if item.kind == "url" {
        let url = url::Url::parse(&item.path).ok()?;
        return matches!(url.scheme(), "https" | "http").then(|| json!({"kind":kind,"title":title,"src":url.as_str()}));
    }
    let path = std::path::Path::new(&item.path);
    if item.kind != "file" || !path.is_absolute() {
        return None;
    }
    Some(json!({"kind":kind,"title":title,"root":path.parent()?.to_str()?,"file":path.file_name()?.to_str()?}))
}
