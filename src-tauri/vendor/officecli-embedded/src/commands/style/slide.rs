use super::{index, invalid, Preset};
use anyhow::{ensure, Context, Result};
use handler_common::{DocumentHandler, HandlerError};
use quick_xml::events::{BytesStart, Event};
use quick_xml::{Reader, Writer};

pub(super) fn apply(
    handler: &dyn DocumentHandler,
    path: &str,
    preset: Preset,
) -> Result<(), HandlerError> {
    let (page, shape) = path
        .strip_prefix('/')
        .and_then(|p| p.split_once('/'))
        .and_then(|(page, shape)| Some((index(page, "slide")?, index(shape, "shape")?)))
        .ok_or_else(|| invalid("expected /slide[1]/shape[2]"))?;
    let part = format!("/slide[{page}]");
    let xpath = format!("/p:sld/p:cSld/p:spTree/p:sp[{shape}]/p:txBody");
    let document = handler.raw(&part, Default::default())?;
    let fragments = oxml::xml_util::find_elements_by_xpath(&document, &xpath)
        .map_err(|err| invalid(format!("{path}: {err}")))?;
    let original = fragments
        .first()
        .ok_or_else(|| invalid("shape has no text body"))?;
    let styled = restyle(original, preset).map_err(|err| invalid(format!("{path}: {err}")))?;
    if styled != *original {
        handler.raw_set(&part, &xpath, "replace", Some(&styled))?;
    }
    Ok(())
}

fn restyle(xml: &str, preset: Preset) -> Result<String> {
    let mut reader = Reader::from_str(xml);
    let mut writer = Writer::new(Vec::with_capacity(xml.len()));
    let mut run = false;
    let mut has_props = false;
    let mut found_text = false;
    let mut depth = 0usize;
    loop {
        let event = reader.read_event()?;
        let (tag, empty) = match event {
            Event::Start(ref e) | Event::Empty(ref e) => (e, matches!(event, Event::Empty(_))),
            Event::End(_) => {
                depth -= 1;
                if depth == 2 {
                    run = false;
                }
                writer.write_event(event)?;
                continue;
            }
            Event::Eof => break,
            _ => {
                writer.write_event(event)?;
                continue;
            }
        };
        let name = tag.local_name();
        if depth == 2 && matches!(name.as_ref(), b"r" | b"fld") {
            run = !empty;
            has_props = false;
        }
        if depth == 3 && run && name.as_ref() == b"t" {
            found_text = true;
            if !has_props {
                let mut props = BytesStart::new("a:rPr");
                props.push_attribute((
                    "xmlns:a",
                    "http://schemas.openxmlformats.org/drawingml/2006/main",
                ));
                writer.write_event(Event::Empty(attributes(&props, preset)?))?;
            }
        }
        if run && depth == 3 && name.as_ref() == b"rPr" {
            has_props = true;
            let props = attributes(tag, preset)?;
            writer.write_event(if empty {
                Event::Empty(props)
            } else {
                Event::Start(props)
            })?;
        } else {
            writer.write_event(event)?;
        }
        if !empty {
            depth += 1;
        }
    }
    ensure!(found_text, "shape contains no editable text runs");
    String::from_utf8(writer.into_inner()).context("invalid slide XML encoding")
}

fn attributes(tag: &BytesStart<'_>, preset: Preset) -> Result<BytesStart<'static>> {
    // sz 和 spc 分别以百分之一磅为单位。
    let (size, spacing, bold) = match preset {
        Preset::Display => ("3600", "-65", "1"),
        Preset::Metric => ("4800", "-110", "1"),
        Preset::Kicker => ("1400", "175", "1"),
        _ => unreachable!(),
    };
    let mut result = tag.to_owned();
    result.clear_attributes();
    for attr in tag.attributes() {
        let attr = attr?;
        if !matches!(attr.key.as_ref(), b"sz" | b"spc" | b"b") {
            result.push_attribute(attr);
        }
    }
    for attr in [("sz", size), ("spc", spacing), ("b", bold)] {
        result.push_attribute(attr);
    }
    Ok(result)
}
