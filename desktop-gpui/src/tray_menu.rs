use super::*;
use tray_icon::menu::{
    Icon as MenuIcon, IconMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu,
};

pub(super) fn tooltip() -> String {
    format!(
        "{} · {}",
        crate::desktop_brand::name(),
        if crate::native_language::english() {
            "Background"
        } else {
            "后台运行中"
        }
    )
}
pub(super) fn build(recent: &[Recent]) -> Result<Menu, Box<dyn Error>> {
    let english = crate::native_language::english();
    let choose = |zh, en| if english { en } else { zh };
    let menu = Menu::new();
    menu.append(&item(
        "tray:show",
        choose("打开工作台", "Open Workspace"),
        include_bytes!("../../src-tauri/icons/tray-menu/workspace.png"),
    )?)?;
    menu.append(&item(
        "tray:new",
        choose("新建对话", "New Conversation"),
        include_bytes!("../../src-tauri/icons/tray-menu/conversation.png"),
    )?)?;
    let projects = Submenu::new(choose("最近项目", "Recent Projects"), true);
    for project in recent.iter().take(5) {
        let normalized = project.name.replace(['\n', '\r', '\t'], " ");
        let mut label: String = normalized.chars().take(36).collect();
        if normalized.chars().count() > 36 {
            label.push_str("...");
        }
        let label = label.replace('&', "&&");
        projects.append(&item(
            &format!("tray:recent:{}", project.id),
            &label,
            include_bytes!("../../src-tauri/icons/tray-menu/folder.png"),
        )?)?;
    }
    if recent.is_empty() {
        projects.append(&MenuItem::with_id(
            "tray:recent:none",
            choose("暂无最近项目", "No recent projects"),
            false,
            None,
        ))?;
    }
    menu.append(&projects)?;
    menu.append(&PredefinedMenuItem::separator())?;
    menu.append(&item(
        "tray:settings",
        choose("设置", "Settings"),
        include_bytes!("../../src-tauri/icons/tray-menu/settings.png"),
    )?)?;
    menu.append(&item(
        "tray:update",
        choose("检查更新", "Check for Updates"),
        include_bytes!("../../src-tauri/icons/tray-menu/update.png"),
    )?)?;
    menu.append(&PredefinedMenuItem::separator())?;
    let quit = if english {
        format!("Quit {}", crate::desktop_brand::name())
    } else {
        format!("退出{}", crate::desktop_brand::name())
    };
    menu.append(&item(
        "tray:quit",
        &quit,
        include_bytes!("../../src-tauri/icons/tray-menu/quit.png"),
    )?)?;
    Ok(menu)
}
fn item(id: &str, title: &str, source: &[u8]) -> Result<IconMenuItem, Box<dyn Error>> {
    let pixels = image::load_from_memory(source)?.into_rgba8();
    let (width, height) = pixels.dimensions();
    let icon = MenuIcon::from_rgba(pixels.into_raw(), width, height)?;
    Ok(IconMenuItem::with_id(id, title, true, Some(icon), None))
}
