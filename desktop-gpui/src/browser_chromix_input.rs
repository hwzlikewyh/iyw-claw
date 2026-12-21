use super::*;

const LINE_HEIGHT: f32 = 16.;
const MAX_INPUT: usize = 4096;

impl Surface {
    pub(super) fn text_input(w: &mut Window, cx: &mut Context<Self>) -> Entity<InputState> {
        let field = cx.new(|cx| InputState::new(w, cx));
        cx.subscribe_in(
            &field,
            w,
            |s: &mut Self, field, event: &InputEvent, w, cx| {
                if !matches!(event, InputEvent::Change) {
                    return;
                }
                let text = field.read(cx).value().to_string();
                if text.is_empty() || field.update(cx, |f, cx| f.marked_text_range(w, cx).is_some())
                {
                    return;
                }
                field.update(cx, |f, cx| f.set_value("", w, cx));
                let mut rest = text.as_str();
                while !rest.is_empty() {
                    let end = rest.floor_char_boundary(MAX_INPUT);
                    s.emit(json!({"kind":"keyboard","eventType":"char","text":&rest[..end]}));
                    rest = &rest[end..];
                }
            },
        )
        .detach();
        field
    }

    fn point(&self, position: Point<Pixels>) -> (f32, f32) {
        let rect = self.rect.get();
        let x = f32::from(position.x - rect.origin.x) / f32::from(rect.size.width).max(1.);
        let y = f32::from(position.y - rect.origin.y) / f32::from(rect.size.height).max(1.);
        (
            x.clamp(0., 1.) * self.viewport.0 as f32,
            y.clamp(0., 1.) * self.viewport.1 as f32,
        )
    }

    fn mouse(&self, kind: &str, position: Point<Pixels>, mods: Modifiers) -> Value {
        let (x, y) = self.point(position);
        json!({"kind":"mouse","eventType":kind,"x":x,"y":y,"button":"none","modifiers":bits(mods)})
    }

    fn emit(&mut self, value: Value) {
        self.moves.push(value);
        self.flush();
    }

    fn flush(&mut self) {
        let events = std::mem::take(&mut self.moves);
        let Some(id) = &self.subscription else { return };
        if !events.is_empty() {
            let _ = self
                .commands
                .try_send(json!({"action":"input","tab":self.page.id,"id":id,"events":events}));
        }
    }

    pub(super) fn press(&mut self, e: &MouseDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        if self.frame.is_none() || !self.rect.get().contains(&e.position) {
            return;
        }
        if !self.field.read(cx).focus_handle(cx).is_focused(w) {
            self.request_focus();
        }
        self.field.update(cx, |field, cx| field.focus(w, cx));
        self.pressed = Some(e.button);
        let mut event = self.mouse("mousePressed", e.position, e.modifiers);
        event["button"] = json!(button(e.button));
        event["clickCount"] = json!(e.click_count.clamp(1, 3));
        self.emit(event);
        cx.stop_propagation();
    }

    pub(super) fn release(&mut self, e: &MouseUpEvent, _: &mut Window, cx: &mut Context<Self>) {
        if self.pressed != Some(e.button) {
            return;
        }
        self.pressed = None;
        let mut event = self.mouse("mouseReleased", e.position, e.modifiers);
        event["button"] = json!(button(e.button));
        event["clickCount"] = json!(e.click_count.clamp(1, 3));
        self.emit(event);
        cx.stop_propagation();
    }

    fn schedule(&mut self, w: &mut Window, cx: &Context<Self>) {
        if self.flushing {
            return;
        }
        self.flushing = true;
        let owner = cx.weak_entity();
        w.on_next_frame(move |_, cx| {
            let _ = owner.update(cx, |s, _| {
                s.flushing = false;
                s.flush();
            });
        });
    }

    pub(super) fn motion(&mut self, e: &MouseMoveEvent, w: &mut Window, cx: &mut Context<Self>) {
        if self.frame.is_none() || !self.rect.get().contains(&e.position) {
            return;
        }
        let event = self.mouse("mouseMoved", e.position, e.modifiers);
        if let Some(last) = self
            .moves
            .iter_mut()
            .find(|m| m["eventType"] == "mouseMoved")
        {
            *last = event;
        } else {
            self.moves.push(event);
        }
        self.schedule(w, cx);
    }

