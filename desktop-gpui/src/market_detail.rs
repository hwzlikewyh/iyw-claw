use super::*;
use crate::{motion::DialogLayout, native_dialog::NativeDialog};
use std::rc::Rc;
#[path = "market_detail_view.rs"]
mod view;
#[path = "market_connector_form.rs"] mod connector;
#[path = "market_connector_view.rs"] mod connector_view;
#[path = "market_detail_load.rs"] mod load;
#[path="market_inspector.rs"] mod inspector;
#[path="market_files.rs"] mod files;
#[path="market_install.rs"] mod install;

struct Detail {
    market: WeakEntity<Market>,
    modal: Option<WeakEntity<NativeDialog>>,
    focus: FocusHandle,
    item: Item,
    connection: connector::Connection,
    installed: bool,
    data: Option<Value>,
    versions: Vec<Value>,
    selected: Option<String>,
    tree: files::Tree,
    agents: Option<Result<Vec<install::Agent>,String>>,
    reading_agents: bool,
    version_error: bool,
    installing: bool,
    confirmation: Option<install::Plan>,
    install_modal: Option<WeakEntity<NativeDialog>>,
    progress: Option<Entity<crate::workspace_settings::event_feed::Feed>>,
    error: Option<String>,
    loading: bool,
    tab: usize,
    request: Option<Task<()>>,
}
impl Market {
    pub(super) fn show_detail(&mut self, item: &Item, w: &mut Window, cx: &mut Context<Self>) {
        let observe = item.section == "connectors";
        if observe { self.poll_installs(cx); }
        let parent = cx.entity();
        let market = cx.weak_entity();
        let item = item.clone();
        let installed = self.is_installed(&item);
        let api = self.api.clone();
        let _ = self.owner.update(cx, |workspace, cx| {
            if workspace.dialog_count > 0 || !workspace.home.account.profile.logged_in {
                return;
            }
            let layout = if item.section == "connectors" {
                DialogLayout::Standard
            } else {
                DialogLayout::MarketDetail
            };
            let title = match item.section {
                "connectors" => "连接器详情",
                "plugins" => "插件详情",
                _ => "技能详情",
            };
            let detail = cx.new(|cx| Detail::new((item, installed), market, cx));
            let body = detail.clone();
            let guard = detail.downgrade();
            let dialog = workspace.open_native_dialog(
                (layout, title, Rc::new(move |_, _| body.clone().into_any_element()), Rc::new(move|cx|guard.upgrade().is_none_or(|d|!d.read(cx).installing))),
                w,
                cx,
            );
            detail.update(cx, |s, cx| {
                if observe {
                    cx.observe_in(&parent, w, |s, market, w, cx| {
                        if s.update_connector(market.read(cx)) {
                            s.continue_setup(w, cx);
                            cx.notify();
                        }
                    }).detach();
                }
                s.modal = Some(dialog.downgrade());
                s.focus.focus(w, cx);
                s.load(api, cx);
            });
        });
    }
}
impl Detail {
    fn new((item, installed): (Item, bool), market: WeakEntity<Market>, cx: &mut Context<Self>) -> Self {
        Self {
            focus: cx.focus_handle(),
            market,
            modal: None,
            item,
            installed,
            connection: Default::default(),
            data: None,
            versions: vec![],
            selected:None,tree:Default::default(),agents:None,reading_agents:false,version_error:false,
            installing:false,confirmation:None,install_modal:None,progress:None,
            error: None,
            loading: true,
            tab: 0,
            request: None,
        }
    }

