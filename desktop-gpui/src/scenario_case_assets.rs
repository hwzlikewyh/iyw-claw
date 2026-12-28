use super::*;
use iyw_claw_lib::preview_resources::parse_allowed_url;
use serde_json::json;

#[path = "scenario_case_tabs.rs"]
mod tabs;

#[derive(Default)]
pub(super) struct Assets {
    steps: Choices,
    files: Choices,
    previews: Vec<(usize, Option<AnyView>)>,
}

#[derive(Default)]
struct Choices {
    groups: Vec<Group>,
    index: usize,
    scroll: ScrollHandle,
    visible: bool,
}

struct Group {
    title: String,
    members: Vec<usize>,
    focus: FocusHandle,
}

impl Choices {
    fn group(&mut self, title: &str, index: usize, cx: &App) {
        if let Some(group) = self.groups.iter_mut().find(|g| g.title == title) {
            group.members.push(index);
        } else {
            self.groups.push(Group {
                title: title.to_owned(),
                members: vec![index],
                focus: cx.focus_handle(),
            });
        }
    }

    fn selected(&self) -> &[usize] {
        self.groups.get(self.index).map_or(&[], |g| g.members.as_slice())
    }
}

impl Assets {
    pub(super) fn clear_previews(&mut self) {
        self.previews.clear();
    }

    pub(super) fn update(&mut self, assets: &[ScenarioCaseAsset], cx: &App) {
        let has_steps = assets.iter().any(|a| a.step.as_deref().is_some_and(|s| !s.is_empty()));
        self.steps.groups.clear();
        self.steps.visible = has_steps;
        for (index, asset) in assets.iter().enumerate() {
            let name = if has_steps { label(asset, &asset.step) } else { "案例成果" };
            self.steps.group(name, index, cx);
        }
        if self.steps.index >= self.steps.groups.len() {
            self.steps.index = 0;
        }
        self.update_files(assets, cx);
    }

    fn update_files(&mut self, assets: &[ScenarioCaseAsset], cx: &App) {
        self.files.groups.clear();
        for &index in self.steps.selected() {
            let asset = &assets[index];
            self.files.group(label(asset, &asset.label), index, cx);
        }
        if self.files.index >= self.files.groups.len() {
            self.files.index = 0;
        }
        self.files.visible = self.files.groups.len() > 1
            || (!self.steps.visible
                && assets.iter().any(|a| {
                    a.label.as_deref().is_some_and(|s| !s.is_empty())
                        || matches!(a.kind.as_str(), "pdf" | "markdown" | "text" | "file")
                }));
    }
}

fn label<'a>(asset: &'a ScenarioCaseAsset, name: &'a Option<String>) -> &'a str {
    name.as_deref().filter(|value| !value.is_empty()).unwrap_or(&asset.file_name)
}

pub(super) fn validate(assets: &mut [ScenarioCaseAsset]) -> bool {
    for asset in assets {
        let Ok(url) = parse_allowed_url(&asset.url) else { return false };
        if chrono::DateTime::parse_from_rfc3339(&asset.expires_at).is_ok_and(|t| t <= chrono::Utc::now()) {
            return false;
        }
        asset.url = url.into();
    }
    true
}

fn extension(asset: &ScenarioCaseAsset) -> Option<&'static str> {
    const IMAGE_TYPES: [&str; 10] =
        ["png", "jpg", "jpeg", "gif", "webp", "bmp", "ico", "svg", "avif", "apng"];
    let name = asset.file_name.to_ascii_lowercase();
    let ext = name.rsplit_once('.').map_or("", |(_, ext)| ext);
    match asset.kind.as_str() {
        "image" => Some(IMAGE_TYPES.into_iter().find(|&kind| kind == ext).unwrap_or("png")),
        "pdf" => Some("pdf"),
        "text" if ext == "csv" => Some("csv"),
        "text" => Some("txt"),
        "markdown" => Some("md"),
        "video" => Some("mp4"),
        "audio" => Some("mp3"),
        _ => None,
    }
}

impl Cases {
    pub(super) fn mount(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(detail) = &self.detail else { return };
        let weak = cx.weak_entity();
        let reload = Rc::new(move |w: &mut Window, cx: &mut App| {
            let weak = weak.clone();
            w.defer(cx, move |w, cx| {
                let _ = weak.update(cx, |s, cx| s.reload(w, cx));
            });
        });
        self.assets.clear_previews();
        for &index in self.assets.files.selected() {
            let asset = &detail.assets[index];
            let view = extension(asset).map(|ext| {
                let file = json!({"fileExt":ext,"fileName":asset.file_name,"fileUrl":asset.url});
                let source = (asset.kind == "image").then(|| {
                    let owner = cx.weak_entity();
                    Rc::new(move |w: &mut Window, cx: &mut App| {
                        let _ = owner.update(cx, |s, cx| s.open_source(index, w, cx));
                    }) as Rc<dyn Fn(&mut Window, &mut App)>
                });
                crate::library_page::case_preview((self.api.clone(), file), (reload.clone(), source), (w, cx))
            });
            self.assets.previews.push((index, view));
        }
        cx.notify();
    }

