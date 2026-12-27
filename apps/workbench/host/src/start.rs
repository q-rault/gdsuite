//! The window shown without a scene: the recent projects, opening another
//! one, and creating one. Opening a project starts `open.sh` in a process of
//! its own; this window shows its progress, then closes.

use crate::workspaces::hit_box;
use crate::projects::{self, NewProject, Project, Renderer, Root, home, short};
use crate::{demo, icons, layout, script, tabs, theme, verify, workspaces};
use crate::system::PathText as _;
use gpui::{
    App, Bounds, Context, Div, Entity, FocusHandle, KeyBinding, Menu, MenuItem, MouseButton, Pixels, Point, Render,
    SharedString, Stateful, Subscription, Window, WindowBounds, WindowOptions, div, img, prelude::*, px, rgb, size,
};
use gpui_component::input::{Input, InputEvent, InputState};
use std::collections::HashMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

gpui::actions!(start, [Quit, New, Open, Previous, Next, Back]);

const CONTEXT: &str = "Start";
const ROW: f32 = 56.;
const SIZE: gpui::Size<Pixels> = size(px(820.), px(580.));

fn session_path() -> Option<PathBuf> {
    tabs::session_path(verifying())
}

/// The `start` test sets this, and also closes what it opens.
fn verifying() -> bool {
    std::env::var_os("WORKBENCH_START_VERIFY").is_some()
}

/// Answers `open.sh`, which was given a project without a scene.
pub fn print_scene(project: Option<OsString>) {
    let project = PathBuf::from(project.expect("launch with open.sh"));
    let last = tabs::last_scene(session_path().as_deref(), &project);
    match projects::scene_to_open(&project, last.as_deref()) {
        Some(scene) => println!("{}", scene.slashed()),
        None => std::process::exit(3),
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Screen {
    Projects,
    New,
    /// A project without scenes needs one before it opens.
    FirstScene(PathBuf),
}

/// `open.sh`, for the same build as this one: a normal launch ignores what tests set.
pub fn open_script() -> std::io::Result<Command> {
    let script = std::env::var_os("WORKBENCH_OPEN_SCRIPT").ok_or_else(|| std::io::Error::other("Lancez l’éditeur avec open.sh."))?;
    let mut command = crate::system::script(script.as_ref());
    command.args(cfg!(feature = "testing").then_some("--test"));
    Ok(command)
}

/// An `open.sh` that has not shown its window yet.
struct Opening {
    name: String,
    step: String,
}

pub(crate) struct Start {
    pub(crate) screen: Screen,
    pub(crate) projects: Vec<Project>,
    pub(crate) selected: Option<PathBuf>,
    search: Entity<InputState>,
    name: Entity<InputState>,
    /// The folder that will hold the new project's own folder.
    pub(crate) parent: PathBuf,
    renderer: Renderer,
    root: Root,
    git: bool,
    opening: Option<Opening>,
    pub(crate) error: String,
    log: Option<PathBuf>,
    pub(crate) opened: bool,
    focus: FocusHandle,
    /// Where each control was drawn, for the test.
    pub(crate) points: HashMap<SharedString, Point<Pixels>>,
    _subscriptions: [Subscription; 2],
}

/// `target` is `new`, the folder of a project without scenes, or nothing.
pub fn run(target: Option<OsString>) {
    let verify = verifying();
    if verify {
        shared::without_dock_icon();
        demo::start_without_view("start");
    }
    #[cfg(feature = "testing")]
    if crate::windowless() {
        if !verify {
            // Asked from the menu of a session: nobody could close it.
            eprintln!("Error: without a window, only a test can list the projects.");
            std::process::exit(1);
        }
        let host = crate::headless::Host::new(SIZE, None, prepare, |window, cx| Start::new(target, window, cx));
        println!("WORKBENCH WINDOW READY");
        host.run("START WINDOW closed");
    }
    gpui::Application::with_platform(crate::platform(verify)).run(move |cx: &mut App| {
        prepare(cx);
        cx.set_menus([
            Menu::new("GDSuite Workbench").items([MenuItem::action("Quitter GDSuite Workbench", Quit)]),
            Menu::new("Projet").items([MenuItem::action("Nouveau projet…", New), MenuItem::action("Ouvrir un projet…", Open)]),
        ]);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::centered(None, SIZE, cx))),
                window_min_size: Some(size(px(640.), px(480.))),
                titlebar: Some(gpui::TitlebarOptions { title: Some("GDSuite Workbench".into()), ..Default::default() }),
                focus: !verify,
                ..Default::default()
            },
            move |window, cx| cx.new(|cx| Start::new(target, window, cx)),
        )
        .detach();
        cx.on_window_closed(move |cx, _| {
            if cx.windows().is_empty() {
                demo::finish();
                cx.quit();
            }
        })
        .detach();
        if !verify {
            cx.activate(true);
        }
        println!("WORKBENCH WINDOW READY");
    });
}

