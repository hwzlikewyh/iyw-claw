use super::*;

impl Workspace {
    // 仅独立窗口需要兜底空标签。分屏关闭最后一个标签后，移除该组或接替相邻组。
    pub(crate) fn collapse_empty_pane(&mut self, w: &mut Window, cx: &mut Context<Self>) -> bool {
        if let Some(child) = self.panes.children.first().cloned() {
            self.join_panes(Some(child.entity_id()), w, cx);
            return !self.tabs.order.is_empty();
        }
        let Some(parent) = self.panes.parent.clone() else {
            return false;
        };
        let id = cx.entity_id();
        w.defer(cx, move |_, cx| {
            let _ = parent.update(cx, |parent, cx| {
                parent.panes.children.retain(|child| {
                    child.entity_id() != id || !child.read(cx).tabs.order.is_empty()
                });
                parent.update_tiles(cx);
            });
        });
        true
    }

    fn update_tiles(&mut self, cx: &mut Context<Self>) {
        self.panes.tiled &= !self.panes.children.is_empty();
        cx.notify();
    }

    pub(super) fn join_panes(
        &mut self,
        one: Option<EntityId>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.busy || self.pending || self.uploading {
            return;
        }
        let list = self.panes.children.clone();
        for child in list
            .into_iter()
            .filter(|c| one.is_none_or(|id| id == c.entity_id()))
        {
            let source = child.read(cx);
            if source.busy || source.pending || source.uploading || source.dialog_count > 0 {
                continue;
            }
            let active = source.tab_id();
            let replacing = self.tabs.order.is_empty();
            let Some(ids) = self.transferable_tabs(source, cx) else {
                self.status = "请先处理重复的草稿或关闭多余标签".into();
                cx.notify();
                return;
            };
            for id in ids {
                let Some(data) = child.read(cx).transfer(id, cx) else {
                    return;
                };
                let failure = child.update(cx, |s, _| s.take_tab_failure(id));
                self.receive(data, failure, w, cx);
                child.update(cx, |s, cx| s.close_moved_tab(id, w, cx));
            }
            self.adopt_children(&child, cx);
            if replacing && self.tabs.order.contains(&active) {
                self.switch_tab(active, w, cx);
            }
        }
        self.update_tiles(cx);
    }

    fn transferable_tabs(&self, source: &Self, cx: &App) -> Option<Vec<TabId>> {
        let mut ids = Vec::new();
        for &id in &source.tabs.order {
            if source.delivery.submitting(id) {
                return None;
            }
            if !self.tabs.order.contains(&id) {
                ids.push(id);
                continue;
            }
            // 仅空白新建页可合并。切换后的草稿可能位于 tabs.draft 中。
            if id.is_some() || source.has_draft(cx) {
                return None;
            }
        }
        let limit = crate::workspace_settings::preferences::Preferences::current(cx).tab_limit;
        (ids.is_empty() || limit == 0 || self.tabs.order.len() + ids.len() <= limit).then_some(ids)
    }

    fn has_draft(&self, cx: &App) -> bool {
        let value = if self.tab_id().is_none() {
            self.draft.read(cx).content()
        } else if let Some(tab) = &self.tabs.draft {
            tab.input.clone()
        } else {
            return false;
        };
        !value.text().is_empty() || !value.tokens().is_empty()
    }

    fn adopt_children(&mut self, child: &Entity<Self>, cx: &mut Context<Self>) {
        let Some(at) = self.panes.children.iter().position(|pane| pane == child) else {
            return;
        };
        let nested = child.update(cx, |s, _| std::mem::take(&mut s.panes.children));
        for item in &nested {
            let parent = cx.weak_entity();
            item.update(cx, |pane, cx| {
                pane.panes.parent = Some(parent);
                cx.notify();
            });
        }
        self.panes.children.splice(at..=at, nested);
    }
}
