use super::*;

const RESIZE_DELAY: Duration = Duration::from_millis(120);
const MIN_VIEW: (f32, f32) = (320., 240.);
const MAX_EDGE: f32 = 4096.;
const STREAM_HEIGHT: f32 = 2560.;
const MIN_RATIO: f32 = 0.5;
const MAX_RATIO: f32 = 3.;

pub(super) fn viewport(size: Size<Pixels>, dpi: f32) -> (u32, u32, f32) {
    let (w, h) = (
        f32::from(size.width).max(1.),
        f32::from(size.height).max(1.),
    );
    let grow = (MIN_VIEW.0 / w).max(MIN_VIEW.1 / h).max(1.);
    let ratio = grow.min(MAX_EDGE / w.max(h));
    let width = (w * ratio).round().max(MIN_VIEW.0);
    let height = (h * ratio).round().max(MIN_VIEW.1);
    let scale = dpi
        .min(MAX_EDGE / width)
        .min(STREAM_HEIGHT / height)
        .clamp(MIN_RATIO, MAX_RATIO);
    (width as u32, height as u32, (scale * 100.).floor() / 100.)
}

const RETRY_DELAY: Duration = Duration::from_millis(750);
type Metrics = (u32, u32, f32);

#[derive(Default)]
pub(super) struct Layout {
    pub target: Rc<Cell<Option<Metrics>>>,
    retry: Option<Task<()>>,
    resize: Option<Task<()>>,
    mismatched: bool,
}

pub(super) fn fitted(bounds: Bounds<Pixels>, image: (u32, u32)) -> Bounds<Pixels> {
    let (w, h) = (image.0 as f32, image.1 as f32);
    let factor = (f32::from(bounds.size.width) / w).min(f32::from(bounds.size.height) / h);
    let scaled = size(px(w * factor), px(h * factor));
    let offset = point(
        (bounds.size.width - scaled.width) / 2.,
        (bounds.size.height - scaled.height) / 2.,
    );
    Bounds::new(bounds.origin + offset, scaled)
}

pub(super) fn dimensions(image: &RenderImage) -> (u32, u32) {
    let size = image.size(0);
    (size.width.0 as u32, size.height.0 as u32)
}

fn same_aspect(a: (u32, u32), b: (u32, u32)) -> bool {
    // 高 DPI 取整允许一个像素的误差。
    let (w, h) = (a.0 as i64, a.1 as i64);
    (w * b.1 as i64 - h * b.0 as i64).abs() <= w.max(h)
}

impl Surface {
    pub(super) fn measure(&mut self, bounds: Bounds<Pixels>, w: &Window, cx: &mut Context<Self>) {
        if self.subscription.is_none() {
            return;
        }
        let target = viewport(bounds.size, w.scale_factor());
        if self.layout.target.replace(Some(target)) == Some(target) {
            return;
        }
        self.layout.retry = None;
        self.layout.mismatched = false;
        self.layout.resize = Some(self.request_size(RESIZE_DELAY, cx));
    }

    fn request_size(&self, delay: Duration, cx: &mut Context<Self>) -> Task<()> {
        let epoch = self.epoch;
        cx.spawn(async move |owner, cx| {
            cx.background_executor().timer(delay).await;
            let _ = owner.update(cx, |s, _| {
                if s.epoch != epoch || s.subscription.is_none() { return; }
                let Some((width,height,scale)) = s.layout.target.get() else { return };
                let command = json!({"action":"resize","tab":s.page.id,"width":width,"height":height,"scale":scale});
                let _ = s.commands.try_send(command);
            });
        })
    }

    pub(super) fn retry_size(&mut self, cx: &mut Context<Self>) {
        if !self.layout.mismatched && self.layout.target.get().is_some() {
            self.layout.mismatched = true;
            self.layout.retry = Some(self.request_size(RETRY_DELAY, cx));
        }
    }

    pub(super) fn align_input(
        &mut self,
        frame: &RenderImage,
        header: (u32, u32),
        cx: &mut Context<Self>,
    ) {
        let pixels = dimensions(frame);
        // 刚切换视口时，首帧的元数据可能仍是上一个页面的尺寸。
        self.viewport = if same_aspect(pixels, header) {
            header
        } else {
            pixels
        };
        let Some((width, height, _)) = self.layout.target.get() else {
            return;
        };
        if same_aspect(pixels, (width, height)) {
            self.viewport = (width, height);
            self.layout.mismatched = false;
            self.layout.retry = None;
        } else {
            self.retry_size(cx);
        }
    }
}
