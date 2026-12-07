use super::*;
use gpui_kit::prelude::FluentBuilder;
impl LiveReply {
    pub(crate) fn channel_message(&self,host:&PictureHost,w:&mut Window,cx:&mut App)->Div {
        let c=crate::appearance::Colors::get(cx);
        let id=SharedString::from(format!("channel-live-process:{}",self.message.as_deref().unwrap_or_default()));
        let state=w.use_keyed_state(id,cx,|_,_|false);let open=*state.read(cx);
        let mut content=v_flex().w_full().min_w_0().gap_2();let mut process=v_flex();let mut has_process=false;
        for(_,part)in &self.parts{match part{
            Part::Text(text)=>content=content.child(text.clone()),
            Part::Picture(key,image)=>content=content.child(picture_tile(key.clone(),(image,host,"assistant"),w,cx)),
            Part::Process(view)=>{has_process=true;process=process.child(view.clone());}
        }}
        if has_process{content=content.child(gpui_kit::base::Button::new("channel-live-disclosure").accessibility_label("处理过程").flex().justify_start().text_xs().text_color(c.muted_fg)
            .child(gpui_kit::component::Icon::new(if open{gpui_kit::component::IconName::ChevronDown}else{gpui_kit::component::IconName::ChevronRight}).size_3()).child("处理过程")
            .on_click(move|_,_,cx|state.update(cx,|value,cx|{*value=!*value;cx.notify();})))
            .when(open,|v|v.child(process.mt_2()));}
        content
    }
}
