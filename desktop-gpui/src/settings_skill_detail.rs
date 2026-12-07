use super::*;
use gpui_kit::component::text::{TextView,TextViewState};
pub(super) struct Detail {
    content: Option<Entity<TextViewState>>,
    error: Option<String>,
}
impl Detail {
    pub(super) fn new(
        api: Service,
        command: &'static str,
        id: String,
        ready: bool,
        cx: &mut Context<Self>,
    ) -> Self {
        if !ready {
            return Self {
                content: Some(cx.new(|cx|TextViewState::markdown("",cx))),
                error: None,
            };
        }
        cx.spawn(async move |view, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { api.call::<String>(command, json!({"skillId":id})) })
                .await;
            let _ = view.update(cx, |s, cx| {
                match result {
                    Ok(content) => {
                        let content = strip_frontmatter(&content);
                        s.content = Some(cx.new(|cx| TextViewState::markdown(content, cx)));
                    }
                    Err(error) => s.error = Some(error),
                }
                cx.notify();
            });
        })
        .detach();
        Self {
            content: None,
            error: None,
        }
    }
}
fn strip_frontmatter(content: &str) -> &str {
    let Some(rest) = content
        .strip_prefix("---\r\n")
        .or_else(|| content.strip_prefix("---\n"))
    else {
        return content;
    };
    for marker in ["\n---\r\n", "\n---\n"] {
        if let Some((_, body)) = rest.split_once(marker) {
            return body;
        }
    }
    content
}
impl Render for Detail {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .id("skill-detail-scroll")
            .flex_1().min_h_0().w_full()
            .overflow_y_scroll()
            .child(form::status(&label(&["SkillMatrix","detail","preview"]),false,cx).mb_2().text_xs())
            .child(if let Some(content) = &self.content {
                TextView::new(content).selectable(true).into_any_element()
            } else {
                form::status(
                    self.error.as_deref().unwrap_or("加载技能内容…"),
                    self.error.is_some(),
                    cx,
                )
                .into_any_element()
            })
    }
}
