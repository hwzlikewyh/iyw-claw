use super::*;
use gpui_kit::base::ElementExt;

#[path = "html_reader_style.rs"]
mod style;

const MAX_FIGURE_HEIGHT: f32 = 34.;

pub(crate) struct Reading {
    parts: Vec<Part>,
    scroll: ScrollHandle,
    images: Arc<HashMap<String, Arc<Image>>>,
}

enum Part {
    Text(Entity<TextViewState>),
    Caption(Entity<TextViewState>),
    Fields(Vec<dom::Field>),
    Picture(Entity<Picture>),
}

struct Picture {
    source: Arc<Image>,
    ratio: f32,
    width: f32,
    visible: bool,
    label: SharedString,
}

impl Content {
    pub(in crate::html_document) fn mount(self, cx: &mut App) -> Reading {
        let parts = self
            .parts
            .into_iter()
            .map(|part| match part {
                Section::Html(html) => Part::Text(cx.new(|cx| TextViewState::html(&html, cx))),
                Section::Fields(items) => Part::Fields(items),
                Section::Caption(html) => {
                    Part::Caption(cx.new(|cx| TextViewState::html(&html, cx)))
                }
                Section::Picture(picture) => Part::Picture(cx.new(|_| Picture::new(picture))),
            })
            .collect();
        Reading {
            parts,
            scroll: ScrollHandle::new(),
            images: Arc::new(self.images),
        }
    }
}

impl Reading {
    pub(super) fn release(self, cx: &mut App) {
        for image in self.images.values() {
            ImageSource::Image(image.clone()).remove_asset(cx);
        }
        for part in self.parts {
            if let Part::Picture(image) = part {
                let source = image.read(cx).source.clone();
                ImageSource::Image(source).remove_asset(cx);
            }
        }
    }
}

impl HtmlDocument {
    pub(in crate::html_document) fn release_reader(&mut self, cx: &mut App) {
        if let Some(article) = self.reading.take() {
            article.release(cx);
        }
    }
}

impl Picture {
    fn new(image: Figure) -> Self {
        let label = if image.alt.is_empty() {
            "文档插图".into()
        } else {
            format!("文档插图 · {}", image.alt).into()
        };
        Self {
            source: image.source,
            ratio: image.width as f32 / image.height as f32,
            width: image.width as f32,
            visible: false,
            label,
        }
    }
}

impl Render for Picture {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let owner = cx.weak_entity();
        let shown = self.visible;
        let max_width = px(self.width).min(window.rem_size() * (MAX_FIGURE_HEIGHT * self.ratio));
        let image = div()
            .id("native-figure-image")
            .role(Role::Image)
            .aria_label(self.label.clone())
            .relative()
            .w_full()
            .max_w(max_width)
            .aspect_ratio(self.ratio)
            .bg(Colors::get(cx).muted)
            .rounded(rems(0.75))
            .overflow_hidden()
            .on_prepaint(move |b, w, cx| {
                let current = w.is_visible() && w.content_mask().bounds.intersects(&b);
                if current == shown {
                    return;
                }
                let owner = owner.clone();
                w.defer(cx, move |_, cx| {
                    let _ = owner.update(cx, |s, cx| {
                        if s.visible == current {
                            return;
                        }
                        s.visible = current;
                        if !current {
                            ImageSource::Image(s.source.clone()).remove_asset(cx);
                        }
                        cx.notify();
                    });
                });
            });
        let image = if shown {
            image.child(
                img(self.source.clone())
                    .absolute()
                    .inset_0()
                    .size_full()
                    .rounded(rems(0.75))
                    .object_fit(ObjectFit::Contain),
            )
        } else {
            image
        };
        h_flex().w_full().justify_center().child(image)
    }
}
