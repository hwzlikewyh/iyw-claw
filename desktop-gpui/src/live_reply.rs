use crate::{
    live_markdown::LiveMarkdown,
    message_image::{picture_tile, Picture, PictureHost},
    process_data::Step,
    process_surface::{ProcessSurface, Stage},
    workspace::Workspace,
};
use gpui_kit::{component::v_flex, *};
use serde_json::Value;
use std::{collections::HashMap, sync::Arc};

enum Part {
    Text(Entity<LiveText>),
    Process(Entity<ProcessSurface>),
    Picture(SharedString, Arc<Picture>),
}

#[derive(Default)]
struct LiveText {
    body: LiveMarkdown,
    owner: Option<WeakEntity<Workspace>>,
    animate: bool,
}
impl Render for LiveText {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.body
            .render_chat(self.animate, self.owner.as_ref(), window, cx)
    }
}

#[derive(Default)]
pub struct LiveReply {
    parts: Vec<(String, Part)>,
    gallery: Option<Arc<[Arc<Picture>]>>,
    message: Option<String>,
    archived: Option<String>,
    started_at: Option<i64>,
    entrance: crate::message_entrance::Entrance,
    pub(crate) artwork: crate::reply_artifacts::Batch,
    pub(crate) fresh_artwork: Option<usize>,
    seen_artwork: crate::reply_artifacts::Batch,
    was_live: bool,
    artwork_key: Option<u64>,
}

impl LiveReply {
    pub fn clear(&mut self) {
        self.reset_artwork();
        self.parts = Vec::new();
        self.gallery = None;
        self.message = None;
        self.archived = None;
        self.started_at = None;
    }
    pub(crate) fn acknowledge_archive(&mut self) {
        if let Some(id) = self.message.take() {
            self.archived = Some(id);
        }
        self.reset_artwork();
        self.parts = Vec::new();
        self.gallery = None;
        self.started_at = None;
    }
    pub(crate) fn is_archived(&self, snapshot: &Value) -> bool {
        self.archived
            .as_deref()
            .is_some_and(|id| snapshot["live_message"]["id"] == id)
    }
    pub fn is_empty(&self) -> bool {
        self.parts.is_empty()
    }
    pub(crate) fn message_id(&self) -> Option<&str> {
        self.message.as_deref()
    }

    pub(crate) fn append_text(&mut self, message: &str, text: &str, cx: &mut App) -> bool {
        if self.message.as_deref() != Some(message) {
            return false;
        }
        let Some((_, Part::Text(body))) = self.parts.last_mut() else {
            return false;
        };
        body.update(cx, |state, cx| {
            state.body.append(text, true, cx);
            cx.notify();
        });
        true
    }

