use super::*;
use gpui_kit::component::popover::Popover;
use gpui_kit::component::input::Textarea;

const HINT: &str = "输入 @成员 指定回复人，或用 @所有人 邀请全体成员。";
struct Targets<'a> {
    bots: Vec<&'a Profile>,
    current: &'a Profile,
    label: String,
    multiple: bool,
}
impl Group {
    fn targets(&self, (draft, editing): (&InputContent, Option<i32>)) -> Option<Targets<'_>> {
        let profiles = self.profiles();
        let ids = mentions::recipients(&send::plain(draft), &profiles).unwrap_or_default();
        let bots: Vec<_> = self
            .members
            .iter()
            .map(|m| &m.bot)
            .filter(|b| b.enabled && (ids.is_empty() || ids.contains(&b.id)))
            .collect();
        let selected = self.reply_mode == "selected" && ids.is_empty();
        let target = if selected { self.selected_bot_id } else { editing };
        let current = bots.iter().copied().find(|b| Some(b.id) == target).unwrap_or(*bots.first()?);
        let label = if !ids.is_empty() {
            bots.iter()
                .map(|b| format!("{} @{}", avatar::face(b.avatar), b.name))
                .collect::<Vec<_>>()
                .join("  ")
        } else if selected {
            format!("{} {}", avatar::face(current.avatar), current.name)
        } else if self.reply_mode == "all" {
            "全体成员".into()
        } else {
            "仅 @ 提及成员".into()
        };
        let multiple = if ids.is_empty() { !selected } else { bots.len() > 1 };
        Some(Targets { bots, current, label, multiple })
    }
    fn workspace_label(&self, bot: &Profile, cx: &App) -> Div {
        let space = self
            .members
            .iter()
            .find(|m| m.bot.id == bot.id && self.reply_mode == "selected")
            .and_then(|m| m.workspace.as_ref());
        let path = space.map_or(self.folder_path.as_str(), |v| v.path.as_str());
        let hint = path.to_owned();
        let name = path.rsplit(['/', '\\']).find(|s| !s.is_empty()).unwrap_or(path);
        h_flex()
            .min_w_0()
            .px_2()
            .pt_1()
            .gap(px(6.))
            .text_xs()
            .text_color(cx.theme().muted_foreground)
            .child(Icon::from(IconName::FolderGit2).size(px(14.)))
            .child(
                div().id("group-folder-name").truncate().child(name.to_owned()).tooltip(move |w, cx| {
                    gpui_kit::component::tooltip::Tooltip::new(hint.clone()).build(w, cx)
                }),
            )
            .children(space.and_then(|m| m.branch.as_ref()).map(|b| div().truncate().child(format!("· {b}"))))
            .child("· 成员工作区相互隔离")
    }
}
impl Workspace {
    pub(super) fn group_composer(
        &self,
        (g, topic, input): (&Group, i32, &Entity<TextareaState>),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let draft = input.read(cx).content();
        let Some(targets) = g.targets((&draft, self.bots.editing)) else {
            return div()
                .py_3()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child("此群暂无可回复的成员，请在群组设置中添加或启用 Bot。")
                .into_any_element();
        };
        let pending = self.bots.outgoing.get(&topic).is_some_and(|o| o.pending);
        let blocked = pending || self.bots.saving || self.bots.room.running();
        let agent = targets.current.agent_type.clone();
        if !self.controls.catalogs.contains_key(&agent) {
            let owner = cx.weak_entity();
            window.defer(cx, move |_, cx| {
                let _ = owner.update(cx, |s, cx| s.load_agent_models((agent, false), cx));
            });
        }
        let participants = g.participants(&draft).unwrap_or_default();
        let rounds = self.bots.room.rounds;
        let invalid = rounds.is_some_and(|r| r > discussion::limit(participants));
        let bar = self.group_controls((g, &targets), (topic, participants, blocked), cx);
        let empty = draft.text().trim().is_empty() && draft.tokens().is_empty();
        let disabled = pending || empty || invalid || self.bots.room.replaying;
        let toolbar = self.group_toolbar((topic, targets.current, disabled), cx);
        let panel = self.group_panel((input, pending, toolbar), window, cx);
        v_flex()
            .min_w_0()
            .child(bar)
            .child(panel)
            .children(self.bot_suggestions(window, cx))
            .child(g.workspace_label(targets.current, cx))
            .into_any_element()
    }
    fn group_controls(
        &self,
        (g, targets): (&Group, &Targets),
        (topic, participants, blocked): (i32, usize, bool),
        cx: &Context<Self>,
    ) -> Div {
        h_flex()
            .gap_x_4()
            .gap_y_1()
            .flex_wrap()
            .min_w_0()
            .px_1()
            .pt_2()
            .pb(px(6.))
            .text_xs()
            .text_color(cx.theme().muted_foreground)
            .child(self.reply_picker((g, &targets.label, blocked), cx))
            .child(self.settings_picker(targets, cx))
            .child(self.round_picker((topic, participants, blocked), cx))
    }

