//! The screens that `check.sh layout` looks at.

use super::reach::{Look, Problem};
use super::{Kind, Known, Named, Report, Screens};
use crate::commands::{Command, ProfileId};
use crate::external::Newer;
use crate::headless::Host;
use crate::layout::Panel;
use crate::theme::TextSize;
use crate::{Workbench, panel_menus};
use gpui::{Bounds, Hitbox, MouseButton, Pixels, Point, px, size};
use std::collections::BTreeMap;
use std::path::Path;
use std::time::{Duration, Instant};

/// The smallest window that macOS allows, a new one, and a full screen.
const SIZES: [(f32, f32); 3] = [crate::SMALLEST, USUAL, (1728., 1080.)];
const USUAL: (f32, f32) = (1240., 760.);

/// The two interfaces whose menus and dialogs are opened. The others are
/// presets: only their panels differ.
const INTERFACES: [ProfileId; 2] = [ProfileId::Godot, ProfileId::Workbench];

/// The panels whose header has a detail, or a menu beside it.
const DETAILED: [Panel; 9] = [Panel::Scene, Panel::Inspector, Panel::Nodes, Panel::Compare, Panel::Groups, Panel::Animation, Panel::Script, Panel::Shader, Panel::Search];
/// It starts with a number, which is never cut.
const DETAIL: &str = "1234 résultats dans 56 fichiers, en lecture seule";
/// From the narrowest panel that a drag leaves open.
const NARROW: [f32; 5] = [crate::layout::CLOSES, 90., 110., 130., 180.];
/// All the properties of a node show.
const TALL: f32 = 2400.;
/// All of a header shows.
const WIDE: f32 = 600.;
/// More than `1234…` needs.
const LEGIBLE: Pixels = px(45.);

const NODE: &str = "ExtraFloor1";
const OTHER_NODE: &str = "ExtraFloor2";
/// Its size and its offset are three numbers in a row.
const NUMBERS: &str = "Reflection1";
/// Of the resources that Godot 4.8 can create.
const LONGEST_CLASS: &str = "VisualShaderNodeParticleMultiplyByAxisAngle";
const CLASS_FILTER: &str = "filter:Filtrer les classes";
const NEW_RESOURCE: &str = "a new resource";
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
        (self.panel_shown(Panel::Viewport) && self.covered.is_none()).then_some(self.view)
    }

    /// None is needed: the parts that take their own clicks leave the middle of
    /// their control free, or are not named.
    fn own_part(_: &str, _: &str) -> bool {
        false
    }

    /// Names, values, code and paths of the project that is open. Numbers
    /// are short: they must show.
    ///
    /// The detail of a panel's header may be a sentence, and `detail:` is only
    /// drawn with a tooltip that gives it whole. Some of it must show.
    ///
    /// Three texts of the editor are cut in Godot's too, and whole in a tooltip:
    /// the name of a property, which has half of the Inspector's width, the class
    /// of a new resource, and the hint of an empty field. `name:` and `new:` are
    /// only drawn with that tooltip, and `hint:` only while the field is empty.
    fn own_text(&self, place: &str, text: &str) -> bool {
        const PLACES: [&str; 17] = [
            "row:",
            "file:",
            "document:",
            "method:",
            "script:file:",
            "shader:file:",
            "script:code",
            "shader:code",
            "prop:",
            "name:",
            "new:",
            "hint:",
            "detail:",
            "godot:title",
            "the panel Output",
            "the panel Script",
            "the panel Shader",
        ];
        let path = text.starts_with("res://") || (!text.contains(' ') && [".tscn", ".tres", ".gd"].iter().any(|end| text.ends_with(end)));
        let number = place.starts_with("prop:") && text.starts_with(|c: char| c.is_ascii_digit() || c == '-');
        let hint = place == "debug:expression" && self.expression_hint(text);
        path || hint || (PLACES.iter().any(|kind| place.starts_with(kind)) && !number)
    }
}

type Open = Box<dyn Fn(&mut Host<Workbench>) -> Result<(), String>>;

/// Something that opens over the panels, or between them.
struct Surface {
    name: String,
    /// Where it opens from.
    panel: Panel,
    /// As a person does: clicks on named controls, or the command of a
    /// shortcut when nothing on the screen opens it.
    open: Open,
    /// Through the state, faster, for the sizes other than `USUAL`.
    quick: Option<Open>,
    /// Whether Godot may have to answer before all of it shows.
    waits: bool,
    /// The controls that show once it is open, and only then.
    shows: Vec<String>,
}