    fn choose(&mut self, (step, index): (bool, usize), w: &mut Window, cx: &mut Context<Self>) {
        let Some(detail) = &self.detail else { return };
        // 与案例页一致，重选当前步骤也回到该步骤的第一份成果。
        let reset_file = step && self.assets.files.index != 0;
        let choices = if step { &mut self.assets.steps } else { &mut self.assets.files };
        let Some(group) = choices.groups.get(index) else { return };
        w.focus(&group.focus, cx);
        choices.scroll.scroll_to_item(index);
        if choices.index == index && !reset_file {
            return;
        }
        choices.index = index;
        if step {
            self.assets.files.index = 0;
            self.assets.files.scroll = ScrollHandle::new();
            self.assets.update_files(&detail.assets, cx);
        }
        self.mount(w, cx);
    }

    pub(super) fn results(&self, detail: &ScenarioCaseDetail, w: &Window, cx: &Context<Self>) -> Div {
        let assets = &self.assets;
        let compact = w.viewport_size().height < px(680.);
        let panel = assets.files.groups.get(assets.files.index).map_or("案例成果", |g| &g.title);
        let mut viewport = v_flex()
            .id("case-results")
            .role(Role::TabPanel)
            .aria_label(panel.to_owned())
            .flex_1()
            .min_h_0()
            .gap_2()
            .overflow_y_scroll();
        for (index, preview) in &assets.previews {
            let asset = &detail.assets[*index];
            let source = preview.is_none();
            let mut slot = v_flex()
                .id(("case-asset", *index))
                .w_full()
                .min_h_0()
                .when(assets.previews.len() == 1, |v| v.flex_1())
                .when(assets.previews.len() > 1 && !source, |v| v.h(px(430.)).flex_shrink_0());
            if let Some(preview) = preview {
                slot =
                    slot.child(div().relative().flex_1().min_h_0().overflow_hidden().child(preview.clone()));
            }
            if source || !matches!(asset.kind.as_str(), "image" | "markdown") {
                slot = slot.child(self.source(asset, (*index, source), cx));
            }
            viewport = viewport.child(slot);
        }
        if assets.previews.is_empty() {
            viewport = viewport.child(div().p_4().text_sm().child("暂无案例成果"));
        }
        let narrow = w.viewport_size().width <= px(740.);
        let plain = !assets.steps.visible && !assets.files.visible;
        v_flex()
            .min_h_0()
            .flex_1()
            .mr(px(-6.))
            .mb(px(if narrow { -24. } else { -30. }))
            .when(plain && !compact, |v| v.mt(px(if narrow { 35. } else { 61. })))
            .when(plain && !narrow, |v| v.ml(px(8.)))
            .when(assets.steps.visible, |v| v.child(self.choices((true, compact), detail, cx)))
            .when(assets.files.visible, |v| v.child(self.choices((false, compact), detail, cx)))
            .child(viewport)
    }

    fn source(&self, asset: &ScenarioCaseAsset, (index, only): (usize, bool), cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        v_flex()
            .items_start()
            .gap_2()
            .py_2()
            .flex_shrink_0()
            .when(only, |v| {
                v.p_4()
                    .text_sm()
                    .child(div().font_weight(FontWeight::MEDIUM).child(label(asset, &asset.label).to_owned()))
                    .child(
                        div().text_color(c.muted_fg).child("此文件可下载后查看；在线预览请上传 PDF 或图片。"),
                    )
            })
            .child(
                Button::new(("case-source", index))
                    .accessibility_label("打开或下载原文件")
                    .h_8()
                    .px_3()
                    .text_xs()
                    .border_1()
                    .border_color(c.border)
                    .rounded_md()
                    .cursor_pointer()
                    .hover(move |s| s.bg(c.muted))
                    .focus_visible(move |s| s.shadow(covers::focus(c)))
                    .child("打开或下载原文件")
                    .on_click(cx.listener(move |s, _, w, cx| {
                        s.open_source(index, w, cx);
                    })),
            )
    }

    fn open_source(&mut self, index: usize, w: &mut Window, cx: &mut Context<Self>) {
        let Some(asset) = self.detail.as_ref().and_then(|d| d.assets.get(index)) else { return };
        if chrono::DateTime::parse_from_rfc3339(&asset.expires_at).is_ok_and(|t| t <= chrono::Utc::now()) {
            self.reload(w, cx);
            return;
        }
        cx.open_url(&asset.url);
    }
}
