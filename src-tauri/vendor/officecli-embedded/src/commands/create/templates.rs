use super::CreateCommand;
use anyhow::{ensure, Context, Result};
use handler_common::HandlerError;
use serde::Deserialize;
use std::borrow::Cow;
use std::collections::BTreeMap;
use std::io::{Cursor, Read, Write};
use std::path::PathBuf;
use zip::{write::SimpleFileOptions, ZipArchive, ZipWriter};

mod design;
mod slide_fit;
mod slides;
mod table;
pub use design::{Accent, Template};

impl Template {
    pub fn create(self, cmd: &CreateCommand, input: &str) -> Result<String, HandlerError> {
        self.render(cmd, input)
            .map_err(|err| HandlerError::OperationFailed(format!("{err:#}")))
    }

    fn render(self, cmd: &CreateCommand, input: &str) -> Result<String> {
        let design = self.design();
        let target = output_path(cmd, design.format)?;
        let content = read_content(input)?;
        let mut package = Package::new(design.seed)?;
        if let Some(accent) = &cmd.accent {
            design.recolor(&mut package, accent)?;
        }
        match self {
            Self::Brief | Self::Editorial | Self::Memo => {
                brief(&mut package, &Outline::parse(&content)?, cmd.compact)?
            }
            Self::Slides | Self::Spotlight | Self::Split => slides::fill(
                &mut package,
                &Outline::parse(&content)?,
                slides::Layout::new(self, cmd.compact),
            )?,
            Self::Table | Self::Ledger | Self::Tracker => table::fill(
                &mut package,
                &content,
                table::Layout::new(self, cmd.compact),
            )?,
        }
        let parent = target.parent().filter(|dir| !dir.as_os_str().is_empty());
        let mut staged =
            tempfile::NamedTempFile::new_in(parent.unwrap_or(std::path::Path::new(".")))?;
        package.write(staged.as_file_mut())?;
        if cmd.force {
            staged.persist(&target)?;
        } else {
            staged.persist_noclobber(&target)?;
        }
        Ok(format!("Created {}", target.display()))
    }
}

fn output_path(cmd: &CreateCommand, ext: &str) -> Result<PathBuf> {
    let mut target = PathBuf::from(&cmd.file);
    let extension = target.extension().and_then(|e| e.to_str());
    for value in [extension, cmd.format.as_deref()].into_iter().flatten() {
        ensure!(
            value.trim_start_matches('.').eq_ignore_ascii_case(ext),
            "this template requires .{ext} output"
        );
    }
    if extension.is_none() {
        target.set_extension(ext);
    }
    ensure!(
        cmd.force || !target.exists(),
        "{} already exists (use --force to replace it)",
        target.display()
    );
    Ok(target)
}

