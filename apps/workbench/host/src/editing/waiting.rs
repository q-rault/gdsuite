//! What the user does while only Godot can tell what is selected.
//!
//! One rule: every key, click and command then waits, and is done again in its
//! order through the window, as if the user acted once the answer is there. A
//! rename field opened by the first key so takes the next ones. A click on a row
//! of the tree keeps its node, since the rows may move meanwhile. If nothing waits
//! yet, what does not depend on the answer goes on: a text field, a script, a file,
//! a menu.
//!
//! Nothing waits for more than `LIMIT`, nor after Escape, an error, a new process
//! or another scene. To lose a key is better than to act on another node.

use crate::commands::{Command, MenuName, RunCommand};
use crate::*;
use gpui::{Keystroke, MouseDownEvent, MouseMoveEvent, MouseUpEvent, PlatformInput, ScrollEvent};
use std::collections::VecDeque;
use std::time::{Duration, Instant};

pub(crate) const LIMIT: Duration = Duration::from_secs(2);
const DROPPED: &str = "Godot a mis trop de temps à répondre : les actions en attente sont annulées.";

pub(crate) enum Act {
    Select { path: String, toggle: bool },
    /// A press on a row, or a right click: it keeps the selection if the node is in it.
    SelectUnlessIn { path: String },
    Command(Command),
    Key(Keystroke),
    Input(PlatformInput),
    Press(MouseDownEvent, Aim),
}

/// What a click was aimed at. It means something else if this changed.
#[derive(PartialEq)]
pub(crate) enum Aim {
    View,
    Menu,
    /// A panel, as it was with these nodes selected.
    Panel(Arc<Vec<String>>),
}

struct Held {
    /// The scene it was done in: it means nothing in another one.
    scene: String,
    at: Instant,
    act: Act,
}

#[derive(Default)]
pub(crate) struct Waiting {
    held: VecDeque<Held>,
    /// The press of the button that is down was held: so is its release.
    pressed: bool,
    /// What waited is being done.
    replaying: bool,
    /// A timer follows the oldest act.
    timed: bool,
    /// What waited was dropped, and the answer it waited for has not come: what this
    /// answer says must not hide it.
    dropped: bool,
    /// The running test is about `LIMIT`. The others wait for Godot, however slow the computer.
    pub(crate) limit_tested: bool,
}

impl Waiting {
    pub(crate) fn is_empty(&self) -> bool {
        self.held.is_empty()
    }

    pub(crate) fn clear(&mut self) {
        self.held.clear();
    }

    /// Whether what the user does now would overtake something.
    pub(crate) fn behind(&self) -> bool {
        !self.held.is_empty() && !self.replaying
    }

    fn limited(&self) -> bool {
        self.limit_tested || !crate::testing()
    }

    /// Whether what was asked or done at `at` has had its time.
    fn over(&self, at: Instant, now: Instant) -> bool {
        self.limited() && now.duration_since(at) >= LIMIT
    }

    fn expired(&self, now: Instant) -> bool {
        self.held.front().is_some_and(|held| self.over(held.at, now))
    }
}

impl Command {
    /// Whether it waits, `behind` something that waits already or not. Quitting,
    /// the game and stopping the preview never do.
    fn waits(self, behind: bool) -> bool {
        !self.global() && self != Self::RestartPreview && (behind || !self.apart())
    }

    /// Whether the scene and its selection change nothing for this command.
    fn apart(self) -> bool {
        matches!(self.menu(), MenuName::Window | MenuName::Look)
            || matches!(
                self,
                Self::Search
                    | Self::QuickOpen
                    | Self::QuickOpenScene
                    | Self::QuickOpenScript
                    | Self::SaveScript
                    | Self::FormatScript
                    | Self::FindInScript
                    | Self::ReplaceInScript
                    | Self::FindInFiles
                    | Self::ReplaceInFiles
                    | Self::GotoLine
                    | Self::GotoFunction
                    | Self::GotoDefinition
                    | Self::GoBack
                    | Self::NextScript
                    | Self::PreviousScript
                    | Self::Snap
                    | Self::SmartSnap
                    | Self::GridSnap
                    | Self::SnapSettings
                    | Self::LocalSpace
                    | Self::ShowOrigin
                    | Self::ShowGrid
                    | Self::PreviewSun
                    | Self::PreviewEnvironment
                    | Self::DaylightSettings
                    | Self::AgentAccess
            )
    }

    /// Whether Godot must have the pose of the selected node first.
    fn needs_pose(self) -> bool {
        matches!(self, Self::Modal(_) | Self::SnapToFloor)
    }
}

