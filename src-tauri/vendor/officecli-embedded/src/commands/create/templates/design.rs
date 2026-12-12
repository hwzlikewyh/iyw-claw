use super::Package;
use anyhow::Result;
use clap::ValueEnum;
use std::str::FromStr;

#[derive(Copy, Clone, ValueEnum, PartialEq)]
pub enum Template {
    /// General purpose report with flowing sections (.docx)
    Brief,
    /// Feature or research article with serif headings and a narrow measure (.docx)
    Editorial,
    /// Decision memo with a shaded title and section rails (.docx)
    Memo,
    /// Banded, filterable data table (.xlsx)
    Table,
    /// Print-friendly ledger with fine horizontal rules (.xlsx)
    Ledger,
    /// Task or project tracker with a frozen, emphasized first column (.xlsx)
    Tracker,
    /// General text presentation (.pptx)
    Slides,
    /// Dark stage presentation with a large graphic cover (.pptx)
    Spotlight,
    /// Split-panel presentation with a fixed heading column (.pptx)
    Split,
}

pub(super) struct Design {
    pub format: &'static str,
    pub seed: &'static [u8],
    accent: &'static str,
    template: Template,
}

macro_rules! seed {
    ($format:literal, $file:literal, $color:literal) => {
        (
            $format,
            include_bytes!(concat!(
                "../../../../assets/templates/",
                $file,
                ".",
                $format
            ))
            .as_slice(),
            $color,
        )
    };
}

impl Template {
    pub(super) fn design(self) -> Design {
        let (format, seed, accent): (_, &[u8], _) = match self {
            Self::Brief => seed!("docx", "brief", "087D75"),
            Self::Editorial => seed!("docx", "editorial", "86493B"),
            Self::Memo => seed!("docx", "memo", "345DB5"),
            Self::Table => seed!("xlsx", "table", "193648"),
            Self::Ledger => seed!("xlsx", "ledger", "9E663A"),
            Self::Tracker => seed!("xlsx", "tracker", "27634C"),
            Self::Slides => seed!("pptx", "slides", "087D75"),
            Self::Spotlight => seed!("pptx", "spotlight", "C7F06B"),
            Self::Split => seed!("pptx", "split", "F4AF69"),
        };
        Design {
            format,
            seed,
            accent,
            template: self,
        }
    }
}

#[derive(Clone)]
pub struct Accent([u8; 3]);

impl FromStr for Accent {
    type Err = &'static str;
    fn from_str(input: &str) -> Result<Self, Self::Err> {
        let hex = input.strip_prefix('#').unwrap_or(input);
        if hex.len() != 6 || !hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return Err("expected a six-digit RGB color such as 375A7F");
        }
        let mut rgb = [0; 3];
        for (index, channel) in rgb.iter_mut().enumerate() {
            *channel = u8::from_str_radix(&hex[index * 2..index * 2 + 2], 16)
                .map_err(|_| "invalid RGB channel")?;
        }
        Ok(Self(rgb))
    }
}

impl Accent {
    fn hex(&self) -> String {
        let [r, g, b] = self.0;
        format!("{r:02X}{g:02X}{b:02X}")
    }

    fn tint(&self) -> String {
        // 底纹只保留十分之一品牌色，保持正文对比度。
        Self(self.0.map(|v| ((u16::from(v) + 9 * 255) / 10) as u8)).hex()
    }

    fn light_background(&self) -> bool {
        // WCAG 相对亮度下，黑字与白字对比度相等的分界。
        let [r, g, b] = self.0.map(|v| {
            let s = f64::from(v) / 255.;
            if s <= 0.04045 {
                s / 12.92
            } else {
                ((s + 0.055) / 1.055).powf(2.4)
            }
        });
        0.2126 * r + 0.7152 * g + 0.0722 * b > 0.179
    }
}

impl Design {
    pub(super) fn recolor(&self, pkg: &mut Package, accent: &Accent) -> Result<()> {
        let color = accent.hex();
        match self.format {
            "docx" => {
                let mut styles = pkg.xml("word/styles.xml")?;
                let heading = if accent.light_background() {
                    "18252B"
                } else {
                    &color
                };
                styles = styles
                    .replace(
                        &format!("w:color=\"{}\"", self.accent),
                        &format!("w:color=\"{color}\""),
                    )
                    .replace(
                        &format!("<w:color w:val=\"{}\"", self.accent),
                        &format!("<w:color w:val=\"{heading}\""),
                    )
                    .replace(
                        "w:fill=\"E9EFFB\"",
                        &format!("w:fill=\"{}\"", accent.tint()),
                    );
                pkg.copies
                    .insert("word/stylesWithEffects.xml", "word/styles.xml");
                pkg.parts.insert("word/styles.xml".into(), styles);
            }
            "xlsx" => {
                let styles = self.sheet_colors(pkg.xml("xl/styles.xml")?, accent);
                pkg.parts.insert("xl/styles.xml".into(), styles);
            }
            _ => {
                for part in ["ppt/slides/slide1.xml", "ppt/slides/slide2.xml"] {
                    let recolored = pkg.xml(part)?.replace(
                        &format!("val=\"{}\"", self.accent),
                        &format!("val=\"{color}\""),
                    );
                    let recolored = if self.template == Template::Slides {
                        recolored.replace("val=\"67D2BD\"", &format!("val=\"{color}\""))
                    } else {
                        recolored
                    };
                    pkg.parts.insert(part.into(), recolored);
                }
            }
        }
        Ok(())
    }

    fn sheet_colors(&self, mut xml: String, accent: &Accent) -> String {
        let color = accent.hex();
        let foreground = if accent.light_background() {
            "000000"
        } else {
            "FFFFFF"
        };
        if self.template != Template::Ledger {
            let alpha = if self.template == Template::Table {
                "00"
            } else {
                "FF"
            };
            xml = xml.replace(
                &format!("<color rgb=\"{alpha}FFFFFF\""),
                &format!("<color rgb=\"FF{foreground}\""),
            );
            let band = if self.template == Template::Table {
                "00EAF4F2"
            } else {
                "FFEDF5EE"
            };
            xml = xml
                .replace(
                    &format!("<fgColor rgb=\"{band}\""),
                    &format!("<fgColor rgb=\"FF{}\"", accent.tint()),
                )
                .replace(
                    &format!("<fgColor rgb=\"{alpha}{}\"", self.accent),
                    &format!("<fgColor rgb=\"FF{color}\""),
                );
        }
        xml.replace(
            &format!("<color rgb=\"FF{}\"", self.accent),
            &format!("<color rgb=\"FF{color}\""),
        )
    }
}
