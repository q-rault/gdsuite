//! What an agent proposes, until the person answers. The plan is always the one of the scene
//! as it is now: if the scene changes, the same actions are computed again, or the proposal is stale.

use super::{Agent, LOOK, code};
use crate::actions::{Action, Focus, Plan, Refusal};
use crate::document::FileText;
use crate::*;
use serde_json::{Value, json};
use tempfile::NamedTempFile;

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum Decision {
    Accepted,
    Refused,
    Withdrawn,
    Stale,
}

enum Phase {
    /// The person has not answered.
    Open,
    /// Godot loads what was accepted. The number of edits before it.
    Accepted(u64),
    /// Nothing can be done with it any more.
    Stale(String),
}

pub(crate) struct Proposal {
    pub(super) id: u64,
    pub(super) why: String,
    actions: Vec<Action>,
    /// The scene it is about.
    pub(super) scene: String,
    /// What to show, and to do once accepted. None while it is computed again.
    plan: Option<Plan>,
    /// What the person reads, which stays while it is computed again.
    pub(super) changes: Vec<String>,
    phase: Phase,
    /// The view shows the result, not the scene as it is.
    pub(super) after: bool,
    /// The scene changed since it was proposed.
    pub(super) again: bool,
    /// The preview that Godot was asked for, and whether an image has shown it.
    sent: Option<u64>,
    seen: bool,
    /// Kept while Godot reads them.
    files: Vec<NamedTempFile>,
}

fn told(plan: &Plan) -> Vec<String> {
    plan.changes.iter().filter(|change| change.changes).map(|change| change.text.clone()).collect()
}

impl Proposal {
    pub(super) fn new(id: u64, why: String, actions: Vec<Action>, scene: String, plan: Plan) -> Self {
        let changes = told(&plan);
        Self { id, why, actions, scene, plan: Some(plan), changes, phase: Phase::Open, after: true, again: false, sent: None, seen: false, files: Vec::new() }
    }

    pub(super) fn stale(&self) -> Option<&str> {
        if let Phase::Stale(reason) = &self.phase { Some(reason) } else { None }
    }

    /// Whether the person can accept: what would be done is what was shown.
    pub(super) fn ready(&self) -> bool {
        matches!(self.phase, Phase::Open) && self.plan.is_some() && self.seen
    }

    /// Godot no longer has the preview.
    fn forget_preview(&mut self) {
        (self.sent, self.seen) = (None, false);
        self.files.clear();
    }
}

impl Agent {
    pub(super) fn decision(&self, id: Option<u64>) -> Value {
        let id = id.unwrap_or(self.last);
        let answer = |code: i32, state: Value, reason: &str| {
            let mut answer = json!({ "code": code, "proposal": id, "state": state });
            if !reason.is_empty() {
                answer["reason"] = json!(reason);
            }
            answer
        };
        if let Some((_, decision, reason)) = self.decided.iter().find(|(one, ..)| *one == id) {
            let code = match decision {
                Decision::Accepted => code::DONE,
                Decision::Stale => code::STALE,
                Decision::Refused | Decision::Withdrawn => code::REFUSED,
            };
            return answer(code, json!(decision), reason);
        }
        if self.proposal.as_ref().is_some_and(|proposal| proposal.id == id) {
            return answer(code::WAITING, json!("waiting"), "");
        }
        super::refused(code::REFUSED, if id == 0 { "Aucune proposition n’a été faite.".into() } else { format!("Aucune proposition {id}.") })
    }

    fn decide(&mut self, id: u64, decision: Decision, reason: &str) {
        if !self.decided.iter().any(|(one, ..)| *one == id) {
            self.decided.push((id, decision, reason.to_owned()));
        }
    }
}

