use super::*;
#[path = "plugin_window_host.rs"]
mod host;

const WINDOW_WIDTH: f32 = 1120.;
const WINDOW_HEIGHT: f32 = 760.;
const MIN_WIDTH: f32 = 640.;
const MIN_HEIGHT: f32 = 480.;
const TITLE_HEIGHT: f32 = 32.;
const OPEN_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(85);

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct OpenPlugin {
    request: String,
    conversation: Option<i64>,
    slug: String,
    app_key: String,
    version: String,
    label: String,
}

struct PluginWindow {
    source: Entity<ToolSurface>,
    input: OpenPlugin,
    key: String,
    web: Option<Entity<WebView>>,
    pending: bool,
    instance: Option<String>,
    error: Option<String>,
}

pub(super) fn open((source, input): (Entity<ToolSurface>, OpenPlugin), w: &Window, cx: &mut App) {
    if uuid::Uuid::parse_str(&input.request).is_err() {
        return;
    }
    let display = w.display(cx).map(|d| d.id());
    w.defer(cx, move |_, cx| {
        let owner = source.read(cx).owner.clone();
        let valid = owner.upgrade().is_some_and(|owner| {
            let panel = source.read(cx);
            panel.visible && panel.matches(owner.read(cx)) && panel.accepts(input.conversation)
        });
        if !valid {
            source.read(cx).window_reply(
                &input.request,
                serde_json::json!({"error":"会话已切换，原页面已保留"}),
                cx,
            );
            return;
        }
        let options = crate::window_geometry::options(
            display,
            (
                size(px(WINDOW_WIDTH), px(WINDOW_HEIGHT)),
                size(px(MIN_WIDTH), px(MIN_HEIGHT)),
            ),
            cx,
        );
        create((source, input), options, cx);
    });
}

fn create(
    (source, input): (Entity<ToolSurface>, OpenPlugin),
    options: WindowOptions,
    cx: &mut App,
) {
    let owner = source.read(cx).owner.clone();
    let request = input.request.clone();
    let parent = source.clone();
    crate::window_geometry::open(options, cx, move |w, cx| {
        w.set_window_title(&input.label);
        cx.new(|cx| PluginWindow::new((parent, input), w, cx))
    }, move |result, cx| match result {
        Ok((window, _)) => {
            let _ = owner.update(cx, |s, _| s.plugin_windows.push((request, window)));
            eprintln!("插件独立窗口已创建，等待页面就绪");
        }
        Err(error) => {
            eprintln!("创建插件独立窗口失败：{error:#}");
            source.read(cx).window_reply(
                &request,
                serde_json::json!({"error":format!("打开插件窗口失败：{error}")}),
                cx,
            );
        }
    });
}

pub(super) fn cancel(owner: &WeakEntity<Workspace>, request: &str, cx: &mut App) {
    let window = owner.upgrade().and_then(|owner| {
        owner
            .read(cx)
            .plugin_windows
            .iter()
            .find(|(id, _)| id == request)
            .map(|(_, window)| *window)
    });
    if let Some(window) = window {
        cx.defer(move |cx| {
            let _ = window.update(cx, |_, w, _| w.remove_window());
        });
    }
}

impl ToolSurface {
    fn accepts(&self, conversation: Option<i64>) -> bool {
        match (self.scope.1, conversation) {
            (Some(expected), Some(actual)) => i64::from(expected) == actual,
            (None, Some(actual)) => actual < 0,
            (_, None) => true,
        }
    }

    fn window_reply(&self, request: &str, detail: serde_json::Value, cx: &App) {
        let event = serde_json::to_string(&format!("gpui-plugin-window-{request}")).unwrap();
        if let Some(web) = &self.web {
            if let Err(error) = web.read(cx).raw().evaluate_script(&format!(
                "window.dispatchEvent(new CustomEvent({event},{{detail:{detail}}}))"
            )) {
                eprintln!("回复插件窗口移交失败：{error}");
            }
        }
    }
}

impl PluginWindow {
    fn new(
        (source, input): (Entity<ToolSurface>, OpenPlugin),
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut page = Self {
            source,
            input,
            key: uuid::Uuid::new_v4().to_string(),
            web: None,
            pending: true,
            instance: None,
            error: None,
        };
        let owner = cx.weak_entity();
        w.on_window_should_close(cx, move |_, cx| {
            owner
                .update(cx, |s, cx| s.request_close(cx))
                .unwrap_or(true)
        });
        cx.on_release(|s, cx| s.released(cx)).detach();
        cx.spawn_in(w, async move |owner, cx| {
            cx.background_executor().timer(OPEN_TIMEOUT).await;
            let _ = owner.update_in(cx, |s, w, cx| {
                if s.pending {
                    s.ready(Some("打开插件窗口超时，原页面已保留".into()), w, cx);
                }
            });
        })
        .detach();
        page.load(w, cx);
        page
    }

    fn released(&self, cx: &mut App) {
        if let (Some(instance), Some(api), Some(conversation)) = (
            self.instance.clone(),
            self.source.read(cx).api.clone(),
            self.input.conversation,
        ) {
            cx.background_executor().spawn(async move {
                if let Err(error) = api.call::<serde_json::Value>("plugin_app_teardown",
                    serde_json::json!({"request":{"instanceId":instance,"conversationId":conversation}})) {
                    eprintln!("释放独立插件窗口租约失败：{error}");
                }
            }).detach();
        }
        let source = self.source.clone();
        let request = self.input.request.clone();
        cx.defer(move |cx| {
            let panel = source.read(cx);
            panel.window_reply(&request, serde_json::json!({"closed":true}), cx);
            let owner = panel.owner.clone();
            let _ = owner.update(cx, |s, _| s.plugin_windows.retain(|(id, _)| id != &request));
            eprintln!("插件独立窗口已关闭，移交引用已释放");
        });
    }

    fn ready(&mut self, error: Option<String>, w: &mut Window, cx: &mut Context<Self>) {
        if !self.pending {
            return;
        }
        self.pending = false;
        self.source.read(cx).window_reply(
            &self.input.request,
            serde_json::json!({"ready":error.is_none(),"error":error}),
            cx,
        );
        if let Some(error) = error {
            eprintln!("插件独立窗口启动失败，保留原页：{error}");
            w.remove_window();
        } else {
            eprintln!("插件独立窗口就绪，完成移交");
        }
    }

    fn request_close(&mut self, cx: &mut Context<Self>) -> bool {
        if self.instance.is_none() {
            return true;
        }
        if let Some(web) = &self.web {
            if let Err(error) = web
                .read(cx)
                .raw()
                .evaluate_script("window.dispatchEvent(new Event('gpui-plugin-close'))")
            {
                self.error = Some(format!("无法确认插件保存状态：{error}"));
                cx.notify();
            }
        }
        false
    }
}

impl Render for PluginWindow {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = Colors::get(cx);
        v_flex()
            .size_full()
            .bg(colors.background)
            .text_color(colors.foreground)
            .child(
                gpui_kit::component::TitleBar::new()
                    .h(px(TITLE_HEIGHT))
                    .child(div().px_3().text_sm().child(self.input.label.clone())),
            )
            .when_some(self.error.clone(), |v, error| {
                v.child(div().p_2().child(error))
            })
            .child(
                v_flex()
                    .flex_1()
                    .min_h_0()
                    .overflow_hidden()
                    .when_some(self.web.clone(), |v, web| v.child(web)),
            )
    }
}
