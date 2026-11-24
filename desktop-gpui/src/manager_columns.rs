use super::*;
const PAD_X: f32 = 16.;
const HEADER: [&str; 6] = ["会话名称", "项目", "智能体", "状态", "更新", ""];

impl Manager {
    pub(super) fn update_widths(&mut self, w: &Window) {
        if self.widths_valid {
            return;
        }
        let measure = |s: &str| {
            let font = crate::dialog_controls::font();
            let run = TextRun {
                font,
                len: s.len(),
                ..Default::default()
            };
            f32::from(w.text_system().layout_line(s, px(12.), &[run], None).width)
        };
        let mut cols = HEADER.map(|s| measure(s) + PAD_X);
        cols[5] = 28. + PAD_X;
        for r in &self.rows {
            let status = labels::STATES
                .iter()
                .find(|v| v.0 == r.chat.status)
                .map_or(r.chat.status.as_str(), |v| v.1);
            let widths = [
                (measure(r.title()) + PAD_X).min(288.),
                (measure(&self.folder_name(r)) + PAD_X).min(160.),
                measure(self.agent_name(&r.chat.agent_type)) + 20. + PAD_X,
                measure(status) + 12. + PAD_X,
                measure(&crate::relative_time::relative_time(&r.chat.updated_at)) + PAD_X,
            ];
            for (col, width) in cols.iter_mut().zip(widths) {
                *col = col.max(width);
            }
        }
        self.widths = cols;
        self.widths_valid = true;
    }
    pub(super) fn folder_name(&self, r: &Row) -> String {
        if r.chat.kind == "chat" {
            return "独立对话".into();
        }
        self.folders
            .iter()
            .find(|f| f.project.id == r.chat.folder_id)
            .map(|f| f.project.name.clone())
            .unwrap_or_else(|| r.chat.folder_id.to_string())
    }
}
