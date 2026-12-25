//! The groups of the selected nodes, as Godot's Groups dock shows them: those
//! of the scene, then those of the whole project, kept in `project.godot`.
//! Also what locks a node and what makes its children act as one.

use crate::commands::Command;
use crate::document::{Mark, group_name};
use crate::inspector::{InputTarget, NumberInput};
use crate::layout::Panel;
use crate::project::text::{self, Change};
use crate::{Workbench, icons, theme};
use gpui::{Context, Div, MouseButton, SharedString, div, prelude::*, rgb};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};

const SECTION: &str = "global_group";
const NO_NODE: &str = "Sélectionnez un ou plusieurs nœuds pour modifier leurs groupes.";

/// A group of a node, as Godot loaded it.
#[derive(Clone, Debug, Deserialize)]
pub(crate) struct NodeGroup {
    pub(crate) name: String,
    /// It comes from the scene of an instance: only that scene can take it off.
    inherited: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Field {
    Filter,
    New,
    /// The name of the group in `Groups::renamed`.
    Name,
}

#[derive(Default)]
pub struct Groups {
    /// The groups of the project, with their descriptions.
    project: BTreeMap<String, String>,
    filter: String,
    renamed: String,
    /// A new group is for the whole project.
    everywhere: bool,
}

/// How many of the selected nodes are in a group.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Held {
    None,
    Some,
    All,
    /// At least one node has it from another scene.
    Inherited,
}

impl Held {
    fn icon(self) -> &'static str {
        match self {
            Self::None => "GuiUnchecked",
            Self::Some => "GuiIndeterminate",
            Self::All => "GuiChecked",
            Self::Inherited => "GuiCheckedDisabled",
        }
    }
}

/// The line of `project.godot` for a group of the project.
fn entry(name: &str, description: &str) -> String {
    // Godot quotes a key with any of these.
    let plain = name.chars().all(|c| ('!'..='~').contains(&c) && !matches!(c, '=' | '"' | ';' | '[' | ']'));
    let key = if plain { name.to_owned() } else { format!("\"{name}\"") };
    format!("{key}=\"{}\"", description.replace('\\', "\\\\").replace('"', "\\\""))
}

impl Groups {
    /// The groups in the text of `project.godot`.
    pub(crate) fn read(&mut self, text: &str) {
        self.project = text::entries(text, SECTION).into_iter().map(|(name, value)| (name, serde_json::from_str(&value).unwrap_or_default())).collect();
    }
}

impl Workbench {
    fn held(&self, group: &str) -> Held {
        let chosen: Vec<_> = self.nodes.iter().filter(|row| self.selected_paths.contains(&row.path)).collect();
        let found: Vec<_> = chosen.iter().filter_map(|row| row.groups.iter().find(|held| held.name == group)).collect();
        match found.len() {
            _ if found.iter().any(|held| held.inherited) => Held::Inherited,
            0 => Held::None,
            count if count == chosen.len() => Held::All,
            _ => Held::Some,
        }
    }

    /// The groups that only nodes of the scene have.
    fn scene_groups(&self) -> BTreeSet<&str> {
        self.nodes.iter().flat_map(|row| &row.groups).map(|group| group.name.as_str()).filter(|name| !self.groups.project.contains_key(*name)).collect()
    }

    fn stage_nodes(&mut self, change: Result<Option<crate::document::SceneChange>, String>) -> Result<(), String> {
        if self.busy() || self.properties.pending_edit.is_some() {
            return Err("Une modification est déjà en cours.".into());
        }
        change?.map_or(Ok(()), |change| self.stage_edit(change))
    }

    pub(crate) fn toggle_group(&mut self, group: &str) -> Result<(), String> {
        let on = match self.held(group) {
            Held::Inherited => return Err("Ce groupe vient d’une autre scène : modifiez-le dans cette scène.".into()),
            held => held != Held::All,
        };
        let paths = self.selected_paths.to_vec();
        self.stage_nodes(self.document.set_group(&paths, group, on, &paths))
    }

    fn change_global_group(&mut self, name: &str, to: Option<&str>, description: Option<&str>) -> Result<(), String> {
        let after = description.map(|description| entry(to.unwrap_or(name), description));
        self.change_project_text(&[Change { name: format!("{SECTION}/{name}"), to: to.map(str::to_owned), after, before: None }])
    }

    fn add_group(&mut self, name: &str) -> Result<(), String> {
        let name = group_name(name)?;
        if self.selected_paths.is_empty() {
            return Err(NO_NODE.into());
        }
        if self.groups.project.contains_key(name) || self.scene_groups().contains(name) {
            return Err(format!("Le groupe {name} existe déjà : cochez-le dans la liste."));
        }
        // The nodes first: the project keeps nothing when they refuse.
        self.toggle_group(name)?;
        if self.groups.everywhere { self.change_global_group(name, None, Some("")) } else { Ok(()) }
    }