    pub fn replace(&mut self, snapshot: &Value, reveal: bool, cx: &mut App) {
        let id = snapshot["live_message"]["id"].as_str();
        if self.message.as_deref() != id {
            self.reset_artwork();
            self.parts.clear();
            self.message = id.map(str::to_owned);
            self.started_at = None;
            if reveal && id.is_some() {
                self.entrance.begin();
            }
        }
        if let Some(start) = crate::turn_completion::millis(&snapshot["activity"]["started_at"]) {
            self.started_at = Some(start);
        }
        self.sync_artwork(snapshot, reveal);
        let mut old: HashMap<_, _> = self.parts.drain(..).collect();
        let calls: HashMap<_, _> = snapshot["active_tool_calls"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|call| Some((call["id"].as_str()?, call)))
            .collect();
        let blocks = snapshot["live_message"]["content"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_default();
        let mut run = Vec::new();
        // 正文后的思考摘要仍归入过程，不能反过来把最终正文折叠成说明。
        let last_text = blocks.iter().rposition(|b| b["kind"] == "text"
            && b["text"].as_str().is_some_and(|t| !t.trim().is_empty()));
        let last_activity = blocks.iter().enumerate().rposition(|(i,b)| {
            b["kind"] == "tool_call_ref" || (b["kind"] == "thinking" && last_text.is_some_and(|end| i < end))
        });
        for (index, block) in blocks.iter().enumerate() {
            match block["kind"].as_str() {
                Some("text") => {
                    let text = block["text"].as_str().unwrap_or("");
                    if text.trim().is_empty() {
                        continue;
                    }
                    if !run.last().is_some_and(Step::thinking) {
                        self.flush(&mut run, &mut old, Stage::Settled, cx);
                    }
                    if last_activity.is_some_and(|last| index < last) {
                        run.push(Step::new(format!("text:{index}"), "说明", text, ""));
                    } else {
                        self.flush(&mut run, &mut old, Stage::Settled, cx);
                        self.text((format!("text:{index}"), text), &mut old, (reveal, cx));
                    }
                }
                Some("thinking")
                    if reveal || !block["text"].as_str().unwrap_or("").trim().is_empty() =>
                {
                    self.flush(&mut run, &mut old, Stage::Settled, cx);
                    run.push(Step::new(
                        format!("thinking:{index}"),
                        "思考",
                        block["text"].as_str().unwrap_or(""),
                        "",
                    ));
                }
                Some("tool_call_ref") => {
                    let Some((id, tool)) = block["tool_call_id"]
                        .as_str()
                        .and_then(|id| Some((id, *calls.get(id)?)))
                    else {
                        continue;
                    };
                    let images = Picture::live(tool);
                    if images.is_empty() {
                        run.push(Step::live_call(id, tool));
                    } else {
                        self.flush(&mut run, &mut old, Stage::Settled, cx);
                        self.images(id, images, &mut old);
                    }
                }
                _ => {}
            }
        }
        self.flush(&mut run, &mut old, Stage::Streaming, cx);
        let images = self.parts.iter().filter_map(|(_, part)| match part {
            Part::Picture(_, p) => Some(p.clone()),
            _ => None,
        });
        self.gallery = images.clone().next().map(|_| images.collect());
    }

    fn flush(
        &mut self,
        run: &mut Vec<Step>,
        old: &mut HashMap<String, Part>,
        stage: Stage,
        cx: &mut App,
    ) {
        let Some(first) = run.first() else { return };
        let id = first.key.clone();
        let stage = if run
            .iter()
            .any(|r| matches!(r.status.as_str(), "in_progress" | "pending"))
        {
            Stage::Streaming
        } else {
            stage
        };
        let steps = std::mem::take(run);
        let process = match old.remove(&id) {
            Some(Part::Process(process)) => {
                process.update(cx, |s, cx| s.sync(steps, stage, cx));
                process
            }
            _ => cx.new(|_| ProcessSurface::new(steps, stage)),
        };
        self.parts.push((id, Part::Process(process)));
    }
    fn images(&mut self, id: &str, images: Vec<Arc<Picture>>, old: &mut HashMap<String, Part>) {
        for (slot, image) in images.into_iter().enumerate() {
            let key = format!("image:{id}:{slot}");
            let part = match old.remove(&key) {
                Some(Part::Picture(id, previous)) if previous == image => {
                    Part::Picture(id, previous)
                }
                _ => Part::Picture(uuid::Uuid::new_v4().to_string().into(), image),
            };
            self.parts.push((key, part));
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
        let body = match old.remove(&key) {
            Some(Part::Text(body)) => body,
            _ => cx.new(|_| LiveText::default()),
        };
        let state = body.read(cx);
        let changed = state.body.source() != source;
        if changed || state.animate != reveal {
            body.update(cx, |state, cx| {
                if changed {
                    state.body.replace(source.to_owned(), reveal, cx);
                }
                state.animate = reveal;
                cx.notify();
            });
        }
        self.parts.push((key, Part::Text(body)));
    }

    pub fn render(&self, input: (bool, &PictureHost), w: &mut Window, cx: &mut App) -> Div {
        let (animate, host) = input;
        let mut host = host.clone();
        if let Some(images) = &self.gallery {
            host.gallery = images.clone();
        }
        let mut content = v_flex()
            .min_w_0()
            .text_size(px(14.))
            .line_height(relative(1.55));
        for (_, part) in &self.parts {
            content = match part {
                Part::Process(process) => content.child(process.clone()),
                Part::Text(text) => {
                    if text.read(cx).animate != animate
                        || text.read(cx).owner.as_ref() != Some(&host.workspace)
                    {
                        text.update(cx, |s, cx| {
                            s.animate = animate;
                            s.owner = Some(host.workspace.clone());
                            cx.notify();
                        });
                    }
                    content.child(div().w_full().pb(px(10.)).child(text.clone()))
                }
                Part::Picture(key, image) => content.child(div().w_full().pb(px(10.)).child(
                    picture_tile(key.clone(), (image, &host, "assistant"), w, cx),
                )),
            };
        }
        self.entrance.row(content.children(self.artwork.buttons(&host.workspace, cx)), w, cx)
    }
}

#[path = "live_reply_channel.rs"]
mod channel;
#[path = "live_reply_handoff.rs"]
mod handoff;
