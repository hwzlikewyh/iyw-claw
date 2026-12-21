use super::*;
use gpui_kit::component::input::InlineToken;

const SHOT_FAILED: &str = "截图发送失败，请重新打开网页后重试。";

impl Browser {
    pub(super) fn deliver_link(&mut self, target: Target, w: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.current() else { return };
        let label = if tab.title.trim().is_empty() {
            &tab.url
        } else {
            tab.title.trim()
        };
        let text = format!("{label}\n{}", tab.url);
        self.insert_browser_content((target, Content::Link(text)), w, cx);
    }

    pub(super) fn deliver_element(
        &mut self,
        (target, value): (Target, Value),
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(token) = element_token(&target.url, &value) else {
            self.tool_notice("无法读取所选元素", true, cx);
            return;
        };
        self.insert_browser_content((target, Content::Element(token)), w, cx);
    }

    fn with_workspace_window<T>(
        &self,
        (w, cx): (&mut Window, &mut App),
        f: impl FnOnce(&mut Window, &mut App) -> T,
    ) -> Option<T> {
        match self.host.main_window() {
            Some(home) => home.update(cx, |_, w, cx| f(w, cx)).ok(),
            None => Some(f(w, cx)),
        }
    }

    fn insert_browser_content(
        &mut self,
        (target, content): (Target, Content),
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let owner = self.owner.clone();
        let result = self
            .with_workspace_window((w, cx), |w, cx| {
                owner
                    .update(cx, |s, cx| {
                        if !target.matches(s) {
                            return None;
                        }
                        let field = match target.topic {
                            Some(id) => s.bot_input(id)?,
                            None => s.draft.clone(),
                        };
                        field.update(cx, |draft, cx| {
                            draft.focus(w, cx);
                            let end = draft.value().len();
                            draft.set_selected_range(end..end, cx);
                            match content {
                                Content::Link(text) => {
                                    let separator =
                                        if draft.value().is_empty() { "" } else { "\n" };
                                    draft.replace(&format!("{separator}{text}"), w, cx);
                                    Some("页面已添加到对话草稿")
                                }
                                Content::Element(token) => {
                                    draft.replace_with_token(token, w, cx).ok()?;
                                    draft.replace(" ", w, cx);
                                    Some("元素已添加到对话草稿")
                                }
                            }
                        })
                    })
                    .ok()
                    .flatten()
            })
            .flatten();
        self.tool_notice(result.unwrap_or(SESSION_CHANGED), result.is_none(), cx);
    }

    pub(super) fn prepare_shot(
        &mut self,
        (target, action, data): (Target, Action, Option<Value>),
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(mut data) = data else {
            return self.tool_notice(SHOT_FAILED, true, cx);
        };
        let Value::String(encoded) = data["data"].take() else {
            return self.tool_notice(SHOT_FAILED, true, cx);
        };
        let renderer = cx.svg_renderer().clone();
        let serial = self.tools.serial;
        self.tools.pending = Some(Pending {
            target: target.clone(),
            action,
            serial,
        });
        cx.spawn_in(w, async move |owner, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    let bytes = crate::account_data::decode_image(&encoded).ok()?;
                    if !bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
                        return None;
                    }
                    let image = Arc::new(Image::from_bytes(ImageFormat::Png, bytes));
                    let render = image.to_image_data(renderer).ok()?;
                    Some((image, render))
                })
                .await;
            let _ = owner.update_in(cx, |s, w, cx| {
                if !s.tools.pending.as_ref().is_some_and(|p| p.serial == serial) {
                    return;
                }
                s.tools.pending = None;
                if s.tool_target(cx).as_ref() != Some(&target) {
                    return s.tool_notice(SESSION_CHANGED, true, cx);
                }
                let Some(shot) = result else {
                    return s.tool_notice(SHOT_FAILED, true, cx);
                };
                s.use_shot((target, action, shot), w, cx);
            });
        })
        .detach();
    }

    fn use_shot(
        &mut self,
        (target, action, shot): (Target, Action, Shot),
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if action == Action::Select {
            self.begin_pick((target, shot.1), w, cx);
        } else if action == Action::Edit {
            self.annotate(target, shot, cx);
        } else {
            let owner = self.owner.clone();
            let accepted = self
                .with_workspace_window((w, cx), |w, cx| {
                    owner
                        .update(cx, |s, cx| {
                            if !target.matches(s) || s.uploading || s.pending || s.busy {
                                return false;
                            }
                            let mut images = crate::attachment::ClipboardImages::default();
                            let Ok(file) = images.save(&shot.0) else {
                                return false;
                            };
                            s.attach_files((vec![file], images), w, cx);
                            true
                        })
                        .unwrap_or(false)
                })
                .unwrap_or(false);
            if !accepted {
                self.tool_notice(SHOT_FAILED, true, cx)
            }
        }
        cx.notify();
    }

    fn annotate(&self, target: Target, shot: Shot, cx: &mut Context<Self>) {
        let host = crate::message_image::PictureHost {
            reading: false,
            api: Some(self.api.clone()),
            workspace: self.owner.clone(),
            gallery: Default::default(),
        };
        // 等浏览器实体退出当前更新，弹窗打开时工作台会重新访问浏览器。
        let home = self.host.main_window().unwrap_or(self.host.window);
        cx.defer(move |cx| {
            if !host
                .workspace
                .upgrade()
                .is_some_and(|s| target.matches(s.read(cx)))
            {
                return;
            }
            let _ = home.update(cx, |_, w, cx| {
                w.activate_window();
                crate::message_image::annotate_browser(&host, shot, (w, cx));
            });
        });
    }
}

type Shot = (Arc<Image>, Arc<RenderImage>);
enum Content {
    Link(String),
    Element(InlineToken),
}

impl Target {
    fn matches(&self, s: &Workspace) -> bool {
        self.session == s.epoch && self.topic == s.displayed_topic() && s.dialog_count == 0
    }
}

fn element_token(url: &str, el: &Value) -> Option<InlineToken> {
    let tag = el["tag"].as_str()?.trim().to_ascii_lowercase();
    if !tag.as_bytes().first()?.is_ascii_lowercase()
        || !tag
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
    {
        return None;
    }
    let selector = el["selector"].as_str()?.trim();
    if selector.is_empty() {
        return None;
    }
    let mut uri = url::Url::parse(&format!("iyw-claw://element/{tag}")).ok()?;
    uri.query_pairs_mut()
        .append_pair("selector", selector)
        .append_pair("url", url);
    for key in ["role", "text", "html"] {
        if let Some(value) = el[key].as_str().filter(|s| !s.is_empty()) {
            uri.query_pairs_mut().append_pair(key, value);
        }
    }
    let label = ["name", "text"]
        .iter()
        .find_map(|k| el[*k].as_str().filter(|s| !s.is_empty()))
        .unwrap_or(selector);
    let escaped = label
        .replace('\\', "\\\\")
        .replace('[', "\\[")
        .replace(']', "\\]");
    Some(
        InlineToken::new(uri.to_string(), format!("[@{escaped}]({uri})"))
            .with_label(label.to_owned()),
    )
}