impl Workbench {
    /// Whether only Godot can tell what is selected.
    fn unknown(&self) -> bool {
        let loading = matches!(self.revival.state, revival::State::Starting | revival::State::Loading) || self.revival.stopping();
        let gesture = self.viewport_drag.as_ref().is_some_and(|drag| !drag.ending);
        !loading && !gesture && (self.busy_with_godot() || self.pending_edit.is_some() || self.properties.pending_edit.is_some())
    }

    /// Whether what the user does now must wait.
    pub(crate) fn waits(&self) -> bool {
        self.waiting.behind() || self.unknown()
    }

    pub(crate) fn hold(&mut self, act: Act) {
        let held = Held { scene: self.scene.clone(), at: Instant::now(), act };
        if self.waiting.replaying {
            // Before what was done after it.
            self.waiting.held.push_front(held);
        } else {
            self.waiting.held.push_back(held);
        }
    }

    fn hold_for(&mut self, act: Act, cx: &mut Context<Self>) {
        self.hold(act);
        self.time_held(cx);
    }

    /// Drops what waits once it has for `LIMIT`. Each drawing calls it too, for the
    /// selections, which come from everywhere.
    pub(crate) fn time_held(&mut self, cx: &mut Context<Self>) {
        if self.waiting.timed || self.waiting.is_empty() || !self.waiting.limited() {
            return;
        }
        self.waiting.timed = true;
        cx.spawn(async move |entity, cx| {
            while let Ok(Some(left)) = entity.update(cx, |this, cx| {
                this.limit_waiting(cx);
                let left = this.waiting.held.front().map(|held| LIMIT.saturating_sub(held.at.elapsed()));
                this.waiting.timed = left.is_some();
                left
            }) {
                cx.background_executor().timer(left).await;
            }
        })
        .detach();
    }

    /// Whether this command waits for its turn.
    pub(crate) fn command_waits(&mut self, command: Command, cx: &mut Context<Self>) -> bool {
        let waits = command.waits(self.waiting.behind()) && (self.waits() || command.needs_pose() && self.selecting.awaiting());
        if waits {
            self.hold_for(Act::Command(command), cx);
        }
        waits
    }

    /// Whether a key goes to a text field or a dialog that is already there.
    fn writing(&self) -> bool {
        self.typing() && !self.modal_active() || self.external.asked.is_some() || self.tree_tools.renaming.is_some()
    }

    /// Keeps a key for later. Returns false if it is for now.
    fn take_key(&mut self, key: &Keystroke, cx: &mut Context<Self>) -> bool {
        if self.waiting.replaying || matches!(key.key.as_str(), "shift" | "control" | "alt" | "platform" | "function") {
            return false;
        }
        if self.waiting.is_empty() {
            // Escape closes what is open. What it selects waits by itself.
            if key.key == "escape" || !self.unknown() || self.writing() {
                return false;
            }
        } else if key.key == "escape" {
            self.waiting.clear();
            self.status = "Actions en attente annulées.".into();
            cx.notify();
            return true;
        }
        let behind = !self.waiting.is_empty();
        let now = |binding: gpui::KeyBinding| binding.action().as_any().downcast_ref::<RunCommand>().is_some_and(|run| !run.0.waits(behind));
        if cx.all_bindings_for_input(std::slice::from_ref(key)).into_iter().any(now) {
            return false;
        }
        self.hold_for(Act::Key(key.clone()), cx);
        true
    }

    /// Whether a click here is for the selected nodes, or changes which they are.
    fn on_selected(&self, at: Point<Pixels>, view: bool) -> bool {
        let shows = |panel| matches!(panel, Panel::Inspector | Panel::Animation | Panel::TileSet | Panel::SpriteFrames | Panel::Groups);
        view || self.workspace_controls.areas.borrow().iter().any(|(panel, area)| shows(*panel) && area.contains(&at))
    }

    fn take_press(&mut self, event: &MouseDownEvent, window: &Window, cx: &mut Context<Self>) -> bool {
        if self.waiting.replaying {
            return false;
        }
        self.waiting.pressed = false;
        let menu = self.menu_shown();
        // The bar moves the window and stops the game: its other buttons wait as commands.
        let bar = event.position.y < px(if theme::godot() { godot::TITLE_BAR } else { TOOLBAR });
        // The rows of the tree know their node.
        let row = self.panel_shown(Panel::Scene) && self.scene_pane.contains(&event.position);
        // And not a menu over it.
        let view = self.view_box.as_ref().is_some_and(|view| view.is_hovered(window));
        if !self.waits() || !menu && (bar || row) || self.waiting.is_empty() && (menu || !self.on_selected(event.position, view)) {
            return false;
        }
        let aim = if menu {
            Aim::Menu
        } else if view {
            Aim::View
        } else {
            Aim::Panel(self.selected_paths.clone())
        };
        self.waiting.pressed = true;
        self.hold_for(Act::Press(event.clone(), aim), cx);
        true
    }

