use super::{escaped, Package, Template};
use anyhow::{ensure, Context, Result};
use serde::Deserialize;
use serde_json::Value;
use std::fmt::Write;

const MAX_COLUMNS: usize = 16_384;
const MAX_ROWS: usize = 1_048_576;
const MAX_CELL_LENGTH: usize = 32_767;
const MIN_WIDTH: usize = 12;
const MAX_WIDTH: usize = 55;
const COLUMN_PADDING: usize = 3;
const HEADER_STYLE: usize = 1;
const FIRST_BAND_STYLE: usize = 2;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Table {
    headers: Vec<String>,
    rows: Vec<Vec<Value>>,
}

pub(super) struct Layout {
    template: Template,
    compact: bool,
}

impl Layout {
    pub(super) fn new(template: Template, compact: bool) -> Self {
        Self { template, compact }
    }
}

pub(super) fn fill(pkg: &mut Package, content: &str, layout: Layout) -> Result<()> {
    const PART: &str = "xl/worksheets/sheet1.xml";
    let table: Table = serde_json::from_str(content.trim_start_matches('\u{feff}'))?;
    let cols = table.headers.len();
    ensure!(
        (1..=MAX_COLUMNS).contains(&cols),
        "invalid Excel column count"
    );
    ensure!(table.rows.len() < MAX_ROWS, "too many rows for Excel");
    let mut widths = vec![if layout.compact { 9 } else { MIN_WIDTH }; cols];
    let headers: Vec<_> = table.headers.into_iter().map(Value::String).collect();
    let mut rows = String::new();
    layout.append_row(&mut rows, (&headers, 1), &mut widths)?;
    let row_count = table.rows.len() + 1;
    for (index, values) in table.rows.iter().enumerate() {
        ensure!(
            values.len() == cols,
            "row {} has {} values for {cols} headers",
            index + 2,
            values.len()
        );
        layout.append_row(&mut rows, (values, index + 2), &mut widths)?;
    }
    let mut columns = String::new();
    for (index, width) in widths.into_iter().enumerate() {
        let col = index + 1;
        write!(
            columns,
            r#"<col min="{col}" max="{col}" width="{width}" customWidth="1"/>"#
        )?;
    }
    let range = format!("A1:{}{row_count}", letters(cols));
    let seed = pkg.xml(PART)?;
    let (before, rest) = seed
        .split_once("<sheetData>")
        .context("missing sheetData")?;
    let (_, after) = rest
        .split_once("</sheetData>")
        .context("missing sheetData end")?;
    let mut before = before.replace("ref=\"A1:A3\"", &format!("ref=\"{range}\""));
    if !layout.compact && layout.template != Template::Table {
        before = before.replace("defaultRowHeight=\"15\"", "defaultRowHeight=\"20\"");
    }
    pkg.parts.insert(PART.into(), format!(r#"{before}<cols>{columns}</cols><sheetData>{rows}</sheetData><autoFilter ref="{range}"/>{after}"#));
    Ok(())
}

impl Layout {
    fn append_row(
        &self,
        out: &mut String,
        row: (&[Value], usize),
        widths: &mut [usize],
    ) -> Result<()> {
        let (values, number) = row;
        let style = if number == 1 {
            HEADER_STYLE
        } else {
            FIRST_BAND_STYLE + number % 2
        };
        let fits_header = |value: &Value| {
            value.as_str().is_some_and(|text| {
                !text.contains(['\n', '\r']) && display_width(text) + COLUMN_PADDING <= MAX_WIDTH
            })
        };
        let height = if number == 1 && values.iter().all(fits_header) {
            if self.compact {
                " ht=\"20\" customHeight=\"1\""
            } else {
                " ht=\"26\" customHeight=\"1\""
            }
        } else {
            ""
        };
        write!(out, r#"<row r="{number}"{height}>"#)?;
        for (index, value) in values.iter().enumerate() {
            // Tracker 的样式 4、5 指向首列的两种原生单元格样式。
            let style = if self.template == Template::Tracker && index == 0 && number > 1 {
                style + 2
            } else {
                style
            };
            let reference = format!("{}{number}", letters(index + 1));
            write!(out, r#"<c r="{reference}" s="{style}""#)?;
            let width = append_value(out, value).with_context(|| format!("cell {reference}"))?;
            let padding = if self.compact { 2 } else { COLUMN_PADDING };
            widths[index] = widths[index].max((width + padding).min(MAX_WIDTH));
        }
        out.push_str("</row>");
        Ok(())
    }
}

fn append_value(out: &mut String, value: &Value) -> Result<usize> {
    match value {
        Value::Null => out.push_str("/>"),
        Value::Bool(flag) => write!(out, r#" t="b"><v>{}</v></c>"#, u8::from(*flag))?,
        Value::Number(number) => {
            let text = number.to_string();
            write!(out, "><v>{text}</v></c>")?;
            return Ok(text.len());
        }
        Value::String(text) => {
            ensure!(
                text.encode_utf16().count() <= MAX_CELL_LENGTH,
                "cell text exceeds Excel's limit"
            );
            let safe = literal_excel_text(text);
            write!(
                out,
                r#" t="inlineStr"><is><t xml:space="preserve">{}</t></is></c>"#,
                escaped(&safe)?
            )?;
            return Ok(text.lines().map(display_width).max().unwrap_or(0));
        }
        _ => anyhow::bail!("expected a string, number, boolean or null"),
    }
    Ok(0)
}

fn literal_excel_text(text: &str) -> std::borrow::Cow<'_, str> {
    use std::sync::LazyLock;
    static OOXML_ESCAPE: LazyLock<regex::Regex> =
        LazyLock::new(|| regex::Regex::new(r"_([xX][0-9a-fA-F]{4}_)").expect("static regex"));
    OOXML_ESCAPE.replace_all(text, "_x005F_${1}")
}

pub(super) fn display_width(text: &str) -> usize {
    text.chars()
        .map(|ch| if ch.is_ascii() { 1 } else { 2 })
        .sum()
}

fn letters(mut col: usize) -> String {
    let mut name = Vec::new();
    while col > 0 {
        col -= 1;
        name.push(b'A' + (col % 26) as u8);
        col /= 26;
    }
    name.reverse();
    String::from_utf8(name).expect("column letters are ASCII")
}
