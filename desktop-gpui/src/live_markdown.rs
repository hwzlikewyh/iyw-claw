use gpui_kit::base::motion::Easing;
use gpui_kit::component::{
    text::{TextView, TextViewState},
    v_flex,
};
use gpui_kit::*;
use markdown::{mdast::Node, to_mdast, ParseOptions};
use std::{
    ops::Range,
    time::{Duration, Instant},
};

const REVEAL: Duration = Duration::from_millis(120);
const APPEND_FADE: Duration = Duration::from_millis(100);
const APPEND_SPAN: Duration = Duration::from_millis(80);
const GLYPH_STEP: Duration = Duration::from_millis(8);
const MAX_LIVE_BLOCKS: usize = 256;
const MAX_PARSE_TAIL_BYTES: usize = 64 * 1024;

struct Block {
    range: Range<usize>,
    text: Entity<TextViewState>,
    entered: Option<Instant>,
    extended: Option<Instant>,
    stagger: Duration,
}

#[derive(Default)]
pub struct LiveMarkdown {
    source: String,
    blocks: Vec<Block>,
    joined: bool,
}

impl LiveMarkdown {
    pub(crate) fn source(&self) -> &str { &self.source }

    pub fn clear(&mut self) {
        *self = Self::default();
    }

    pub fn replace(&mut self, next: String, reveal: bool, cx: &mut App) {
        if self.source == next {
            return;
        }
        if next.is_empty() {
            self.clear();
            return;
        }
        let previous = std::mem::take(&mut self.source);
        let appended = next.starts_with(&previous);
        self.reconcile(&previous, &next, appended.then_some(reveal), cx);
        self.source = next;
    }

    pub fn append(&mut self, extra: &str, reveal: bool, cx: &mut App) {
        if extra.is_empty() {
            return;
        }
        if self.append_inside_block(extra, reveal, cx) {
            return;
        }
        let mut source = std::mem::take(&mut self.source);
        let previous_len = source.len();
        source.push_str(extra);
        self.reconcile(&source[..previous_len], &source, Some(reveal), cx);
        self.source = source;
    }

    // 普通字符不会改变块边界，交给 TextView 的增量解析器更新块内样式。
    fn append_inside_block(&mut self, extra: &str, reveal: bool, cx: &mut App) -> bool {
        if !extra.chars().all(char::is_alphanumeric) {
            return false;
        }
        let Some(block) = self
            .blocks
            .last_mut()
            .filter(|b| b.range.end == self.source.len())
        else {
            return false;
        };
        if !self
            .source
            .chars()
            .last()
            .is_some_and(char::is_alphanumeric)
        {
            return false;
        }
        block.stagger = append_stagger(extra);
        block.text.update(cx, |state, cx| {
            state.set_motion(stream_motion(reveal, block.stagger));
            state.push_str(extra, cx);
        });
        self.source.push_str(extra);
        block.range.end = self.source.len();
        block.extended = reveal.then(std::time::Instant::now);
        true
    }

    fn reconcile(&mut self, previous: &str, next: &str, append_motion: Option<bool>, cx: &mut App) {
        let appended = append_motion.is_some();
        let reveal = append_motion == Some(true);
        let keep = if appended && !self.joined {
            self.blocks.len().saturating_sub(1)
        } else {
            0
        };
        let start = if keep == 0 {
            0
        } else {
            self.blocks[keep].range.start
        };
        let ranges = if self.joined && appended {
            None
        } else {
            block_ranges(next, start, keep)
        };
        let (keep, ranges, joined) = match ranges {
            Some(ranges) => (keep, ranges, false),
            None => (0, vec![(0..next.len(), false)], true),
        };
        let now = Instant::now();
        for (index, (range, paragraph)) in ranges.iter().enumerate() {
            let slot = keep + index;
            let content = &next[range.clone()];
            if let Some(block) = self
                .blocks
                .get_mut(slot)
                .filter(|b| b.range.start == range.start && self.joined == joined)
            {
                let old = &previous[block.range.clone()];
                block.stagger = append_stagger(content.strip_prefix(old).unwrap_or(content));
                block.text.update(cx, |state, _| {
                    state.set_motion(stream_motion(reveal, block.stagger))
                });
                update_text(&block.text, old, content, cx);
                block.range = range.clone();
                block.extended = (reveal && appended).then_some(now);
                if !paragraph || !appended {
                    block.entered = None;
                }
            } else {
                self.blocks.truncate(slot);
                let stagger = append_stagger(content);
                let text = cx.new(|cx| {
                    let mut state =
                        TextViewState::markdown("", cx).motion(stream_motion(reveal, stagger));
                    state.push_str(content, cx);
                    state
                });
                self.blocks.push(Block {
                    range: range.clone(),
                    text,
                    entered: (reveal && appended && *paragraph).then_some(now),
                    extended: reveal.then_some(now),
                    stagger,
                });
            }
        }
        self.blocks.truncate(keep + ranges.len());
        self.joined = joined;
    }

