//! The preview when Godot stops: it starts again and takes back the scene as
//! it stands. The texts, their history and the selection live in this process,
//! so nothing is lost but the edit Godot was computing.

use crate::messages::Update;
use crate::startup::varied_pixels;
use crate::*;
use std::collections::BTreeMap;
use std::time::{Duration, Instant};

/// Godot is left stopped after this many stops in `WINDOW`: the scene itself may cause them.
const LIMIT: usize = 3;
const WINDOW: Duration = Duration::from_secs(60);
/// How often Godot is asked whether it answers, and how long it can stay silent
/// before the user is told. It stops answering while it compiles shaders.
const PING: Duration = Duration::from_secs(2);
const SILENCE: Duration = Duration::from_secs(10);
/// The ids of the files that moved or appeared since the import, for `engine.gd`.
const UIDS: &str = "__workbench/uids.json";

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) enum State {
    #[default]
    Running,
    /// Its process is starting.
    Starting,
    /// It loads the scene's file, then its text with the edits.
    Loading,
    /// It stopped too often, or cannot start: the user decides.
    Stopped,
}

#[derive(Default)]
pub(crate) struct Revival {
    pub(crate) state: State,
    pub(crate) stops: Vec<Instant>,
    /// What the new process sent before the editor had its socket.
    queued: Vec<Update>,
    /// The cameras, as `engine.gd` last described them.
    pub(crate) view: Option<String>,
    uids: BTreeMap<String, String>,
    /// An edit was under way when Godot stopped.
    lost_edit: bool,
    /// The stop was asked for, and has not come yet.
    asked: bool,
    /// What to say once the preview is back, when Workbench stopped it itself.
    reason: Option<String>,
    /// When Godot was asked for an answer that has not come.
    pub(crate) ping: Option<Instant>,
    /// The user was told that Godot does not answer.
    pub(crate) silent: bool,
    /// The status at that time.
    told: String,
}

impl Revival {
    pub(crate) fn active(&self) -> bool {
        self.state != State::Running
    }

    /// Whether Godot was told to stop, and still has to.
    pub(crate) fn stopping(&self) -> bool {
        self.asked
    }

    /// Godot is about to be stopped, to start again at once.
    pub(crate) fn expect_stop(&mut self, reason: String) {
        self.asked = true;
        self.reason = Some(reason);
    }

    /// Godot's id of a file, which its import did not know there.
    pub(crate) fn register(&mut self, uid: &str, path: &str) {
        self.uids.insert(uid.to_owned(), path.to_owned());
    }

    /// Godot answered. Whether to say so: it had been silent for long, and the status has said
    /// nothing else since.
    pub(crate) fn answered(&mut self, status: &str) -> bool {
        self.ping = None;
        std::mem::take(&mut self.silent) && self.told == status
    }

    /// Whether Godot has just been silent for too long.
    fn falls_silent(&mut self, now: Instant, status: &str) -> bool {
        let late = self.ping.is_some_and(|ping| now.duration_since(ping) >= SILENCE);
        let falls = late && !std::mem::replace(&mut self.silent, true);
        if falls {
            self.told = status.to_owned();
        }
        falls
    }

    /// Whether to start Godot again after a stop.
    fn retries(&mut self, now: Instant) -> bool {
        self.stops.retain(|stop| now.duration_since(*stop) < WINDOW);
        self.stops.push(now);
        self.stops.len() < LIMIT
    }
}

/// Starts Godot's preview: its frames go to `layer`, the rest to `events`.
/// `Update::Pixels` comes once, with the first frame, or never without `first_frame`.
pub(crate) fn start_engine(
    godot: &Path,
    preview: &Path,
    scene: &str,
    layer: Layer,
    stream: output::Stream,
    events: mpsc::UnboundedSender<Update>,
    first_frame: Option<FirstFrame>,
) -> std::io::Result<Engine> {
    let output_events = events.clone();
    let message_stream = stream.clone();
    let cache = Mutex::new(Images { generation: 0, surfaces: Vec::new() });
    let mut first_frame = first_frame;
    Engine::start(
        godot,
        preview,
        scene,
        crate::testing(),
        move |stderr, line| {
            if stream.push(stderr, line) {
                let _ = output_events.unbounded_send(Update::Output);
            }
        },
        move |event| match event {
            Event::Frame(frame, ids) => {
                let mut images = cache.lock().unwrap();
                if images.generation != frame.generation {
                    let Some(surfaces) = ids.iter().map(|id| shared::open_surface(*id)).collect() else {
                        return;
                    };
                    *images = Images { generation: frame.generation, surfaces };
                }
                if let Some(texture) = images.surfaces.get(frame.slot) {
                    crate::system::show(&layer, texture);
                    demo::set_surface(ids[frame.slot]);
                    if first_frame.as_ref().is_some_and(|first| !first.varied || varied_pixels(texture)) {
                        first_frame = None;
                        let _ = events.unbounded_send(Update::Pixels);
                    }
                }
            }
            Event::Message(text) => match serde_json::from_str(&text) {
                Ok(message) => {
                    let _ = events.unbounded_send(Update::Message(Box::new(message)));
                }
                // A dropped message would leave the editor waiting without a trace.
                Err(error) => {
                    let line = format!("ERROR: message Godot illisible ({error}) : {text}");
                    eprintln!("{line}");
                    if message_stream.push(true, line) {
                        let _ = events.unbounded_send(Update::Output);
                    }
                }
            },
            Event::Closed => {
                let _ = events.unbounded_send(Update::Closed);
            }
        },
    )
}

