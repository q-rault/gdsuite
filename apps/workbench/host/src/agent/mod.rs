//! A person and an agent take turns on the open scene: see docs/agent.md. `link` is the local
//! connection, off until the person turns it on. `client` is the command line that the agent
//! runs. `proposal` is what waits for the person's answer.

mod card;
pub(crate) mod client;
mod link;
mod proposal;

use crate::actions::{self, Action, Focus, Plan};
use crate::*;
use gpui::{AsyncApp, WeakEntity};
use link::Link;
pub(crate) use proposal::Proposal;
use proposal::Decision;
use serde_json::{Value, json};
use std::time::{Duration, Instant};

/// How long the agent waits for the person to be done with a gesture or a word.
const PATIENCE: Duration = Duration::from_secs(3);
/// How long Godot can take to compute, or to load, what was asked.
const ANSWER: Duration = Duration::from_secs(20);
const LOOK: Duration = Duration::from_millis(50);
/// After a key, the person may press another one.
const KEY: Duration = Duration::from_secs(1);
/// The characters that an agent may use to explain a proposal.
const WHY: usize = 400;

/// What the command line answers with, and ends with.
pub(crate) mod code {
    pub(crate) const DONE: i32 = 0;
    pub(crate) const REFUSED: i32 = 1;
    pub(crate) const USAGE: i32 = 2;
    pub(crate) const ABSENT: i32 = 3;
    /// The person is busy: ask again.
    pub(crate) const BUSY: i32 = 4;
    /// The person has not decided yet.
    pub(crate) const WAITING: i32 = 5;
    pub(crate) const STALE: i32 = 6;
}

/// All that an agent can ask. There is no command of the editor in it, no script, no file.
#[derive(Debug, Deserialize, serde::Serialize)]
#[serde(tag = "ask", rename_all = "snake_case", deny_unknown_fields)]
pub(crate) enum Ask {
    State,
    Scene { node: Option<String> },
    Text,
    Apply { actions: Value, version: Option<String> },
    Propose { actions: Value, why: String, version: Option<String> },
    Decision { id: Option<u64> },
    Withdraw,
}

#[derive(Default)]
pub(crate) struct Agent {
    link: Option<Link>,
    pub(crate) proposal: Option<Proposal>,
    decided: Vec<(u64, Decision, String)>,
    last: u64,
    /// The number of the last preview that Godot was asked for.
    asked: u64,
    /// A button of the mouse is down.
    pub(crate) held: bool,
    pub(crate) key: Option<Instant>,
    /// A timer looks again at a proposal that waits for the person.
    looking: bool,
}

fn refused(code: i32, error: impl std::fmt::Display) -> Value {
    json!({ "code": code, "error": error.to_string() })
}

impl Plan {
    /// Says in the history who does it.
    fn by_agent(mut self) -> Self {
        self.label = self.label.map(|label| format!("Agent · {label}"));
        self
    }
}

impl Workbench {
    pub(crate) fn agent_allowed(&self) -> bool {
        self.agent.link.is_some()
    }

    /// Lets a local agent in, or closes the door. Each launch starts with it closed.
    pub(crate) fn toggle_agent(&mut self, cx: &mut Context<Self>) {
        if self.agent.link.take().is_some() {
            self.withdraw_proposal();
            self.status = "L’agent n’a plus accès à cette scène.".into();
            return;
        }
        let opened = projects::support().ok_or("Dossier de l’utilisateur introuvable.".to_owned()).and_then(|folder| Link::open(&folder.join(link::FOLDER)).map_err(|error| error.to_string()));
        let (link, mut requests) = match opened {
            Ok(opened) => opened,
            Err(error) => {
                self.refuse(format!("La connexion de l’agent ne s’ouvre pas. {error}"));
                return;
            }
        };
        self.agent.link = Some(link);
        self.status = "Un agent de cet ordinateur peut lire cette scène, la modifier ou proposer.".into();
        cx.spawn(async move |entity, cx| {
            while let Some(request) = requests.next().await {
                let answer = match entity.read_with(cx, |this, _| this.agent_allowed()) {
                    Ok(true) => answer(&entity, cx, request.ask).await.unwrap_or_else(|answer| answer),
                    _ => refused(code::ABSENT, "La personne a fermé l’accès de l’agent."),
                };
                let _ = request.reply.send(answer);
            }
        })
        .detach();
    }

