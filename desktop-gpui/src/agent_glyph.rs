use gpui_kit::{Image, ImageFormat};
use std::collections::HashMap;
use std::sync::{Arc, LazyLock};
pub fn image(key: &str) -> Option<Arc<Image>> {
    static IMAGES: LazyLock<HashMap<&str, Arc<Image>>> = LazyLock::new(|| {
        [
            (
                "codex",
                include_bytes!("../assets/agents/codex.svg").as_slice(),
            ),
            (
                "hermes",
                include_bytes!("../assets/agents/hermes.svg").as_slice(),
            ),
            (
                "open_code",
                include_bytes!("../assets/agents/open_code.svg").as_slice(),
            ),
            (
                "open_claw",
                include_bytes!("../assets/agents/open_claw.svg").as_slice(),
            ),
            (
                "code_buddy",
                include_bytes!("../assets/agents/code_buddy.svg").as_slice(),
            ),
            (
                "claude_code",
                include_bytes!("../assets/agents/claude_code.svg").as_slice(),
            ),
            (
                "gemini",
                include_bytes!("../assets/agents/gemini.svg").as_slice(),
            ),
            (
                "cline",
                include_bytes!("../assets/agents/cline.svg").as_slice(),
            ),
            (
                "kimi_code",
                include_bytes!("../assets/agents/kimi_code.svg").as_slice(),
            ),
            ("pi", include_bytes!("../assets/agents/pi.svg").as_slice()),
            (
                "grok",
                include_bytes!("../assets/agents/grok.svg").as_slice(),
            ),
            (
                "deepseek",
                include_bytes!("../assets/agents/deepseek.svg").as_slice(),
            ),
        ]
        .into_iter()
        .map(|(k, s)| (k, Arc::new(Image::from_bytes(ImageFormat::Svg, s.to_vec()))))
        .collect()
    });
    IMAGES.get(key).cloned()
}