/// Tells when the first frame shows, or in a test the first one that is not plain.
pub(crate) struct FirstFrame {
    pub(crate) varied: bool,
}

impl Workbench {
    /// Keeps an update for later when it comes from a process whose socket is not here yet.
    pub(crate) fn queue_update(&mut self, update: Update) -> Option<Update> {
        if self.revival.state == State::Starting && !matches!(update, Update::Output) {
            self.revival.queued.push(update);
            return None;
        }
        Some(update)
    }

    /// Godot stopped: what it was asked will not come. Then it starts again.
    pub(crate) fn preview_closed(&mut self, cx: &mut Context<Self>) {
        if self.revival.state == State::Stopped {
            return;
        }
        self.revival.lost_edit |= self.pending_edit.is_some()
            || self.properties.pending_edit.is_some()
            || self.animation.pending_keys.is_some()
            || self.pending_reload.as_ref().is_some_and(|pending| matches!(pending.action, ReloadAction::Edit(_)));
        self.drop_requests();
        self.revival.answered(&self.status);
        let asked = std::mem::take(&mut self.revival.asked);
        if !asked {
            // Godot stopped by itself, even if Workbench had just started it again.
            self.revival.reason = None;
        }
        if self.revival.reason.is_none() {
            self.status = "Le processus Godot s’est arrêté.".into();
            self.output.stream.note(true, self.status.clone());
            self.output.stream.acknowledge();
        }
        if asked || self.revival.retries(Instant::now()) {
            self.start_preview(cx);
        } else {
            self.preview_failed("L’aperçu s’arrête à répétition.");
        }
    }

