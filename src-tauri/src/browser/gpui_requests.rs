use serde::Deserialize;

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub(super) enum Request {
    Create,
    Register {
        detached: bool,
    },
    Transfer {
        tab: String,
        destination: String,
        index: usize,
        generation: u64,
        frame: u64,
    },
    Refresh,
    Focus {
        tab: String,
    },
    Activity {
        tab: String,
    },
    PageTool {
        tab: String,
        serial: u64,
        tool: PageTool,
    },
    Find {
        tab: String,
        text: String,
        backwards: bool,
    },
    Stop {
        tab: String,
    },
    Dialog {
        tab: String,
        id: String,
        accept: bool,
        text: Option<String>,
    },
    Choose {
        tab: String,
        id: String,
        files: Vec<String>,
    },
    CancelDownload {
        id: String,
    },
    Navigate {
        tab: String,
        url: String,
    },
    Back {
        tab: String,
    },
    Forward {
        tab: String,
    },
    Reload {
        tab: String,
    },
    Resize {
        tab: String,
        width: u32,
        height: u32,
        scale: f64,
    },
    Input {
        tab: String,
        id: String,
        events: Vec<crate::browser::stream_input::BrowserInputEvent>,
    },
    Activate {
        tab: String,
    },
    Close {
        tab: String,
    },
    Page {
        tab: String,
        url: String,
        title: String,
    },
    Visible {
        visible: bool,
    },
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(super) enum PageTool {
    Hold { held: bool },
    Capture,
    Inspect { x: f64, y: f64 },
}
