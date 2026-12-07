use super::*;
impl Backup {
    pub(super) fn export(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let pass = self.pass.read(cx).value().to_string();
        if !pass.is_empty() && pass != self.confirm.read(cx).value().as_str() {
            self.error = Some("两次输入的备份口令不一致".into());
            cx.notify();
            return;
        }
        let path = cx.prompt_for_new_path(
            std::path::Path::new("."),
            Some(if pass.is_empty() {
                "原助理备份.iyw-claw.zip"
            } else {
                "原助理备份.iyw-clawbak"
            }),
        );
        let (api, external) = (self.api.clone(), self.external);
        let feed = self.feed.clone();
        self.busy = true;
        self.error = None;
        cx.spawn(async move|view,cx|{
            let result=match path.await{
                Ok(Ok(Some(path)))=>{
                    event_feed::Feed::connect(&feed,&api,("backup://progress",None),cx).await;
                    cx.background_executor().spawn(async move{
                    let ticket=api.call::<Value>("backup_create_ticket",json!({"includeExternalTranscripts":external,"passphrase":if pass.is_empty(){None}else{Some(pass)}}))?;
                    let url=ticket["url"].as_str().ok_or("备份没有返回下载地址")?;api.download_backup(url,&path)
                }).await},
                Ok(Ok(None))=>Ok(()),other=>Err(format!("无法选择保存位置：{other:?}")),
            };
            let _=feed.update(cx,|s,cx|s.stop(cx));
            let _=view.update(cx,|s,cx|{s.busy=false;match result{Ok(())=>s.message="导出操作结束".into(),Err(error)=>s.error=Some(error)}cx.notify();});
        }).detach();
        cx.notify();
    }
    pub(super) fn pick(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let choice = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("选择备份文件".into()),
        });
        let api = self.api.clone();
        self.busy = true;
        self.error = None;
        cx.spawn_in(w, async move |view, cx| {
            let path = match choice.await {
                Ok(Ok(Some(mut paths))) => paths.pop(),
                _ => None,
            };
            let result = if let Some(path) = path {
                let name = path
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .to_string();
                let (send, recv) = async_channel::unbounded();
                let upload = cx.background_executor().spawn(async move {
                    api.upload_backup(&path, move |sent, total| {
                        let _ = send.try_send((sent, total));
                    })
                });
                while let Ok(progress) = recv.recv().await {
                    let _ = view.update(cx, |s, cx| {
                        s.upload_progress = Some(progress);
                        cx.notify();
                    });
                }
                upload.await.map(|id| Some((id, name)))
            } else {
                Ok(None)
            };
            let _ = view.update_in(cx, |s, w, cx| {
                s.upload_progress = None;
                s.busy = false;
                match result {
                    Ok(Some((id, name))) => {
                        s.upload = Some(id);
                        s.filename = name;
                        s.preview = Value::Null;
                        s.conflicts.clear();
                        s.restore_pass.update(cx, |i, cx| i.set_value("", w, cx));
                        s.inspect(cx);
                    }
                    Ok(None) => {}
                    Err(error) => s.error = Some(error),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
    pub(super) fn inspect(&mut self, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let Some(upload) = self.upload.clone() else {
            return;
        };
        self.busy = true;
        self.error = None;
        let pass = self.restore_pass.read(cx).value().to_string();
        let api = self.api.clone();
        let feed = self.feed.clone();
        cx.spawn(async move|view,cx|{
            event_feed::Feed::connect(&feed,&api,("backup://progress",None),cx).await;
            let result=cx.background_executor().spawn(async move{
                let args=json!({"uploadId":upload,"passphrase":if pass.is_empty(){None}else{Some(pass)}});
                let preview=api.call::<Value>("backup_inspect",args.clone())?;
                let conflicts=if preview["compatible"]==true&&preview["manifest"]["includesExternalTranscripts"]==true{api.call::<Vec<Value>>("backup_scan_external_conflicts",args)?}else{vec![]};
                Ok::<_,String>((preview,conflicts))
            }).await;
            let _=feed.update(cx,|s,cx|s.stop(cx));
            let _=view.update(cx,|s,cx|{s.busy=false;match result{Ok((preview,conflicts))=>{s.preview=preview;s.conflicts=conflicts;},Err(error)=>s.error=Some(error)}cx.notify();});
        }).detach();
        cx.notify();
    }
    pub(super) fn restore(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.busy || self.preview["compatible"] != true {
            return;
        }
        let Some(upload) = self.upload.clone() else {
            return;
        };
        let pass = self.restore_pass.read(cx).value().to_string();
        let mode = if self.preview["manifest"]["includesExternalTranscripts"] != true {
            Value::Null
        } else if self.mode == "original_locations" {
            json!({"mode":self.mode,"on_conflict":if self.overwrite{"overwrite"}else{"skip_existing"}})
        } else {
            json!({"mode":self.mode})
        };
        let confirm = w.prompt(
            PromptLevel::Warning,
            "恢复备份",
            Some("恢复后当前数据将由备份替换，并重启服务。请确认重要内容已经备份。"),
            &["取消", "恢复"],
            cx,
        );
        let api = self.api.clone();
        let workspace = self.workspace.clone();
        let feed = self.feed.clone();
        cx.spawn(async move|view,cx|{
            if confirm.await.ok()!=Some(1){return;}
            if !view.update(cx,|s,cx|{if s.busy{return false;}s.busy=true;s.error=None;s.message.clear();cx.notify();true}).unwrap_or(false){return;}
            event_feed::Feed::connect(&feed,&api,("backup://progress",None),cx).await;
            let restarter=api.clone();
            let result=cx.background_executor().spawn(async move{
                restarter.call::<Value>("backup_restore_stage",json!({"uploadId":upload,"passphrase":if pass.is_empty(){None}else{Some(pass)},"externalMode":mode}))?;
                restarter.call::<Value>("restart_app",json!({})).map_err(|why|format!("{} {why}",label(&["BackupSettings","restore","restartFailed"])))?;
                Ok::<_,String>(())
            }).await;
            let _=feed.update(cx,|s,cx|{s.stop(cx);s.value=Value::Null;});
            let result=match result {
                Ok(())=>{
                    let _=view.update(cx,|s,cx|{s.message=label(&["BackupSettings","restore","restarting"]);cx.notify();});
                    wait_healthy(api,cx).await
                }
                Err(error)=>Err(error)
            };
            if result.is_ok() {
                let _=workspace.update(cx,|w,cx|{w.reload(cx);if w.selected.is_some(){w.load_history(false,cx);} });
            }
            let _=view.update(cx,|s,cx|{s.busy=false;s.message.clear();match result{
                Ok(())=>{s.message="后台服务已恢复".into();s.upload=None;s.preview=Value::Null;s.conflicts.clear();s.filename.clear();}
                Err(error)=>s.error=Some(error)}cx.notify();});
        }).detach();
    }
}

async fn wait_healthy(api: Service, cx: &mut AsyncApp) -> Result<(), String> {
    let interval = Duration::from_millis(1500);
    cx.background_executor().timer(interval).await;
    let deadline = std::time::Instant::now() + Duration::from_secs(120);
    while std::time::Instant::now() < deadline {
        if api
            .read_async::<Value>(cx.background_executor(), "health", json!({}))
            .await
            .is_ok()
        {
            return Ok(());
        }
        cx.background_executor().timer(interval).await;
    }
    Err(label(&["BackupSettings", "restore", "restartTimeout"]))
}
