use crate::{Workbench, commands::Command, debugger::Debugger, layout::Panel, output::Stream, theme};
use gpui::{App, Context, Div, MouseButton, WeakEntity, Window, prelude::*};
use std::{
    io::{self, BufRead, BufReader, Read},
    os::unix::{fs::PermissionsExt, process::CommandExt},
    path::{Path, PathBuf},
    process::{Child, Command as ProcessCommand, ExitStatus, Stdio},
    thread::{self, JoinHandle},
    time::Duration,
};

pub(super) enum Target {
    Project,
    Scene(String),
    Tests,
}

impl Target {
    fn label(&self) -> &str {
        match self {
            Self::Project => "Projet",
            Self::Scene(_) => "Scène",
            Self::Tests => "Tests",
        }
    }
}

pub(crate) struct Process {
    child: Child,
    readers: [JoinHandle<()>; 2],
    status: Option<ExitStatus>,
}

impl Process {
    pub(crate) fn start(mut command: ProcessCommand, stream: &Stream) -> io::Result<Self> {
        // gdtest starts Godot workers. Keep the whole job in its own process group.
        let mut child = command
            .process_group(0)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        let readers = [
            capture(
                child.stdout.take().expect("piped stdout"),
                false,
                stream.clone(),
            ),
            capture(
                child.stderr.take().expect("piped stderr"),
                true,
                stream.clone(),
            ),
        ];
        Ok(Self {
            child,
            readers,
            status: None,
        })
    }

    fn kill_group(&self) {
        // SAFETY: process_group(0) gave this child a group of its own. A negative
        // PID addresses that group. The positive PID is representable on macOS.
        unsafe { libc::kill(-(self.child.id() as libc::pid_t), libc::SIGKILL) };
    }

    pub(crate) fn poll(&mut self) -> io::Result<Option<ExitStatus>> {
        if self.status.is_none() {
            self.status = self.child.try_wait()?;
            if self.status.is_some() && self.readers.iter().any(|reader| !reader.is_finished()) {
                self.kill_group();
            }
        }
        Ok(self
            .status
            .filter(|_| self.readers.iter().all(JoinHandle::is_finished)))
    }
}

impl Drop for Process {
    fn drop(&mut self) {
        if self.status.is_none() {
            self.kill_group();
            let _ = self.child.wait();
        }
    }
}

fn capture(pipe: impl Read + Send + 'static, stderr: bool, output: Stream) -> JoinHandle<()> {
    thread::spawn(move || {
        let mut reader = BufReader::new(pipe);
        let mut line = Vec::new();
        loop {
            line.clear();
            match reader.read_until(b'\n', &mut line) {
                Ok(0) | Err(_) => break,
                Ok(_) => {
                    let text = String::from_utf8_lossy(&line);
                    // The logs of the tests do not contain the output of a game: they need this.
                    if crate::testing() && text.contains(shared::DOCK_ICON) {
                        eprint!("{text}");
                    }
                    output.push(stderr, plain(text.trim_end_matches(['\r', '\n'])));
                }
            }
        }
    })
}

/// The text without the colors of a terminal (`ESC [ … m`).
fn plain(text: &str) -> String {
    let mut parts = text.split("\u{1b}[");
    let mut out = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        out += part.trim_start_matches(|ch: char| ch.is_ascii_digit() || ch == ';').get(1..).unwrap_or_default();
    }
    out
}

struct Job {
    process: Process,
    target: Target,
    importing: bool,
    stopping: bool,
}

/// How many seconds a game started by a test or a session can run.
const GAME_LIMIT: u32 = 120;

pub(super) struct Launcher {
    godot: PathBuf,
    /// In tests, the engine library: it keeps the game behind the user's application
    /// and ends it with the editor.
    background: Option<PathBuf>,
    job: Option<Job>,
}

impl Launcher {
    pub fn new(godot: PathBuf, background: Option<PathBuf>) -> Self {
        Self { godot, background, job: None }
    }

