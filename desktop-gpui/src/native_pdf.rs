use crate::{appearance::Colors, dialog_controls::text};
use gpui_kit::{
    component::{
        h_flex,
        input::{Input, InputEvent, InputState},
        v_flex,
    },
    *,
};
use std::{
    collections::{BTreeMap, HashMap},
    ops::Range,
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
};
#[path = "native_pdf_cache.rs"]
mod cache;
#[path = "native_pdf_loading.rs"]
mod loading;
#[path = "native_pdf_pages.rs"]
mod pages_view;
#[path = "pdf_render.rs"]
mod render;
pub(crate) use render::run_worker;
#[path = "native_pdf_view.rs"]
mod view;

const PAGE_PADDING: f32 = 40.;
const PAGE_GAP: f32 = 10.;
const MAX_WORKERS: usize = 1;

pub(crate) struct Pdf {
    path: PathBuf,
    page: usize,
    pages: usize,
    sizes: Vec<[f32; 2]>,
    widest_page: usize,
    zoom: f32,
    width: f32,
    bottom_radius: f32,
    layout: ListState,
    keep: Range<usize>,
    images: BTreeMap<usize, Result<Arc<Image>, String>>,
    jobs: HashMap<usize, Arc<AtomicBool>>,
    renderer: Arc<render::Renderer>,
    idle_release: Option<Task<()>>,
    identity: Option<cache::Identity>,
    loading: bool,
    window_visible: bool,
    error: Option<String>,
    page_input: Entity<InputState>,
    password: Entity<InputState>,
}
impl Drop for Pdf {
    fn drop(&mut self) {
        self.renderer.shutdown();
        for cancel in self.jobs.values() {
            cancel.store(true, Ordering::Relaxed);
        }
    }
}
impl Pdf {
    pub(crate) fn open(path: PathBuf, w: &mut Window, cx: &mut App) -> Entity<Self> {
        let page_input = cx.new(|cx| InputState::new(w, cx).default_value("1"));
        let password = cx.new(|cx| InputState::new(w, cx).placeholder("PDF 密码").masked(true));
        cx.new(|cx| {
            let mut state = Self {
                path,
                page: 0,
                pages: 0,
                sizes: vec![],
                widest_page: 0,
                zoom: 1.,
                width: 0.,
                bottom_radius: 0.,
                layout: ListState::new(0, ListAlignment::Top, px(100.)),
                keep: 0..2,
                images: BTreeMap::new(),
                jobs: HashMap::new(),
                renderer: Arc::new(render::Renderer::default()),
                idle_release: None,
                identity: None,
                loading: false,
                window_visible: w.is_visible(),
                error: None,
                page_input,
                password,
            };
            cx.subscribe_in(&state.page_input, w, |s: &mut Self, _, event, w, cx| {
                if matches!(event, InputEvent::Change) && !s.loading {
                    s.queue_page(w, cx);
                }
            })
            .detach();
            cx.on_release(|pdf: &mut Self, cx| {
                for image in std::mem::take(&mut pdf.images).into_values().flatten() {
                    image.remove_asset(cx);
                }
            }).detach();
            cx.observe_window_visibility(w, |pdf, visibility, _, cx| {
                pdf.set_window_visible(visibility.is_visible(), cx);
            }).detach();
            state.begin_document(cx);
            state
        })
    }

    fn load(&mut self, page: usize, w: &mut Window, cx: &mut Context<Self>) {
        if self.pages == 0 {
            self.request_page(0, cx);
            return;
        }
        let page = page.min(self.pages - 1);
        self.set_current(page, w, cx);
        self.layout.scroll_to(ListOffset {
            item_ix: page,
            offset_in_item: px(0.),
        });
        self.keep = page.saturating_sub(1)..(page + 2).min(self.pages);
        self.fill_visible(cx);
        cx.notify();
    }

    pub(crate) fn set_radius(&mut self, radius: f32, cx: &mut Context<Self>) {
        self.bottom_radius = radius;
        cx.notify();
    }

    fn set_current(&mut self, page: usize, w: &mut Window, cx: &mut Context<Self>) {
        self.page = page;
        let value = (page + 1).to_string();
        if self.page_input.read(cx).value().as_ref() != value {
            self.page_input
                .update(cx, |input, cx| input.set_value(value, w, cx));
        }
    }

    fn go_to_page(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let requested = self
            .page_input
            .read(cx)
            .value()
            .parse::<f64>()
            .ok()
            .filter(|page| page.is_finite())
            .unwrap_or(1.)
            .floor()
            .clamp(1., self.pages.max(1) as f64) as usize;
        if requested != self.page + 1 {
            self.load(requested - 1, w, cx);
        } else {
            self.set_current(self.page, w, cx);
        }
    }

    fn queue_page(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.page_input.read(cx).value().as_ref() != (self.page + 1).to_string() {
            self.go_to_page(w, cx);
        }
    }

    fn set_sizes(&mut self, sizes: Vec<[f32; 2]>) {
        self.widest_page = sizes.iter().enumerate()
            .max_by(|(_, a), (_, b)| a[0].total_cmp(&b[0]))
            .map_or(0, |(index, _)| index);
        self.sizes = sizes;
    }

    fn page_size(&self, page: usize) -> (f32, f32) {
        let first = self.sizes.first().copied().unwrap_or([1., 1.]);
        let size = self.sizes.get(page).copied().unwrap_or(first);
        let scale = (self.width - PAGE_PADDING).max(100.) / first[0] * self.zoom;
        (size[0] * scale, size[1] * scale)
    }

    fn rescale(&mut self, (width, zoom): (f32, f32), cx: &mut Context<Self>) {
        let mut anchor = self.layout.logical_scroll_top();
        let old_height = self.page_size(anchor.item_ix).1 + PAGE_GAP;
        self.width = width;
        self.zoom = zoom.clamp(0.5, 3.);
        anchor.offset_in_item *= (self.page_size(anchor.item_ix).1 + PAGE_GAP) / old_height;
        self.layout.remeasure_items(0..self.pages);
        self.layout.scroll_to(anchor);
        cx.notify();
    }
}