    pub fn render(&self, animate: bool, window: &mut Window, cx: &App) -> Div {
        self.render_chat(animate, None, window, cx)
    }
    pub(crate) fn render_chat(&self, animate: bool, owner: Option<&WeakEntity<crate::workspace::Workspace>>, window: &mut Window, cx: &App) -> Div {
        let mut document = v_flex().min_w_0().gap(rems(0.75));
        let enabled = animate && crate::control_motion::decorative_motion(window, cx);
        let now = Instant::now();
        let mut moving = false;
        for block in &self.blocks {
            let view = TextView::new(&block.text)
                .style(response_style())
                .motion(stream_motion(enabled, block.stagger))
                .selectable(true);
            let view = if let Some(owner) = owner { crate::message_links::attach(view, owner.clone()) } else { view };
            moving |= enabled && block
                    .extended
                    .is_some_and(|time| now.duration_since(time) < APPEND_FADE + APPEND_SPAN);
            let elapsed = block.entered.map(|entered| now.duration_since(entered));
            if let Some(time) = elapsed.filter(|time| enabled && *time < REVEAL) {
                let opacity = Easing::CubicBezier {
                    x1: 0.22,
                    y1: 1.,
                    x2: 0.36,
                    y2: 1.,
                }
                .sample(time.as_secs_f32() / REVEAL.as_secs_f32());
                document = document.child(
                    div()
                        .relative()
                        .top(px(1.0 - opacity))
                        .opacity(opacity)
                        .child(view),
                );
                moving = true;
            } else {
                document = document.child(div().relative().child(view));
            }
        }
        if moving {
            window.request_animation_frame();
        }
        document
    }
}

fn update_text(state: &Entity<TextViewState>, previous: &str, next: &str, cx: &mut App) {
    if previous == next {
        return;
    }
    state.update(cx, |state, cx| {
        if let Some(extra) = next.strip_prefix(previous) {
            state.push_str(extra, cx);
        } else {
            state.set_text(next, cx);
        }
    });
}

fn needs_document(node: &Node) -> bool {
    matches!(
        node,
        Node::Definition(_) | Node::FootnoteDefinition(_) | Node::Html(_)
    ) || node
        .children()
        .is_some_and(|nodes| nodes.iter().any(needs_document))
}

fn block_ranges(source: &str, start: usize, retained: usize) -> Option<Vec<(Range<usize>, bool)>> {
    let tail = source.get(start..)?;
    if tail.len() > MAX_PARSE_TAIL_BYTES {
        return None;
    }
    let Node::Root(root) = to_mdast(tail, &ParseOptions::gfm()).ok()? else {
        return None;
    };
    if retained + root.children.len() > MAX_LIVE_BLOCKS || root.children.iter().any(needs_document)
    {
        return None;
    }
    root.children
        .iter()
        .map(|node| {
            let pos = node.position()?;
            let offset = pos.start.offset;
            let line = tail
                .get(..offset)?
                .rfind('\n')
                .map_or(0, |break_at| break_at + 1);
            let begin = start + line;
            let end = start + pos.end.offset;
            source.get(begin..end)?;
            Some((begin..end, matches!(node, Node::Paragraph(_))))
        })
        .collect()
}
pub(crate) fn response_style() -> gpui_kit::component::text::TextViewStyle {
    gpui_kit::component::text::TextViewStyle::default()
        .paragraph_gap(rems(0.75))
        .heading_font_size(|level, _| px(if level <= 2 { 16. } else { 14. }))
}
fn append_stagger(text: &str) -> Duration {
    let intervals = text.chars().count().saturating_sub(1).max(1) as u32;
    GLYPH_STEP.min(APPEND_SPAN / intervals)
}

fn stream_motion(enabled: bool, stagger: Duration) -> gpui_kit::base::text::TextViewMotion {
    let duration = if enabled { APPEND_FADE } else { Duration::ZERO };
    gpui_kit::base::text::TextViewMotion::default()
        .with_stream_fade(duration)
        .with_stream_fade_stagger(if enabled { stagger } else { Duration::ZERO })
        .with_stream_fade_easing(Easing::Linear)
}