    pub(crate) fn godot(&self) -> &Path {
        &self.godot
    }

    /// The user's own Godot, with their editor settings and export templates.
    pub(crate) fn user_godot(&self) -> PathBuf {
        std::env::var_os("WORKBENCH_GODOT").filter(|value| !value.is_empty()).map_or_else(|| self.godot.clone(), PathBuf::from)
    }

    fn command(&self, root: &Path, target: &Target, importing: bool) -> ProcessCommand {
        if matches!(target, Target::Tests) {
            let mut command = ProcessCommand::new(gdsuite());
            command
                .current_dir(root)
                .args(["test", "--godot-exe"])
                .arg(&self.godot);
            command.env("NO_COLOR", "1");
            if self.background.is_some() {
                command.args(["--display-mode", "headless"]);
            }
            self.hide(&mut command);
            return command;
        }
        let mut command = ProcessCommand::new(&self.godot);
        if self.background.is_some() {
            command.args(shared::SILENT);
        }
        command.current_dir(root).arg("--path").arg(root);
        if importing {
            command.args(["--headless", "--import"]);
        } else if let Target::Scene(scene) = target {
            command.arg(format!("res://{scene}"));
        }
        self.hide(&mut command);
        command
    }

    fn hide(&self, command: &mut ProcessCommand) {
        if let Some(library) = &self.background {
            shared::in_background(command, &self.godot, library);
            if cfg!(feature = "testing") {
                command.env(shared::GAME_LIMIT, GAME_LIMIT.to_string());
            }
        }
    }

    fn start(&mut self, root: &Path, target: Target, stream: &Stream) -> io::Result<()> {
        let importing = !matches!(target, Target::Tests);
        let command = self.command(root, &target, importing);
        let process = Process::start(command, stream)?;
        self.job = Some(Job {
            process,
            target,
            importing,
            stopping: false,
        });
        Ok(())
    }

    fn advance(&mut self, root: &Path, stream: &Stream, debugger: &mut Debugger) -> Option<(bool, String)> {
        let job = self.job.as_mut()?;
        let result = job.process.poll();
        if matches!(result, Ok(None)) {
            return None;
        }
        let mut job = self.job.take().expect("active job");
        let label = job.target.label();
        if job.stopping {
            return Some((false, format!("{label} · arrêté.")));
        }
        match result {
            Ok(Some(status)) if status.success() && job.importing => {
                let mut command = self.command(root, &job.target, false);
                match debugger.arguments() {
                    Ok(arguments) => {
                        command.args(arguments);
                    }
                    Err(error) => {
                        stream.push(true, format!("Le jeu se lance sans débogueur : {error}"));
                    }
                }
                match Process::start(command, stream) {
                    Ok(process) => {
                        let message = format!("{label} · en cours.");
                        job.process = process;
                        job.importing = false;
                        self.job = Some(job);
                        Some((false, message))
                    }
                    Err(error) => Some((true, format!("{label} · lancement impossible : {error}"))),
                }
            }
            Ok(Some(status)) if status.success() => Some((false, format!("{label} · terminé."))),
            Ok(Some(status)) => {
                let phase = if job.importing {
                    "importation"
                } else {
                    "exécution"
                };
                Some((true, format!("{label} · échec de l’{phase} ({status}).")))
            }
            Err(error) => Some((
                true,
                format!("{label} · suivi du processus impossible : {error}"),
            )),
            Ok(None) => unreachable!(),
        }
    }
}

fn gdsuite() -> PathBuf {
    if let Some(program) = std::env::var_os("GDSUITE_BIN").filter(|value| !value.is_empty()) {
        return program.into();
    }
    let path = std::env::var_os("PATH").unwrap_or_default();
    let cargo_bin = std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".cargo/bin"));
    std::env::split_paths(&path)
        .chain(cargo_bin)
        .map(|dir| dir.join("gdsuite"))
        .find(|path| {
            path.metadata()
                .is_ok_and(|info| info.is_file() && info.permissions().mode() & 0o111 != 0)
        })
        .unwrap_or_else(|| PathBuf::from("gdsuite"))
}

