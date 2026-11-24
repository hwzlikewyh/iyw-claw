use crate::{
    live_markdown::LiveMarkdown,
    message_image::{picture_tile, Picture, PictureHost},
};
use gpui_kit::{component::v_flex, *};
use serde_json::Value;
use std::{collections::HashMap, sync::Arc};

enum Part {
    Text(LiveMarkdown),
    Picture(SharedString, Arc<Picture>),
}

#[derive(Default)]
pub struct LiveReply {
    parts: Vec<(String, Part)>,
}

impl LiveReply {
    pub fn clear(&mut self) {
        self.parts.clear();
    }
    pub fn is_empty(&self) -> bool {
        self.parts
            .iter()
            .all(|(_, p)| matches!(p, Part::Text(t) if t.is_empty()))
    }

    pub fn replace(&mut self, snapshot: &Value, reveal: bool, cx: &mut App) {
        let mut old: HashMap<_, _> = self.parts.drain(..).collect();
        let calls: HashMap<_, _> = snapshot["active_tool_calls"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|call| Some((call["id"].as_str()?, call)))
            .collect();
        for (index, block) in snapshot["live_message"]["content"]
            .as_array()
            .into_iter()
            .flatten()
            .enumerate()
        {
            if block["kind"] == "text" {
                self.text(
                    (
                        format!("text:{index}"),
                        block["text"].as_str().unwrap_or(""),
                    ),
                    &mut old,
                    (reveal, cx),
                );
            } else if let Some(tool) = block["tool_call_id"].as_str().and_then(|id| calls.get(id)) {
                let pictures = Picture::live(tool);
                for (slot, image) in pictures.into_iter().enumerate() {
                    let key = format!("image:{index}:{slot}");
                    let reused = old.remove(&key).and_then(|part| match part {
                        Part::Picture(id, previous) if previous == image => {
                            Some(Part::Picture(id, previous))
                        }
                        _ => None,
                    });
                    self.parts.push((
                        key,
                        reused.unwrap_or_else(|| {
                            Part::Picture(uuid::Uuid::new_v4().to_string().into(), image)
                        }),
                    ));
                }
            }
        }
    }

    fn text(
        &mut self,
        (key, source): (String, &str),
        old: &mut HashMap<String, Part>,
        (reveal, cx): (bool, &mut App),
    ) {
        if source.is_empty() {
            return;
        }
        let mut body = match old.remove(&key) {
            Some(Part::Text(body)) => body,
            _ => LiveMarkdown::default(),
        };
        body.replace(source.to_owned(), reveal, cx);
        self.parts.push((key, Part::Text(body)));
    }

    pub fn render(&self, input: (bool, &PictureHost), w: &mut Window, cx: &mut App) -> Div {
        let (animate, host) = input;
        let host = PictureHost {
            gallery: self
                .parts
                .iter()
                .filter_map(|(_, part)| match part {
                    Part::Picture(_, p) => Some(p.clone()),
                    _ => None,
                })
                .collect(),
            ..host.clone()
        };
        let mut content = v_flex()
            .min_w_0()
            .gap_3()
            .text_size(px(14.))
            .line_height(relative(1.55));
        for (_, part) in &self.parts {
            content = match part {
                Part::Text(text) => content.child(text.render(animate, w, cx)),
                Part::Picture(key, image) => content.child(picture_tile(
                    key.clone(),
                    (image, &host, "assistant"),
                    w,
                    cx,
                )),
            };
        }
        content
    }
}
