use super::*;

pub(super) struct Section {
    query: Entity<InputState>,
    scroll: ScrollHandle,
    source: String,
    category: String,
    page: usize,
    size: usize,
    automatic: bool,
}

impl Market {
    pub(super) fn new_query(section: &str, w: &mut Window, cx: &mut Context<Self>) -> Entity<InputState> {
        let query = cx.new(|cx| {
            InputState::new(w, cx).placeholder(if section == "connectors" {
                "搜索连接器"
            } else {
                SEARCH
            })
        });
        cx.subscribe(&query, |s: &mut Market, field, e: &InputEvent, cx| {
            if matches!(e, InputEvent::Change) && field == s.query {
                s.filtered = None;
                s.inventory_changed();
                s.page = 1;
                s.scroll.set_offset(Point::default());
                cx.notify();
            }
        })
        .detach();
        query
    }

    pub(super) fn change_section(&mut self, section: &'static str, w: &mut Window, cx: &mut Context<Self>) {
        if self.reference.busy() || self.section == section {
            return;
        }
        self.icons.remember_page();
        self.leave_inventory(cx);
        let next = self.visited.remove(section).unwrap_or_else(|| Self::fresh_section(section, w, cx));
        let previous = self.replace_section(next);
        self.visited.insert(self.section, previous);
        self.section = section;
        if section == "connectors" { self.poll_installs(cx); }
        cx.notify();
    }

    fn fresh_section(section: &str, w: &mut Window, cx: &mut Context<Self>) -> Section {
        Section {
            query: Self::new_query(section, w, cx),
            scroll: ScrollHandle::new(),
            source: String::new(),
            category: String::new(),
            page: 1,
            size: PAGE_SIZES[0],
            automatic: true,
        }
    }

    fn replace_section(&mut self, next: Section) -> Section {
        self.layout.card = 0.;
        self.filtered = None;
        Section {
            query: std::mem::replace(&mut self.query, next.query),
            scroll: std::mem::replace(&mut self.scroll, next.scroll),
            source: std::mem::replace(&mut self.source, next.source),
            category: std::mem::replace(&mut self.category, next.category),
            page: std::mem::replace(&mut self.page, next.page),
            size: std::mem::replace(&mut self.size, next.size),
            automatic: std::mem::replace(&mut self.automatic, next.automatic),
        }
    }

    pub(super) fn open_inventory(&mut self, mode: &str, w: &mut Window, cx: &mut Context<Self>) {
        if self.section == "all" || self.reference.busy() { return; }
        if self.inventory.is_none() {
            let next = Self::fresh_section(self.section, w, cx);
            let previous = self.replace_section(next);
            self.inventory = Some(inventory::Inventory::new(previous));
        }
        self.inventory_changed();
        self.source = mode.into();
        self.filtered = None;
        self.page = 1;
        self.scroll.set_offset(Point::default());
        if self.section != "plugins" {
            self.refresh_inventory(cx);
        }
        cx.notify();
    }

    pub(super) fn leave_inventory(&mut self, cx: &mut Context<Self>) {
        let Some(inventory) = self.inventory.take() else { return };
        self.replace_section(inventory.previous);
        self.reference.reset();
        cx.notify();
    }
}

impl Workspace {
    pub(in crate::workspace_pages) fn return_market(&mut self, cx: &mut Context<Self>) -> bool {
        let Some((_, Page::MarketChild { catalog, .. })) = &self.page_view else {
            return false;
        };
        let catalog = catalog.clone();
        self.page_request.take();
        self.page_view = Some(("能力市场".into(), Page::Native(catalog)));
        cx.notify();
        true
    }

    pub(in crate::workspace_pages) fn market_child(&self, path: &str, content: Page) -> Page {
        if !path.starts_with("/native-market?") {
            return content;
        }
        let Some((name, page)) = &self.page_view else {
            return content;
        };
        let catalog = match page {
            Page::Native(view) if name == "能力市场" => view,
            Page::MarketChild { catalog, .. } => catalog,
            _ => return content,
        };
        Page::MarketChild {
            catalog: catalog.clone(),
            content: Box::new(content),
        }
    }

    pub(in crate::workspace_pages) fn market_child_view(
        &self,
        panel: &Page,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let c = Colors::get(cx);
        let back = Button::new("return-market")
            .small()
            .ghost()
            .rounded_full()
            .h_8()
            .icon(crate::sidebar_controls::icon(
                include_bytes!("../assets/settings/ArrowLeft.svg"),
                14.,
            ))
            .label("返回能力市场")
            .tooltip("返回能力市场")
            .on_click(cx.listener(|s, _, _, cx| {
                s.return_market(cx);
            }));
        v_flex()
            .size_full()
            .min_h_0()
            .min_w_0()
            .child(
                h_flex()
                    .px_2()
                    .py_1()
                    .flex_shrink_0()
                    .bg(c.background)
                    .border_b_1()
                    .border_color(c.border)
                    .child(back),
            )
            .child(self.web_panel("市场详情与管理", panel, w, cx))
    }
}
