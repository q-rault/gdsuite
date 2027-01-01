//! The actions in the editor: what the interface, a session and an agent call.

use super::resolve::{self, Step, Tree};
use super::{Action, Move, Plan, Refusal, write};
use crate::messages::Flow;
use crate::{SceneOperation, Workbench};
use gpui::Context;
use serde::Deserialize;
use serde_json::{Value, json};

/// What is selected once the actions are done.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Focus {
    /// The node that the action is about, as after a gesture.
    Touched,
    /// The same nodes as before, wherever they went.
    Keep,
}

/// Takes the plan, or why there is none. What it answers is for the person.
pub(crate) type Then = Box<dyn FnOnce(&mut Workbench, Result<Plan, Refusal>) -> Result<(), String>>;

/// The actions asked, until Godot answers.
#[derive(Default)]
pub(crate) struct Actions {
    pending: Option<Pending>,
    /// Waits for the classes of Godot, which only a new node asks for.
    held: Option<(Vec<Action>, Focus, Then)>,
    /// What the history says of those that Godot loads now.
    applying: Option<(String, Vec<Move>)>,
    /// How many were done, for those who wait for theirs.
    pub(crate) commits: u64,
}

struct Pending {
    request: u64,
    base: String,
    tree: Tree,
    steps: Vec<Step>,
    names: Vec<&'static str>,
    focus: Focus,
    then: Then,
}

/// What Godot says of the steps.
#[derive(Deserialize)]
pub(crate) struct Answer {
    request: u64,
    #[serde(default)]
    facts: Vec<Value>,
    #[serde(default)]
    failed: usize,
    #[serde(default)]
    error: Option<String>,
}

impl Actions {
    pub(crate) fn waiting(&self) -> bool {
        self.pending.is_some() || self.held.is_some()
    }

    /// The words and the moves of the actions that Godot has loaded.
    pub(crate) fn applied(&mut self) -> (String, Vec<Move>) {
        self.applying.take().unwrap_or_default()
    }

    /// What the person reads once they are done.
    pub(crate) fn told(&self) -> String {
        self.applying.as_ref().map(|(label, _)| format!("Fait : {label}.")).unwrap_or_default()
    }

    /// The request that Godot has not answered.
    pub(crate) fn request(&self) -> Option<u64> {
        self.pending.as_ref().map(|pending| pending.request)
    }
}

impl Workbench {
    /// Computes what the actions would do, and gives it to `then`: at once, or when Godot has
    /// answered. Nothing changes: neither the scene, nor the history, nor the selection.
    /// An error says that it cannot be asked now, or is what `then` answered at once.
    pub(crate) fn compute(&mut self, actions: Vec<Action>, focus: Focus, then: Then) -> Result<(), String> {
        if self.busy() || self.actions.waiting() || self.properties.pending_edit.is_some() {
            return Err("Attendez la fin de l’opération en cours.".into());
        }
        if actions.iter().any(|action| matches!(action, Action::Create { .. })) && self.ask_node_classes() {
            self.actions.held = Some((actions, focus, then));
            return Ok(());
        }
        let tree = Tree::new(&self.nodes);
        let steps = match resolve::resolve(&actions, tree.clone(), &|name| self.node_class(name)) {
            Ok(steps) => steps,
            Err(refusal) => return then(self, Err(refusal)),
        };
        let names: Vec<_> = actions.iter().map(Action::name).collect();
        // Godot has nothing to say of what comes after the last step that needs it.
        let Some(asked) = steps.iter().rposition(Step::asks_godot) else {
            let plan = write::write(&self.shown(), tree, &steps, &names, &[], focus);
            return then(self, plan);
        };
        let request = self.properties.next_request();
        self.send_command(&format!("actions {}", json!({ "request": request, "steps": steps[..=asked] })))
            .map_err(|error| format!("Le viewport Godot est indisponible. {error}"))?;
        self.actions.pending = Some(Pending { request, base: self.document.text().to_owned(), tree, steps, names, focus, then });
        Ok(())
    }

    fn shown(&self) -> write::Shown<'_> {
        write::Shown { document: &self.document, scene: &self.scene, selection: &self.selected_paths }
    }

    /// Does what was computed, as one edit, unless the scene changed since then.
    pub(crate) fn apply(&mut self, plan: Plan) -> Result<(), String> {
        if self.busy() || self.actions.waiting() {
            return Err("Attendez la fin de l’opération en cours.".into());
        }
        plan.check(&self.scene, &self.document)?;
        if plan.is_empty() {
            return Ok(());
        }
        let Plan { change, moves, label, world, placed, .. } = plan;
        if let Some(placed) = placed {
            if !self.restore_pose(&placed.path, placed.after) {
                return Err(std::mem::take(&mut self.status));
            }
            return self.document.commit_transform(change.text, placed);
        }
        self.stage_edit_with_world_pose(change, world)?;
        self.actions.applying = label.map(|label| (label, moves));
        Ok(())
    }

    /// Does an action of the interface, which tells its refusal where it was made.
    pub(crate) fn act(&mut self, action: Action) -> Result<(), String> {
        self.compute(vec![action], Focus::Touched, Box::new(|this, plan| this.apply(plan.map_err(|refusal| refusal.reason)?)))
    }

    /// Godot told its classes: a new node may have waited for them.
    pub(crate) fn resume_actions(&mut self) {
        if let Some((actions, focus, then)) = self.actions.held.take()
            && let Err(error) = self.compute(actions, focus, then)
        {
            self.refuse(error);
        }
    }

    pub(crate) fn on_actions(&mut self, answer: Answer, cx: &mut Context<Self>) -> Flow {
        let Some(pending) = self.actions.pending.take_if(|pending| pending.request == answer.request) else { return Flow::Break(None) };
        let Pending { base, tree, steps, names, focus, then, .. } = pending;
        let refused = |index: usize, reason: String| Refusal { index, name: names[index].to_owned(), reason };
        let plan = if let Some(error) = answer.error {
            Err(refused(answer.failed.min(steps.len() - 1), error))
        } else if base != self.document.text() {
            Err(refused(0, "La scène a changé pendant le calcul.".into()))
        } else {
            write::write(&self.shown(), tree, &steps, &names, &answer.facts, focus)
        };
        let done = then(self, plan);
        // It was put in a material by these actions.
        match &done {
            Ok(()) => self.open_new_shader(cx),
            Err(_) => self.discard_new_shader(),
        }
        if let Err(error) = done {
            self.refuse(error);
        }
        cx.notify();
        Flow::Continue(())
    }

    /// The name of the next edit to undo, or to redo, when it has several actions.
    pub(crate) fn actions_told(&self, redo: bool, operation: SceneOperation) -> String {
        if !matches!(operation, SceneOperation::Actions) {
            return String::new();
        }
        let (steps, done) = self.document.steps();
        let label = steps.get(if redo { done } else { done.wrapping_sub(1) }).map_or("", String::as_str);
        format!("{} : {label}.", if redo { "Rétabli" } else { "Annulé" })
    }
}
