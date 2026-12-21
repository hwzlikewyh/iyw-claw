use crate::choice_menu::ChoiceMenu;
use super::*;
use gpui_kit::component::{
    checkbox::Checkbox,
};

const CONFIG_KEYS: &[(&str, &str)] = &[
    ("proxy", "代理地址"),
    ("github_token", "GitHub Token"),
    ("groq_key", "Groq Key"),
    ("openai_key", "OpenAI Key"),
    ("twitter_cookies", "Twitter Cookies"),
    ("youtube_cookies", "YouTube Cookies"),
    ("xhs_cookies", "小红书 Cookies"),
];
const BROWSERS: &[(&str, &str)] = &[
    ("chrome", "Chrome"),
    ("edge", "Edge"),
    ("firefox", "Firefox"),
    ("brave", "Brave"),
    ("opera", "Opera"),
];
const CHANNELS: &[(&str, &str)] = &[
    ("twitter", "Twitter"),
    ("xiaoyuzhou", "小宇宙"),
    ("xueqiu", "雪球"),
    ("xiaohongshu", "小红书"),
    ("reddit", "Reddit"),
    ("bilibili", "哔哩哔哩"),
    ("linkedin", "LinkedIn"),
];
pub(super) struct Config {
    api: Service,
    key: &'static str,
    browser: &'static str,
    value: Entity<InputState>,
    channels: std::collections::BTreeSet<&'static str>,
    busy: bool,
    message: String,
    failed: bool,
}
impl Config {
    pub(super) fn new(api: Service, w: &mut Window, cx: &mut Context<Self>) -> Self {
        Self {
            api,
            key: "proxy",
            browser: "chrome",
            value: cx.new(|cx| {
                let mut input = InputState::new(w, cx);
                input.set_masked(true, w, cx);
                input
            }),
            channels: Default::default(),
            busy: false,
            message: String::new(),
            failed: false,
        }
    }
    fn run(
        &mut self,
        (command, input): (&'static str, Value),
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.busy {
            return;
        }
        self.busy = true;
        self.failed = false;
        self.message = "正在处理…".into();
        let api = self.api.clone();
        cx.spawn_in(w, async move |view, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { api.call::<Value>(command, input) })
                .await;
            let _ = view.update_in(cx, |s, w, cx| {
                s.busy = false;
                s.failed = result.is_err();
                s.message = match result {
                    Ok(value) => {
                        if command == "internet_tools_configure_agent_reach" {
                            s.value.update(cx, |input, cx| input.set_value("", w, cx));
                        }
                        if let Some(channels) = value.as_array() {
                            channels
                                .iter()
                                .map(|v| format!("{}：{}", string(v, "name"), string(v, "message")))
                                .collect::<Vec<_>>()
                                .join("\n")
                        } else {
                            "已完成，可关闭此窗口并检测连接。".into()
                        }
                    }
                    Err(error) => error,
                };
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
    fn selector(&self, browser: bool, cx: &Context<Self>) -> impl IntoElement {
        let choices = if browser { BROWSERS } else { CONFIG_KEYS };
        let selected = if browser { self.browser } else { self.key };
        let label = choices
            .iter()
            .find(|(key, _)| *key == selected)
            .map(|(_, label)| *label)
            .unwrap_or(selected);
        let owner = cx.weak_entity();
        Button::new(if browser {
            "import-browser-select"
        } else {
            "internet-config-key"
        })
        .small()
        .outline()
        .label(label)
        .dropdown_caret(true)
        .disabled(self.busy)
        .choices(if browser { "浏览器" } else { "配置项" }, move |menu| {
            for &(key, label) in choices {
                let owner = owner.clone();
                menu.option(label, key == selected, move |_, cx| {
                    let _ = owner.update(cx, |s, cx| {
                        if browser {
                            s.browser = key;
                        } else {
                            s.key = key;
                        }
                        cx.notify();
                    });
                });
            }
        })
    }
}
impl Render for Config {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut channels = h_flex().flex_wrap().gap_3();
        for &(key, label) in CHANNELS {
            channels = channels.child(
                Checkbox::new(key)
                    .label(label)
                    .checked(self.channels.contains(key))
                    .disabled(self.busy)
                    .on_click(cx.listener(move |s, checked, _, cx| {
                        if *checked {
                            s.channels.insert(key);
                        } else {
                            s.channels.remove(key);
                        }
                        cx.notify();
                    })),
            );
        }
        v_flex()
            .gap_4()
            .child(self.selector(false, cx))
            .child(
                Input::new(&self.value).bg(cx.theme().input.opacity(0.3))
                    .aria_label("配置值")
                    .disabled(self.busy),
            )
            .child(
                Button::new("save-internet-config")
                    .small()
                    .primary()
                    .label("保存配置")
                    .disabled(self.busy)
                    .on_click(cx.listener(|s, _, w, cx| {
                        let value = s.value.read(cx).value().trim().to_owned();
                        if value.is_empty() {
                            s.failed = true;
                            s.message = "请填写配置值。".into();
                            cx.notify();
                            return;
                        }
                        s.run(
                            (
                                "internet_tools_configure_agent_reach",
                                json!({"key":s.key,"value":value}),
                            ),
                            w,
                            cx,
                        );
                    })),
            )
            .child(form::section(
                "导入浏览器登录状态",
                "从本机浏览器读取授权信息。",
                h_flex().p_3().gap_2().child(self.selector(true, cx)).child(
                    Button::new("import-internet-browser")
                        .small()
                        .outline()
                        .label("导入")
                        .disabled(self.busy)
                        .on_click(cx.listener(|s, _, w, cx| {
                            s.run(
                                (
                                    "internet_tools_import_browser",
                                    json!({"browser":s.browser}),
                                ),
                                w,
                                cx,
                            )
                        })),
                ),
                cx,
            ))
            .child(form::section(
                "安装渠道",
                "选择需要的渠道组件。",
                v_flex().p_3().gap_3().child(channels).child(
                    Button::new("install-internet-channels")
                        .small()
                        .outline()
                        .label("安装所选渠道")
                        .disabled(self.busy || self.channels.is_empty())
                        .on_click(cx.listener(|s, _, w, cx| {
                            s.run(
                                (
                                    "internet_tools_install_channels",
                                    json!({"channels":s.channels}),
                                ),
                                w,
                                cx,
                            )
                        })),
                ),
                cx,
            ))
            .child(form::status(&self.message, self.failed, cx))
    }
}
