use super::*;

impl Picker {
    pub(super) fn load_selection(&mut self, cx: &mut Context<Self>) {
        if self.loading || self.saving {
            return;
        }
        self.loading = true;
        self.error = None;
        let api = self.api.clone();
        cx.spawn(async move |view, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { data::current(&api) })
                .await;
            let _ = view.update(cx, |p, cx| {
                p.loading = false;
                match result {
                    Ok(current) => {
                        p.selection = Some(
                            p.initial
                                .take()
                                .filter(|s| s.scope == current.scope)
                                .unwrap_or(current),
                        );
                        p.load_folders(cx);
                    }
                    Err(error) => {
                        eprintln!("知识库选择读取失败：{error}");
                        p.error = Some(error);
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    pub(super) fn load_folders(&mut self, cx: &mut Context<Self>) {
        let Some(selection) = &self.selection else {
            return;
        };
        let (category, scope, api) = (self.category, selection.scope.clone(), self.api.clone());
        self.folders[category as usize] = None;
        cx.spawn(async move |view, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    data::scoped(&api, &scope, || {
                        api.call("knowledge_folders", json!({"category":category}))
                    })
                })
                .await;
            let _ = view.update(cx, |p, cx| {
                if let Err(error) = &result {
                    eprintln!("知识库目录读取失败，分类 {category}：{error}");
                }
                p.folders[category as usize] = Some(result);
                p.refresh_rows(cx);
            });
        })
        .detach();
        cx.notify();
    }

    pub(super) fn load_files(&mut self, id: String, cx: &mut Context<Self>) {
        let Some(selection) = &self.selection else {
            return;
        };
        let key = (self.category, id);
        let files = self.files.entry(key.clone()).or_default();
        if files.busy {
            return;
        }
        files.busy = true;
        files.error = None;
        let page = files.next_page.max(1);
        let (api, scope) = (self.api.clone(), selection.scope.clone());
        cx.spawn(async move |view, cx| {
            let request = key.clone();
            let result = cx
                .background_executor()
                .spawn(async move {
                    data::scoped(&api, &scope, || {
                        api.call::<FilePage>("knowledge_files",
                    json!({"input":{"category":request.0,"folderId":request.1,"page":page}}))
                    })
                })
                .await;
            let _ = view.update(cx, |p, cx| p.finish_files(key, result, cx));
        })
        .detach();
    }

    fn finish_files(
        &mut self,
        key: (u8, String),
        result: Result<FilePage, String>,
        cx: &mut Context<Self>,
    ) {
        let Some(files) = self.files.get_mut(&key) else {
            return;
        };
        files.busy = false;
        match result {
            Ok(page) => {
                let mut seen: HashSet<_> = files.items.iter().map(|f| f.file_id.clone()).collect();
                files.items.extend(
                    page.list
                        .into_iter()
                        .filter(|f| seen.insert(f.file_id.clone())),
                );
                files.total = page.total;
                files.next_page = files.next_page.max(1) + 1;
            }
            Err(error) => {
                eprintln!("知识库文件分页读取失败，分类 {}：{error}", key.0);
                files.error = Some(error);
            }
        }
        self.refresh_rows(cx);
    }

    pub(super) fn refresh_rows(&mut self, cx: &mut Context<Self>) {
        let query = self.query.read(cx).value().trim().to_lowercase();
        let mut rows = vec![];
        if let Some(Ok(folders)) = &self.folders[self.category as usize] {
            for folder in folders.iter().filter(|f| f.matches(&query)) {
                self.collect(folder, (0, false, &query), &mut rows);
            }
        }
        let needed: Vec<_> = rows
            .iter()
            .filter_map(|r| match &r.kind {
                tree::RowKind::Load { id, .. }
                    if !self.files.contains_key(&(self.category, id.clone())) =>
                {
                    Some(id.clone())
                }
                _ => None,
            })
            .collect();
        self.rows = rows;
        for id in needed {
            self.load_files(id, cx);
        }
        cx.notify();
    }
}