    fn group_panel(
        &self,
        (input, pending, toolbar): (&Entity<TextareaState>, bool, Div),
        window: &Window,
        cx: &Context<Self>,
    ) -> Div {
        let owner = cx.weak_entity();
        let draft_field = input.clone();
        let field = Textarea::new(input)
            .aria_label("发送群消息")
            .disabled(pending)
            .w_full()
            .appearance(false)
            .bordered(false)
            .min_h(rems(3.375))
            .px_1()
            .py_1()
            .max_h(rems(12.375))
            .token(move |token, w, cx| {
                crate::attachment::Attachment::read(token.token())
                    .map(|file| crate::attachment_badge::render(&file, token, &owner, w, cx))
                    .unwrap_or_else(|| crate::scenario_variable::render(token, &draft_field, w, cx))
            });
        let wrapper = div().key_context("NativeComposer").w_full()
            .on_action(cx.listener(Self::group_key)).child(field);
        let field = crate::composer_field::suggestion_keys(wrapper, Self::suggestion_key, cx);
        let focused = input.read(cx).focus_handle(cx).is_focused(window);
        let ring = cx.theme().ring;
        v_flex()
            .w_full()
            .min_h(rems(6.))
            .rounded(rems(0.875))
            .border_1()
            .border_color(cx.theme().input)
            .bg(cx.theme().background)
            .mb_1()
            .when(focused, |v| {
                v.border_color(ring.opacity(0.65)).shadow(vec![BoxShadow::new(
                    px(0.),
                    px(0.),
                    ring.opacity(0.3),
                )
                .spread_radius(px(1.))])
            })
            .child(field)
            .child(toolbar)
    }
    fn settings_picker(&self, targets: &Targets, cx: &Context<Self>) -> AnyElement {
        let current = targets.current;
        let label = self.bot_agent(current);
        if !targets.multiple {
            return h_flex()
                .gap(px(6.))
                .children(crate::agent_glyph::image(&current.agent_type).map(|im| img(im).size(px(14.))))
                .child(label)
                .into_any_element();
        }
        let choices = targets.bots.iter().map(|b| b.id).collect::<Vec<_>>();
        let owner = cx.weak_entity();
        let selected = current.id;
        let trigger = Button::new("bot-choose-options")
            .small()
            .custom(crate::composer_dropdown::trigger_style(cx))
            .h_7()
            .icon(Icon::from(IconName::Settings2).size(rems(0.875)))
            .px_1()
            .text_color(cx.theme().muted_foreground)
            .text_xs()
            .max_w(rems(15.))
            .when(self.bots.tight, |b| b.max_w_full().px_0())
            .accessibility_label("调整成员的智能体设置")
            .tooltip(format!("调整成员的智能体设置\n{} · {label}", current.name))
            .dropdown_caret(true)
            .child(div().min_w_0().truncate().text_xs().child(format!("{} · {label}", current.name)));
        Popover::new("bot-setting-target")
            .anchor(Anchor::BottomLeft)
            .trigger_style(StyleRefinement::default().min_w_0().max_w_full())
            .appearance(false)
            .trigger(trigger)
            .content(move |_, w, cx| member_menu::settings_options((&owner, &choices, selected), w, cx))
            .into_any_element()
    }
    fn reply_picker(&self, (g, label, blocked): (&Group, &str, bool), cx: &Context<Self>) -> AnyElement {
        let owner = cx.weak_entity();
        let group = g.id;
        let trigger = Button::new("reply-policy")
            .custom(crate::composer_dropdown::trigger_style(cx))
            .small()
            .h_7()
            .gap(px(6.))
            .max_w_full()
            .text_xs()
            .accessibility_label(format!("回复人 {label}"))
            .disabled(blocked)
            .tooltip(format!("回复人 {label}\n{HINT}"))
            .px(px(6.))
            .text_color(cx.theme().muted_foreground)
            .icon(Icon::from(IconName::Reply).size(px(14.)))
            .when(!self.bots.tight, |b| b.child(div().text_xs().child("回复人")))
            .when(self.bots.tight, |b| b.px_0().gap_1())
            .child(
                div()
                    .truncate()
                    .text_xs()
                    .min_w_0()
                    .max_w(rems(if self.bots.tight { 4. } else { 12. }))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(cx.theme().foreground)
                    .child(label.to_owned()),
            )
            .dropdown_caret(true);
        Popover::new(("reply-options", group as usize))
            .anchor(Anchor::BottomLeft)
            .trigger_style(StyleRefinement::default().min_w_0().max_w_full())
            .appearance(false)
            .trigger(trigger)
            .content(move |_, w, cx| member_menu::reply_options((&owner, group), w, cx))
            .into_any_element()
    }
}