impl Surface {
    fn new(name: impl Into<String>, panel: Panel, shows: &[&str], open: impl Fn(&mut Host<Workbench>) -> Result<(), String> + 'static) -> Self {
        Self { name: name.into(), panel, open: Box::new(open), quick: None, waits: true, shows: shows.iter().map(|&name| name.into()).collect() }
    }

    fn click(name: impl Into<String>, panel: Panel, openers: &[&str], shows: &[&str]) -> Self {
        let openers: Vec<String> = openers.iter().map(|&name| name.into()).collect();
        Self::new(name, panel, shows, move |host| openers.iter().try_for_each(|opener| host.press(opener)))
    }

    /// No control opens it, only a shortcut or the search of commands.
    fn command(name: &str, panel: Panel, command: Command, shows: &[&str]) -> Self {
        Self::new(name, panel, shows, move |host| {
            host.command(command);
            Ok(())
        })
    }

    /// Nothing that a person does opens it: `_why` says what does. The next
    /// answer of Godot can close it.
    fn state_only(name: &str, panel: Panel, _why: &str, shows: &[&str], open: impl Fn(&mut Workbench) + 'static) -> Self {
        let surface = Self::new(name, panel, shows, move |host| {
            host.with(|this, _, _| open(this));
            Ok(())
        });
        Self { waits: false, ..surface }
    }

    fn quick(mut self, open: impl Fn(&mut Host<Workbench>) -> Result<(), String> + 'static) -> Self {
        self.quick = Some(Box::new(open));
        self
    }
}

