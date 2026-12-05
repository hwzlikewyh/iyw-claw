use super::*;

impl Workspace {
    pub(crate) fn open_project_terminal(
        &mut self,
        project: crate::service::Project,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.auxiliary_open = true;
        self.sync_aux_scope(w, cx);
        if let Some(panel) = &self.auxiliary {
            panel.update(cx, |p, cx| {
                p.pending_terminal =
                    Some(serde_json::json!({"path":project.path,"title":project.name}));
                p.set_open(true, cx);
                p.flush_terminal(cx);
            });
        }
        cx.notify();
    }
}

impl ToolSurface {
    pub(super) fn flush_terminal(&mut self, cx: &App) {
        if !self.plugin_listener_ready {
            return;
        }
        let (Some(data), Some(web)) = (&self.pending_terminal, &self.web) else {
            return;
        };
        let detail = serde_json::json!({"view":self.key,"terminal":data});
        match web.read(cx).raw().evaluate_script(&format!(
            "window.__IYW_PROJECT_TERMINAL__={detail};window.dispatchEvent(new Event('gpui-project-terminal'))"))
        {
            Ok(())=>{self.pending_terminal=None;}
            Err(e)=>eprintln!("打开项目终端失败：{e}"),
        }
    }
}