fn read_content(input: &str) -> Result<String> {
    let mut content = String::new();
    if input == "-" {
        std::io::stdin().read_to_string(&mut content)?;
    } else {
        content = std::fs::read_to_string(input).with_context(|| format!("reading {input}"))?;
    }
    Ok(content)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Outline {
    title: String,
    sections: Vec<Section>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Section {
    heading: String,
    paragraphs: Vec<String>,
}

impl Outline {
    fn parse(content: &str) -> Result<Self> {
        let outline: Self = serde_json::from_str(content.trim_start_matches('\u{feff}'))?;
        ensure!(!outline.title.trim().is_empty(), "title is empty");
        ensure!(!outline.sections.is_empty(), "sections is empty");
        for section in &outline.sections {
            ensure!(
                !section.heading.trim().is_empty(),
                "section heading is empty"
            );
            ensure!(
                !section.paragraphs.is_empty(),
                "section {:?} has no paragraphs",
                section.heading
            );
        }
        Ok(outline)
    }
}

fn escaped(value: &str) -> Result<Cow<'_, str>> {
    ensure!(value.chars().all(|c| matches!(c, '\t' | '\r' | '\n' | '\u{20}'..='\u{d7ff}' | '\u{e000}'..='\u{fffd}' | '\u{10000}'..='\u{10ffff}')), "text contains a character outside XML 1.0");
    Ok(quick_xml::escape::escape(value))
}

fn brief(pkg: &mut Package, outline: &Outline, compact: bool) -> Result<()> {
    const PART: &str = "word/document.xml";
    let seed = pkg.xml(PART)?;
    let (before, rest) = seed.split_once("<w:body>").context("missing Word body")?;
    let (_, after) = rest
        .split_once("<w:sectPr")
        .context("missing Word section settings")?;
    let mut doc = format!("{before}<w:body>");
    let props = |style, before, after| {
        let mut properties = format!(r#"<w:pStyle w:val="{style}"/>"#);
        if compact {
            properties.push_str(&format!(r#"<w:spacing w:before="{before}" w:after="{after}" w:line="260" w:lineRule="auto"/>"#));
        }
        properties
    };
    let title = props("Title", 0, 100);
    let heading = props("Heading1", 160, 50);
    let body = props("Normal", 0, 60);
    paragraph(&mut doc, &title, &outline.title)?;
    for section in &outline.sections {
        paragraph(&mut doc, &heading, &section.heading)?;
        for text in &section.paragraphs {
            paragraph(&mut doc, &body, text)?;
        }
    }
    doc.push_str("<w:sectPr");
    doc.push_str(after);
    pkg.parts.insert(PART.into(), doc);
    Ok(())
}

fn paragraph(doc: &mut String, properties: &str, text: &str) -> Result<()> {
    use std::fmt::Write;
    write!(doc, r#"<w:p><w:pPr>{properties}</w:pPr><w:r>"#)?;
    let text = escaped(text)?.replace("\r\n", "\n").replace('\r', "\n");
    let text = text
        .replace('\n', "</w:t><w:br/><w:t xml:space=\"preserve\">")
        .replace('\t', "</w:t><w:tab/><w:t xml:space=\"preserve\">");
    write!(doc, r#"<w:t xml:space="preserve">{text}</w:t></w:r></w:p>"#)?;
    Ok(())
}

// 仅重写与内容有关的部件。主题、字体、母版等直接复制其压缩字节。
struct Package<'a> {
    seed: ZipArchive<Cursor<&'a [u8]>>,
    parts: BTreeMap<String, String>,
    copies: BTreeMap<&'static str, &'static str>,
}

impl<'a> Package<'a> {
    fn new(seed: &'a [u8]) -> Result<Self> {
        Ok(Self {
            seed: ZipArchive::new(Cursor::new(seed))?,
            parts: BTreeMap::new(),
            copies: BTreeMap::new(),
        })
    }

    fn xml(&mut self, name: &str) -> Result<String> {
        if let Some(xml) = self.parts.get(name) {
            return Ok(xml.clone());
        }
        let mut text = String::new();
        self.seed.by_name(name)?.read_to_string(&mut text)?;
        Ok(text)
    }

    fn write(mut self, file: &mut std::fs::File) -> Result<()> {
        let mut out = ZipWriter::new(file);
        for index in 0..self.seed.len() {
            let entry = self.seed.by_index(index)?;
            if !self.parts.contains_key(entry.name()) && !self.copies.contains_key(entry.name()) {
                out.raw_copy_file(entry)?;
            }
        }
        for (name, text) in self.parts {
            out.start_file(
                name,
                SimpleFileOptions::default()
                    .compression_method(zip::CompressionMethod::Deflated)
                    .compression_level(Some(1)),
            )?;
            out.write_all(text.as_bytes())?;
        }
        // 两代 Word 样式部件内容相同时，复制已压缩数据即可。
        for (dest, source) in self.copies {
            out.deep_copy_file(source, dest)?;
        }
        out.finish()?;
        Ok(())
    }
}
