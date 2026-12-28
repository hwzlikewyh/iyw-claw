use gpui_kit::{rgba, Hsla};
use std::{collections::HashMap, sync::OnceLock};

pub const PRESETS: [&str; 12] = [
    "neutral", "zinc", "slate", "stone", "gray", "red", "rose", "orange", "green", "blue",
    "yellow", "violet",
];

pub struct Palette(HashMap<&'static str, Hsla>);

impl Palette {
    pub fn get(name: &'static str, dark: bool) -> &'static Self {
        static PALETTES: OnceLock<HashMap<(&'static str, bool), Palette>> = OnceLock::new();
        let palettes = PALETTES.get_or_init(|| {
            PRESETS
                .iter()
                .flat_map(|&name| [false, true].map(|dark| ((name, dark), Self::read(name, dark))))
                .collect()
        });
        palettes
            .get(&(name, dark))
            .unwrap_or(&palettes[&("blue", dark)])
    }

    fn read(name: &str, dark: bool) -> Self {
        let css = include_str!("../../src/app/globals.css");
        let suffix = if dark { ".dark" } else { "" };
        let selector = format!("[data-theme=\"{name}\"]{suffix} {{");
        let tokens = css
            .split_once(&selector)
            .and_then(|(_, body)| body.split_once('}'))
            .map(|(body, _)| body)
            .unwrap_or_default();
        Self(
            tokens
                .lines()
                .filter_map(|line| {
                    let (token, value) = line.trim().strip_prefix("--")?.split_once(':')?;
                    color(value.trim()).map(|color| (token, color))
                })
                .collect(),
        )
    }

    pub fn token(&self, name: &str, fallback: Hsla) -> Hsla {
        self.0.get(name).copied().unwrap_or(fallback)
    }
}

fn color(value: &str) -> Option<Hsla> {
    let raw = value.strip_prefix("oklch(")?.split_once(')')?.0;
    let (channels, alpha) = raw.split_once('/').unwrap_or((raw, "100%"));
    let mut channels = channels.split_whitespace().map(str::parse::<f32>);
    let lightness = channels.next()?.ok()?;
    let chroma = channels.next()?.ok()?;
    let angle = channels.next()?.ok()?.to_radians();
    let (a, b) = (chroma * angle.cos(), chroma * angle.sin());
    let l = (lightness + 0.39633778 * a + 0.21580376 * b).powi(3);
    let m = (lightness - 0.10556135 * a - 0.06385417 * b).powi(3);
    let s = (lightness - 0.08948418 * a - 1.2914855 * b).powi(3);
    let red = srgb(4.0767417 * l - 3.3077116 * m + 0.23096994 * s);
    let green = srgb(-1.268438 * l + 2.6097574 * m - 0.3413194 * s);
    let blue = srgb(-0.0041960863 * l - 0.7034186 * m + 1.7076147 * s);
    let alpha = alpha.trim().strip_suffix('%')?.parse::<f32>().ok()?;
    let opacity = (alpha.clamp(0., 100.) * 2.55).round() as u32;
    Some(rgba(red << 24 | green << 16 | blue << 8 | opacity).into())
}

fn srgb(channel: f32) -> u32 {
    let channel = channel.clamp(0., 1.);
    let encoded = if channel <= 0.0031308 {
        12.92 * channel
    } else {
        1.055 * channel.powf(1. / 2.4) - 0.055
    };
    (encoded * 255.).round() as u32
}

pub(crate) fn contrast(a: Hsla, b: Hsla) -> f32 {
    fn luminance(color: gpui_kit::Rgba) -> f32 {
        let linear = |x: f32| {
            if x <= 0.04045 {
                x / 12.92
            } else {
                ((x + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * linear(color.r) + 0.7152 * linear(color.g) + 0.0722 * linear(color.b)
    }
    let a = luminance(a.into());
    let b = luminance(b.into());
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

// 沿用当前主题色。仅在主按钮文字不足 4.5:1 时加深或提亮底色。
pub(crate) fn dialog_primary(fill: Hsla, ink: Hsla, surface: Hsla) -> (Hsla, Hsla) {
    const MINIMUM: f32 = 4.5;
    const HOVER_ALPHA: f32 = 0.8;
    const TINT: f32 = 0.16;
    let darken = contrast(ink, gpui_kit::black()) > contrast(ink, gpui_kit::white());
    let edge = if darken {
        gpui_kit::black()
    } else {
        gpui_kit::white()
    };
    let mut base = fill;
    for _ in 0..4 {
        if contrast(base, ink) >= MINIMUM {
            break;
        }
        base = base.blend(edge.opacity(TINT));
    }
    let hover = surface.blend(fill.opacity(HOVER_ALPHA));
    if contrast(hover, ink) >= MINIMUM && contrast(hover, ink) < contrast(base, ink) {
        (base, hover)
    } else {
        (base, base.blend(edge.opacity(0.1)))
    }
}