    /// Why the agent must wait, if it must: what the person does now would change under their hand.
    fn occupied(&self) -> Option<&'static str> {
        let typing = self.rename_input.is_some() || self.number_input.is_some() || self.workspace_controls.name.is_some() || self.command_search.is_some() || self.script.prompt_active || self.project.capturing();
        if self.asking() || self.close_prompt {
            Some("un dialogue attend une réponse")
        } else if self.viewport_drag.is_some() || self.tree_dragging || self.modal_active() || self.agent.held {
            Some("la personne fait un geste")
        } else if typing || self.agent.key.is_some_and(|at| at.elapsed() < KEY) {
            Some("la personne écrit")
        } else if self.menu_open() || self.header_menu.is_some() || self.add_palette {
            Some("un menu est ouvert")
        } else if self.placing.is_some() {
            Some("la personne place un nœud")
        } else if self.animation.previewing {
            Some("un aperçu d’animation est affiché")
        } else if self.nodes.is_empty() || self.busy() || self.goal.is_some() || self.pending_edit.is_some() || self.properties.pending_edit.is_some() || self.revival.active() {
            Some("Workbench finit une opération")
        } else {
            None
        }
    }

    /// Changes with the scene, whoever changes it.
    fn version(&self) -> String {
        use std::hash::{DefaultHasher, Hash, Hasher};
        let mut hasher = DefaultHasher::new();
        (&self.scene, self.document.text()).hash(&mut hasher);
        for file in self.document.files() {
            (file.path, file.text).hash(&mut hasher);
        }
        format!("{:016x}", hasher.finish())
    }

    fn check_version(&self, asked: Option<&str>) -> Result<(), Value> {
        let now = self.version();
        if asked.is_none_or(|asked| asked == now) {
            return Ok(());
        }
        Err(json!({ "code": code::REFUSED, "error": "La scène n’est plus celle que vous avez lue : relisez-la.", "version": now }))
    }

    fn agent_state(&self) -> Value {
        let (steps, done) = self.document.steps();
        let mut state = json!({
            "code": code::DONE, "project": self.files.root(), "scene": self.scene, "version": self.version(), "selection": *self.selected_paths,
            "unsaved": self.document.dirty(), "history": steps[done.saturating_sub(5)..done], "nodes": self.nodes.len(),
        });
        if let Some(reason) = self.occupied() {
            state["busy"] = json!(reason);
        }
        if let Some(proposal) = &self.agent.proposal {
            state["proposal"] = json!(proposal.id);
        }
        state
    }

    fn agent_scene(&self, node: Option<&str>) -> Value {
        let line = |row: &SceneNode| format!("{} · {}", row.path, row.class);
        let mut answer = json!({ "code": code::DONE, "scene": self.scene, "version": self.version() });
        let Some(path) = node else {
            answer["nodes"] = self.nodes.iter().map(line).collect();
            return answer;
        };
        let Some(row) = self.nodes.iter().find(|row| row.path == path) else {
            return refused(code::REFUSED, format!("Aucun nœud {path} dans cette scène."));
        };
        let below = if path == "." { String::new() } else { format!("{path}/") };
        answer["node"] = json!(line(row));
        answer["children"] = self.nodes.iter().filter(|child| child.path != "." && child.path.strip_prefix(&below).is_some_and(|rest| !rest.contains('/'))).map(line).collect();
        // What the scene writes. The defaults, and what an instance brings, are not there.
        let written = compare::scene::read(self.document.text()).unwrap_or_default();
        answer["properties"] = written.into_iter().filter(|written| written.path == path).flat_map(|written| written.properties).map(|(name, value)| (name, json!(value))).collect::<serde_json::Map<_, _>>().into();
        answer
    }
}

type Editor = WeakEntity<Workbench>;

fn gone<T>(_: T) -> Value {
    refused(code::ABSENT, "Cette fenêtre est fermée.")
}

/// Until the person is free, or a refusal that says what they do.
async fn free(editor: &Editor, cx: &mut AsyncApp) -> Result<(), Value> {
    let began = Instant::now();
    while let Some(reason) = editor.read_with(cx, |this, _| this.occupied()).map_err(gone)? {
        if began.elapsed() > PATIENCE {
            return Err(refused(code::BUSY, format!("Pas maintenant : {reason}. Rien n’a changé, réessayez.")));
        }
        cx.background_executor().timer(LOOK).await;
    }
    Ok(())
}

fn read_actions(actions: Value) -> Result<Vec<Action>, Value> {
    match actions::read(&actions.to_string()) {
        Ok(actions) if actions.is_empty() => Err(refused(code::REFUSED, "La liste d’actions est vide.")),
        actions => actions.map_err(|error| refused(code::REFUSED, error)),
    }
}

