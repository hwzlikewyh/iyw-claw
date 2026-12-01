pub(super) use super::slide_fit::Layout;
use super::{escaped, Outline, Package};
use anyhow::{Context, Result};
use std::fmt::Write;

const COVER: &str = "ppt/slides/slide1.xml";
const BODY: &str = "ppt/slides/slide2.xml";
const LAYOUT: &str = "ppt/slides/_rels/slide2.xml.rels";
pub(super) fn fill(pkg: &mut Package, outline: &Outline, fit: Layout) -> Result<()> {
    fit.title(&outline.title, true)?;
    let cover = pkg.xml(COVER)?;
    let cover = text_paragraphs(&cover, "TITLE", outline.title.lines())?;
    pkg.parts.insert(COVER.into(), cover);
    let mut seed = pkg.xml(BODY)?;
    if fit.compact {
        seed = seed
            .replace("sz=\"2300\"", "sz=\"2000\"")
            .replace("sz=\"2200\"", "sz=\"2000\"")
            .replace("<a:spcPts val=\"1000\"", "<a:spcPts val=\"450\"");
    }
    let layout = pkg.xml(LAYOUT)?;
    let mut count = 1;
    for section in &outline.sections {
        fit.title(&section.heading, false)?;
        let pages = fit.pages(&section.paragraphs);
        for paragraphs in pages {
            count += 1;
            let (prefix, tail) = seed
                .split_once("<a:t>BODY</a:t>")
                .context("missing slide body")?;
            // 分开填充模板，正文或标题可以合法包含另一个占位词。
            let heading = text_paragraphs(prefix, "HEADING", section.heading.lines())?;
            let xml = fill_paragraphs(&heading, tail, paragraphs.into_iter())?;
            pkg.parts
                .insert(format!("ppt/slides/slide{count}.xml"), xml);
            if count > 2 {
                pkg.parts.insert(
                    format!("ppt/slides/_rels/slide{count}.xml.rels"),
                    layout.clone(),
                );
            }
        }
    }
    register_slides(pkg, count)
}

fn text_paragraphs<'a>(
    seed: &str,
    marker: &str,
    lines: impl Iterator<Item = &'a str>,
) -> Result<String> {
    let (prefix, tail) = seed
        .split_once(&format!("<a:t>{marker}</a:t>"))
        .context("missing slide text")?;
    fill_paragraphs(prefix, tail, lines)
}

fn fill_paragraphs<'a>(
    before: &str,
    after: &str,
    lines: impl Iterator<Item = &'a str>,
) -> Result<String> {
    let (prefix, start) = before
        .rsplit_once("<a:p>")
        .context("missing slide paragraph")?;
    let (end, tail) = after
        .split_once("</a:p>")
        .context("missing slide paragraph end")?;
    let mut xml = String::from(prefix);
    for line in lines {
        write!(xml, "<a:p>{start}<a:t>{}</a:t>{end}</a:p>", escaped(line)?)?;
    }
    xml.push_str(tail);
    Ok(xml)
}

fn register_slides(pkg: &mut Package, count: usize) -> Result<()> {
    let mut ids = String::new();
    let mut rels = String::new();
    let mut types = String::new();
    // 母版中的两个幻灯片 ID 从 OOXML 规范的 256 开始。
    const FIRST_ID: usize = 256;
    for page in 3..=count {
        let id = FIRST_ID + page - 1;
        write!(ids, r#"<p:sldId id="{id}" r:id="preset{page}"/>"#)?;
        write!(
            rels,
            r#"<Relationship Id="preset{page}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide" Target="slides/slide{page}.xml"/>"#
        )?;
        write!(
            types,
            r#"<Override PartName="/ppt/slides/slide{page}.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.slide+xml"/>"#
        )?;
    }
    for (part, end, extra) in [
        ("ppt/presentation.xml", "</p:sldIdLst>", ids),
        ("ppt/_rels/presentation.xml.rels", "</Relationships>", rels),
        ("[Content_Types].xml", "</Types>", types),
    ] {
        if !extra.is_empty() {
            let seed = pkg.xml(part)?;
            let at = seed.find(end).context("invalid slide template manifest")?;
            let mut xml = seed;
            xml.insert_str(at, &extra);
            pkg.parts.insert(part.into(), xml);
        }
    }
    Ok(())
}
