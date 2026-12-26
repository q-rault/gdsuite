//! The screens that `check.sh layout` looks at.

use super::reach::{Look, Problem};
use super::{Known, Report, Kind, Named};
use crate::commands::{Command, ProfileId};
use crate::external::Newer;
use crate::headless::Host;
use crate::layout::Panel;
use crate::{Workbench, panel_menus};
use gpui::{Bounds, Hitbox, MouseButton, Pixels, px, size};
use std::collections::BTreeMap;
use std::path::Path;

/// The smallest window that macOS allows, a new one, and a full screen.
const SIZES: [(f32, f32); 3] = [crate::SMALLEST, (1240., 760.), (1728., 1080.)];

/// The two interfaces whose menus and dialogs are opened. The others are
/// presets: only their panels differ.
const INTERFACES: [ProfileId; 2] = [ProfileId::Godot, ProfileId::Workbench];

const NODE: &str = "ExtraFloor1";
const OTHER_NODE: &str = "ExtraFloor2";
/// Its size and its offset are three numbers in a row.
const NUMBERS: &str = "Reflection1";
const NODE_MENU: &str = "node menu";
/// It takes more than one node.
const RENAME: &str = "rename nodes";

impl Named for Workbench {
    fn controls(&mut self) -> &mut BTreeMap<String, Hitbox> {
        &mut self.test.probes
    }

    fn parts(&self) -> Vec<(String, Bounds<Pixels>)> {
        self.workspace_controls.areas.borrow().iter().map(|&(panel, bounds)| (format!("the panel {panel:?}"), bounds)).collect()
    }

    fn native(&self) -> Option<Bounds<Pixels>> {
        (self.panel_shown(Panel::Viewport) && !self.covered).then_some(self.view)
    }

    /// Names, values, code and paths of the project that is open. Numbers
    /// are short: they must show.
    fn own_text(&self, place: &str, text: &str) -> bool {
        const PLACES: [&str; 11] = [
            "row:",
            "file:",
            "document:",
            "method:",
            "script:file:",
            "shader:file:",
            "prop:",
            "godot:title",
            "the panel Output",
            "the panel Script",
            "the panel Shader",
        ];
        let path = text.starts_with("res://") || (!text.contains(' ') && [".tscn", ".tres", ".gd"].iter().any(|end| text.ends_with(end)));
        let number = place.starts_with("prop:") && text.starts_with(|c: char| c.is_ascii_digit() || c == '-');
        path || (PLACES.iter().any(|kind| place.starts_with(kind)) && !number)
    }
}

type Open = Box<dyn Fn(&mut Host<Workbench>) -> Result<(), String>>;

/// Something that opens over the panels, or between them.
struct Surface {
    name: String,
    /// Where it opens from.
    panel: Panel,
    open: Open,
}

fn surface(name: impl Into<String>, panel: Panel, open: impl Fn(&mut Host<Workbench>) -> Result<(), String> + 'static) -> Surface {
    Surface { name: name.into(), panel, open: Box::new(open) }
}

fn command(name: &str, panel: Panel, command: Command) -> Surface {
    surface(name, panel, move |host| {
        host.command(command);
        Ok(())
    })
}