impl Workbench {
    pub(super) fn launch(&mut self, target: Target, window: &mut Window, cx: &mut Context<Self>) {
        if self.launcher.job.is_some() {
            self.status = "Un lancement est déjà en cours. Arrêtez-le avec F8.".into();
            return;
        }
        if self.busy() {
            self.status = "Attendez la fin de la modification de la scène.".into();
            return;
        }
        if self.exports.working() {
            self.status = "Attendez la fin de l’export.".into();
            return;
        }
        if self.document.is_empty() && matches!(target, Target::Scene(_)) {
            self.status = "Cette scène est vide : choisissez d’abord son nœud racine.".into();
            return;
        }
        if !self.save_for_run(cx) {
            return;
        }
        let label = target.label();
        let message = if matches!(target, Target::Tests) {
            format!("{label} · lancement de gdsuite test.")
        } else {
            format!("{label} · importation des ressources.")
        };
        let tests = matches!(target, Target::Tests);
        let stream = &self.output.stream;
        stream.push(false, message.clone());
        match self.launcher.start(self.files.root(), target, stream) {
            Ok(()) => self.status = message,
            Err(error) => {
                self.status = if tests && error.kind() == io::ErrorKind::NotFound {
                    "GDSuite introuvable. Installez gdsuite ou indiquez GDSUITE_BIN.".into()
                } else {
                    format!("Lancement impossible : {error}")
                };
                stream.push(true, self.status.clone());
                stream.acknowledge();
            }
        }
        self.reveal_panel(Panel::Output, cx);
        if self.launcher.job.is_none() {
            return;
        }
        cx.spawn_in(window, async move |entity, cx| {
            loop {
                // Often enough for a step of the debugger to look immediate.
                cx.background_executor()
                    .timer(Duration::from_millis(16))
                    .await;
                let running = cx
                    .update(|window, cx| {
                        entity
                            .update(cx, |this, cx| {
                                this.poll_debugger(window, cx);
                                let stream = &this.output.stream;
                                if let Some((error, status)) =
                                    this.launcher.advance(this.files.root(), stream, &mut this.debugger)
                                {
                                    stream.push(error, status.clone());
                                    this.status = status;
                                    if this.launcher.job.is_none() {
                                        this.debugger.end();
                                    }
                                    cx.notify();
                                }
                                if stream.take_pending() {
                                    this.output.follow_launch();
                                    cx.notify();
                                }
                                this.launcher.job.is_some()
                            })
                            .unwrap_or(false)
                    })
                    .unwrap_or(false);
                if !running {
                    break;
                }
            }
        })
        .detach();
    }

    /// Godot reads the project from the disk: what is edited goes there first.
    pub(crate) fn save_for_run(&mut self, cx: &mut Context<Self>) -> bool {
        self.pull_script_component(cx);
        if !self.save_scripts() || !self.document.is_empty() && !self.save() {
            return false;
        }
        if self.any_dirty() {
            self.status = "Enregistrez d’abord les modifications des autres scènes.".into();
            return false;
        }
        true
    }

    pub(crate) fn launching(&self) -> bool {
        self.launcher.job.is_some()
    }

    /// Kills what runs, before a session ends.
    #[cfg(feature = "testing")]
    pub(crate) fn end_launch(&mut self) {
        self.launcher.job = None;
    }

    pub(super) fn stop_launch(&mut self) {
        if let Some(job) = &mut self.launcher.job {
            job.stopping = true;
            if job.process.status.is_none() {
                job.process.kill_group();
            }
            self.status = "Arrêt en cours…".into();
        }
    }

