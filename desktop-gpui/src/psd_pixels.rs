use super::*;
use image::RgbaImage;

const EDGE: usize = 4096;
const PIXEL: usize = 4;
const ALPHA: usize = 3;
const RAW: u16 = 0;
const PACKBITS: u16 = 1;
const NOOP: usize = 128;

#[derive(Clone, Copy)]
pub(super) struct Rect {
    pub left: usize,
    pub top: usize,
    pub width: usize,
    pub height: usize,
}

pub(super) struct Canvas {
    source: Size,
    target: Size,
}

pub(super) fn preview((w, h): Size, count: usize) -> Canvas {
    let ratio = ((PREVIEW_PIXELS as f64) / (w * h * count) as f64).sqrt().min(EDGE as f64 / w.max(h) as f64).min(1.);
    let scaled = |n: usize| ((n as f64 * ratio).round() as usize).max(1);
    Canvas { source: (w, h), target: (scaled(w), scaled(h)) }
}

impl Canvas {
    fn buffer(&self) -> RgbaImage {
        RgbaImage::new(self.target.0 as u32, self.target.1 as u32)
    }
    fn sample(&self, rect: Rect) -> Rect {
        let col = |x: usize| (x * self.target.0).div_ceil(self.source.0);
        let row = |y: usize| (y * self.target.1).div_ceil(self.source.1);
        let (left, top) = (col(rect.left), row(rect.top));
        Rect { left, top, width: col(rect.left + rect.width) - left, height: row(rect.top + rect.height) - top }
    }
}

struct Planes<'a> {
    data: Reader<'a>,
    lengths: Option<Reader<'a>>,
}

impl<'a> Planes<'a> {
    fn new(mut data: Reader<'a>, rows: usize) -> Option<Self> {
        let lengths = match data.word()? {
            RAW => None,
            PACKBITS => Some(Reader(data.take(rows * 2)?)),
            _ => return None,
        };
        Some(Self { data, lengths })
    }

    fn draw(
        &mut self,
        (img, channel): (&mut RgbaImage, usize),
        (rect, canvas, active): (Rect, &Canvas, &AtomicBool),
    ) -> Option<()> {
        let dest = canvas.sample(rect);
        let (width, height) = canvas.target;
        let mut line = vec![0; rect.width];
        let pixels: &mut [u8] = img.as_mut();
        let mut y = dest.top;
        for row in rect.top..rect.top + rect.height {
            if !active.load(Ordering::Relaxed) {
                return None;
            }
            let scan = y < dest.top + dest.height && y * canvas.source.1 / height == row;
            let source = if let Some(lengths) = &mut self.lengths {
                let bytes = self.data.take(lengths.word()? as usize)?;
                if !scan {
                    continue;
                }
                unpack(bytes, &mut line)?;
                &line[..]
            } else {
                let bytes = self.data.take(rect.width)?;
                if !scan {
                    continue;
                }
                bytes
            };
            for x in dest.left..dest.left + dest.width {
                pixels[(y * width + x) * PIXEL + channel] = source[x * canvas.source.0 / width - rect.left];
            }
            y += 1;
        }
        Some(())
    }
}

fn unpack(bytes: &[u8], out: &mut [u8]) -> Option<()> {
    let mut input = Reader(bytes);
    let mut written = 0;
    while written < out.len() {
        let code = input.byte()? as usize;
        if code == NOOP {
            continue;
        }
        let count = if code < NOOP { code + 1 } else { 257 - code };
        let dst = out.get_mut(written..written + count)?;
        if code < NOOP {
            dst.copy_from_slice(input.take(count)?);
        } else {
            dst.fill(input.byte()?);
        }
        written += count;
    }
    Some(())
}

fn render(img: RgbaImage) -> Arc<RenderImage> {
    Arc::new(RenderImage::new(vec![image::Frame::new(img)]))
}

pub(super) fn composite(
    file: Reader,
    (w, h): Size,
    (count, alpha, active): (usize, bool, &AtomicBool),
) -> Option<Arc<RenderImage>> {
    let canvas = preview((w, h), 1);
    let mut img = canvas.buffer();
    let mut planes = Planes::new(file, count * h)?;
    let rect = Rect { left: 0, top: 0, width: w, height: h };
    for channel in [2, 1, 0] {
        planes.draw((&mut img, channel), (rect, &canvas, active))?;
    }
    if alpha && count > ALPHA {
        planes.draw((&mut img, ALPHA), (rect, &canvas, active))?;
        for p in img.pixels_mut() {
            let a = i32::from(p[ALPHA]);
            if a == 0 || a == 255 {
                continue;
            }
            for c in &mut p.0[..ALPHA] {
                *c = (255 - ((255 - i32::from(*c)) * 255 + a / 2) / a).max(0) as u8;
            }
        }
    } else {
        for p in img.pixels_mut() {
            p[ALPHA] = FULL;
        }
    }
    Some(render(img))
}

pub(super) fn layer(
    data: &mut Reader,
    r: &Record,
    (canvas, active): (&Canvas, &AtomicBool),
) -> Option<Arc<RenderImage>> {
    let mut img = canvas.buffer();
    let mut alpha = false;
    for &(id, len) in &r.planes {
        let channel = match id {
            -1 => {
                alpha = true;
                ALPHA
            }
            0..=2 => 2 - id as usize,
            _ => return None,
        };
        let mut planes = Planes::new(Reader(data.take(len)?), r.rect.height)?;
        planes.draw((&mut img, channel), (r.rect, canvas, active))?;
    }
    let area = canvas.sample(r.rect);
    for y in area.top..area.top + area.height {
        for x in area.left..area.left + area.width {
            let p = img.get_pixel_mut(x as u32, y as u32);
            p[ALPHA] = if alpha { ((u16::from(p[ALPHA]) * u16::from(r.opacity) + 127) / 255) as u8 } else { r.opacity };
        }
    }
    Some(render(img))
}
