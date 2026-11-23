use crate::preview::{Document, Preview};
use gpui_kit::component::{
    button::{Button, ButtonVariants},
    h_flex,
    input::{Input, InputState},
    v_flex, ActiveTheme, WindowExt,
};
use gpui_kit::*;
use std::path::PathBuf;
use std::time::Duration;

const SAMPLE: &str = include_str!("../../docs/plans/2026-11-21-gpui-desktop-migration.md");
const CHUNK_CHARS: usize = 48;
const FLUSH: Duration = Duration::from_millis(33);

pub struct Shell {
    draft: Entity<InputState>,
    transcript: crate::live_markdown::LiveMarkdown,
    playback: Option<Task<()>>,
    pending_file: Option<Task<()>>,
    preview: Option<Preview>,
    status: String,
    fade: bool,
}

impl Shell {
    pub fn open(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let draft = cx.new(|cx| {
            InputState::new(window, cx).placeholder("输入中文草稿，点“回放”查看逐段输出")
        });
        Self {
            draft,
            transcript: Default::default(),
            playback: None,
            pending_file: None,
            preview: None,
            status: String::new(),
            fade: true,
        }
    }

    pub fn replay(&mut self, cx: &mut Context<Self>) {
        if self.playback.take().is_some() {
            self.status = "回放已暂停，可从头重播".into();
            cx.notify();
            return;
        }
        let draft = self.draft.read(cx).value().to_string();
        let source = if draft.trim().is_empty() {
            SAMPLE.to_owned()
        } else {
            draft
        };
        self.transcript.clear();
        self.status = "正在回放".into();
        self.playback = Some(cx.spawn(async move |view, cx| {
            let mut chars = source.chars().peekable();
            while chars.peek().is_some() {
                let chunk: String = chars.by_ref().take(CHUNK_CHARS).collect();
                let last = chars.peek().is_none();
                if view
                    .update(cx, |this, cx| {
                        this.transcript.append(&chunk, this.fade, cx);
                        cx.notify();
                        if last {
                            this.playback.take();
                            this.status = "回放完成".into();
                            cx.notify();
                        }
                    })
                    .is_err()
                    || last
                {
                    break;
                }
                cx.background_executor().timer(FLUSH).await;
            }
        }));
        cx.notify();
    }

    pub fn load(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        self.status = "正在读取文件".into();
        self.pending_file = Some(cx.spawn_in(window, async move |view, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { Document::read(path) })
                .await;
            let _ = view.update_in(cx, |this, window, cx| {
                match result.and_then(|doc| doc.mount(window, cx)) {
                    Ok(preview) => {
                        if window.has_active_dialog(cx) {
                            preview.visible(false, cx);
                        }
                        this.preview = Some(preview);
                        this.status.clear();
                    }
                    Err(message) => this.status = message,
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn pick_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let paths = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("预览文件".into()),
        });
        cx.spawn_in(window, async move |view, cx| {
            let result = paths.await;
            let _ = view.update_in(cx, |this, window, cx| match result {
                Ok(Ok(Some(paths))) => {
                    if let Some(path) = paths.into_iter().next() {
                        this.load(path, window, cx);
                    }
                }
                Ok(Ok(None)) => {}
                _ => {
                    this.status = "文件选择器未能打开".into();
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn close_preview(&mut self, cx: &mut Context<Self>) {
        self.pending_file.take();
        if let Some(preview) = self.preview.take() {
            preview.visible(false, cx);
        }
        self.status.clear();
        cx.notify();
    }

    fn settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(preview) = &self.preview {
            preview.visible(false, cx);
        }
        let view = cx.weak_entity();
        window.open_dialog(cx, move |dialog, _, cx| {
            let toggle = view.clone();
            let restore = view.clone();
            let enabled = view.upgrade().is_some_and(|entity| entity.read(cx).fade);
            dialog
                .title("显示设置")
                .entrance(gpui_kit::component::dialog::DialogEntrance::None)
                .child(
                    Button::new("fade")
                        .outline()
                        .label(if enabled {
                            "流式淡入：开"
                        } else {
                            "流式淡入：关"
                        })
                        .on_click(move |_, window, cx| {
                            let _ = toggle.update(cx, |this, cx| {
                                this.fade = !this.fade;
                                cx.notify();
                            });
                            window.refresh();
                        }),
                )
                .on_close(move |_, _, cx| {
                    let _ = restore.update(cx, |this, cx| {
                        if let Some(preview) = &this.preview {
                            preview.visible(true, cx);
                        }
                    });
                })
        });
    }

    fn toolbar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let toolbar = h_flex();
        #[cfg(target_os = "windows")]
        let toolbar = if cx.try_global::<crate::tray::NativeTray>().is_some() {
            toolbar.child(
                Button::new("tray")
                    .ghost()
                    .label("收起到托盘")
                    .on_click(|_, window, _| crate::tray::set_visible(window, false)),
            )
        } else {
            toolbar
        };
        toolbar
            .gap_2()
            .px_4()
            .py_2()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(div().flex_1().child("原助理 · 原生工作区"))
            .child(
                Button::new("file")
                    .outline()
                    .label("打开文件")
                    .on_click(cx.listener(|this, _, window, cx| this.pick_file(window, cx))),
            )
            .child(
                Button::new("settings")
                    .ghost()
                    .label("设置")
                    .on_click(cx.listener(|this, _, window, cx| this.settings(window, cx))),
            )
    }

    fn conversation(&self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        v_flex()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .p_4()
            .gap_3()
            .child("对话回放")
            .child(
                div()
                    .id("transcript")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(self.transcript.render(self.fade, window, cx)),
            )
            .child(
                h_flex()
                    .gap_2()
                    .child(div().flex_1().child(Input::new(&self.draft)))
                    .child(
                        Button::new("replay")
                            .primary()
                            .label(if self.playback.is_some() {
                                "暂停"
                            } else {
                                "回放"
                            })
                            .on_click(cx.listener(|this, _, _, cx| this.replay(cx))),
                    ),
            )
    }

    fn preview_pane(&self, preview: &Preview, cx: &mut Context<Self>) -> impl IntoElement {
        v_flex()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .border_l_1()
            .border_color(cx.theme().border)
            .child(
                h_flex()
                    .gap_2()
                    .p_2()
                    .child(div().flex_1().child(preview.title.clone()))
                    .child(
                        Button::new("close-file")
                            .ghost()
                            .label("关闭预览")
                            .on_click(cx.listener(|this, _, _, cx| this.close_preview(cx))),
                    ),
            )
            .child(div().flex_1().min_h_0().child(preview.element()))
    }
}

impl Render for Shell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let body = h_flex()
            .flex_1()
            .min_h_0()
            .items_stretch()
            .child(self.conversation(window, cx));
        v_flex()
            .size_full()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .child(self.toolbar(cx))
            .child(match &self.preview {
                Some(preview) => body.child(self.preview_pane(preview, cx)),
                None => body,
            })
            .child(div().px_4().py_1().text_sm().child(self.status.clone()))
    }
}
