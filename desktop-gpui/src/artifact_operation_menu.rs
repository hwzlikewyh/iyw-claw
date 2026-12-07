use super::*;

impl ArtifactOperations {
    pub(crate) fn menu(&self, menu: PopupMenu, item: Artifact, cx: &Context<Self>) -> PopupMenu {
        let menu = preview_entries(menu, self, &item, cx);
        let menu = clipboard_entries(menu, self, &item, cx);
        system_entries(menu, self, &item, cx)
    }

    fn entry(
        &self,
        menu: PopupMenu,
        item: &Artifact,
        (label, icon, action): (&str, IconName, Operation),
        cx: &Context<Self>,
    ) -> PopupMenu {
        let owner = cx.weak_entity();
        let item = item.clone();
        let icon=match action {
            Operation::Workspace=>crate::sidebar_controls::icon(include_bytes!("../assets/resources/Waypoints.svg"),16.),
            Operation::CopyName=>crate::sidebar_controls::icon(include_bytes!("../assets/resources/TextCursorInput.svg"),16.),
            _=>Icon::from(icon),
        };
        menu.item(
            PopupMenuItem::new(label.to_owned())
                .icon(icon)
                .disabled(self.busy)
                .on_click(move |_, w, cx| {
                    let (owner, item) = (owner.clone(), item.clone());
                    w.defer(cx, move |w, cx| {
                        let _ = owner.update(cx, |s, cx| s.dispatch((action, item), w, cx));
                    });
                }),
        )
    }
}

fn preview_entries(
    mut menu: PopupMenu,
    operations: &ArtifactOperations,
    item: &Artifact,
    cx: &Context<ArtifactOperations>,
) -> PopupMenu {
    if item.status != "available" {
        return menu;
    }
    if item.kind == "file" {
        menu = operations.entry(
            menu,
            item,
            ("在工作区打开", IconName::Waypoints, Operation::Workspace),
            cx,
        );
    }
    if item.kind != "url" {
        menu = operations.entry(
            menu,
            item,
            ("发送到对话", IconName::MessageSquarePlus, Operation::Attach),
            cx,
        );
    }
    if item.kind == "file" || image_artifact(item) {
        menu = operations.entry(menu, item, ("另存为", IconName::Save, Operation::Save), cx);
    }
    menu.separator()
}

fn clipboard_entries(
    mut menu: PopupMenu,
    operations: &ArtifactOperations,
    item: &Artifact,
    cx: &Context<ArtifactOperations>,
) -> PopupMenu {
    if item.status == "available" && item.kind != "url" && cfg!(windows) {
        let label = if item.kind == "directory" {
            "复制文件夹"
        } else {
            "复制文件"
        };
        menu = operations.entry(menu, item, (label, IconName::Copy, Operation::CopyFile), cx);
    }
    menu = operations.entry(
        menu,
        item,
        ("复制名称", IconName::TextCursorInput, Operation::CopyName),
        cx,
    );
    let label = if item.kind == "url" {
        "复制链接"
    } else {
        "复制路径"
    };
    operations.entry(menu, item, (label, IconName::Copy, Operation::CopyPath), cx)
}

fn system_entries(
    mut menu: PopupMenu,
    operations: &ArtifactOperations,
    item: &Artifact,
    cx: &Context<ArtifactOperations>,
) -> PopupMenu {
    if item.status != "available" {
        return menu;
    }
    menu = menu.separator();
    let label = if item.kind == "url" {
        "打开链接"
    } else {
        "使用默认应用打开"
    };
    menu = operations.entry(menu, item, (label, IconName::ExternalLink, Operation::Open), cx);
    if item.kind == "url" {
        return menu;
    }
    if item.kind == "file" && cfg!(windows) {
        menu = operations.entry(
            menu,
            item,
            ("选择其他应用打开", IconName::AppWindow, Operation::OpenWith),
            cx,
        );
    }
    operations.entry(
        menu,
        item,
        ("在文件管理器中显示", IconName::FolderSearch, Operation::Reveal),
        cx,
    )
}