    fn menu_shown(&self) -> bool {
        self.context_menu.is_some() || self.files.menu.is_some()
    }

    /// Keeps a move or a release that follows a press kept for later.
    fn take_mouse(&mut self, input: PlatformInput) -> bool {
        if self.waiting.replaying {
            return false;
        }
        let up = matches!(input, PlatformInput::MouseUp(_));
        let follows = if up { std::mem::take(&mut self.waiting.pressed) } else { self.waiting.pressed };
        let scrolls = matches!(input, PlatformInput::Scroll(_));
        if self.waiting.is_empty() || !follows && !scrolls {
            return false;
        }
        if let (PlatformInput::MouseMove(_), Some(Held { act: Act::Input(last @ PlatformInput::MouseMove(_)), .. })) = (&input, self.waiting.held.back_mut()) {
            *last = input;
        } else {
            self.hold(Act::Input(input));
        }
        true
    }

    /// A key that is down for as long as it is held is released in its turn too.
    pub(crate) fn take_key_up(&mut self, event: &gpui::KeyUpEvent) -> bool {
        let down = |held: &Held| matches!(&held.act, Act::Key(key) if key.key == event.keystroke.key);
        let waits = self.waiting.behind() && self.waiting.held.iter().any(down);
        if waits {
            self.hold(Act::Input(PlatformInput::KeyUp(event.clone())));
        }
        waits
    }

    pub(crate) fn intercept_keys(window: &mut Window, cx: &mut Context<Self>) {
        let (entity, window) = (cx.entity().downgrade(), window.window_handle());
        cx.intercept_keystrokes(move |event, from, cx| {
            if from.window_handle() != window {
                return;
            }
            let _ = entity.update(cx, |this, _| this.agent.key = Some(Instant::now()));
            // In a field, what AltGr types comes before the shortcuts. The code editor does it by itself.
            if cfg!(windows)
                && entity.read_with(cx, |this, cx| this.typing() && !this.project.capturing() && !this.script_component_focused(from, cx)).unwrap_or(false)
                && let Some(typed) = crate::keys::in_field(&event.keystroke)
            {
                // An accent types nothing until the next key.
                if let Some(key) = typed {
                    from.defer(cx, move |window, cx| _ = window.dispatch_keystroke(key, cx));
                }
                cx.stop_propagation();
                return;
            }
            if entity.update(cx, |this, cx| this.take_key(&event.keystroke, cx)).unwrap_or(false) {
                cx.stop_propagation();
            }
        })
        .detach();
    }