fn prepare(cx: &mut App) {
    script::component::init(cx);
    let colors = &mut gpui_component::Theme::global_mut(cx).colors;
    let layout = layout::Layout::open(workspaces::settings_path(verifying()));
    theme::set(layout.colors());
    theme::set_own(layout.own());
    colors.foreground = rgb(theme::get().text).into();
    colors.muted_foreground = rgb(theme::get().disabled).into();
    let typing = format!("{CONTEXT} > Input");
    let key = |mac, other| if crate::keys::MAC { mac } else { other };
    cx.bind_keys([
        KeyBinding::new(key("cmd-q", "ctrl-q"), Quit, None),
        KeyBinding::new(key("cmd-w", "ctrl-w"), Quit, None),
        KeyBinding::new(key("cmd-n", "ctrl-n"), New, None),
        KeyBinding::new(key("cmd-o", "ctrl-o"), Open, None),
        KeyBinding::new("up", Previous, Some(&typing)),
        KeyBinding::new("down", Next, Some(&typing)),
        KeyBinding::new("escape", Back, Some(&typing)),
        KeyBinding::new("escape", Back, Some(CONTEXT)),
    ]);
}

impl Start {
    fn new(target: Option<OsString>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let opened = tabs::opened_projects(session_path().as_deref());
        let godot = home().map(|home| crate::system::godot_projects(&home));
        let projects = projects::recent(&opened, godot.as_deref());
        // New projects go next to the last one.
        let parent = projects
            .first()
            .and_then(|project| project.folder.parent().map(Path::to_path_buf))
            .or_else(home)
            .unwrap_or_else(|| "/".into());
        let screen = match target {
            None => Screen::Projects,
            Some(target) if target == "new" => Screen::New,
            Some(folder) => Screen::FirstScene(folder.into()),
        };
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Rechercher un projet"));
        let name = cx.new(|cx| InputState::new(window, cx).default_value("Nouveau projet"));
        let _subscriptions = [
            cx.subscribe_in(&search, window, |this, _, event, window, cx| match event {
                InputEvent::Change => {
                    this.selected = this.shown(cx).first().map(|project| project.folder.clone());
                    cx.notify();
                }
                InputEvent::PressEnter { .. } => this.open_selected(window, cx),
                _ => {}
            }),
            cx.subscribe_in(&name, window, |this, _, event, window, cx| match event {
                InputEvent::Change => {
                    this.error.clear();
                    cx.notify();
                }
                InputEvent::PressEnter { .. } => this.create(window, cx),
                _ => {}
            }),
        ];
        let mut start = Self {
            selected: projects.first().map(|project| project.folder.clone()),
            screen: screen.clone(),
            projects,
            search,
            name,
            parent,
            renderer: Renderer::default(),
            root: Root::default(),
            git: true,
            opening: None,
            error: String::new(),
            log: None,
            opened: false,
            focus: cx.focus_handle(),
            points: HashMap::new(),
            _subscriptions,
        };
        start.show(screen, window, cx);
        if verifying() {
            verify::start::verify(window, cx);
        }
        start
    }

