use super::*;

pub(super) fn fact(label: &str, value: &str, cx: &App) -> Div {
    let c = Colors::get(cx);
    h_flex()
        .w_full()
        .min_w_0()
        .gap_3()
        .items_start()
        .py_2()
        .text_xs()
        .border_b_1()
        .border_color(c.border)
        .child(div().text_color(c.muted_fg).child(label.to_owned()))
        .child(
            div()
                .min_w_0()
                .flex_1()
                .text_right()
                .child(if value.is_empty() { "—" } else { value }.to_owned()),
        )
}
pub(super) fn size(value: &Value) -> String {
    let Some(n) = value.as_u64() else { return "—".into() };
    const KIB: u64 = 1024;
    if n < KIB {
        format!("{n} B")
    } else if n < KIB * KIB {
        format!("{:.1} KB", n as f64 / KIB as f64)
    } else {
        format!("{:.1} MB", n as f64 / (KIB * KIB) as f64)
    }
}
impl Detail {
    pub(super) fn summary(&self, cx: &App) -> Div {
        let item = &self.item;
        let data = self.data.as_ref().unwrap_or(&Value::Null);
        let description = data["description"]
            .as_str()
            .or_else(|| data["summary"].as_str())
            .filter(|v| !v.is_empty())
            .unwrap_or(&item.summary);
        let version = data["currentVersion"]["version"]
            .as_str()
            .or_else(|| data["latest_version"].as_str())
            .unwrap_or(&item.version);
        let mut view = v_flex()
            .min_w_0()
            .gap_2()
            .child(div().text_color(Colors::get(cx).muted_fg).child(description.to_owned()))
            .child(fact("发布者", &item.publisher, cx))
            .child(fact("版本", version, cx));
        if let Some(installed) = &item.installed {
            view = view.child(fact("已安装", installed, cx));
        }
        if let Some(status) = item.status {
            view = view.child(fact("状态", status, cx));
        }
        view
    }
    pub(super) fn content(&self, data: &Value, cx: &Context<Self>) -> Div {
        let version=&data["currentVersion"];
        match self.tab {
            1=>self.versions_view(version,cx),
            2=>self.tree.view(cx),
            3=>dependencies(&version["dependencies"],cx),
            4=>self.components(version,cx),
            5=>self.targets(&data["installTargets"],cx),
            _=>self.overview(data,version,cx),
        }
    }
    fn overview(&self, data: &Value, version: &Value, cx: &App) -> Div {
        let mut view = v_flex()
            .min_w_0()
            .child(fact("分类", item::category_label(&self.item.category), cx))
            .child(fact("文件数量", &version["fileCount"].as_u64().map_or("—".into(), |v| v.to_string()), cx))
            .child(fact("安装包大小", &size(&version["packageSize"]), cx));
        let tags =
            data["tags"].as_array().into_iter().flatten().filter_map(Value::as_str).collect::<Vec<_>>();
        if !tags.is_empty() {
            view = view.child(fact("标签", &tags.join(" · "), cx));
        }
        if let Some(min) = version["plugin"]["minClientVersion"].as_str() {
            view = view.child(fact("最低客户端版本", min, cx));
        }
        if let Some(text) = version["changelog"].as_str().filter(|s| !s.is_empty()) {
            view = view
                .child(div().pt_4().font_weight(FontWeight::MEDIUM).child("更新说明"))
                .child(div().text_sm().pt_2().child(text.to_owned()));
        }
        view
    }

}
fn dependencies(rows: &Value, cx: &App) -> Div {
    let Some(rows) = rows.as_array().filter(|v| !v.is_empty()) else {
        return div().child("暂无依赖");
    };
    v_flex().min_w_0().children(rows.iter().map(|row| {
        let name = row["name"]
            .as_str()
            .or_else(|| row["slug"].as_str())
            .or_else(|| row["id"].as_str())
            .unwrap_or("依赖项");
        fact(name, row["version"].as_str().unwrap_or(""), cx)
    }))
}