fn surfaces(profile: ProfileId) -> Vec<Surface> {
    let tree = Panel::Scene;
    let view = Panel::Viewport;
    let mut surfaces = vec![
        command("layouts", view, Command::Layouts),
        surface("layouts, all choices", view, |host| {
            host.with(|this, _, _| this.workspace_controls.parts = true);
            host.command(Command::Layouts);
            Ok(())
        }),
        command("search", view, Command::Search),
        command("quick open", view, Command::QuickOpen),
        command("snapping", view, Command::SnapSettings),
        command("daylight", view, Command::DaylightSettings),
        command("add a node", view, Command::AddNode),
        command("create a node", tree, Command::CreateNode),
        surface(RENAME, tree, |host| {
            host.with(|this, _, cx| this.open_batch_rename(cx));
            Ok(())
        }),
        surface("newer files", view, |host| {
            host.with(|this, _, _| this.external.asked = Some(vec![Newer { file: "stage/stage.tscn".into(), edited: true }, Newer { file: "stage/stage.gd".into(), edited: false }]));
            Ok(())
        }),
        surface("silent preview", view, |host| {
            host.with(|this, _, _| this.revival.silent = true);
            Ok(())
        }),
        surface(NODE_MENU, tree, |host| {
            let first = host.edge("row:", false)?;
            host.menu(&first)
        }),
        surface(format!("{NODE_MENU}, last row"), tree, |host| {
            let last = host.edge("row:", true)?;
            host.menu(&last)
        }),
        surface("file menu", Panel::Files, |host| {
            let last = host.edge("file:", true)?;
            host.menu(&last)
        }),
        surface("files, order", Panel::Files, |host| host.press("files-sort")),
    ];
    if profile != ProfileId::Godot {
        surfaces.push(surface("files, favorites", Panel::Files, |host| host.press("files-favorites")));
    }
    for panel in Panel::ALL {
        for (index, (name, _)) in panel_menus::menus(panel).iter().enumerate() {
            // Godot's scripts have menus of their own.
            if profile == ProfileId::Godot && matches!(panel, Panel::Script | Panel::Shader) {
                continue;
            }
            surfaces.push(surface(format!("{panel:?} › {name}"), panel, move |host| {
                host.with(|this, _, _| this.header_menu = Some((panel, index)));
                Ok(())
            }));
        }
        surfaces.push(surface(format!("panel menu, {panel:?}"), panel, move |host| {
            let corner = host.with(|this, _, _| this.workspace_controls.areas.borrow().iter().find(|(shown, _)| *shown == panel).map(|(_, bounds)| bounds.top_right()));
            let at = corner.ok_or("the panel is not shown")? - gpui::point(px(12.), px(-12.));
            host.with(|this, _, cx| this.open_panel_menu(panel, at, cx));
            Ok(())
        }));
    }
    if profile == ProfileId::Godot {
        for (panel, tag) in [(Panel::Script, "script"), (Panel::Shader, "shader")] {
            for menu in ["Fichier", "Édition", "Rechercher", "Atteindre", "Débogage", "zoom", "indentation"] {
                if (tag, menu) != ("shader", "Débogage") {
                    surfaces.push(surface(format!("{tag} › {menu}"), panel, move |host| host.press(&format!("{tag}:{menu}"))));
                }
            }
        }
        for (menu, more) in [("Fichier", "Ouvrir un fichier récent"), ("Édition", "Ligne"), ("Édition", "Repli"), ("Atteindre", "Signets"), ("Atteindre", "Points d’arrêt")] {
            surfaces.push(surface(format!("script › {menu} › {more}"), Panel::Script, move |host| {
                host.press(&format!("script:{menu}"))?;
                host.press(&format!("script:menu:{more}"))
            }));
        }
    }
    surfaces
}

impl Host<Workbench> {
    fn command(&mut self, command: Command) {
        let focus = self.with(|this, _, _| this.focus.clone());
        self.act(|window, cx| focus.dispatch_action(&crate::commands::RunCommand(command), window, cx));
    }

    fn press(&mut self, name: &str) -> Result<(), String> {
        self.click(name, MouseButton::Left)
    }

    fn menu(&mut self, name: &str) -> Result<(), String> {
        self.click(name, MouseButton::Right)
    }

    /// The first or the last control of this kind that shows whole: a menu has the least room there.
    fn edge(&mut self, kind: &str, last: bool) -> Result<String, String> {
        self.draw();
        self.with(|this, _, _| {
            let whole = |hitbox: &&Hitbox| hitbox.bounds.intersect(&hitbox.content_mask.bounds) == hitbox.bounds;
            let mut shown: Vec<_> = this.test.probes.iter().filter(|(name, hitbox)| name.starts_with(kind) && whole(hitbox)).collect();
            shown.sort_by(|(_, a), (_, b)| f32::from(a.top()).total_cmp(&f32::from(b.top())));
            let found = if last { shown.last() } else { shown.first() };
            found.map(|(name, _)| (*name).clone()).ok_or(format!("no {kind} is drawn whole"))
        })
    }

    /// Closes what the last screen opened.
    fn close(&mut self) {
        self.with(|this, _, _| {
            this.external.asked = None;
            this.revival.silent = false;
            this.header_menu = None;
            this.context_menu = None;
            this.files.menu = None;
            this.snapping_shown = false;
            this.daylight_shown = false;
            this.add_palette = false;
            this.command_search = None;
            this.node_classes.dialog = None;
            this.tree_tools.renaming = None;
            this.number_input = None;
            this.workspace_controls.parts = false;
            this.workspace_controls.close_menus();
            this.script.close_menu();
        });
    }

    fn resize(&mut self, (width, height): (f32, f32)) {
        self.act(|window, _| window.resize(size(px(width), px(height))));
        self.cx.simulate_window_scale_factor_change(self.window.into(), crate::session::SCALE);
    }

    /// Every screen, and what is wrong there: the text for a person, whether
    /// it passes, and the list as it would be if all of it was known.
    pub(crate) fn check_layout(&mut self, known: &str) -> Result<(String, bool, String), String> {
        let known: Known = serde_json::from_str(known).map_err(|error| format!("the known list cannot be read: {error}"))?;
        let mut report = Report::default();
        self.prepare_visit()?;
        for profile in ProfileId::ALL {
            self.command(Command::Profile(profile));
            for room in SIZES {
                self.resize(room);
                let place = format!("{profile:?} {}×{}", room.0, room.1);
                self.choose(1)?;
                self.visit_panels(&place, &mut report)?;
                if INTERFACES.contains(&profile) {
                    self.visit_surfaces(profile, &place, &mut report)?;
                }
            }
        }
        let (text, passes) = report.against(&known);
        let list = serde_json::to_string_pretty(&report.as_known(&known)).expect("JSON");
        Ok((text, passes, list + "\n"))
    }

