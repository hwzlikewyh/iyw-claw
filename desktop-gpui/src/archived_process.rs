use super::*;
use std::{cell::RefCell, rc::Rc};

// 历史消息只记住用户展开的位置。滚出虚拟列表后释放步骤视图，回看时从内存记录重建。
#[derive(Default)]
struct Choices {
    rows: HashSet<String>,
    groups: HashMap<String, bool>,
    preferences: Option<ConversationDisplay>,
}

pub(crate) struct ArchivedProcess {
    view_id: SharedString,
    range: Range<usize>,
    choices: Rc<RefCell<Choices>>,
}

impl ArchivedProcess {
    pub(crate) fn new(range: Range<usize>, previous: Option<Self>) -> Self {
        Self {
            view_id: uuid::Uuid::new_v4().to_string().into(),
            range,
            choices: previous.map(|run| run.choices).unwrap_or_default(),
        }
    }

    pub(crate) fn mount(
        &self,
        steps: impl FnOnce(Range<usize>) -> Vec<Step>,
        w: &mut Window,
        cx: &mut App,
    ) -> Entity<ProcessSurface> {
        w.use_keyed_state(self.view_id.clone(), cx, |_, cx| {
            let mut view = ProcessSurface::new(steps(self.range.clone()), Stage::Settled);
            self.choices.borrow().restore(&mut view);
            let saved = Rc::downgrade(&self.choices);
            cx.on_release(move |view: &mut ProcessSurface, _| {
                if let Some(choices) = saved.upgrade() {
                    choices.borrow_mut().save(view);
                }
            }).detach();
            view
        })
    }
}

impl Choices {
    fn save(&mut self, view: &mut ProcessSurface) {
        self.preferences = view.preferences;
        self.rows = view.rows.iter().filter(|row| row.fold.open)
            .map(|row| row.data.key.clone()).collect();
        self.groups = view.groups.drain().map(|(key, fold)| (key, fold.open)).collect();
    }

    fn restore(&self, view: &mut ProcessSurface) {
        view.preferences = self.preferences;
        for row in &mut view.rows {
            if self.rows.contains(&row.data.key) {
                row.fold = Fold::new(true);
            }
            if let Some(open) = self.groups.get(&row.data.key) {
                view.groups.insert(row.data.key.clone(), Fold::new(*open));
            }
        }
    }
}