    fn show(&mut self, screen: Screen, window: &mut Window, cx: &mut Context<Self>) {
        self.error.clear();
        self.points.clear();
        match &screen {
            Screen::Projects => self.search.update(cx, |search, cx| search.focus(window, cx)),
            Screen::New => self.name.update(cx, |name, cx| name.focus(window, cx)),
            Screen::FirstScene(_) => window.focus(&self.focus, cx),
        }
        self.screen = screen;
        cx.notify();
    }

    /// The projects whose name or folder holds every word of the search.
    pub(crate) fn shown(&self, cx: &App) -> Vec<Project> {
        let search = crate::search::normalize(&self.search.read(cx).value());
        let words: Vec<&str> = search.split_whitespace().collect();
        self.projects
            .iter()
            .filter(|project| {
                let text = crate::search::normalize(&format!("{} {}", project.name, project.folder.display()));
                words.iter().all(|word| text.contains(word))
            })
            .cloned()
            .collect()
    }

    fn step(&mut self, forward: bool, cx: &mut Context<Self>) {
        let shown = self.shown(cx);
        let current = shown.iter().position(|project| Some(&project.folder) == self.selected.as_ref());
        let next = match current {
            Some(index) if forward => (index + 1).min(shown.len() - 1),
            Some(index) => index.saturating_sub(1),
            None => 0,
        };
        self.selected = shown.get(next).map(|project| project.folder.clone());
        cx.notify();
    }

    fn open_selected(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let shown = self.shown(cx);
        if let Some(project) = shown.iter().find(|project| Some(&project.folder) == self.selected.as_ref()) {
            self.open_project(project.folder.clone(), window, cx);
        }
    }

    pub(crate) fn open_project(&mut self, folder: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let folder = match folder.real() {
            Ok(folder) if folder.join("project.godot").is_file() => folder,
            _ => {
                self.error = format!("Aucun projet Godot dans {}.", short(&folder));
                cx.notify();
                return;
            }
        };
        let last = tabs::last_scene(session_path().as_deref(), &folder);
        match projects::scene_to_open(&folder, last.as_deref()) {
            Some(scene) => self.open(folder, scene, window, cx),
            None => self.show(Screen::FirstScene(folder), window, cx),
        }
    }

    /// Asks macOS for a project: its folder, its `project.godot` or one of its scenes.
    fn choose_project(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.ask(true, "Ouvrir", window, cx, |this, path, window, cx| {
            let extension = path.extension().and_then(|extension| extension.to_str());
            if path.is_dir() {
                this.open_project(path, window, cx);
            } else if path.file_name().is_some_and(|name| name == "project.godot") {
                this.open_project(path.parent().expect("a file has a folder").to_path_buf(), window, cx);
            } else if extension == Some("tscn")
                && let Some(folder) = path.ancestors().skip(1).find(|folder| folder.join("project.godot").is_file())
            {
                let scene = path.strip_prefix(folder).expect("an ancestor").to_path_buf();
                this.open(folder.to_path_buf(), scene, window, cx);
            } else {
                this.error = "Choisissez le dossier d’un projet, son project.godot ou une scène .tscn.".into();
                cx.notify();
            }
        });
    }

    fn choose_parent(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.ask(false, "Choisir", window, cx, |this, path, _, cx| {
            this.parent = path;
            this.error.clear();
            cx.notify();
        });
    }

