use super::*;
impl FileDialog {
    pub(super) fn load_points(&mut self, cx: &mut Context<Self>) {
        if self.loading {
            return;
        }
        let mut input = self.input();
        input["offset"] = json!(0);
        input["limit"] = json!(100);
        let api = self.api.clone();
        self.loading = true;
        self.error.clear();
        self.read = Some(cx.spawn(async move |view, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    api.call::<Value>("knowledge_library_points", json!({"input":input}))
                })
                .await;
            let _ = view.update(cx, |s, cx| {
                s.loading = false;
                match result {
                    Ok(mut v) => {
                        s.points = match v.get_mut("list").map(Value::take) {
                            Some(Value::Array(rows)) => rows,
                            _ => Vec::new(),
                        };
                    }
                    Err(e) => {
                        eprintln!("读取知识库切片失败：{e}");
                        s.error = e;
                    }
                }
                cx.notify();
            });
        }));
        cx.notify();
    }
    pub(super) fn edit_point(&mut self, point: Value, w: &mut Window, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        self.name.update(cx, |i, cx| {
            i.set_value(pick(&point, &["chunkTitle", "chunk_title"]), w, cx)
        });
        self.content.update(cx, |i, cx| {
            i.set_value(
                pick(&point, &["content", "origin_text", "md_content"]),
                w,
                cx,
            )
        });
        self.question.update(cx, |i, cx| {
            i.set_value(
                pick(
                    &point,
                    &["question", "originalQuestion", "original_question"],
                ),
                w,
                cx,
            )
        });
        self.point = Some(point);
        self.error.clear();
        cx.notify();
    }
    pub(super) fn point_command(&self, input: &mut Value, cx: &App) -> &'static str {
        input["content"] = json!(self.content.read(cx).value().trim());
        input["chunkTitle"] = json!(self.name.read(cx).value().trim());
        input["question"] = json!(self.question.read(cx).value().trim());
        let id = self
            .point
            .as_ref()
            .map(|p| pick(p, &["pointId", "point_id"]))
            .unwrap_or_default();
        if id.is_empty() {
            input["chunkType"] = json!("text");
            "knowledge_library_point_create"
        } else {
            input["pointId"] = json!(id);
            "knowledge_library_point_update"
        }
    }
    pub(super) fn delete_point(&mut self, id: String, w: &mut Window, cx: &mut Context<Self>) {
        let mut input = self.input();
        input["pointId"] = json!(id);
        self.perform(("knowledge_library_point_delete", input), w, cx);
    }
}
pub(super) fn pick(value: &Value, keys: &[&str]) -> String {
    keys.iter()
        .filter_map(|key| value.get(key))
        .find_map(|v| {
            if v.is_null() {
                return None;
            }
            let text = v
                .as_str()
                .map(str::to_owned)
                .unwrap_or_else(|| v.to_string());
            (!text.is_empty()).then_some(text)
        })
        .unwrap_or_default()
}