fn surfaces(profile: ProfileId) -> Vec<Surface> {
    let godot = profile == ProfileId::Godot;
    let (tree, view, files) = (Panel::Scene, Panel::Viewport, Panel::Files);
    const MENU: &[&str] = &["floating:context-menu"];
    let mut surfaces = vec![
        Surface::click("layouts", view, &["space:layouts"], &["floating:layouts", "look:parts"]),
        Surface::click("layouts, all choices", view, &["space:layouts", "look:parts"], &["floating:layouts", "style:Godot"]),
        Surface::command("search", view, Command::Search, &["search:Rechercher une commande…"]),
        Surface::command("quick open", view, Command::QuickOpen, &["search:Nom du fichier…"]),
        Surface::command("snapping", view, Command::SnapSettings, &["snap:position"]),
        Surface::click("daylight", view, &["daylight:DaylightSettings"], &["daylight-panel"]),
        if godot {
            Surface::click("add a node", tree, &["godot:Ajouter un nœud…"], &["floating:create", "create:create"])
        } else {
            Surface::click("add a node", view, &["toolbar:add-node"], &["add-palette"])
        },
        Surface::command("create a node", tree, Command::CreateNode, &["floating:create", "create:create"]),
        Surface::command(RENAME, tree, Command::BatchRename, &["floating:rename"]),
        Surface::state_only("newer files", view, "another program has to change open files", &["floating:newer-files"], |this| {
            this.external.asked = Some(vec![Newer { file: "stage/stage.tscn".into(), edited: true }, Newer { file: "stage/stage.gd".into(), edited: false }]);
        }),
        Surface::state_only("silent preview", view, "Godot has to stop answering for several seconds", &["banner:restart"], |this| this.revival.silent = true),
        Surface::new("a proposal", view, &["agent:access", "agent:card", "agent:before", "agent:after", "agent:refuse", "agent:accept"], |host| {
            host.command(Command::AgentAccess);
            host.with(|this, _, _| {
                // As before any other screen: a status may be cut.
                this.status.clear();
                this.show_long_proposal(NODE, false)
            })
        }),
        Surface::new("a stale proposal", view, &["agent:access", "agent:card", "agent:close"], |host| {
            host.command(Command::AgentAccess);
            host.with(|this, _, _| {
                // As before any other screen: a status may be cut.
                this.status.clear();
                this.show_long_proposal(NODE, true)
            })
        }),
        Surface::new(NODE_MENU, tree, MENU, |host| {
            let first = host.edge("row:", false)?;
            host.menu(&first)
        }),
        Surface::new(format!("{NODE_MENU}, last row"), tree, MENU, |host| {
            let last = host.edge("row:", true)?;
            host.menu(&last)
        }),
        Surface::new("file menu", files, MENU, |host| {
            let last = host.edge("file:", true)?;
            host.menu(&last)
        }),
        Surface::click("files, order", files, &["files-sort"], &["floating:files", "files:menu:Relire les fichiers du projet"]),
    ];
    // Through the state: no node of the scene has an empty slot with a long list.
    surfaces.push(Surface {
        waits: false,
        ..Surface::new(NEW_RESOURCE, Panel::Inspector, &[CLASS_FILTER, "new:mesh:BoxMesh", &format!("new:mesh:{LONGEST_CLASS}")], |host| {
            host.with(|this, _, _| this.list_test_classes("mesh", ["BoxMesh", LONGEST_CLASS]));
            Ok(())
        })
    });
    if !godot {
        surfaces.push(Surface::click("files, favorites", files, &["files-favorites"], &["floating:files"]));
    }
    for panel in Panel::ALL {
        for (index, (name, commands)) in panel_menus::menus(panel).iter().enumerate() {
            // Godot's scripts have menus of their own.
            if godot && matches!(panel, Panel::Script | Panel::Shader) {
                continue;
            }
            let opener = if godot && panel == tree { "godot:scene-menu".to_owned() } else { format!("header:{panel:?}:{name}") };
            let entries: Vec<String> = commands.iter().map(|command| format!("header-entry:{}", command.label())).collect();
            let surface = Surface::click(format!("{panel:?} › {name}"), panel, &[&opener], &[]).quick(move |host| {
                host.with(|this, _, _| this.header_menu = Some((panel, index)));
                Ok(())
            });
            surfaces.push(Surface { shows: entries, ..surface });
        }
        // In Godot's interface, only the panels of a dock have a button for this menu.
        if godot && !matches!(panel, Panel::Scene | Panel::Import | Panel::Files | Panel::History | Panel::Inspector | Panel::Groups) {
            continue;
        }
        let opener = if godot { format!("dock-menu:{}", panel.godot_label()) } else { format!("grip:{panel:?}") };
        surfaces.push(Surface::click(format!("panel menu, {panel:?}"), panel, &[&opener], &["floating:panel-menu", "panel-menu:menu:Masquer ce panneau"]).quick(move |host| {
            let corner = host.with(|this, _, _| this.workspace_controls.areas.borrow().iter().find(|(shown, _)| *shown == panel).map(|(_, bounds)| bounds.top_right()));
            let at = corner.ok_or("the panel is not shown")? - gpui::point(px(12.), px(-12.));
            host.with(|this, _, cx| this.open_panel_menu(panel, at, cx));
            Ok(())
        }));
    }
    if godot {
        let menus = [
            ("Fichier", ["Nouveau script…", "Nouveau shader…"]),
            ("Édition", ["Annuler", "Annuler"]),
            ("Rechercher", ["Suivant", "Suivant"]),
            ("Atteindre", ["Atteindre la ligne…", "Atteindre la ligne…"]),
            ("Débogage", ["Continuer", ""]),
            ("zoom", ["100 %", "100 %"]),
            ("indentation", ["Convertir en espaces", "Convertir en espaces"]),
        ];
        for (index, (panel, tag)) in [(Panel::Script, "script"), (Panel::Shader, "shader")].into_iter().enumerate() {
            for (menu, first) in menus.iter().filter(|(_, first)| !first[index].is_empty()) {
                surfaces.push(Surface::click(format!("{tag} › {menu}"), panel, &[&format!("{tag}:{menu}")], &[&format!("floating:{tag}"), &format!("{tag}:menu:{}", first[index])]));
            }
        }
        // “Indentation” is the menu of the bar at the bottom. “Changer la casse” needs a selection.
        for (menu, more, first) in [
            ("Fichier", "Ouvrir un fichier récent", "stage/stage.gd"),
            ("Édition", "Ligne", "Joindre les lignes"),
            ("Édition", "Repli", "Replier toutes les lignes"),
            ("Atteindre", "Signets", "Signet suivant"),
            ("Atteindre", "Points d’arrêt", "Point d’arrêt suivant"),
        ] {
            let openers = [format!("script:{menu}"), format!("script:menu:{more}")];
            surfaces.push(Surface::click(format!("script › {menu} › {more}"), Panel::Script, &[&openers[0], &openers[1]], &["floating:script", &format!("script:menu:{first}")]));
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
        self.bring(name)?;
        self.click(name, MouseButton::Left)
    }

    /// Clicks on the arrow of a row of tabs or menus until it shows this one.
    fn bring(&mut self, name: &str) -> Result<(), String> {
        for _ in 0..12 {
            let Some(arrow) = self.with(|this, _, _| this.test.arrow_to(name)) else { break };
            self.click(&arrow, MouseButton::Left)?;
            self.draw();
        }
        Ok(())
    }

    /// In the smallest window, a property and what opens under it may be past the bottom of the Inspector.
    fn scroll_inspector_to(&mut self, name: &str, under: Pixels) -> Result<(), String> {
        self.draw();
        self.with(|this, _, _| {
            let hitbox = this.test.probes.get(name).ok_or(format!("{name} is not drawn"))?;
            let hidden = hitbox.bounds.bottom() + under - this.properties.scroll.bounds().bottom();
            if hidden > px(0.) {
                let offset = this.properties.scroll.offset();
                this.properties.scroll.set_offset(offset - gpui::point(px(0.), hidden));
            }
            Ok(())
        })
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
    fn close(&mut self) -> Result<(), String> {
        if self.with(|this, _, _| this.agent_allowed()) {
            self.command(Command::AgentAccess);
            self.with(|this, _, _| this.agent.proposal = None);
        }
        let emptied = self.with(|this, _, _| {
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
            this.properties.choosing.take().is_some()
        });
        if emptied {
            // Godot lists again the slot that the check emptied.
            self.with(|this, _, _| {
                this.properties.scroll.set_offset(gpui::Point::default());
                this.request_properties();
            });
            self.wait()?;
        }
        Ok(())
    }

    fn resize(&mut self, (width, height): (f32, f32)) {
        self.act(|window, _| window.resize(size(px(width), px(height))));
        self.cx.simulate_window_scale_factor_change(self.window.into(), crate::session::SCALE);
    }

    /// Every screen, and what is wrong there: the text for a person, whether
    /// it passes, and both lists as they would be if all of it was known.
    pub(crate) fn check_layout(&mut self, known: &str, screens: &str) -> Result<(String, bool, [String; 2]), String> {
        let screens: Screens = serde_json::from_str(screens).map_err(|error| format!("the list of screens cannot be read: {error}"))?;
        let known: Known = serde_json::from_str(known).map_err(|error| format!("the known list cannot be read: {error}"))?;
        let mut report = Report::default();
        self.prepare_visit()?;
        for profile in ProfileId::ALL {
            self.command(Command::Profile(profile));
            self.resize(USUAL);
            self.visit_headers(profile, &mut report)?;
            for room in SIZES {
                self.resize(room);
                self.choose(1)?;
                self.visit_panels(profile, room, &mut report)?;
                if room == crate::SMALLEST {
                    self.visit_squeezed(profile, room, &mut report)?;
                }
                if INTERFACES.contains(&profile) {
                    self.visit_surfaces(profile, room, &mut report)?;
                    if room == crate::SMALLEST {
                        self.visit_top_bar(profile, room, &mut report)?;
                    }
                }
            }
        }
        let (text, passes) = report.against(&known, &screens);
        let list = serde_json::to_string_pretty(&report.as_known(&known)).expect("JSON");
        Ok((text, passes, [list + "\n", report.as_screens(&SIZES.map(size_name))]))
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

    /// Godot answers a ping before it tells a new selection, now and then, and
    /// loses a message when too many wait: this looks at what is chosen.
    fn select(&mut self, nodes: &[&str]) -> Result<(), String> {
        for _ in 0..3 {
            // The first one replaces what was chosen, so starting again is safe.
            let mut all = true;
            for index in 0..nodes.len() {
                self.wait()?;
                self.with(|this, _, _| this.select(nodes[index], index > 0));
                all = all && self.chosen(&nodes[..=index])?;
            }
            if all {
                return Ok(());
            }
        }
        let chosen = self.with(|this, _, _| this.selected_paths.clone());
        Err(format!("{chosen:?} is chosen instead of {nodes:?}"))
    }

    /// Whether these nodes are chosen, within two seconds.
    fn chosen(&mut self, nodes: &[&str]) -> Result<bool, String> {
        let asked = Instant::now();
        loop {
            self.wait()?;
            if self.with(|this, _, _| this.selected_paths.len() == nodes.len() && nodes.iter().all(|node| this.selected_paths.iter().any(|path| path.ends_with(node)))) {
                return Ok(true);
            }
            if asked.elapsed() > Duration::from_secs(2) {
                return Ok(false);
            }
        }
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

    fn visit_panels(&mut self, profile: ProfileId, room: (f32, f32), report: &mut Report) -> Result<(), String> {
        for panel in Panel::ALL {
            self.show(panel)?;
            self.visit_panel(profile, room, panel, &format!("panel {panel:?}"), report);
        }
        // Its fields are not those of the first node.
        self.select(&[NUMBERS])?;
        self.show(Panel::Inspector)?;
        self.visit_panel(profile, room, Panel::Inspector, &format!("panel Inspector, {NUMBERS}"), report);
        self.choose(1)
    }

    /// One more panel along the right edge of the smallest window leaves the
    /// others hardly any width.
    fn visit_squeezed(&mut self, profile: ProfileId, room: (f32, f32), report: &mut Report) -> Result<(), String> {
        for node in [NODE, NUMBERS] {
            self.select(&[node])?;
            self.show(Panel::Inspector)?;
            self.with(|this, _, cx| {
                this.reveal_panel(Panel::Search, cx);
                this.layout.move_to_edge(Panel::Search, crate::layout::Axis::Horizontal, false);
            });
            self.draw();
            self.wait()?;
            let screen = format!("panel Inspector, {node}, beside Search");
            self.visit_panel(profile, room, Panel::Inspector, &screen, report);
            // The end of the Inspector too: nothing is read, nor found covered, under the edge of a panel that scrolls.
            let tall = (room.0, TALL);
            self.resize(tall);
            let look = self.look();
            let problems = self.problems(&look, None);
            report.seen(profile, tall, &screen, &look, problems);
            self.resize(room);
        }
        self.command(Command::ResetLayout);
        self.choose(1)
    }

    /// The bar at the top and the card of an agent at each size of the text. The bar has the button that it only has while an agent
    /// may come in. What opens is told from what it adds: a button that covers the bar is not seen there.
    fn visit_top_bar(&mut self, profile: ProfileId, room: (f32, f32), report: &mut Report) -> Result<(), String> {
        let usual = crate::theme::text_size();
        self.show(Panel::Viewport)?;
        self.command(Command::AgentAccess);
        for text in TextSize::ALL {
            self.command(Command::TextSize(text));
            self.wait()?;
            let look = self.look();
            let height = px(if crate::theme::godot() { crate::godot::TITLE_BAR } else { crate::TOOLBAR });
            let buttons: Vec<_> = look.controls.iter().filter(|(_, hitbox)| hitbox.bounds.center().y < height).collect();
            let problems = apart(&buttons, Bounds::new(Point::default(), size(px(room.0), px(room.1))));
            let screen = format!("the top bar, an agent allowed, text {text:?}");
            let names: Vec<_> = buttons.iter().map(|(name, _)| (*name).clone()).collect();
            report.visit(&format!("{profile:?}, {screen}"), &size_name(room), names.iter().any(|name| name == "agent:access"), names);
            report.seen(profile, room, &screen, &look, problems);
            // The same size of text leaves the card less room: its buttons stay inside it.
            self.with(|this, _, _| this.show_long_proposal(NODE, false))?;
            self.wait()?;
            let look = self.look();
            let buttons: Vec<_> = look.controls.iter().filter(|(name, _)| ["agent:before", "agent:after", "agent:refuse", "agent:accept"].contains(&name.as_str())).collect();
            let card = look.controls.get("agent:card").map(|card| card.bounds).unwrap_or_default();
            let mut problems = apart(&buttons, card);
            // macOS draws the view over the window, but for this hole. The border is around what has the name.
            let whole = card.dilate(px(1.));
            let hole = self.with(|this, _, _| this.covered).map(|(hole, _)| hole).unwrap_or_default();
            if hole.intersect(&whole) != whole {
                let detail = format!("the view leaves {hole:?} to it");
                problems.push(Problem { control: "agent:card".into(), kind: Kind::BehindView, serious: true, detail, bounds: whole });
            }
            let screen = format!("the card of an agent, text {text:?}");
            let names: Vec<_> = buttons.iter().map(|(name, _)| (*name).clone()).collect();
            report.visit(&format!("{profile:?}, {screen}"), &size_name(room), names.len() == 4, names);
            report.seen(profile, room, &screen, &look, problems);
            self.with(|this, _, _| this.agent.proposal = None);
        }
        self.command(Command::TextSize(usual));
        self.close()
    }

    /// Only the headers: a panel as narrow as this has no room for the rest of it.
    fn visit_headers(&mut self, profile: ProfileId, report: &mut Report) -> Result<(), String> {
        for panel in DETAILED {
            // Godot's code editors have a bar of their own instead of this header.
            if profile == ProfileId::Godot && matches!(panel, Panel::Script | Panel::Shader) {
                continue;
            }
            self.show(panel)?;
            self.with(|this, _, _| this.test.detail = Some(DETAIL.into()));
            let mut at = |width| {
                self.with(|this, _, _| this.dock_right(panel, width));
                self.look()
            };
            // Each button that a wide header has stays in a narrow one.
            let buttons: Vec<String> = header_buttons(&at(WIDE), panel).map(|(name, _)| name.clone()).collect();
            for width in NARROW {
                let problems = header_problems(&at(width), panel, width, &buttons);
                report.headers += 1;
                report.add(&format!("{profile:?} {width} px"), &format!("the header of {panel:?}"), problems);
            }
            self.with(|this, _, _| this.test.detail = None);
        }
        self.command(Command::ResetLayout);
        Ok(())
    }

    fn visit_panel(&mut self, profile: ProfileId, room: (f32, f32), panel: Panel, screen: &str, report: &mut Report) {
        let look = self.look();
        let part = format!("the panel {panel:?}");
        let mut problems = self.problems(&look, None);
        let drawn = look.draws(&part);
        if !drawn {
            problems.push(not_opened(screen, "nothing of it is drawn".into()));
        }
        // Each row once: its arrows are the same on every panel and at every size.
        problems.extend(self.dead_arrows(&look, |row| report.arrows.insert(format!("{profile:?} {row}"))));
        // What is around the panels is the same for all of them: told once.
        report.visit(&format!("{profile:?}, around the panels"), &size_name(room), true, look.names_in(None));
        report.visit(&format!("{profile:?}, {screen}"), &size_name(room), drawn, look.names_in(Some(&part)));
        report.seen(profile, room, screen, &look, problems);
    }

    fn visit_surfaces(&mut self, profile: ProfileId, room: (f32, f32), report: &mut Report) -> Result<(), String> {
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
            let open = surface.quick.as_ref().filter(|_| room != USUAL).unwrap_or(&surface.open);
            if surface.name.starts_with(NODE_MENU) {
                // It also chooses the node: what that changes is not the menu's.
                _ = open(self);
                self.wait()?;
                self.close()?;
            }
            if surface.name == NEW_RESOURCE {
                // What this hides at the top is not the list's either.
                self.scroll_inspector_to("clear:mesh", px(80.))?;
            }
            let base = self.look();
            let opened = open(self);
            if surface.waits {
                self.wait()?;
            }
            let look = self.look();
            let opened = opened.and_then(|()| look.opened(&base, &surface.shows));
            let problems = match &opened {
                Err(error) => vec![not_opened(&surface.name, error.clone())],
                Ok(()) => self.problems(&look, Some(&base)),
            };
            let new = look.controls.keys().filter(|name| !base.controls.contains_key(*name)).cloned().collect();
            report.visit(&format!("{profile:?}, {}", surface.name), &size_name(room), opened.is_ok(), new);
            report.seen(profile, room, &surface.name, &look, problems);
            self.close()?;
        }
        Ok(())
    }
}

/// The buttons and the handle in the header of this panel.
fn header_buttons(look: &Look, panel: Panel) -> impl Iterator<Item = (&String, &Hitbox)> {
    let menu = format!("header:{panel:?}:");
    let names = ["grip", "area", "expand"].map(|kind| format!("{kind}:{panel:?}"));
    look.controls.iter().filter(move |(name, _)| names.contains(name) || name.starts_with(&menu))
}

/// Each of these buttons shows whole in this area, and none goes over another, not even at its edge.
fn apart(buttons: &[(&String, &Hitbox)], area: Bounds<Pixels>) -> Vec<Problem> {
    let problem = |control: &str, kind: Kind, detail: String, bounds: Bounds<Pixels>| Problem { control: control.into(), kind, serious: true, detail, bounds };
    let mut problems = Vec::new();
    for (index, (name, hitbox)) in buttons.iter().enumerate() {
        let seen = hitbox.bounds.intersect(&hitbox.content_mask.bounds).intersect(&area);
        if f32::from(hitbox.bounds.size.width - seen.size.width) > 0.6 || f32::from(hitbox.bounds.size.height - seen.size.height) > 0.6 {
            problems.push(problem(name, Kind::Cut, format!("{:?} of {:?} shows", seen.size, hitbox.bounds.size), hitbox.bounds));
        }
        for (other, beside) in &buttons[index + 1..] {
            let both = hitbox.bounds.intersect(&beside.bounds).size;
            if both.width > px(0.6) && both.height > px(0.6) {
                problems.push(problem(name, Kind::Covered, format!("{other} is over {:?} of it", both), hitbox.bounds));
            }
        }
    }
    problems
}

/// The buttons and the handle are all there, whole and apart, and the detail takes what they leave.
fn header_problems(look: &Look, panel: Panel, width: f32, expected: &[String]) -> Vec<Problem> {
    let problem = |control: &str, kind: Kind, detail: String, bounds: Bounds<Pixels>| Problem { control: control.into(), kind, serious: true, detail, bounds };
    let Some(area) = look.place(&format!("the panel {panel:?}")) else {
        return vec![not_opened(&format!("the narrow panel {panel:?}"), "it is not shown".into())];
    };
    let mut problems = Vec::new();
    if (f32::from(area.size.width) - width).abs() > 2. {
        problems.push(not_opened(&format!("the narrow panel {panel:?}"), format!("it is {:?} wide", area.size.width)));
    }
    let buttons: Vec<_> = header_buttons(look, panel).collect();
    let missing = expected.iter().filter(|name| !look.controls.contains_key(*name));
    problems.extend(missing.map(|name| not_opened(name, "it is not drawn in the narrow header".into())));
    problems.extend(apart(&buttons, area));
    let godot = crate::theme::godot();
    let name = format!("expand:{panel:?}");
    let expand = look.controls.get(&name);
    if expand.is_none() && !godot && !expected.contains(&name) {
        problems.push(not_opened(&name, "it is not drawn".into()));
    }
    // The letters that are painted, not the box that they have.
    let name = format!("detail:{panel:?}");
    if let Some(detail) = look.controls.get(&name) {
        let text = detail.bounds.intersect(&detail.content_mask.bounds);
        let under = buttons.iter().map(|(button, hitbox)| (button, text.intersect(&hitbox.bounds).size)).filter(|(_, both)| both.width > px(0.6) && both.height > px(0.6));
        problems.extend(under.map(|(button, both)| problem(button, Kind::Covered, format!("{name} runs over {both:?} of it"), detail.bounds)));
    }
    let painted = look.controls.get(&name).is_some_and(|hitbox| look.words.iter().any(|words| hitbox.bounds.contains(&words.bounds.center()) && words.seen.starts_with("1234")));
    // In the lines of the Godot interface it always has room.
    let free = expand.map_or(area.size.width, |expand| {
        let before = buttons.iter().filter(|(_, hitbox)| hitbox.bounds.right() <= expand.bounds.left() + px(0.6) && hitbox.bounds.center().y > expand.bounds.top() && hitbox.bounds.center().y < expand.bounds.bottom());
        expand.bounds.left() - before.map(|(_, hitbox)| hitbox.bounds.right()).fold(area.left(), Pixels::max)
    });
    if !painted && free > LEGIBLE {
        problems.push(problem(&name, Kind::Hidden, format!("its text is not painted, with {free:?} free"), area));
    }
    problems
}

fn size_name(room: (f32, f32)) -> String {
    format!("{}×{}", room.0, room.1)
}

fn not_opened(screen: &str, detail: String) -> Problem {
    Problem { control: format!("“{screen}”"), kind: Kind::NotOpened, serious: true, detail, bounds: Bounds::default() }
}

impl Report {
    fn seen(&mut self, profile: ProfileId, room: (f32, f32), screen: &str, look: &Look, problems: Vec<Problem>) {
        self.visited.screens += 1;
        self.visited.controls += look.controls.len();
        // Godot says more or less, depending on how fast it goes.
        self.visited.texts += look.words.iter().filter(|words| look.part(words.bounds.center()) != Some("the panel Output")).count();
        self.add(&format!("{profile:?} {}", size_name(room)), screen, problems);
    }
}