    fn rename_group(&mut self, from: &str, to: &str) -> Result<(), String> {
        let to = group_name(to)?;
        if from == to {
            return Ok(());
        }
        if self.groups.project.contains_key(to) || self.scene_groups().contains(to) {
            return Err(format!("Le groupe {to} existe déjà."));
        }
        self.stage_nodes(self.document.replace_group(from, Some(to), &self.selected_paths))?;
        match self.groups.project.get(from).cloned() {
            Some(description) => self.change_global_group(from, Some(to), Some(&description)),
            None => Ok(()),
        }
    }

    fn delete_group(&mut self, name: &str) -> Result<(), String> {
        self.stage_nodes(self.document.replace_group(name, None, &self.selected_paths))?;
        if self.groups.project.contains_key(name) { self.change_global_group(name, None, None) } else { Ok(()) }
    }

    /// Makes a group of the scene one of the project, or the other way round.
    fn convert_group(&mut self, name: &str) -> Result<(), String> {
        let description = (!self.groups.project.contains_key(name)).then_some("");
        self.change_global_group(name, None, description)
    }

    pub(crate) fn finish_group_field(&mut self, field: Field, text: &str) -> Result<(), String> {
        match field {
            Field::Filter => self.groups.filter = text.trim().to_owned(),
            Field::New if text.trim().is_empty() => {}
            Field::New => self.add_group(text)?,
            Field::Name => {
                let from = self.groups.renamed.clone();
                self.rename_group(&from, text)?;
            }
        }
        Ok(())
    }

    pub(crate) fn mark_command(command: Command) -> Option<(Mark, bool)> {
        Some(match command {
            Command::LockNodes => (Mark::Lock, true),
            Command::UnlockNodes => (Mark::Lock, false),
            Command::GroupNodes => (Mark::Group, true),
            Command::UngroupNodes => (Mark::Group, false),
            _ => return None,
        })
    }

    /// Whether the command would change a selected node.
    pub(crate) fn can_mark(&self, mark: Mark, on: bool) -> bool {
        self.nodes.iter().any(|row| self.selected_paths.contains(&row.path) && on != if mark == Mark::Lock { row.locked } else { row.grouped })
    }

    pub(crate) fn mark_nodes(&mut self, paths: &[String], mark: Mark, on: bool) {
        self.number_input = None;
        let change = self.document.set_mark(paths, mark, on, &self.selected_paths);
        if let Err(error) = self.stage_nodes(change) {
            self.status = error;
        }
    }

