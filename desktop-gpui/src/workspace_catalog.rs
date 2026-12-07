use super::*;
use serde_json::json;

impl Workspace {
    pub fn reload(&mut self, cx: &mut Context<Self>) {
        let Some(api) = self.api.clone() else { return };
        self.refresh_sidebar(cx);
        cx.spawn(async move |owner, cx| {
            let result = api.catalog(cx.background_executor()).await;
            let _ = owner.update(cx, |this, cx| {
                match result {
                    Ok(catalog) => this.catalog(catalog, cx),
                    Err(message) => this.status = message,
                }
                cx.notify();
            });
        }).detach();
    }

    fn catalog(&mut self, catalog: Catalog, cx: &mut Context<Self>) {
        self.projects = catalog.projects;
        self.agents = catalog.agents;
        if self.agent.is_empty() {
            self.agent = self
                .agents
                .iter()
                .find(|a| a.agent_type == "codex")
                .or(self.agents.first())
                .map(|a| a.agent_type.clone())
                .unwrap_or_default();
        }
        self.load_models(false, cx);
        if self.status == "正在加载工作区…" {
            self.status.clear();
        }
        if self.project.is_none() {
            if let Some(folder) = self.projects.first().cloned() {
                self.project = Some(folder);
            }
        }
        self.rebuild_tree();
        #[cfg(windows)]
        if !self.panes.secondary {crate::tray::refresh_recent(cx);}
    }

    pub(crate) fn refresh_sidebar(&mut self, cx: &mut Context<Self>) {
        self.tree.revision += 1;
        let revision = self.tree.revision;
        self.run(
            cx,
            |api| {
                api.call::<Vec<Conversation>>(
                    "list_all_conversations",
                    json!({
                        "sortBy":"newest", "includeChildren":false
                    }),
                )
            },
            move |s, result, _| {
                if s.tree.revision != revision {
                    return;
                }
                match result {
                    Ok(rows) => {
                        s.sessions = rows;
                        s.rebuild_tree();
                    }
                    Err(error) => s.status = error,
                }
            },
        );
    }
}