    /// The same scene, scripts and selection every time, once all that they start has ended.
    fn prepare_visit(&mut self) -> Result<(), String> {
        for file in ["stage/skybox.gdshader", "stage/stage.gd", "player/player.gd"] {
            self.with(|this, _, cx| {
                let path = this.files.root().join(Path::new(file));
                this.open_script(&path, cx);
            });
            self.wait()?;
        }
        self.choose(1)?;
        // Each panel reads its files the first time it shows.
        for panel in Panel::ALL {
            self.with(|this, _, cx| this.reveal_panel(panel, cx));
            self.wait()?;
        }
        Ok(())
    }

    /// One node or two: a menu that was opened over another one chose that one.
    fn choose(&mut self, count: usize) -> Result<(), String> {
        if self.with(|this, _, _| this.selected_paths.len() == count && this.selected_paths.iter().any(|path| path.ends_with(NODE))) {
            return Ok(());
        }
        self.select(&[NODE, OTHER_NODE][..count])
    }

    fn select(&mut self, nodes: &[&str]) -> Result<(), String> {
        self.wait()?;
        for (index, node) in nodes.iter().enumerate() {
            self.with(|this, _, _| this.select(node, index > 0));
            self.wait()?;
        }
        let chosen = self.with(|this, _, _| this.selected_paths.clone());
        (chosen.len() == nodes.len()).then_some(()).ok_or(format!("{chosen:?} is chosen instead of {nodes:?}"))
    }

    fn wait(&mut self) -> Result<(), String> {
        self.settle().then_some(()).ok_or("Godot did not finish in time".into())
    }

    fn show(&mut self, panel: Panel) -> Result<(), String> {
        self.command(Command::ResetLayout);
        self.with(|this, _, cx| this.reveal_panel(panel, cx));
        // Some panels ask Godot what they show, once they are drawn.
        self.draw();
        self.wait()?;
        // It tells what happened before.
        self.with(|this, _, _| this.status.clear());
        Ok(())
    }

    fn visit_panels(&mut self, place: &str, report: &mut Report) -> Result<(), String> {
        for panel in Panel::ALL {
            self.show(panel)?;
            let look = self.look();
            let problems = self.problems(&look, None);
            report.seen(place, &format!("panel {panel:?}"), &look, problems);
        }
        // Its fields are not those of the first node.
        self.select(&[NUMBERS])?;
        self.show(Panel::Inspector)?;
        let look = self.look();
        let problems = self.problems(&look, None);
        report.seen(place, &format!("panel Inspector, {NUMBERS}"), &look, problems);
        self.choose(1)
    }

    fn visit_surfaces(&mut self, profile: ProfileId, place: &str, report: &mut Report) -> Result<(), String> {
        let mut surfaces = surfaces(profile);
        surfaces.sort_by_key(|surface| Panel::ALL.iter().position(|panel| *panel == surface.panel));
        let mut shown = None;
        for surface in surfaces {
            self.choose(if surface.name == RENAME { 2 } else { 1 })?;
            // The last one closed: the panel is as it was.
            if shown.replace(surface.panel) != Some(surface.panel) {
                self.show(surface.panel)?;
            }
            self.with(|this, _, _| this.status.clear());
            if surface.name.starts_with(NODE_MENU) {
                // It also chooses the node: what that changes is not the menu's.
                _ = (surface.open)(self);
                self.wait()?;
                self.close();
            }
            let base = self.look();
            let opened = (surface.open)(self);
            self.wait()?;
            let look = self.look();
            let new = look.since(&base);
            let nothing = new.controls.is_empty() && new.words.is_empty();
            let missing = match opened {
                Err(error) => Some(error),
                Ok(()) if nothing => Some("nothing new shows".to_owned()),
                Ok(()) => None,
            };
            let problems = match missing {
                Some(detail) => vec![Problem { control: format!("the menu “{}”", surface.name), kind: Kind::NotOpened, serious: true, detail, bounds: Bounds::default() }],
                None => self.problems(&look, Some(&base)),
            };
            report.seen(place, &surface.name, &look, problems);
            self.close();
        }
        Ok(())
    }
}

impl Report {
    fn seen(&mut self, place: &str, screen: &str, look: &Look, problems: Vec<Problem>) {
        self.visited.screens += 1;
        self.visited.controls += look.controls.len();
        // Godot says more or less, depending on how fast it goes.
        self.visited.texts += look.words.iter().filter(|words| look.part(words.bounds.center()) != Some("the panel Output")).count();
        self.add(place, screen, problems);
    }
}