/// What the actions would do now, once the person is free.
async fn compute(editor: &Editor, cx: &mut AsyncApp, actions: &[Action], version: Option<&str>) -> Result<Plan, Value> {
    free(editor, cx).await?;
    let (sender, mut told) = futures::channel::oneshot::channel();
    editor
        .update(cx, |this, _| {
            this.check_version(version)?;
            let then: actions::Then = Box::new(move |_, plan| {
                let _ = sender.send(plan);
                Ok(())
            });
            this.compute(actions.to_vec(), Focus::Keep, then).map_err(|error| refused(code::BUSY, error))
        })
        .map_err(gone)??;
    let began = Instant::now();
    loop {
        match told.try_recv() {
            Ok(Some(plan)) => return plan.map_err(|refusal| refused(code::REFUSED, refusal)),
            Ok(None) if began.elapsed() < ANSWER => cx.background_executor().timer(LOOK / 5).await,
            _ => return Err(refused(code::BUSY, "Godot n’a pas répondu à temps. Rien n’a changé.")),
        }
    }
}

async fn apply(editor: &Editor, cx: &mut AsyncApp, actions: Vec<Action>, version: Option<String>) -> Result<Value, Value> {
    let began = Instant::now();
    loop {
        let plan = compute(editor, cx, &actions, version.as_deref()).await?;
        let mut answer = json!({ "code": code::DONE, "changes": plan.changes, "created": plan.created });
        if plan.is_empty() {
            return Ok(answer);
        }
        // The person may have started something meanwhile, or changed the scene.
        free(editor, cx).await?;
        let commits = editor.read_with(cx, |this, _| this.actions.commits).map_err(gone)?;
        let staged = editor
            .update(cx, |this, cx| {
                cx.notify();
                this.apply(plan.by_agent())
            })
            .map_err(gone)?;
        if let Err(error) = staged {
            if began.elapsed() < PATIENCE {
                continue;
            }
            return Err(refused(code::REFUSED, error));
        }
        let asked = Instant::now();
        loop {
            let (done, busy, status) = editor.read_with(cx, |this, _| (this.actions.commits > commits, this.pending_reload.is_some(), this.status.clone())).map_err(gone)?;
            if done {
                break;
            }
            if !busy || asked.elapsed() > ANSWER {
                return Err(refused(code::REFUSED, status));
            }
            cx.background_executor().timer(LOOK / 5).await;
        }
        answer["version"] = editor.read_with(cx, |this, _| this.version()).map_err(gone)?.into();
        return Ok(answer);
    }
}

async fn propose(editor: &Editor, cx: &mut AsyncApp, actions: Vec<Action>, why: String, version: Option<String>) -> Result<Value, Value> {
    let why = why.trim().to_owned();
    if why.is_empty() || why.chars().count() > WHY {
        return Err(refused(code::REFUSED, format!("Il faut une phrase pour la personne, de {WHY} caractères au plus.")));
    }
    // One that is stale gives its place: the person has nothing to answer.
    let alone = |this: &Workbench| match this.agent.proposal.as_ref().filter(|proposal| proposal.stale().is_none()) {
        Some(proposal) => Err(refused(code::REFUSED, format!("La proposition {} attend déjà une réponse.", proposal.id))),
        None => Ok(()),
    };
    editor.read_with(cx, |this, _| alone(this)).map_err(gone)??;
    let plan = compute(editor, cx, &actions, version.as_deref()).await?;
    if plan.is_empty() {
        return Err(refused(code::REFUSED, "La scène est déjà ainsi : il n’y a rien à proposer."));
    }
    // The person may have started something, and the view is about to change.
    free(editor, cx).await?;
    editor
        .update(cx, |this, cx| {
            alone(this)?;
            let answer = json!({ "code": code::DONE, "state": "waiting", "changes": plan.changes, "created": plan.created });
            this.agent.last += 1;
            let id = this.agent.last;
            this.agent.proposal = Some(Proposal::new(id, why, actions, this.scene.clone(), plan));
            cx.notify();
            let mut answer = answer;
            answer["proposal"] = json!(id);
            Ok(answer)
        })
        .map_err(gone)?
}

async fn answer(editor: &Editor, cx: &mut AsyncApp, ask: Ask) -> Result<Value, Value> {
    match ask {
        Ask::State => editor.read_with(cx, |this, _| this.agent_state()).map_err(gone),
        Ask::Scene { node } => editor.read_with(cx, |this, _| this.agent_scene(node.as_deref())).map_err(gone),
        Ask::Text => editor.read_with(cx, |this, _| json!({ "code": code::DONE, "scene": this.scene, "version": this.version(), "text": this.document.text() })).map_err(gone),
        Ask::Apply { actions, version } => apply(editor, cx, read_actions(actions)?, version).await,
        Ask::Propose { actions, why, version } => propose(editor, cx, read_actions(actions)?, why, version).await,
        Ask::Decision { id } => editor.read_with(cx, |this, _| this.agent.decision(id)).map_err(gone),
        Ask::Withdraw => editor
            .update(cx, |this, cx| {
                cx.notify();
                if this.withdraw_proposal() { json!({ "code": code::DONE }) } else { refused(code::REFUSED, "Aucune proposition n’attend.") }
            })
            .map_err(gone),
    }
}