    pub(super) fn launch_controls(&self, cx: &mut Context<Self>) -> Div {
        let running = self.launcher.job.is_some();
        theme::tool_group()
            .child(theme::action("Tests", !running).on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| this.run_command(Command::RunTests, window, cx)),
            ))
            .child(theme::icon_action(crate::icons::STOP, running).id("stop-run").tooltip(theme::hint(self.tip("Arrêter", Command::StopRun))).on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| this.run_command(Command::StopRun, window, cx)),
            ))
    }
}

/// Exercise the real key bindings, Godot process, and GDSuite command.
pub(super) fn verify(entity: &WeakEntity<Workbench>, window: &mut Window, cx: &mut App) {
    enum Action {
        Key(&'static str),
        Connect,
        Tests,
        Close,
    }
    let steps = [
        (Action::Key("f5"), "LAUNCH PROJECT READY", true),
        (Action::Key("f8"), "Projet · arrêté.", false),
        (Action::Connect, "Connexion de signal modifiée.", false),
        (Action::Key("f6"), "Scène · terminé.", false),
        (Action::Tests, "Tests · terminé.", false),
        (Action::Close, "", false),
    ];
    let entity = entity.clone();
    window.spawn(cx, async move |cx| {
        let mut scene_verified = false;
        for (action, marker, active) in steps {
            let connecting = matches!(action, Action::Connect);
            cx.update(|window, cx| {
                match action {
                    Action::Key(key) => crate::test_key(key, window, cx),
                    Action::Connect => {
                        entity.update(cx, |this, _| this.verify_launch_connection()).unwrap();
                    }
                    Action::Tests => {
                        assert!(scene_verified);
                        window.dispatch_action(Box::new(crate::commands::RunCommand(Command::RunTests)), cx);
                    }
                    Action::Close => {
                        entity.update(cx, |this, _| {
                            assert!(this.output.stream.contains("test_launch_probe"));
                            assert!(this.panel_shown(Panel::Output));
                        }).unwrap();
                        println!("LAUNCH PASS F5 started the project, F8 stopped it, F6 opened the current scene, and gdtest passed");
                        window.remove_window();
                    }
                }
            }).unwrap();
            if marker.is_empty() { break; }
            let start = std::time::Instant::now();
            loop {
                cx.background_executor().timer(Duration::from_millis(50)).await;
                let ready = cx.update(|_, cx| entity.update(cx, |this, _| {
                    let ready = if connecting {
                        this.document.dirty() && !this.busy() && this.status == marker
                    } else {
                        this.output.stream.contains(marker) && this.launcher.job.is_some() == active
                    };
                    if ready && marker == "Scène · terminé." {
                        scene_verified = this.output.stream.contains("LAUNCH SCENE SIGNAL");
                    }
                    assert!(ready || start.elapsed() < Duration::from_secs(60), "waiting for {marker}: {}", this.status);
                    ready
                }).unwrap()).unwrap();
                if ready { break; }
            }
        }
    }).detach();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leaves_out_the_colors_of_a_terminal() {
        assert_eq!(plain("\u{1b}[92m[ DONE ]\u{1b}[39m \u{1b}[1;4mreimport\u{1b}[22m"), "[ DONE ] reimport");
        assert_eq!(plain("a [0m b"), "a [0m b");
        assert_eq!(plain("\u{1b}[0m"), "");
    }

    #[test]
    fn captures_both_pipes_before_reporting_a_failed_exit() {
        let output = Stream::default();
        let mut command = ProcessCommand::new("/bin/sh");
        command.args([
            "-c",
            "printf 'output without newline'; printf 'diagnostic\\n' >&2; exit 7",
        ]);
        let mut process = Process::start(command, &output).unwrap();
        let start = std::time::Instant::now();
        let status = loop {
            if let Some(status) = process.poll().unwrap() {
                break status;
            }
            assert!(start.elapsed() < Duration::from_secs(5));
            thread::sleep(Duration::from_millis(5));
        };
        assert_eq!(status.code(), Some(7));
        assert!(output.contains("output without newline"));
        assert!(output.contains("diagnostic"));
    }
}