    fn inspector_body(&self, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        v_flex()
            .w_full()
            .min_w_0()
            .gap_4()
            .p_5()
            .text_sm()
            .line_height(rems(1.4))
            .when(self.tab==0,|v|v.child(self.summary(cx)))
            .when(self.loading, |v| {
                v.child(
                    h_flex()
                        .id("market-detail-progress")
                        .role(Role::Status)
                        .gap_2()
                        .text_xs()
                        .text_color(c.muted_fg)
                        .child("正在加载详情…"),
                )
            })
            .when_some(self.error.as_ref(), |v, e| {
                v.child(
                    v_flex()
                        .gap_2()
                        .items_start()
                        .child(
                            div()
                                .id("market-detail-error")
                                .role(Role::Alert)
                                .text_sm()
                                .text_color(c.danger())
                                .child(e.clone()),
                        )
                        .child(
                            Button::new("retry-market-detail")
                                .outline()
                                .label("重试")
                                .on_click(cx.listener(|s, _, _, cx| s.retry(cx))),
                        ),
                )
            })
            .when_some(self.data.as_ref(), |v, data| v.child(self.content(data, cx)))
    }

    fn close(&self, w: &mut Window, cx: &mut App) {
        if let Some(dialog) = &self.modal {
            NativeDialog::dismiss(dialog, w, cx);
        }
    }
    fn retry(&mut self, cx: &mut Context<Self>) {
        if let Some(m) = self.market.upgrade() {
            self.load(m.read(cx).api.clone(), cx);
        }
    }
    fn proceed(&self, reference: bool, w: &mut Window, cx: &mut Context<Self>) {
        let Some(m) = self.market.upgrade() else { return };
        let item = self.item.clone();
        self.close(w, cx);
        m.update(cx, |market, cx| {
            if reference {
                market.apply_reference((item, None), w, cx);
            } else if item.section == "connectors" && self.installed {
                market.change_section("connectors", w, cx);
                market.open_inventory("installed", w, cx);
            } else {
                market.navigate(&item.route(), w, cx);
            }
        });
    }
    fn kind(&self) -> &'static str {
        match self.item.section {
            "connectors" => "连接器",
            "plugins" => "插件",
            _ => "技能",
        }
    }
    fn header(&self, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let image = self.market.upgrade().map(|m| m.read(cx).icons.icon(&self.item, c));
        let name = SharedString::from(self.item.name.clone());
        let title = v_flex()
            .min_w_0()
            .flex_1()
            .gap_1()
            .child(div().text_lg().font_weight(FontWeight::SEMIBOLD).truncate()
                .child(name.clone())
                .id("market-detail-heading")
                .tooltip(move |w, cx| gpui_kit::component::tooltip::Tooltip::new(name.clone()).build(w, cx)))
            .child(div().text_xs().text_color(c.muted_fg).child(format!(
                "{} · {}",
                self.kind(),
                self.item.source_name
            )));
        h_flex()
            .flex_shrink_0()
            .gap_3()
            .px_5()
            .py_4()
            .border_b_1()
            .border_color(c.border)
            .children(image)
            .child(title)
            .child(
                Button::new("close-market-detail")
                    .ghost()
                    .size_8()
                    .rounded_full()
                    .icon(crate::sidebar_controls::icon(include_bytes!("../assets/dialog/X.svg"),16.))
                    .disabled(self.installing)
                    .accessibility_label("关闭详情")
                    .tooltip("关闭")
                    .on_click(cx.listener(|s, _, w, cx| s.close(w, cx))),
            )
    }
}
impl Render for Detail {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.item.section == "connectors" {
            if let Some(setup) = &self.connection.setup { return setup.clone().into_any_element(); }
            return self.connector_view(w, cx).into_any_element();
        }
        let height = (w.viewport_size().height - px(32.)).min(w.rem_size() * 52.);
        let body = self.inspector_body(cx);
        v_flex()
            .id("market-detail-body")
            .track_focus(&self.focus)
            .capture_key_down(cx.listener(|s, e: &KeyDownEvent, w, cx| {
                if e.keystroke.key == "escape" && !s.installing {
                    cx.stop_propagation();
                    w.prevent_default();
                    if s.confirmation.is_none() { s.close(w, cx); }
                }
            }))
            .w_full()
            .min_w_0()
            .max_h(height)
            .h(height)
            .child(self.header(cx))
            .child(self.inspector_tabs(cx))
            .child(
                div()
                    .id(("market-detail-scroll", self.tab))
                    .min_h_0()
                    .overflow_y_scroll()
                    .flex_1()
                    .child(body),
            )
            .child(self.install_footer(cx)).into_any_element()
    }
}