    fn ask(
        &mut self,
        files: bool,
        prompt: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Self, PathBuf, &mut Window, &mut Context<Self>) + 'static,
    ) {
        if self.opening.is_some() {
            return;
        }
        let options = gpui::PathPromptOptions { files, directories: true, multiple: false, prompt: Some(prompt.into()) };
        let answer = cx.prompt_for_paths(options);
        cx.spawn_in(window, async move |entity, cx| {
            if let Ok(Ok(Some(paths))) = answer.await
                && let Some(path) = paths.into_iter().next()
            {
                let _ = entity.update_in(cx, |this, window, cx| then(this, path, window, cx));
            }
        })
        .detach();
    }

    /// The folder the form creates.
    pub(crate) fn new_folder(&self, cx: &App) -> PathBuf {
        self.parent.join(projects::folder_name(&self.name.read(cx).value()))
    }

    fn create(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.opening.is_some() {
            return;
        }
        let name = self.name.read(cx).value().trim().to_owned();
        if name.is_empty() {
            self.error = "Donnez un nom au projet.".into();
            cx.notify();
            return;
        }
        let new = NewProject { folder: self.new_folder(cx), name, renderer: self.renderer, root: self.root, git: self.git };
        let icon = icons::path("DefaultProjectIcon")
            .ok_or_else(|| "L’icône des nouveaux projets est introuvable.".to_owned())
            .and_then(|path| std::fs::read(path.as_ref()).map_err(|error| error.to_string()));
        match icon.and_then(|icon| new.create(&icon)) {
            Ok(()) => self.open_project(new.folder, window, cx),
            Err(error) => {
                self.error = error;
                cx.notify();
            }
        }
    }

    fn create_first_scene(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Screen::FirstScene(folder) = self.screen.clone() else { return };
        match projects::create_first_scene(&folder, self.root) {
            Ok(scene) => self.open(folder, scene, window, cx),
            Err(error) => {
                self.error = error;
                cx.notify();
            }
        }
    }

    /// Starts the editor on a scene. Its output goes to a file: this window
    /// closes long before the editor does, and a pipe would close with it.
    fn open(&mut self, folder: PathBuf, scene: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        if self.opening.is_some() {
            return;
        }
        self.error.clear();
        let started = log_file().and_then(|(path, log)| {
            let child = open_script()?
                .args([folder.as_os_str(), scene.as_os_str()])
                .args(verifying().then(|| format!("start:{}", self.root.class())))
                // `open.sh` has just compiled the editor to show this window.
                .env("WORKBENCH_STEP", "prebuilt")
                .stdin(Stdio::null())
                .stdout(log.try_clone()?)
                .stderr(log)
                .spawn()?;
            Ok((path, child))
        });
        let (path, mut child) = match started {
            Ok(started) => started,
            Err(error) => {
                self.error = format!("Impossible d’ouvrir {}. {error}", short(&folder));
                cx.notify();
                return;
            }
        };
        let name = Project::read(&folder).map(|project| project.name).unwrap_or_else(|_| short(&folder));
        self.opening = Some(Opening { name, step: "Copie du projet…".into() });
        self.log = Some(path.clone());
        cx.notify();
        cx.spawn_in(window, async move |entity, cx| {
            loop {
                cx.background_executor().timer(Duration::from_millis(100)).await;
                let output = std::fs::read_to_string(&path).unwrap_or_default();
                let ended = child.try_wait().ok().flatten();
                // The test waits for the editor it opened to check itself and quit.
                let ready = !verifying() && ["WORKBENCH FIRST FRAME", "WORKBENCH WINDOW READY"].iter().any(|mark| output.contains(mark));
                let done = entity.update_in(cx, |this, window, cx| this.follow(&output, ready, ended, window, cx));
                if done.unwrap_or(true) {
                    break;
                }
            }
        })
        .detach();
    }

    /// Reads how far the editor is. Whether there is nothing more to follow.
    fn follow(&mut self, output: &str, ready: bool, ended: Option<std::process::ExitStatus>, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if ready || ended.is_some_and(|status| status.success()) {
            self.opened = true;
            window.remove_window();
            return true;
        }
        let Some(opening) = &mut self.opening else { return true };
        if ended.is_some() {
            // The last line that names an error, else the last one with words.
            let last = |wanted: fn(&str) -> bool| output.lines().rev().find(|line| wanted(line));
            let reason = last(|line| line.to_lowercase().contains("error"))
                .or_else(|| last(|line| line.contains(char::is_alphabetic)))
                .unwrap_or("Le lancement s’est arrêté.");
            if verifying() {
                println!("{output}");
            }
            self.error = format!("Impossible d’ouvrir {}. {reason}", opening.name);
            self.opening = None;
            cx.notify();
            return true;
        }
        let step = if output.contains("\nOuverture de ") {
            "Ouverture de la scène…"
        } else if output.contains("Importation de ") {
            "Importation par Godot… La première fois prend plus de temps."
        } else {
            "Copie du projet…"
        };
        if opening.step != step {
            opening.step = step.into();
            cx.notify();
        }
        false
    }
}