    /// Notices a preview that is alive and no longer answers.
    pub(crate) fn watch_preview(cx: &mut Context<Self>) {
        cx.spawn(async move |entity, cx| {
            loop {
                cx.background_executor().timer(PING).await;
                let watched = entity.update(cx, |this, cx| {
                    if !matches!(this.revival.state, State::Running | State::Loading) {
                        return;
                    }
                    this.limit_waiting(cx);
                    if this.external_idle() && !this.external.running() {
                        match this.sync_preview_renderer() {
                            Ok(true) => {
                                this.revival.expect_stop("Le moteur de rendu a changé. Vos modifications sont intactes.".into());
                                this.engine.kill();
                                cx.notify();
                                return;
                            }
                            Ok(false) => {}
                            Err(error) => {
                                this.status = format!("Impossible de synchroniser le moteur de rendu. {error}");
                                cx.notify();
                            }
                        }
                    }
                    let now = Instant::now();
                    if this.revival.ping.is_none() {
                        if this.engine.send("ping").is_ok() {
                            this.revival.ping = Some(now);
                        }
                    } else if this.revival.falls_silent(now, &this.status) {
                        cx.notify();
                    }
                });
                if watched.is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    /// Forgets every request Godot had not answered, and gives back what they held.
    pub(crate) fn drop_requests(&mut self) {
        self.selecting.answered();
        self.waiting.clear();
        self.pending_placement = None;
        self.placing = None;
        self.add_palette = false;
        self.forget_tile_changes();
        (self.tile_sets.pending, self.tile_sets.asked) = (None, None);
        self.drop_sprite_requests();
        self.drop_particle_requests();
        self.drop_tree_requests();
        self.pending_instance = None;
        self.pending_tree_instance = None;
        self.actions = Default::default();
        if let Some(pending) = self.pending_reload.take() {
            self.cancel_reload(pending.action);
        }
        if let Some(redo) = self.pending_group_history.take() {
            self.revert_history(redo);
        }
        self.pending_pose = false;
        self.pending_edit = None;
        self.viewport_drag = None;
        self.camera_view = None;
        self.cells = Default::default();
        self.values = Default::default();
        self.properties.pending = None;
        self.properties.pending_edit = None;
        self.animation.halt();
        self.animation.pending_keys = None;
        self.animation.pending_key = None;
        self.animation.pending_properties = None;
        self.animation.resume = None;
        self.classes.reading = false;
        self.previews.ask_again();
        self.project.ask_again();
        self.imports.ask_again();
        self.exports.ask_again();
        self.audio.ask_again();
        for open in self.script.every_mut().filter(|open| open.shader) {
            open.checking = None;
            open.analyzed = None;
        }
    }

    /// What a reload that will not end leaves to undo.
    pub(crate) fn cancel_reload(&mut self, action: ReloadAction) {
        match action {
            ReloadAction::Switch { back } => self.cancel_switch(back),
            ReloadAction::Edit(change) if matches!(change.operation, SceneOperation::Signal) => {
                if let Some(file) = change.file {
                    self.restore_signal_preview(&file.path);
                }
            }
            ReloadAction::History { redo, operation: SceneOperation::Signal } => {
                if let Some(path) = self.document.history_file(redo) {
                    self.restore_signal_preview(path);
                }
            }
            ReloadAction::Recover { edits } => {
                for _ in 0..edits {
                    self.document.undo();
                }
            }
            ReloadAction::External { back: Some(back), .. } => self.document = *back,
            _ => {}
        }
    }

    /// The menu's command, for a preview that no longer answers.
    pub(crate) fn restart_preview(&mut self, cx: &mut Context<Self>) {
        match self.revival.state {
            State::Starting => {}
            State::Stopped => {
                self.revival.stops.clear();
                self.start_preview(cx);
            }
            State::Running | State::Loading => {
                // Its end of the socket closes, and `preview_closed` follows.
                self.revival.asked = true;
                self.engine.kill();
            }
        }
    }

    fn start_preview(&mut self, cx: &mut Context<Self>) {
        if let Err(error) = self.sync_preview_renderer() {
            return self.preview_failed(&format!("Impossible de synchroniser le moteur de rendu. {error}"));
        }
        let ids: Vec<_> = self.revival.uids.iter().map(|(uid, path)| serde_json::json!({ "uid": uid, "path": path })).collect();
        if let Err(error) = fs::write(self.preview.join(UIDS), serde_json::json!(ids).to_string()) {
            return self.preview_failed(&format!("L’aperçu ne peut pas redémarrer. {error}"));
        }
        self.revival.state = State::Starting;
        self.classes.restart(&self.preview);
        self.node_classes.forget();
        self.status = "L’aperçu redémarre…".into();
        let (godot, preview, scene) = (self.launcher.godot().to_path_buf(), self.preview.clone(), self.scene.clone());
        let (layer, stream, events) = (self.layer.clone(), self.output.stream.clone(), self.events.clone());
        let engine = cx.background_spawn(async move { start_engine(&godot, &preview, &scene, layer, stream, events, None) });
        cx.spawn(async move |entity, cx| {
            let engine = engine.await;
            let _ = entity.update(cx, |this, cx| {
                match engine {
                    Ok(engine) => {
                        this.engine = engine;
                        this.revival.state = State::Loading;
                        for update in std::mem::take(&mut this.revival.queued) {
                            this.receive(update, cx);
                        }
                    }
                    Err(error) => {
                        this.revival.queued.clear();
                        this.preview_failed(&format!("L’aperçu ne peut pas redémarrer. {error}"));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// The new process has loaded the scene's file: it takes the text with its edits.
    pub(crate) fn restore_preview(&mut self) {
        let paths = self.selected_paths.to_vec();
        let sent = self
            .stage_reload(self.document.text(), &paths, None, &self.document.files())
            .and_then(|(snapshot, command)| self.start_reload(snapshot, &command, ReloadAction::Restore));
        if let Err(error) = sent {
            self.preview_failed(&error);
        }
    }

    /// Undo and redo while the preview is stopped: the scene as it stands may be
    /// what stops Godot. The tree follows when the preview starts again.
    pub(crate) fn history_without_preview(&mut self, redo: bool) {
        if self.document.history_file(redo).is_some_and(|path| path.ends_with(".gd")) {
            self.status = "Relancez l’aperçu pour changer cette connexion de signal.".into();
            return;
        }
        let files = self.document.history_files(redo);
        self.follow_rename_history(redo);
        let edit = if redo { self.document.redo() } else { self.document.undo() };
        if edit.is_none() {
            return;
        }
        for file in self.shared_files(&files) {
            let written = file.path.strip_prefix("res://").map(|path| fs::write(self.preview.join(path), &file.text));
            if let Some(Err(error)) = written {
                self.status = error.to_string();
                return;
            }
        }
        self.status = if redo { "Modification rétablie. Relancez l’aperçu pour la voir." } else { "Modification annulée. Relancez l’aperçu pour le voir." }.into();
    }

    /// Godot shows the scene again.
    pub(crate) fn preview_restored(&mut self) {
        self.revival.state = State::Running;
        if let Some(view) = &self.revival.view {
            let command = format!("restore_view {view}");
            self.send(&command);
        }
        self.set_point_mode(crate::handles::PointMode::Edit);
        self.previews.refresh();
        self.previews.ask_again();
        self.project.ask_again();
        self.imports.ask_again();
        self.exports.ask_again();
        self.audio.ask_again();
        let lost = std::mem::take(&mut self.revival.lost_edit);
        let reason = self.revival.reason.take();
        self.status = if let Some(reason) = reason.filter(|_| !lost) {
            reason
        } else if lost {
            "L’aperçu a redémarré. Seule la modification en cours est perdue : refaites-la.".into()
        } else {
            "L’aperçu a redémarré. Vos modifications sont intactes.".into()
        };
    }

    pub(crate) fn preview_failed(&mut self, reason: &str) {
        self.engine.kill();
        self.revival.state = State::Stopped;
        self.status = format!("{reason} Vos modifications sont gardées.");
        self.output.stream.note(true, self.status.clone());
        self.output.stream.acknowledge();
    }

    /// What to do about a preview that stays stopped.
    pub(crate) fn revival_banner(&self, cx: &mut Context<Self>) -> Option<gpui::Div> {
        let text = match self.revival.state {
            State::Stopped => "L’aperçu Godot est arrêté. Vous pouvez enregistrer votre travail, puis le relancer. Sortie donne le détail.",
            State::Running | State::Loading if self.revival.silent => "L’aperçu Godot ne répond plus. Il prépare peut-être une scène lourde : attendez, ou relancez-le. Vos modifications sont gardées.",
            _ => return None,
        };
        Some(
            theme::banner(text).child(
                theme::control("Relancer l’aperçu", false)
                    .relative()
                    .children(self.banner_point("restart", cx))
                    .id("restart-preview")
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            this.restart_preview(cx);
                            cx.notify();
                        }),
                    ),
            ),
        )
    }

    /// Where a banner's button is, for the tests.
    pub(crate) fn banner_point(&self, name: &'static str, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        self.verify.is_some().then(|| {
            let entity = cx.entity();
            crate::workspaces::hit_box(move |hitbox, cx| {
                entity.update(cx, |this, _| {
                    let point = this.test.mark(format!("banner:{name}"), hitbox);
                    this.test.points.insert(format!("banner:{name}"), point);
                });
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_preview_is_silent_once_and_until_it_answers() {
        let (mut revival, now) = (Revival::default(), Instant::now());
        assert!(!revival.falls_silent(now + SILENCE, ""), "nothing was asked");
        revival.ping = Some(now);
        assert!(!revival.falls_silent(now + SILENCE / 2, ""));
        assert!(revival.falls_silent(now + SILENCE, "Nœud créé.") && revival.silent);
        assert!(!revival.falls_silent(now + SILENCE * 2, "Autre chose."), "told once");
        assert!(revival.answered("Nœud créé.") && !revival.silent && revival.ping.is_none());
        assert!(!revival.answered("Nœud créé."));
        // What came meanwhile says more: Godot started again, for example.
        revival.ping = Some(now);
        assert!(revival.falls_silent(now + SILENCE, "Nœud créé."));
        assert!(!revival.answered("L’aperçu a redémarré.") && !revival.silent);
    }

    #[test]
    fn gives_up_when_stops_come_close_together() {
        let (mut revival, now) = (Revival::default(), Instant::now());
        assert!(revival.retries(now));
        assert!(revival.retries(now + Duration::from_secs(10)));
        assert!(!revival.retries(now + Duration::from_secs(20)));
        let mut revival = Revival::default();
        for minute in 1..10 {
            assert!(revival.retries(now + Duration::from_secs(minute * 40)), "far apart, Godot starts again each time");
        }
    }
}
