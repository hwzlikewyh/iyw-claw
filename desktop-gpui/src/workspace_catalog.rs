use super::*;

impl Workspace {
    pub fn reload(&mut self, cx: &mut Context<Self>) {
        self.run(
            cx,
            |api| api.catalog(),
            |this, result, cx| match result {
                Ok(catalog) => this.catalog(catalog, cx),
                Err(message) => this.status = message,
            },
        );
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
        self.status.clear();
        if self.project.is_none() {
            if let Some(folder) = self.projects.first().cloned() {
                self.project = Some(folder);
            }
        }
        if self.project.is_some() {
            self.more(false, cx);
        }
    }

    pub fn more(&mut self, append: bool, cx: &mut Context<Self>) {
        let Some(project) = self.project.as_ref().map(|v| v.id) else {
            return;
        };
        let cursor = if append { self.cursor.clone() } else { None };
        let epoch = self.epoch;
        let status = self.home.status_filter.clone();
        let requested_status = status.clone();
        self.run(
            cx,
            move |api| api.page(project, cursor, status),
            move |this, result, _| {
                if this.epoch != epoch
                    || this.project.as_ref().map(|p| p.id) != Some(project)
                    || this.home.status_filter != requested_status
                {
                    return;
                }
                match result {
                    Ok(Page { items, next_cursor }) => {
                        if !append {
                            this.sessions.clear();
                        }
                        for item in items {
                            if !this.sessions.iter().any(|s| s.id == item.id) {
                                this.sessions.push(item);
                            }
                        }
                        this.cursor = next_cursor;
                    }
                    Err(message) => this.status = message,
                }
            },
        );
    }
}