fn log_file() -> std::io::Result<(PathBuf, std::fs::File)> {
    let folder = crate::system::logs(&home().ok_or_else(|| std::io::Error::other("HOME manque."))?);
    std::fs::create_dir_all(&folder)?;
    // Only the user can read it, as with the launcher's own logs.
    let file = tempfile::Builder::new().prefix("launch.").suffix(".log").tempfile_in(folder)?;
    let (file, path) = file.keep().map_err(|error| error.error)?;
    Ok((path, file))
}

fn primary(label: &'static str) -> Div {
    theme::control(label, false)
        .px_3()
        .bg(rgb(theme::get().accent))
        .text_color(rgb(theme::get().accent_ink))
        .hover(|style| style.bg(rgb(theme::get().accent_hover)))
}

fn field(input: &Entity<InputState>) -> Div {
    div()
        .flex()
        .items_center()
        .h(theme::tall(32.))
        .rounded(crate::theme::medium())
        .border_1()
        .border_color(rgb(theme::get().border))
        .bg(rgb(theme::get().field))
        .child(Input::new(input).appearance(false))
}

fn labelled(label: &'static str, content: impl IntoElement) -> Div {
    div().flex().gap_4().child(div().w(px(120.)).flex_none().pt(px(5.)).text_color(rgb(theme::get().muted)).child(label)).child(
        div().flex_1().min_w_0().flex().flex_col().gap_1().child(content),
    )
}

fn note(text: impl Into<SharedString>) -> Div {
    div().text_size(theme::text(12.)).text_color(rgb(theme::get().muted)).child(text.into())
}

impl Start {
    /// Makes an element do something on a click, and lets the test find it.
    fn button(
        &self,
        name: impl Into<SharedString>,
        element: Div,
        cx: &mut Context<Self>,
        action: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) -> Stateful<Div> {
        let name = name.into();
        let entity = cx.weak_entity();
        element
            .relative()
            .id(name.clone())
            .children(verifying().then(|| hit_box(move |hitbox, cx| {
                let _ = entity.update(cx, |this, _| this.points.insert(name.clone(), hitbox.bounds.center()));
            })))
            .on_mouse_down(MouseButton::Left, cx.listener(move |this, _, window, cx| {
                // The window would take the keys from the field that the action focuses.
                window.prevent_default();
                if this.opening.is_none() {
                    action(this, window, cx);
                }
            }))
    }

    fn header(&self, title: impl Into<SharedString>, cx: &mut Context<Self>) -> Div {
        let bar = div()
            .flex()
            .flex_none()
            .items_center()
            .gap_2()
            .h(px(56.))
            .px_4()
            .bg(rgb(theme::get().chrome))
            .child(div().flex_1().min_w_0().truncate().text_size(theme::text(17.)).font_weight(gpui::FontWeight::SEMIBOLD).child(title.into()));
        if self.screen == Screen::Projects {
            bar.child(self.button("open", theme::control("Ouvrir un projet…", false), cx, Self::choose_project))
                .child(self.button("new", primary("Nouveau projet"), cx, |this, window, cx| this.show(Screen::New, window, cx)))
        } else {
            bar.child(self.button("back", theme::control("Retour aux projets", false), cx, |this, window, cx| {
                this.show(Screen::Projects, window, cx);
            }))
        }
    }