/// The scene with the edited resource file under another name: Godot keeps the loaded one for
/// the open scene.
fn with_file(text: &str, file: &FileText, name: &str) -> String {
    let path = format!("path=\"{}\"", file.path);
    text.lines()
        .map(|line| {
            if !line.starts_with("[ext_resource ") || !line.contains(&path) {
                return line.to_owned();
            }
            let line = line.replace(&path, &format!("path=\"{name}\""));
            // Godot would follow the id before the path.
            match line.split_once(" uid=\"").and_then(|(before, rest)| Some((before, rest.split_once('"')?.1))) {
                Some((before, rest)) => format!("{before}{rest}"),
                None => line,
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
        + "\n"
}

impl Workbench {
    /// The longest card that an agent can ask for, for `check.sh layout`.
    #[cfg(feature = "testing")]
    pub(crate) fn show_long_proposal(&mut self, node: &str, stale: bool) -> Result<(), String> {
        let names = (1..=12).map(|index| format!("PlancherSupplémentaire{index}"));
        let mut old = node.to_owned();
        let actions: Vec<_> = names.map(|name| Action::Rename { node: std::mem::replace(&mut old, name.clone()), name }).collect();
        // No sentence twice: the check tells the lines of a text apart by their letters.
        let why = "Renommer chaque plancher pour savoir où il se trouve quand on lit l’arbre de la scène. Les noms actuels viennent d’une copie et se \
                   ressemblent tous, ce qui oblige à cliquer dessus un par un. Rien ne bouge dans le niveau : ni les positions, ni les couleurs, ni les \
                   collisions. Les scripts qui citent ces objets suivent automatiquement. Si un mot ne convient pas, refusez et donnez-moi votre \
                   préférence, je recommencerai avec elle dès que possible."
            .chars()
            .take(super::WHY)
            .collect();
        self.compute(
            actions.clone(),
            Focus::Keep,
            Box::new(move |this, plan| {
                let plan = plan.map_err(|refusal| refusal.to_string())?;
                this.agent.proposal = Some(Proposal::new(0, why, actions, this.scene.clone(), plan));
                if stale {
                    this.stale_proposal("La scène a changé depuis. Action 1 (rename) : Aucun nœud de ce nom dans la scène.");
                }
                Ok(())
            }),
        )
    }

    fn write_preview(&self, text: &str, suffix: &str) -> std::io::Result<(NamedTempFile, String)> {
        let mut file = tempfile::Builder::new().prefix("__workbench_proposed_").suffix(suffix).tempfile_in(&self.preview)?;
        file.write_all(text.as_bytes())?;
        file.flush()?;
        let name = file.path().file_name().and_then(|name| name.to_str()).map(|name| format!("res://{name}")).unwrap_or_default();
        Ok((file, name))
    }

    /// Gives Godot the scene that the plan leaves, in views of its own.
    fn send_proposal(&mut self) {
        let Some((proposal, plan)) = self.agent.proposal.as_ref().and_then(|proposal| Some((proposal, proposal.plan.as_ref()?))) else { return };
        let written = (|| -> Result<_, String> {
            let mut files = Vec::new();
            let mut text = plan.text().to_owned();
            if let Some(file) = plan.file() {
                let suffix = file.path.rsplit_once('.').map_or(String::new(), |(_, suffix)| format!(".{suffix}"));
                let (copy, name) = self.write_preview(&file.text, &suffix).map_err(|error| error.to_string())?;
                text = with_file(&text, file, &name);
                files.push(copy);
            }
            let (scene, name) = self.write_preview(&text, ".tscn").map_err(|error| error.to_string())?;
            files.push(scene);
            Ok((files, name, compare::marked(&compare::between(self.document.text(), plan.text())?)))
        })();
        let after = proposal.after;
        match written {
            Ok((files, file, nodes)) => {
                self.agent.asked += 1;
                let version = self.agent.asked;
                self.send(&format!("proposal {}", json!({ "version": version, "file": file, "nodes": nodes, "shown": after })));
                if let Some(proposal) = &mut self.agent.proposal {
                    (proposal.files, proposal.sent, proposal.seen) = (files, Some(version), false);
                }
            }
            Err(error) => self.stale_proposal(&format!("L’aperçu ne s’écrit pas. {error}")),
        }
    }

    pub(crate) fn on_proposed(&mut self, version: u64, error: &str) {
        let Some(proposal) = self.agent.proposal.as_mut().filter(|proposal| proposal.sent == Some(version)) else { return };
        proposal.files.clear();
        proposal.seen = true;
        if !error.is_empty() {
            self.stale_proposal(error);
        }
    }

    /// Keeps the proposal and its preview in step with the scene.
    pub(crate) fn follow_proposal(&mut self, cx: &mut Context<Self>) {
        let Some(proposal) = &self.agent.proposal else { return };
        match proposal.phase {
            Phase::Stale(_) => return,
            Phase::Accepted(before) => {
                if self.actions.commits > before {
                    self.close_proposal(Decision::Accepted, "");
                } else if self.pending_reload.is_none() {
                    let reason = self.status.clone();
                    self.stale_proposal(&reason);
                }
                return;
            }
            Phase::Open => {}
        }
        // A gesture is about the scene as it is.
        if proposal.after && self.viewport_drag.is_some() {
            self.show_after(false);
        }
        let Some(proposal) = &mut self.agent.proposal else { return };
        if proposal.scene != self.scene {
            if proposal.sent.is_some() {
                proposal.forget_preview();
                self.send("proposal {}");
            }
            return;
        }
        if proposal.plan.as_ref().is_some_and(|plan| plan.check(&self.scene, &self.document).is_err()) {
            (proposal.plan, proposal.again) = (None, true);
            proposal.forget_preview();
        }
        let (computed, sent) = (proposal.plan.is_some(), proposal.sent.is_some());
        if computed && sent {
            return;
        }
        if self.occupied().is_some() {
            return self.look_again(cx);
        }
        if computed {
            return self.send_proposal();
        }
        let (id, actions) = self.agent.proposal.as_ref().map(|proposal| (proposal.id, proposal.actions.clone())).expect("open above");
        let asked = self.compute(actions, Focus::Keep, Box::new(move |this, plan| {
            this.recomputed(id, plan);
            Ok(())
        }));
        if asked.is_err() {
            self.look_again(cx);
        } else if self.agent.proposal.as_ref().is_some_and(|proposal| proposal.plan.is_some() && proposal.sent.is_none()) {
            self.send_proposal();
        }
    }

    fn recomputed(&mut self, id: u64, plan: Result<Plan, Refusal>) {
        let Some(proposal) = self.agent.proposal.as_mut().filter(|proposal| proposal.id == id && matches!(proposal.phase, Phase::Open)) else { return };
        match plan {
            Ok(plan) if plan.is_empty() => self.stale_proposal("La scène contient déjà ces changements."),
            Ok(plan) => (proposal.changes, proposal.plan) = (told(&plan), Some(plan)),
            Err(refusal) => self.stale_proposal(&format!("La scène a changé depuis. {refusal}")),
        }
    }

    /// Nothing may draw the window again when the person lets go: a timer does.
    fn look_again(&mut self, cx: &mut Context<Self>) {
        if std::mem::replace(&mut self.agent.looking, true) {
            return;
        }
        cx.spawn(async move |entity, cx| {
            cx.background_executor().timer(LOOK * 2).await;
            let _ = entity.update(cx, |this, cx| {
                this.agent.looking = false;
                cx.notify();
            });
        })
        .detach();
    }

    /// Godot has loaded a scene, or started again: what it showed of the proposal may be gone.
    pub(crate) fn preview_proposal_again(&mut self) {
        if let Some(proposal) = &mut self.agent.proposal {
            proposal.forget_preview();
        }
    }

    pub(super) fn show_after(&mut self, after: bool) {
        if let Some(proposal) = &mut self.agent.proposal {
            proposal.after = after;
            if proposal.sent.is_some() {
                self.send(&format!("proposal_side {}", u8::from(after)));
            }
        }
    }

    pub(crate) fn shows_after(&self) -> bool {
        self.agent.proposal.as_ref().is_some_and(|proposal| proposal.after && proposal.sent.is_some())
    }

    /// A click in the view that shows the result brings the scene back, and does nothing else:
    /// nobody selects what they do not see.
    pub(crate) fn leave_after(&mut self) -> bool {
        let shown = self.shows_after();
        if shown {
            self.show_after(false);
            self.status = "La vue montre de nouveau la scène telle qu’elle est.".into();
        }
        shown
    }

    pub(super) fn accept_proposal(&mut self) {
        let Some(proposal) = self.agent.proposal.as_mut().filter(|proposal| proposal.ready() && proposal.scene == self.scene) else { return };
        if self.number_input.is_some() || self.rename_input.is_some() {
            self.refuse("Terminez d’abord votre saisie.".into());
            return;
        }
        let Some(plan) = proposal.plan.take() else { return };
        let before = self.actions.commits;
        // It refuses if the scene is not the one of the plan: the proposal is then computed again.
        match self.apply(plan.by_agent()) {
            Ok(()) => {
                if let Some(proposal) = &mut self.agent.proposal {
                    proposal.phase = Phase::Accepted(before);
                }
            }
            Err(error) => {
                self.preview_proposal_again();
                self.refuse(error);
            }
        }
    }

    pub(super) fn refuse_proposal(&mut self) {
        self.close_proposal(Decision::Refused, "La personne a refusé.");
        self.status = "Proposition refusée : la scène n’a pas changé.".into();
    }

    /// Whether there was one to take back.
    pub(super) fn withdraw_proposal(&mut self) -> bool {
        // What was accepted is being done.
        if !self.agent.proposal.as_ref().is_some_and(|proposal| matches!(proposal.phase, Phase::Open)) {
            return false;
        }
        self.close_proposal(Decision::Withdrawn, "");
        true
    }

    fn stale_proposal(&mut self, reason: &str) {
        let Some(proposal) = &mut self.agent.proposal else { return };
        let id = proposal.id;
        (proposal.plan, proposal.phase) = (None, Phase::Stale(reason.to_owned()));
        proposal.forget_preview();
        self.agent.decide(id, Decision::Stale, reason);
        self.send("proposal {}");
    }

    /// Ends it: only its decision stays, for the agent.
    pub(super) fn close_proposal(&mut self, decision: Decision, reason: &str) {
        let Some(proposal) = self.agent.proposal.take() else { return };
        self.agent.decide(proposal.id, decision, reason);
        self.send("proposal {}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_agent_learns_each_decision() {
        let mut agent = Agent { last: 4, ..Default::default() };
        for (id, decision, code) in [(1, Decision::Accepted, 0), (2, Decision::Refused, 1), (3, Decision::Stale, 6), (4, Decision::Withdrawn, 1)] {
            agent.decide(id, decision, "parce que");
            assert_eq!(agent.decision(Some(id)), json!({ "code": code, "proposal": id, "state": decision, "reason": "parce que" }));
        }
        // To close a stale one does not change what it was.
        agent.decide(3, Decision::Refused, "");
        assert_eq!(agent.decision(Some(3))["state"], "stale");
        assert_eq!(agent.decision(None)["proposal"], 4);
        assert_eq!(agent.decision(Some(9))["code"], 1);
    }

    #[test]
    fn the_preview_reads_a_copy_of_the_edited_file() {
        let scene = "[gd_scene format=3]\n\n[ext_resource type=\"Material\" uid=\"uid://abc\" path=\"res://a.tres\" id=\"1\"]\n[ext_resource type=\"Material\" uid=\"uid://def\" path=\"res://b.tres\" id=\"2\"]\n";
        let copied = with_file(scene, &FileText { path: "res://a.tres".into(), text: String::new() }, "res://copy.tres");
        assert!(copied.contains("[ext_resource type=\"Material\" path=\"res://copy.tres\" id=\"1\"]\n"), "{copied}");
        assert!(copied.contains("uid=\"uid://def\" path=\"res://b.tres\""), "{copied}");
    }
}