    /// Drawn before all else: it sees the mouse first.
    pub(crate) fn mouse_gate(cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let entity = cx.entity().downgrade();
        canvas(
            |_, _, _| {},
            move |_, (), window, _| {
                let press = entity.clone();
                window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
                    if phase.capture() && press.update(cx, |this, cx| {
                        this.agent.held = true;
                        this.take_press(event, window, cx)
                    }).unwrap_or(false) {
                        cx.stop_propagation();
                    }
                });
                let take = move |input: PlatformInput, phase: gpui::DispatchPhase, cx: &mut App| {
                    if phase.capture() && entity.update(cx, |this, _| {
                        // A release outside the window is only seen by the next move.
                        this.agent.held &= !matches!(&input, PlatformInput::MouseUp(_) | PlatformInput::MouseMove(MouseMoveEvent { pressed_button: None, .. }));
                        this.take_mouse(input)
                    }).unwrap_or(false) {
                        cx.stop_propagation();
                    }
                };
                let (moved, scrolled) = (take.clone(), take.clone());
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| moved(PlatformInput::MouseMove(event.clone()), phase, cx));
                window.on_mouse_event(move |event: &ScrollEvent, phase, _, cx| scrolled(PlatformInput::Scroll(event.clone()), phase, cx));
                window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| take(PlatformInput::MouseUp(event.clone()), phase, cx));
            },
        )
        .absolute()
        .size_0()
    }

    /// Does what waited, up to what must wait again. Each act has its own update of
    /// the window, so that it finds what the last one opened.
    pub(crate) fn release_held(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.waiting.behind() && !self.unknown() {
            let entity = cx.entity().downgrade();
            window.defer(cx, move |window, cx| replay(&entity, window, cx));
        }
    }

    fn next_held(&mut self) -> Option<Act> {
        while self.waiting.held.front().is_some_and(|held| held.scene != self.scene) {
            self.waiting.held.pop_front();
        }
        if self.waiting.expired(Instant::now()) || self.external.asked.is_some() {
            self.drop_held();
        }
        let pose = matches!(self.waiting.held.front(), Some(Held { act: Act::Command(command), .. }) if command.needs_pose());
        if self.waiting.replaying || self.unknown() || pose && self.selecting.awaiting() {
            return None;
        }
        let held = self.waiting.held.pop_front()?;
        self.waiting.replaying = true;
        Some(held.act)
    }

    fn drop_held(&mut self) {
        if !self.waiting.is_empty() {
            self.waiting.clear();
            self.waiting.dropped = self.unknown();
            self.status = DROPPED.into();
        }
    }

    /// Whether the status says that something was dropped.
    pub(crate) fn tells_dropped(&self) -> bool {
        self.status.contains(DROPPED)
    }

    /// Once Godot has answered, says again what was dropped meanwhile.
    pub(crate) fn tell_dropped(&mut self) {
        if self.waiting.dropped && !self.unknown() {
            self.waiting.dropped = false;
            if !self.tells_dropped() {
                self.status = format!("{} {DROPPED}", self.status).trim_start().to_owned();
            }
        }
    }

    /// Drops what waited for too long, and asks Godot whether it still answers.
    pub(crate) fn limit_waiting(&mut self, cx: &mut Context<Self>) {
        let now = Instant::now();
        if self.waiting.expired(now) {
            self.drop_held();
            cx.notify();
        }
        if self.revival.ping.is_none() && self.selection_asked().is_some_and(|at| self.waiting.over(at, now)) && self.engine.send("ping").is_ok() {
            self.revival.ping = Some(now);
        }
    }

    /// Godot answered a question asked at `ping`. It answers in order: a selection
    /// asked before is lost if it has no answer. Godot then takes the scene and the
    /// selection of the editor back, as the user sees them.
    pub(crate) fn find_lost_answer(&mut self, ping: Option<Instant>, cx: &mut Context<Self>) {
        let lost = self.selection_asked().is_some_and(|at| ping.is_some_and(|ping| ping >= at) && self.waiting.over(at, Instant::now()));
        if !lost || self.revival.active() {
            return;
        }
        self.waiting.clear();
        self.waiting.dropped = false;
        let ended = self.selecting.ended.map(|(id, _)| id);
        self.viewport_drag.take_if(|drag| drag.ending && Some(drag.id) == ended);
        self.selecting.answered();
        cx.notify();
        let status = "Une réponse de Godot s’est perdue : la dernière action est annulée.".to_owned();
        self.status.clone_from(&status);
        if self.busy() {
            return;
        }
        let paths = self.selected_paths.to_vec();
        let shown = self
            .stage_reload(self.document.text(), &paths, None, &self.document.files())
            .and_then(|(snapshot, command)| self.start_reload(snapshot, &command, ReloadAction::Files { status }));
        if let Err(error) = shown {
            self.status = error;
        }
    }
}

fn replay(entity: &gpui::WeakEntity<Workbench>, window: &mut Window, cx: &mut App) {
    let Ok(Some(act)) = entity.update(cx, |this, _| this.next_held()) else {
        return;
    };
    match act {
        Act::Select { .. } | Act::SelectUnlessIn { .. } => {
            let _ = entity.update(cx, |this, _| {
                if let Err(error) = this.apply_selection(act) {
                    // What follows was for this node, not for another one.
                    this.waiting.clear();
                    this.status = error;
                }
            });
        }
        Act::Command(command) => _ = entity.update(cx, |this, cx| this.run_command(command, window, cx)),
        Act::Key(key) => _ = window.dispatch_keystroke(key, cx),
        Act::Input(input) => _ = window.dispatch_event(input, cx),
        Act::Press(event, aim) => {
            let same = entity.update(cx, |this, _| {
                let same = match &aim {
                    Aim::View => true,
                    Aim::Menu => this.menu_shown(),
                    Aim::Panel(paths) => *paths == this.selected_paths,
                };
                if !same {
                    this.waiting.clear();
                    this.status = "Le panneau a changé avant ce clic : il est annulé.".into();
                }
                same
            });
            if same.unwrap_or(false) {
                window.refresh();
                window.draw(cx).clear(cx);
                window.dispatch_event(PlatformInput::MouseDown(event), cx);
            }
        }
    }
    let _ = entity.update(cx, |this, cx| {
        this.waiting.replaying = false;
        cx.notify();
    });
    let entity = entity.clone();
    window.defer(cx, move |window, cx| replay(&entity, window, cx));
}
