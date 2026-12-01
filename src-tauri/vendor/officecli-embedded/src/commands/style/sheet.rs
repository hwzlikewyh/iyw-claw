use super::{invalid, properties, Preset};
use handler_common::{DocumentHandler, HandlerError, InsertPosition};
use serde::Deserialize;
use std::collections::HashMap;
use xlsx_handler::worksheet_conditions::read_differential_colors;

pub(super) fn apply(
    handler: &dyn DocumentHandler,
    path: &str,
    preset: Preset,
) -> Result<(), HandlerError> {
    let (sheet, range) = path
        .strip_prefix('/')
        .and_then(|p| p.rsplit_once('/'))
        .filter(|(sheet, range)| {
            !sheet.is_empty()
                && !range.is_empty()
                && range
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, b':' | b'$'))
        })
        .ok_or_else(|| invalid("expected /SheetName/A1:F10"))?;
    let range = range.replace('$', "").to_ascii_uppercase();
    let mut props = match preset {
        Preset::HeaderBand => properties(&[
            ("type", "expression"),
            ("formula", "TRUE"),
            ("fill", "233E51"),
            ("color", "FFFFFF"),
        ]),
        Preset::SageRows => properties(&[
            ("type", "expression"),
            ("formula", "MOD(ROW(),2)=0"),
            ("fill", "E7F1EC"),
        ]),
        Preset::Negative => properties(&[
            ("type", "cellIs"),
            ("operator", "lessThan"),
            ("formula", "0"),
            ("fill", "FBE8E3"),
            ("color", "882F38"),
        ]),
        _ => unreachable!(),
    };
    if already_applied(handler, (sheet, &range), &props)? {
        return Ok(());
    }
    props.insert("range".into(), range);
    handler.add(
        &format!("/{sheet}"),
        "conditionalFormat",
        InsertPosition::Append,
        &props,
        None,
    )?;
    Ok(())
}

#[derive(Deserialize)]
struct Rule {
    #[serde(rename = "@type")]
    kind: String,
    #[serde(rename = "@dxfId")]
    style: Option<usize>,
    #[serde(rename = "@operator")]
    operator: Option<String>,
    formula: Option<String>,
}

fn already_applied(
    handler: &dyn DocumentHandler,
    region: (&str, &str),
    props: &HashMap<String, String>,
) -> Result<bool, HandlerError> {
    let (sheet, range) = region;
    let workbook = handler.raw("/workbook", Default::default())?;
    let sheets = oxml::xml_util::find_elements_by_xpath(&workbook, "/workbook/sheets/sheet")
        .map_err(|e| invalid(e.to_string()))?;
    #[derive(Deserialize)]
    struct Name {
        #[serde(rename = "@name")]
        name: String,
    }
    let index = sheets
        .iter()
        .position(|xml| quick_xml::de::from_str::<Name>(xml).is_ok_and(|n| n.name == sheet))
        .ok_or_else(|| HandlerError::PathNotFound(format!("sheet '{sheet}'")))?;
    let xml = handler.raw(&format!("/sheet[{}]", index + 1), Default::default())?;
    if !xml.contains("conditionalFormatting") {
        return Ok(false);
    }
    let query = format!("/worksheet/conditionalFormatting[@sqref='{range}']/cfRule");
    let rules = match oxml::xml_util::find_elements_by_xpath(&xml, &query) {
        Ok(rules) => rules,
        Err(oxml::xml_util::XmlUtilError::XPathNotFound(_)) => return Ok(false),
        Err(e) => return Err(invalid(e.to_string())),
    };
    // 非标准位置的样式表由原生写入器按工作簿关系解析。
    let Ok(styles) = handler.raw("/styles", Default::default()) else {
        return Ok(false);
    };
    let colors = read_differential_colors(&styles).map_err(invalid)?;
    let equal_color = |a: Option<&str>, b: Option<&String>| {
        a.map(|v| v.trim_start_matches('#').to_ascii_uppercase()) == b.cloned()
    };
    Ok(rules
        .iter()
        .filter_map(|r| quick_xml::de::from_str::<Rule>(r).ok())
        .any(|r| {
            r.kind == props["type"]
                && r.formula.as_ref() == props.get("formula")
                && r.operator.as_ref() == props.get("operator")
                && r.style
                    .and_then(|i| colors.get(i))
                    .and_then(|c| c.as_ref())
                    .is_some_and(|c| {
                        equal_color(c.fill.as_deref(), props.get("fill"))
                            && equal_color(c.color.as_deref(), props.get("color"))
                    })
        }))
}