    pub(super) fn wheel(&mut self, e: &ScrollEvent, w: &mut Window, cx: &mut Context<Self>) {
        if self.frame.is_none() || !self.rect.get().contains(&e.position) {
            return;
        }
        let delta = e.delta.pixel_delta(px(LINE_HEIGHT));
        let mut event = self.mouse("mouseWheel", e.position, e.modifiers);
        let old = self
            .moves
            .iter()
            .position(|m| m["eventType"] == "mouseWheel")
            .map(|i| self.moves.remove(i))
            .unwrap_or_default();
        event["deltaX"] =
            json!(old["deltaX"].as_f64().unwrap_or_default() - f32::from(delta.x) as f64);
        event["deltaY"] =
            json!(old["deltaY"].as_f64().unwrap_or_default() - f32::from(delta.y) as f64);
        self.moves.push(event);
        self.schedule(w, cx);
        cx.stop_propagation();
    }

    pub(super) fn down(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        if self
            .field
            .update(cx, |f, cx| f.marked_text_range(w, cx).is_some())
        {
            return;
        }
        let key = &e.keystroke;
        let mods = key.modifiers;
        if mods.control && key.key == "v" {
            return;
        }
        let text = key
            .key_char
            .as_deref()
            .or_else(|| (key.key == "space").then_some(" "));
        let printable = text.filter(|text| {
            !text.is_empty()
                && !text.chars().any(char::is_control)
                && (e.prefer_character_input || !(mods.control || mods.alt || mods.platform))
        });
        // 普通按键只走一次按下和字符事件。组合输入和粘贴由原生输入框提交。
        if let Some(text) = printable {
            self.moves.push(keyboard(key, "keyDown"));
            self.emit(json!({"kind":"keyboard","eventType":"char","text":text}));
        } else {
            self.emit(keyboard(key, "rawKeyDown"));
        }
        w.prevent_default();
        cx.stop_propagation();
    }

    pub(super) fn up(&mut self, e: &KeyUpEvent, w: &mut Window, cx: &mut Context<Self>) {
        if self
            .field
            .update(cx, |f, cx| f.marked_text_range(w, cx).is_some())
        {
            return;
        }
        self.emit(keyboard(&e.keystroke, "keyUp"));
        cx.stop_propagation();
    }
}

fn bits(mods: Modifiers) -> u8 {
    u8::from(mods.alt)
        | (u8::from(mods.control) << 1)
        | (u8::from(mods.platform) << 2)
        | (u8::from(mods.shift) << 3)
}

fn button(b: MouseButton) -> &'static str {
    match b {
        MouseButton::Left => "left",
        MouseButton::Right => "right",
        MouseButton::Middle => "middle",
        _ => "none",
    }
}

fn keyboard(key: &Keystroke, kind: &str) -> Value {
    let (name, vk) = match key.key.as_str() {
        "backspace" => ("Backspace", 8),
        "tab" => ("Tab", 9),
        "enter" => ("Enter", 13),
        "escape" => ("Escape", 27),
        "space" => (" ", 32),
        "pageup" => ("PageUp", 33),
        "pagedown" => ("PageDown", 34),
        "end" => ("End", 35),
        "home" => ("Home", 36),
        "left" => ("ArrowLeft", 37),
        "up" => ("ArrowUp", 38),
        "right" => ("ArrowRight", 39),
        "down" => ("ArrowDown", 40),
        "delete" => ("Delete", 46),
        k if k.len() == 1 => (
            key.key_char.as_deref().unwrap_or(k),
            k.as_bytes()[0].to_ascii_uppercase(),
        ),
        k => (k, 0),
    };
    let code = match vk {
        b'A'..=b'Z' => format!("Key{}", vk as char),
        b'0'..=b'9' => format!("Digit{}", vk as char),
        32 => "Space".into(),
        _ => name.to_owned(),
    };
    json!({"kind":"keyboard","eventType":kind,"key":name,"code":code,
        "windowsVirtualKeyCode":vk,"modifiers":bits(key.modifiers)})
}
