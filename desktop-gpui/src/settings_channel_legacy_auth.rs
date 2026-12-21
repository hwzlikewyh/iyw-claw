use super::*;
pub(super) struct LegacyAuth {api:Service,phase:&'static str,url:Option<String>,error:Option<String>,copied:bool,poll:Option<Task<()>>,generation:u64}
impl LegacyAuth {
    pub(super) fn new(api:Service,cx:&mut Context<Self>)->Self{
        let client=api.clone();cx.spawn(async move|view,cx|{
            let result=cx.background_executor().spawn(async move{client.call::<Value>("wecom_get_auth_status",json!({}))}).await;
            let _=view.update(cx,|s,cx|{match result{Ok(value)=>s.phase=if value["authorized"]==true{"authorized"}else{"unauthorized"},Err(error)=>{s.phase="unauthorized";s.error=Some(error);}}cx.notify();});
        }).detach();Self{api,phase:"loading",url:None,error:None,copied:false,poll:None,generation:0}
    }
    fn start(&mut self,cx:&mut Context<Self>){
        self.generation+=1;self.poll=None;self.phase="authorizing";self.error=None;self.url=None;
        let(api,generation)=(self.api.clone(),self.generation);
        cx.spawn(async move|view,cx|{
            let result=cx.background_executor().spawn(async move{api.call::<Value>("wecom_start_auth",json!({}))}).await;
            let _=view.update(cx,|s,cx|{if s.generation!=generation{return;}match result{Ok(value)=>{s.url=value["auth_url"].as_str().map(str::to_owned);s.watch(cx);},Err(error)=>{s.phase="unauthorized";s.error=Some(error);}}cx.notify();});
        }).detach();cx.notify();
    }
    fn watch(&mut self,cx:&mut Context<Self>){
        let(api,generation)=(self.api.clone(),self.generation);
        self.poll=Some(cx.spawn(async move|view,cx|{let mut grace=false;loop{
            cx.background_executor().timer(Duration::from_secs(3)).await;let client=api.clone();
            let result=cx.background_executor().spawn(async move{client.call::<Value>("wecom_get_auth_status",json!({}))}).await;
            let again=view.update(cx,|s,cx|{if s.generation!=generation{return false;}if let Ok(value)=result{
                if value["authorized"]==true{s.phase="authorized";s.url=None;cx.notify();return false;}
                if value["auth_process_running"]!=true{
                    if value["auth_process_error"].is_null() && !grace{grace=true;return true;}
                    s.phase="unauthorized";s.url=None;s.error=Some(value["auth_process_error"].as_str().map(str::to_owned).unwrap_or_else(||label(&["wecomAuthProcessGone"])));cx.notify();return false;
                }
            }true}).unwrap_or(false);if !again{break;}
        }}));
    }
}
impl Render for LegacyAuth {
    fn render(&mut self,_:&mut Window,cx:&mut Context<Self>)->impl IntoElement {
        let c=Colors::get(cx);let actions=if self.phase=="authorized"{
            h_flex().gap_1().text_xs().text_color(rgb(0x10b981)).child(Icon::from(IconName::Check).size(px(14.))).child(label(&["wecomAuthorized"]))
        }else{h_flex().child(Button::new("start-legacy-wecom-auth").outline().h_8().px_3().rounded(px(26.)).text_sm().icon(crate::sidebar_controls::icon(include_bytes!("../assets/account/QrCode.svg"),14.))
            .label(label(&["wecomStartAuth"])).disabled(self.phase=="authorizing" && self.url.is_none()).on_click(cx.listener(|s,_,_,cx|s.start(cx))))};
        let mut body=v_flex().gap_2().px_3().py_2p5().rounded_md().border_1().border_color(c.border)
            .child(h_flex().justify_between().gap_2().child(div().text_xs().font_weight(FontWeight::MEDIUM).child(label(&["wecomAuthTitle"]))).child(actions))
            .child(form::status(&label(&["wecomAuthDescription"]),false,cx).text_xs());
        if let Some(url)=self.url.clone().filter(|_|self.phase=="authorizing"){
            let copy=url.clone();body=body.child(v_flex().gap_1p5().child(form::status(&label(&["wecomAuthLinkHint"]),false,cx).text_xs())
                .child(h_flex().gap_1p5().child(Button::new("open-legacy-wecom-auth").outline().h_8().px_2().rounded(px(8.)).flex_1().text_xs().icon(IconName::ExternalLink)
                    .label(label(&["wecomOpenAuthPage"])).on_click(move|_,_,cx|cx.open_url(&url)))
                    .child(Button::new("copy-legacy-wecom-auth").ghost().size_7().rounded(px(26.)).icon(if self.copied{IconName::Check}else{IconName::Copy})
                        .accessibility_label("复制授权链接").tooltip(if self.copied {"已复制"} else {"复制授权链接"})
                        .on_click(cx.listener(move|s,_,_,cx|{cx.write_to_clipboard(ClipboardItem::new_string(copy.clone()));s.copied=true;
                            cx.spawn(async move|view,cx|{cx.background_executor().timer(Duration::from_secs(2)).await;let _=view.update(cx,|s,cx|{s.copied=false;cx.notify();});}).detach();cx.notify();}))))
                .child(form::status(&label(&["wecomWaitingScan"]),false,cx).text_xs()));
        }
        body.children(self.error.as_ref().map(|error|form::status(error,true,cx).text_xs()))
    }
}
