use super::*;
#[path = "settings_backup_actions.rs"]
mod actions;
#[path = "settings_backup_restore_view.rs"]
mod restore_view;
#[path = "settings_backup_view.rs"]
mod view;
pub(super) struct Backup {
    api: Service,
    pass: Entity<InputState>,
    confirm: Entity<InputState>,
    restore_pass: Entity<InputState>,
    external: bool,
    restore_tab: bool,
    mode: &'static str,
    overwrite: bool,
    upload: Option<String>,
    upload_progress: Option<(u64,u64)>,
    workspace: WeakEntity<Workspace>,
    filename: String,
    preview: Value,
    conflicts: Vec<Value>,
    busy: bool,
    message: String,
    error: Option<String>,
    feed: Entity<event_feed::Feed>,
}
impl Backup {
    pub(super) fn new((api,workspace): (Service,WeakEntity<Workspace>), w: &mut Window, cx: &mut Context<Self>) -> Self {
        let pass = cx.new(|cx| {
            InputState::new(w, cx).masked(true).placeholder(label(&[
                "BackupSettings",
                "export",
                "passphrasePlaceholder",
            ]))
        });
        let confirm = cx.new(|cx| {
            InputState::new(w, cx).masked(true).placeholder(label(&[
                "BackupSettings",
                "export",
                "passphraseConfirm",
            ]))
        });
        for field in [&pass, &confirm] {
            cx.subscribe(field, |_, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            })
            .detach();
        }
        let feed = cx.new(|_| event_feed::Feed::default());
        cx.on_release(|s: &mut Self, cx| s.feed.update(cx, |feed, _| feed.release()))
            .detach();
        cx.observe(&feed, |_, _, cx| cx.notify()).detach();
        Self {
            api,
            pass,
            confirm,
            restore_pass: cx.new(|cx| {
                InputState::new(w, cx)
                    .masked(true)
                    .placeholder("如备份已加密，请输入口令")
            }),
            external: true,
            restore_tab: false,
            mode: "original_locations",
            overwrite: false,
            upload: None,
            upload_progress: None,
            workspace,
            filename: String::new(),
            preview: Value::Null,
            conflicts: vec![],
            busy: false,
            message: String::new(),
            error: None,
            feed,
        }
    }
}
