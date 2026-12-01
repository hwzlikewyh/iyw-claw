use clap::{Args, ValueEnum};
use handler_common::{DocumentHandler, HandlerError};
use serde::Deserialize;
use std::collections::HashMap;
use std::path::Path;

mod sheet;
mod slide;

#[derive(Clone, Copy, Deserialize, ValueEnum)]
#[serde(rename_all = "kebab-case")]
pub enum Preset {
    /// Word paragraph: prominent dark headline
    Headline,
    /// Word paragraph: indented quotation with a left rule
    PullQuote,
    /// Word paragraph: compact colored section label
    SectionLabel,
    /// Word paragraph: quiet supporting caption
    Caption,
    /// Excel range: navy header with white text
    HeaderBand,
    /// Excel range: alternating pale sage rows
    SageRows,
    /// Excel range: highlight negative numbers in rose
    Negative,
    /// PowerPoint text shape: large, closely spaced display type
    Display,
    /// PowerPoint text shape: large bold metric
    Metric,
    /// PowerPoint text shape: small, letter-spaced label
    Kicker,
}

#[derive(Args)]
#[command(
    after_help = "Word: /body/p[2]   Excel: /Data/A1:F1   PowerPoint: /slide[1]/shape[2]\nBatch item: {\"command\":\"style\",\"path\":\"/body/p[2]\",\"preset\":\"pull-quote\"}"
)]
pub struct StyleCommand {
    pub file: String,
    /// Existing paragraph, worksheet range or slide text shape
    pub path: String,
    #[arg(value_enum)]
    pub preset: Preset,
}

pub fn handle(cmd: StyleCommand) -> Result<String, HandlerError> {
    let handler = crate::open_handler(&cmd.file, true)?;
    let result = apply(handler.as_ref(), &cmd.file, (&cmd.path, cmd.preset))?;
    handler.save()?;
    Ok(result)
}

pub(super) fn apply_batch(
    handler: &dyn DocumentHandler,
    file: &str,
    params: &HashMap<String, serde_json::Value>,
) -> Result<String, HandlerError> {
    let required = |key: &str| {
        params
            .get(key)
            .and_then(|value| value.as_str())
            .ok_or_else(|| invalid(format!("style requires a string '{key}'")))
    };
    let path = required("path")?;
    let preset = Preset::from_str(required("preset")?, false).map_err(invalid)?;
    apply(handler, file, (path, preset))
}

fn apply(
    handler: &dyn DocumentHandler,
    file: &str,
    request: (&str, Preset),
) -> Result<String, HandlerError> {
    let (path, preset) = request;
    let ext = Path::new(file)
        .extension()
        .and_then(|v| v.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    match (ext.as_str(), preset) {
        ("docx", Preset::Headline | Preset::PullQuote | Preset::SectionLabel | Preset::Caption) => {
            word(handler, path, preset)?
        }
        ("xlsx", Preset::HeaderBand | Preset::SageRows | Preset::Negative) => {
            sheet::apply(handler, path, preset)?
        }
        ("pptx", Preset::Display | Preset::Metric | Preset::Kicker) => {
            slide::apply(handler, path, preset)?
        }
        _ => {
            return Err(invalid(format!(
                "preset does not apply to .{ext}; see officecli style --help"
            )))
        }
    }
    Ok(format!("Styled {path}"))
}

fn word(handler: &dyn DocumentHandler, path: &str, preset: Preset) -> Result<(), HandlerError> {
    if !path.starts_with("/body/")
        || index(path.rsplit('/').next().unwrap_or_default(), "p").is_none()
    {
        return Err(invalid(
            "Word styles require a paragraph path such as /body/p[2]",
        ));
    }
    let props = word_properties(preset)?;
    let unsupported = handler.set(path, &props)?;
    if !unsupported.is_empty() {
        return Err(invalid(format!(
            "unsupported paragraph properties: {}",
            unsupported.join(", ")
        )));
    }
    Ok(())
}

pub(super) fn add_look(
    file: &str,
    element: &str,
    look: &str,
) -> Result<HashMap<String, String>, HandlerError> {
    if !Path::new(file)
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("docx"))
        || !matches!(element, "p" | "paragraph")
    {
        return Err(invalid("look on add requires a Word paragraph"));
    }
    word_properties(Preset::from_str(look, false).map_err(invalid)?)
}

fn word_properties(preset: Preset) -> Result<HashMap<String, String>, HandlerError> {
    Ok(match preset {
        Preset::Headline => properties(&[
            ("size", "28"),
            ("bold", "true"),
            ("color", "203849"),
            ("spacingAfter", "200"),
            ("keepNext", "true"),
        ]),
        Preset::PullQuote => properties(&[
            ("size", "15"),
            ("italic", "true"),
            ("color", "2C625B"),
            ("indentLeft", "360"),
            ("border", "left=single"),
            ("spacingBefore", "140"),
            ("spacingAfter", "160"),
        ]),
        Preset::SectionLabel => properties(&[
            ("size", "11"),
            ("bold", "true"),
            ("color", "87452F"),
            ("spacingBefore", "180"),
            ("spacingAfter", "55"),
            ("keepNext", "true"),
        ]),
        Preset::Caption => properties(&[
            ("size", "9"),
            ("color", "52616B"),
            ("spacingBefore", "55"),
            ("spacingAfter", "90"),
        ]),
        _ => return Err(invalid("expected a Word paragraph preset")),
    })
}

fn properties(items: &[(&str, &str)]) -> HashMap<String, String> {
    items
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

fn index(segment: &str, name: &str) -> Option<usize> {
    let digits = segment
        .strip_prefix(name)?
        .strip_prefix('[')?
        .strip_suffix(']')?;
    digits.parse::<usize>().ok().filter(|v| *v > 0)
}

fn invalid(message: impl Into<String>) -> HandlerError {
    HandlerError::InvalidArgument(message.into())
}
