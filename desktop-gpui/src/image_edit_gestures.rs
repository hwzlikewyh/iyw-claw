use super::*;

impl ImageViewer {
    fn image_point(
        &self,
        position: Point<Pixels>,
        scale: f32,
        origin: Point<Pixels>,
    ) -> Point<f32> {
        let p = (position - self.edit_bounds.get().origin - origin).map(|v| f32::from(v) / scale);
        point(
            p.x.clamp(0., self.editor.size.width),
            p.y.clamp(0., self.editor.size.height),
        )
    }
    pub(crate) fn edit_down(
        &mut self,
        (position, scale, origin): (Point<Pixels>, f32, Point<Pixels>),
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.saving || self.rotating.is_some() {
            return;
        }
        let region = Bounds::new(
            self.edit_bounds.get().origin + origin,
            self.editor.size.map(|v| px(v * scale)),
        );
        if !region.contains(&position) {
            return;
        }
        self.finish_text(w, cx);
        let at = self.image_point(position, scale, origin);
        if self.editor.tool == Tool::Text {
            self.start_text(at, w, cx);
            return;
        }
        if matches!(self.editor.tool, Tool::Select | Tool::Crop) {
            self.begin_transform(at, scale);
        } else {
            self.editor.draft = Some(self.editor.shape(at));
            self.gesture = Some(Gesture::Draw(at));
        }
        cx.notify();
        cx.stop_propagation();
    }

    fn begin_transform(&mut self, at: Point<f32>, scale: f32) {
        let bounds = if self.editor.tool == Tool::Crop {
            self.editor.state.crop
        } else {
            self.editor
                .selected
                .and_then(|i| self.editor.state.shapes.get(i))
                .map(|s| s.bounds)
        };
        let handle = bounds.and_then(|b| {
            model::handles(b)
                .iter()
                .position(|p| (p.x - at.x).hypot(p.y - at.y) < 7. / scale)
        });
        if self.editor.tool == Tool::Select && handle.is_none() {
            self.editor.selected = self.editor.hit(at);
        }
        self.gesture = Some(Gesture::Move {
            at,
            before: self.editor.state.clone(),
            handle,
        });
    }

    pub(crate) fn edit_move(
        &mut self,
        (event, scale, origin): (&MouseMoveEvent, f32, Point<Pixels>),
        cx: &mut Context<Self>,
    ) {
        if event.pressed_button != Some(MouseButton::Left) {
            self.edit_up(cx);
            return;
        }
        let at = self.image_point(event.position, scale, origin);
        match &self.gesture {
            Some(Gesture::Draw(start)) => {
                if let Some(shape) = &mut self.editor.draft {
                    shape.update(*start, at);
                }
            }
            Some(Gesture::Move {
                at: start,
                before,
                handle,
            }) => {
                move_selection(&mut self.editor, (*start, at), (before, *handle));
            }
            None => return,
        }
        cx.notify();
    }

    pub(crate) fn edit_up(&mut self, cx: &mut Context<Self>) {
        match self.gesture.take() {
            Some(Gesture::Draw(_)) => {
                if let Some(shape) = self.editor.draft.take().filter(|s| s.usable()) {
                    self.editor.add(shape);
                }
            }
            Some(Gesture::Move { before, .. }) => {
                let next = std::mem::replace(&mut self.editor.state, before);
                self.editor.commit(next);
            }
            None => return,
        }
        cx.notify();
    }

    pub(crate) fn edit_shortcuts(
        &mut self,
        event: &KeyDownEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.editor.active {
            return false;
        }
        if self.saving || self.rotating.is_some() {
            cx.stop_propagation();
            return true;
        }
        if self.text_entry.is_some() {
            if event.keystroke.key == "escape" {
                self.text_entry = None;
                cx.notify();
                cx.stop_propagation();
            }
            return true;
        }
        let command = event.keystroke.modifiers.control || event.keystroke.modifiers.platform;
        match event.keystroke.key.as_str() {
            "z" if command && event.keystroke.modifiers.shift => self.editor.redo(),
            "z" if command => self.editor.undo(),
            "y" if command => self.editor.redo(),
            "delete" | "backspace" => self.editor.remove_selected(),
            "escape" if self.style_menu.is_some() => self.style_menu = None,
            _ => return false,
        }
        let _ = w;
        cx.notify();
        cx.stop_propagation();
        true
    }
}

fn transform(
    b: Bounds<f32>,
    delta: Point<f32>,
    (handle, extent, minimum): (Option<usize>, Size<f32>, f32),
) -> Bounds<f32> {
    let minimum = minimum
        .min(extent.width)
        .min(extent.height)
        .max(f32::EPSILON);
    let Some(handle) = handle else {
        return Bounds::new(
            point(
                (b.left() + delta.x).clamp(0., (extent.width - b.size.width).max(0.)),
                (b.top() + delta.y).clamp(0., (extent.height - b.size.height).max(0.)),
            ),
            b.size,
        );
    };
    let mut min = b.origin;
    let mut max = b.bottom_right();
    if [0, 6, 7].contains(&handle) {
        min.x = (min.x + delta.x).clamp(0., (max.x - minimum).max(0.));
    }
    if [0, 1, 2].contains(&handle) {
        min.y = (min.y + delta.y).clamp(0., (max.y - minimum).max(0.));
    }
    if [2, 3, 4].contains(&handle) {
        max.x = (max.x + delta.x).clamp(min.x + minimum, extent.width.max(min.x + minimum));
    }
    if [4, 5, 6].contains(&handle) {
        max.y = (max.y + delta.y).clamp(min.y + minimum, extent.height.max(min.y + minimum));
    }
    model::between(min, max)
}
fn move_selection(
    editor: &mut model::Editor,
    (start, at): (Point<f32>, Point<f32>),
    (before, handle): (&model::Snapshot, Option<usize>),
) {
    let crop = editor.tool == Tool::Crop;
    let bounds = if crop {
        before.crop
    } else {
        editor
            .selected
            .and_then(|i| before.shapes.get(i))
            .map(|s| s.bounds)
    };
    if let Some(bounds) = bounds {
        let next = transform(
            bounds,
            at - start,
            (
                handle,
                editor.size,
                if crop { 24. } else { model::MIN_DRAW_SIZE },
            ),
        );
        if crop {
            editor.state.crop = Some(next);
        } else if let Some(i) = editor.selected {
            editor.state.shapes[i] = before.shapes[i].transformed(next);
        }
    }
}