    pub(crate) fn groups_panel(&self, cx: &mut Context<Self>) -> Div {
        let palette = theme::get();
        let filter = self.filter_text(InputTarget::Groups(Field::Filter), &self.groups.filter).trim().to_lowercase();
        let everywhere = self.groups.everywhere;
        let chosen = self.selected_paths.len();
        let body = if chosen == 0 {
            div().p_2().text_color(rgb(palette.muted)).child(NO_NODE).into_any_element()
        } else {
            let shown = |name: &&str| name.to_lowercase().contains(&filter);
            let scene: Vec<_> = self.scene_groups().into_iter().filter(shown).map(|name| (name.to_owned(), String::new())).collect();
            let project: Vec<_> = self.groups.project.iter().filter(|(name, _)| shown(&name.as_str())).map(|(name, text)| (name.clone(), text.clone())).collect();
            div()
                .id("groups")
                .size_full()
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .child(title("Groupes de la scène", "PackedScene"))
                .children(scene.is_empty().then(|| none("Aucun groupe dans cette scène.")))
                .children(scene.into_iter().map(|(name, text)| self.group_row(name, text, false, cx)))
                .child(title("Groupes du projet", "Environment"))
                .children(project.is_empty().then(|| none("Aucun groupe dans le projet.")))
                .children(project.into_iter().map(|(name, text)| self.group_row(name, text, true, cx)))
                .into_any_element()
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .overflow_hidden()
            .bg(rgb(palette.panel))
            .child(self.pane_header(Panel::Groups, if chosen > 1 { format!("{chosen} nœuds") } else { String::new() }, None, cx))
            .children((chosen > 0).then(|| {
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap_1()
                    .p_1()
                    .child(self.property_field(InputTarget::Groups(Field::New), "Nouveau", String::new(), !self.busy(), "groups:new".into(), cx))
                    .child(
                        theme::control("Projet", everywhere)
                            .id("groups-everywhere")
                            .relative()
                            .tooltip(theme::hint("Le nouveau groupe sera proposé dans toutes les scènes du projet"))
                            .children(self.point_of("groups:everywhere".into(), cx))
                            .on_mouse_down(MouseButton::Left, cx.listener(move |this, _, _, cx| {
                                this.groups.everywhere = !everywhere;
                                cx.stop_propagation();
                                cx.notify();
                            })),
                    )
            }))
            .children((chosen > 0).then(|| div().flex().flex_none().px_1().pb_1().child(self.filter_field(InputTarget::Groups(Field::Filter), &self.groups.filter, "Filtrer les groupes", cx))))
            .child(div().flex_1().min_h_0().child(body))
    }

    pub(crate) fn filter_groups(&mut self, text: &str) {
        self.groups.filter = text.trim().to_owned();
    }

    fn group_button(&self, icon: &'static str, tip: &'static str, point: String, cx: &mut Context<Self>, act: impl Fn(&mut Self) -> Result<(), String> + 'static) -> impl IntoElement {
        theme::icon_quiet(icon)
            .size(theme::tall(20.))
            .id(SharedString::from(point.clone()))
            .relative()
            .tooltip(theme::hint(tip))
            .children(self.point_of(point, cx))
            .on_mouse_down(MouseButton::Left, cx.listener(move |this, _, window, cx| {
                cx.stop_propagation();
                window.focus(&this.focus, cx);
                if let Err(error) = act(this) {
                    this.status = error;
                }
                cx.notify();
            }))
    }

    fn group_row(&self, name: String, description: String, project: bool, cx: &mut Context<Self>) -> Div {
        let palette = theme::get();
        let held = self.held(&name);
        let naming = self.number_input.as_ref().is_some_and(|input| input.target == InputTarget::Groups(Field::Name)) && self.groups.renamed == name;
        // The nodes of an instance keep the name their scene gives them.
        let borrowed = self.nodes.iter().any(|row| row.groups.iter().any(|group| group.inherited && group.name == name));
        let row = div().flex().flex_none().items_center().gap_1().h(theme::tall(26.)).px_2().hover(|style| style.bg(rgb(palette.hover)));
        if naming {
            return row.child(self.property_field(InputTarget::Groups(Field::Name), "", name, true, "groups:name".into(), cx));
        }
        let [toggled, renamed, converted, deleted] = [(); 4].map(|()| name.clone());
        let about = match held {
            Held::Inherited => "Ce groupe vient d’une autre scène et ne se retire pas ici".to_owned(),
            _ if description.is_empty() => format!("Mettre la sélection dans {name}, ou l’en retirer"),
            _ => description,
        };
        row.child(
            div()
                .id(SharedString::from(format!("group:{name}")))
                .relative()
                .flex()
                .flex_1()
                .min_w_0()
                .items_center()
                .gap_2()
                .cursor_pointer()
                .tooltip(theme::hint(about))
                .children(self.point_of(format!("group:{name}"), cx))
                .children(icons::path(held.icon()).map(|icon| icons::picture(&icon, 16.)))
                .child(div().min_w_0().truncate().child(name.clone()))
                .on_mouse_down(MouseButton::Left, cx.listener(move |this, _, _, cx| {
                    this.number_input = None;
                    if let Err(error) = this.toggle_group(&toggled) {
                        this.status = error;
                    }
                    cx.notify();
                })),
        )
        .children(borrowed.then(|| theme::icon("Lock", palette.muted)))
        .children((!borrowed).then(|| {
            self.group_button(icons::RENAME, "Renommer le groupe", format!("group-rename:{name}"), cx, move |this| {
                this.groups.renamed = renamed.clone();
                this.number_input = Some(NumberInput { target: InputTarget::Groups(Field::Name), text: renamed.clone(), select_all: true });
                Ok(())
            })
        }))
        .child(self.group_button(
            if project { "PackedScene" } else { "Environment" },
            if project { "Garder ce groupe dans la scène seulement" } else { "Proposer ce groupe dans tout le projet" },
            format!("group-convert:{name}"),
            cx,
            move |this| this.convert_group(&converted),
        ))
        .children((!borrowed).then(|| {
            self.group_button(icons::REMOVE, "Supprimer le groupe et le retirer des nœuds", format!("group-delete:{name}"), cx, move |this| this.delete_group(&deleted))
        }))
    }
}

fn title(label: &'static str, icon: &'static str) -> Div {
    let palette = theme::get();
    div().flex().flex_none().items_center().gap_2().h(theme::tall(28.)).px_2().text_color(rgb(palette.muted)).child(theme::icon(icon, palette.muted)).child(label)
}

fn none(text: &'static str) -> Div {
    div().flex_none().px_2().pb_1().text_size(theme::text(11.)).text_color(rgb(theme::get().disabled)).child(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_and_writes_the_groups_of_the_project_as_godot_does() {
        let mut groups = Groups::default();
        groups.read("[application]\n\nconfig/name=\"A\"\n\n[global_group]\n\nenemies=\"What hurts\"\n\"les murs\"=\"\"\n\n[input]\n");
        let found: Vec<_> = groups.project.iter().map(|(name, text)| (name.as_str(), text.as_str())).collect();
        assert_eq!(found, [("enemies", "What hurts"), ("les murs", "")]);
        assert_eq!(entry("enemies", "Say \"hi\""), "enemies=\"Say \\\"hi\\\"\"");
        assert_eq!(entry("les murs", ""), "\"les murs\"=\"\"");
    }
}