    fn row(&self, project: &Project, cx: &mut Context<Self>) -> Stateful<Div> {
        let palette = theme::get();
        let folder = project.folder.clone();
        let selected = self.selected.as_ref() == Some(&folder);
        let icon = project.icon.clone().or_else(|| icons::path("DefaultProjectIcon").map(|path| PathBuf::from(path.as_ref())));
        let row = div()
            .flex()
            .flex_none()
            .items_center()
            .gap_3()
            .h(px(ROW))
            .px_3()
            .rounded(crate::theme::medium())
            .cursor_pointer()
            .when(selected, |row| row.bg(rgb(palette.selected)))
            .when(!selected, |row| row.hover(|style| style.bg(rgb(palette.control))))
            .children(icon.map(|icon| img(icon).size(px(36.)).flex_none()))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(div().truncate().child(project.name.clone()))
                    .child(note(short(&project.folder)).truncate()),
            )
            .children(project.version.clone().map(|version| {
                let color = if project.other_version() { palette.warning } else { palette.muted };
                div()
                    .id(SharedString::from(format!("version:{}", folder.display())))
                    .flex_none()
                    .text_size(theme::text(12.))
                    .text_color(rgb(color))
                    .child(format!("Godot {version}"))
                    .when(project.other_version(), |label| {
                        label.tooltip(theme::hint("Workbench utilise Godot 4.8 : une scène enregistrée ici prend le format de cette version."))
                    })
            }));
        let name = format!("project:{}", project.folder.file_name().unwrap_or_default().to_string_lossy());
        let clicked = project.folder.clone();
        self.button(name, row, cx, move |this, _, cx| {
            this.selected = Some(clicked.clone());
            cx.notify();
        })
        .on_click(cx.listener(move |this, event: &gpui::ClickEvent, window, cx| {
            if event.click_count() == 2 {
                this.open_project(folder.clone(), window, cx);
            }
        }))
    }

    fn list(&self, cx: &mut Context<Self>) -> Div {
        let shown = self.shown(cx);
        let empty = match (self.projects.is_empty(), shown.is_empty()) {
            (true, _) => Some("Aucun projet récent. Créez-en un, ou ouvrez le dossier d’un projet Godot."),
            (false, true) => Some("Aucun projet ne correspond à cette recherche."),
            _ => None,
        };
        let can_open = self.selected.is_some() && !shown.is_empty();
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .child(div().flex_none().p_4().pb_2().child(field(&self.search)))
            .child(
                div()
                    .id("projects")
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .px_4()
                    .children(empty.map(|text| note(text).p_3()))
                    .children(shown.iter().map(|project| self.row(project, cx))),
            )
            .child(
                div().flex().flex_none().justify_end().p_4().child(if can_open {
                    self.button("open-selected", primary("Ouvrir"), cx, Self::open_selected)
                } else {
                    theme::action("Ouvrir", false).id("open-selected")
                }),
            )
    }

    fn roots(&self, cx: &mut Context<Self>) -> Div {
        div().flex().gap_1().children(Root::ALL.map(|root| {
            self.button(format!("root:{}", root.class()), theme::control(root.label(), self.root == root), cx, move |this, _, cx| {
                this.root = root;
                cx.notify();
            })
        }))
    }

    fn form(&self, cx: &mut Context<Self>) -> Div {
        let renderers = div().flex().gap_1().children(Renderer::ALL.map(|renderer| {
            let button = theme::control(renderer.label(), self.renderer == renderer);
            self.button(format!("renderer:{}", renderer.label()), button, cx, move |this, _, cx| {
                this.renderer = renderer;
                cx.notify();
            })
        }));
        let git = [(true, "Oui"), (false, "Non")].map(|(value, label)| {
            self.button(format!("git:{value}"), theme::control(label, self.git == value), cx, move |this, _, cx| {
                this.git = value;
                cx.notify();
            })
        });
        let place = div()
            .flex()
            .items_center()
            .gap_2()
            .child(div().min_w_0().truncate().child(short(&self.parent)))
            .child(self.button("parent", theme::control("Choisir…", false), cx, Self::choose_parent));
        div()
            .flex()
            .flex_col()
            .flex_1()
            .gap_5()
            .p_6()
            .child(labelled("Nom", field(&self.name)))
            .child(labelled("Emplacement", place).child(div()))
            .child(labelled("", note(format!("Le projet sera créé dans {}", short(&self.new_folder(cx))))).mt(px(-16.)))
            .child(labelled("Moteur de rendu", div().flex().flex_col().gap_1().child(renderers).child(note(self.renderer.description()))))
            .child(labelled("Première scène", self.roots(cx)))
            .child(labelled(
                "Fichiers pour Git",
                div().flex().flex_col().gap_1().child(div().flex().gap_1().children(git)).child(note("Un .gitignore et un .gitattributes, comme ceux de Godot.")),
            ))
            .child(div().flex_1())
            .child(div().flex().justify_end().child(self.button("create", primary("Créer et ouvrir"), cx, Self::create)))
    }

    fn first_scene(&self, folder: &Path, cx: &mut Context<Self>) -> Div {
        div()
            .flex()
            .flex_col()
            .flex_1()
            .gap_5()
            .p_6()
            .child(format!("{} n’a pas encore de scène. Choisissez la première : elle sera créée dans main.tscn.", short(folder)))
            .child(labelled("Première scène", self.roots(cx)))
            .child(div().flex_1())
            .child(div().flex().justify_end().child(self.button("create-scene", primary("Créer et ouvrir"), cx, Self::create_first_scene)))
    }

    fn progress(opening: &Opening) -> Div {
        div()
            .flex()
            .flex_col()
            .flex_1()
            .items_center()
            .justify_center()
            .gap_2()
            .child(div().text_size(theme::text(17.)).child(format!("Ouverture de {}", opening.name)))
            .child(note(opening.step.clone()))
    }
}

