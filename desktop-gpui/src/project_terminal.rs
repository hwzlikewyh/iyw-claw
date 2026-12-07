use super::*;

impl Workspace {
    pub(crate) fn open_artifact_in_workspace(&mut self, path: String, w: &mut Window, cx: &mut Context<Self>) {
        self.auxiliary_open = true;
        self.sync_aux_scope(w, cx);
        if let Some(panel) = &self.auxiliary {
            panel.update(cx, |p, cx| {
                p.pending_file = Some(path);
                p.set_open(true, cx);
                p.flush_file(cx);
            });
        }
        cx.notify();
    }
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
    pub(super) fn flush_file(&mut self, cx: &App) {
        let (Some(path), Some(web)) = (&self.pending_file, &self.web) else { return; };
        let detail = serde_json::json!({"view":self.key,"path":path});
        match web.read(cx).raw().evaluate_script(&format!(
            "window.__IYW_OPEN_FILE__={detail};window.dispatchEvent(new Event('gpui-open-file'))")) {
            Ok(()) => self.pending_file = None,
            Err(error) => eprintln!("打开成果工作区失败：{error}"),
        }
    }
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