impl Render for Start {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = theme::get();
        let (title, body) = match (&self.opening, self.screen.clone()) {
            (Some(opening), _) => (None, Self::progress(opening)),
            (None, Screen::Projects) => (Some("Projets"), self.list(cx)),
            (None, Screen::New) => (Some("Nouveau projet"), self.form(cx)),
            (None, Screen::FirstScene(folder)) => (Some("Première scène"), self.first_scene(&folder, cx)),
        };
        let header = title.map(|title| self.header(title, cx));
        let log = self.log.clone().filter(|_| !self.error.is_empty());
        div()
            .key_context(CONTEXT)
            .track_focus(&self.focus)
            .on_action(cx.listener(|_, _: &Quit, window, _| window.remove_window()))
            .on_action(cx.listener(|this, _: &New, window, cx| {
                if this.opening.is_none() {
                    this.show(Screen::New, window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &Open, window, cx| this.choose_project(window, cx)))
            .on_action(cx.listener(|this, _: &Previous, _, cx| this.step(false, cx)))
            .on_action(cx.listener(|this, _: &Next, _, cx| this.step(true, cx)))
            .on_action(cx.listener(|this, _: &Back, window, cx| {
                if this.opening.is_none() && this.screen != Screen::Projects {
                    this.show(Screen::Projects, window, cx);
                }
            }))
            .flex()
            .flex_col()
            .size_full()
            .bg(rgb(palette.panel))
            .text_color(rgb(palette.text))
            .text_size(theme::text(14.))
            .children(header)
            .child(body)
            .when(!self.error.is_empty(), |window| {
                window.child(
                    div()
                        .flex()
                        .flex_none()
                        .items_center()
                        .gap_2()
                        .px_4()
                        .py_2()
                        .bg(rgb(palette.chrome))
                        .child(div().flex_1().min_w_0().text_color(rgb(palette.error)).child(self.error.clone()))
                        .children(log.map(|log| {
                            self.button("log", theme::control("Voir le journal", false), cx, move |_, _, cx| cx.open_with_system(&log))
                        })),
                )
            })
    }
}
