//! What Godot's scene tree also does to nodes: give them another class, make
//! one the root, save a branch as a scene, rename several at once, answer to a
//! unique name, and show the file of an instance.

use crate::dimmed::Cover;
use crate::document::Converted;
use crate::inspector::{InputTarget, NumberInput};
use crate::messages::Flow;
use crate::{SceneNode, Workbench, layout::Panel, theme};
use crate::system::PathText as _;
use gpui::{Context, Div, MouseButton, div, prelude::*, px, rgb, rgba};
use serde::Deserialize;
use serde_json::json;
use std::path::Path;

/// What is typed in the dialog that renames several nodes.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Field {
    Find,
    Replace,
    Prefix,
    Suffix,
    First,
}

impl Field {
    const ALL: [(Self, &'static str); 5] =
        [(Self::Find, "Chercher"), (Self::Replace, "Remplacer par"), (Self::Prefix, "Préfixe"), (Self::Suffix, "Suffixe"), (Self::First, "Numéroter à partir de")];
}

/// The dialog that renames several nodes, while it is open.
#[derive(Default)]
pub(crate) struct BatchRename {
    texts: [String; 5],
}

impl BatchRename {
    fn text(&self, field: Field) -> &str {
        &self.texts[field as usize]
    }

    /// The new name of the node at this place in the selection.
    fn name(&self, old: &str, index: u32) -> String {
        let find = self.text(Field::Find);
        let name = if find.is_empty() { old.to_owned() } else { old.replace(find, self.text(Field::Replace)) };
        let number = self.text(Field::First).trim().parse::<u32>().map_or(String::new(), |first| first.saturating_add(index).to_string());
        format!("{}{name}{}{number}", self.text(Field::Prefix), self.text(Field::Suffix))
    }
}

/// The nodes that Godot made in another class.
#[derive(Deserialize)]
pub(crate) struct ChangedTypes {
    request: u64,
    #[serde(default)]
    error: Option<String>,
    #[serde(default)]
    nodes: Vec<Converted>,
}

/// The new class being made: its request, its name, and its script, with the
/// identifier of that file.
type NewType = (u64, String, Option<(String, String)>);

#[derive(Default)]
pub(crate) struct TreeTools {
    pub(crate) renaming: Option<BatchRename>,
    pending: Option<NewType>,
}

impl Workbench {
    fn chosen_rows(&self) -> Vec<&SceneNode> {
        self.nodes.iter().filter(|row| self.selected_paths.contains(&row.path)).collect()
    }

    /// Whether this scene holds these nodes whole, and none is an instance.
    fn all_own(&self, root: bool) -> bool {
        let rows = self.chosen_rows();
        !rows.is_empty() && rows.iter().all(|row| (row.local || row.path == ".") && !row.inherited && row.instance.is_empty() && (root || row.path != "."))
    }

    pub(crate) fn can_change_type(&self) -> bool {
        !self.busy() && self.all_own(true)
    }

    /// One node that is not the root, for a branch or a new root.
    pub(crate) fn can_detach(&self) -> bool {
        !self.busy() && self.selected_paths.len() == 1 && self.all_own(false) && self.nodes.first().is_some_and(|root| !root.inherited)
    }

    pub(crate) fn can_rename_all(&self) -> bool {
        !self.busy() && self.chosen_rows().iter().filter(|row| row.local && row.path != ".").count() > 1
    }

    pub(crate) fn can_be_unique(&self) -> bool {
        !self.busy() && self.chosen_rows().iter().any(|row| row.local && row.path != ".")
    }

    /// The scene that the selected node is an instance of.
    pub(crate) fn instance_file(&self) -> Option<&str> {
        let [path] = self.selected_paths.as_slice() else { return None };
        self.nodes.iter().find(|row| &row.path == path).map(|row| row.instance.as_str()).filter(|file| !file.is_empty())
    }

    /// Asks Godot for the selected nodes in this class. `script` is that of a
    /// class of the project, with its identifier.
    pub(crate) fn change_type(&mut self, name: &str, native: &str, script: Option<(String, String)>) -> Result<(), String> {
        if !self.can_change_type() || self.properties.pending_edit.is_some() || self.tree_tools.pending.is_some() {
            return Err("Sélectionnez des nœuds de cette scène, qui ne sont pas des instances.".into());
        }
        let request = self.properties.next_request();
        let file = script.as_ref().map_or("", |(path, _)| path);
        self.send_command(&format!("change_type {}", json!({ "request": request, "paths": *self.selected_paths, "class": native, "script": file }))).map_err(|error| error.to_string())?;
        self.tree_tools.pending = Some((request, name.to_owned(), script));
        Ok(())
    }

    pub(crate) fn on_changed_types(&mut self, message: ChangedTypes, cx: &mut Context<Self>) -> Flow {
        let Some((_, name, script)) = self.tree_tools.pending.take_if(|(request, ..)| *request == message.request) else { return Flow::Break(None) };
        let result = (|| {
            if let Some(error) = message.error {
                return Err(error);
            }
            let selection = self.selected_paths.to_vec();
            let mut change = self.document.change_types(&self.scene, &message.nodes, &selection)?;
            if let Some((path, uid)) = script {
                for node in &message.nodes {
                    change.after = vec![node.path.clone()];
                    change = crate::document::with_script(change, &path, &uid)?;
                }
                change.after = selection;
            }
            self.tree_message = if message.nodes.len() == 1 { format!("Le nœud est maintenant un {name}.") } else { format!("{} nœuds sont maintenant des {name}.", message.nodes.len()) };
            self.stage_edit(change)
        })();
        if let Err(error) = result {
            self.status = error;
        }
        cx.notify();
        Flow::Continue(())
    }

    /// Forgets what Godot had not answered.
    pub(crate) fn drop_tree_requests(&mut self) {
        self.tree_tools.pending = None;
    }

    pub(crate) fn tree_settled(&self) -> bool {
        self.tree_tools.pending.is_none()
    }

    pub(crate) fn make_root(&mut self) -> Result<(), String> {
        if !self.can_detach() {
            return Err("Sélectionnez un seul nœud de cette scène, qui n’est pas une instance.".into());
        }
        let row = self.nodes.iter().find(|row| row.path == self.selection).ok_or("Ce nœud n’est plus dans la scène.")?;
        if !row.spatial && !row.canvas {
            return Err(format!("L’aperçu n’ouvre pas encore une scène dont la racine est un {}.", row.class));
        }
        let change = self.document.make_root(&self.selection, &self.live_paths())?;
        self.tree_message = format!("{} est la racine de la scène.", row.name);
        self.stage_edit(change)
    }

    /// Asks where the branch goes, with Godot's name for the file.
    pub(crate) fn ask_branch(&mut self, cx: &mut Context<Self>) {
        if !self.can_detach() {
            self.status = "Sélectionnez un seul nœud de cette scène, qui n’est ni la racine ni une instance.".into();
            return;
        }
        let name = self.selection.rsplit('/').next().unwrap_or("scene");
        let folder = self.files.root().join(Path::new(&self.scene).parent().unwrap_or(Path::new("")));
        let answer = cx.prompt_for_new_path(&folder, Some(&format!("{}.tscn", crate::script::snake_case(name))));
        cx.spawn(async move |entity, cx| {
            let Ok(Ok(Some(path))) = answer.await else { return };
            let _ = entity.update(cx, |this, cx| {
                let result = path.strip_prefix(this.files.root()).map(Path::to_path_buf).map_err(|_| "Choisissez un dossier du projet.".to_owned()).and_then(|file| this.save_branch(&file));
                if let Err(error) = result {
                    this.status = error;
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Writes the selected node and what is under it in a new scene, which
    /// takes its place here.
    pub(crate) fn save_branch(&mut self, relative: &Path) -> Result<(), String> {
        if !self.can_detach() || self.properties.pending_edit.is_some() {
            return Err("Attendez la fin de l’opération en cours.".into());
        }
        if relative.extension().is_none_or(|extension| extension != "tscn") {
            return Err("Le nom doit finir par .tscn.".into());
        }
        let destination = self.files.new_file(relative).map_err(|error| format!("{} : {error}", relative.slashed()))?;
        let (path, uid) = (format!("res://{}", relative.slashed()), crate::projects::new_uid());
        let (text, change, dropped) = self.document.save_branch(&self.selection, &path, &uid)?;
        let write = |file: &Path| file.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|()| std::fs::write(file, &text));
        write(&destination).and_then(|()| write(&self.preview.join(relative))).map_err(|error| format!("Impossible d’écrire {path}. {error}"))?;
        self.revival.register(&uid, &path);
        self.send(&format!("changed_files {}", json!({ "paths": [path], "ids": [{ "uid": uid, "path": path }] })));
        self.files.refresh();
        self.tree_message = match dropped {
            0 => format!("La branche est dans {}.", relative.slashed()),
            1 => format!("La branche est dans {}. Une connexion vers l’intérieur n’a pas pu suivre.", relative.slashed()),
            count => format!("La branche est dans {}. {count} connexions vers l’intérieur n’ont pas pu suivre.", relative.slashed()),
        };
        self.stage_edit(change)
    }

    /// Turns the unique names on, or off when all the nodes have one.
    pub(crate) fn toggle_unique(&mut self) -> Result<(), String> {
        let rows: Vec<(String, bool)> = self.chosen_rows().iter().filter(|row| row.local && row.path != ".").map(|row| (row.path.clone(), row.unique)).collect();
        if rows.is_empty() || self.busy() {
            return Err("Sélectionnez des nœuds de cette scène.".into());
        }
        let on = rows.iter().any(|(_, unique)| !unique);
        let paths: Vec<String> = rows.into_iter().map(|(path, _)| path).collect();
        let change = self.document.set_unique(&paths, on, &self.selected_paths)?;
        self.tree_message = match (paths.as_slice(), on) {
            ([path], true) => format!("Les scripts atteignent ce nœud par %{}.", path.rsplit('/').next().unwrap_or(path)),
            (_, true) => "Ces nœuds ont un nom unique dans la scène.".into(),
            (_, false) => "Nom unique retiré.".into(),
        };
        self.stage_edit(change)
    }

    pub(crate) fn show_instance_file(&mut self, cx: &mut Context<Self>) {
        let Some(file) = self.instance_file().map(|file| file.trim_start_matches("res://").to_owned()) else {
            self.status = "Ce nœud n’est pas une scène instanciée.".into();
            return;
        };
        let file = Path::new(&file);
        self.reveal_panel(Panel::Files, cx);
        self.files.open_folder(file.parent().unwrap_or(Path::new("")));
        self.files.selected = file.file_name().map(|name| name.to_string_lossy().into_owned());
    }

    pub(crate) fn open_batch_rename(&mut self, cx: &mut Context<Self>) {
        if !self.can_rename_all() {
            self.status = "Sélectionnez plusieurs nœuds de cette scène.".into();
            return;
        }
        self.rename_input = None;
        self.context_menu = None;
        self.workspace_controls.close_menus();
        self.tree_tools.renaming = Some(BatchRename::default());
        self.status.clear();
        self.edit_rename_field(Field::Find);
        cx.notify();
    }

    fn edit_rename_field(&mut self, field: Field) {
        let Some(dialog) = &self.tree_tools.renaming else { return };
        self.number_input = Some(NumberInput { target: InputTarget::BatchRename(field), text: dialog.text(field).to_owned(), select_all: true });
    }

    /// The selected nodes in the order of the tree, with their new names.
    fn new_names(&self) -> Vec<(String, String, String)> {
        let Some(dialog) = &self.tree_tools.renaming else { return Vec::new() };
        self.chosen_rows()
            .into_iter()
            .filter(|row| row.local && row.path != ".")
            .zip(0..)
            .map(|(row, index)| (row.path.clone(), row.name.clone(), dialog.name(&row.name, index)))
            .collect()
    }

    fn rename_all(&mut self) {
        let names: Vec<(String, String)> = self.new_names().into_iter().map(|(path, _, name)| (path, name)).collect();
        let result = self.document.rename_all(&names, &self.live_paths()).and_then(|change| change.map_or(Err("Aucun nom ne change.".into()), |change| self.stage_edit(change)));
        match result {
            Ok(()) => self.close_batch_rename(),
            Err(error) => self.status = error,
        }
    }

    fn close_batch_rename(&mut self) {
        self.tree_tools.renaming = None;
        self.number_input = None;
    }

    /// While the dialog is open, it takes every key. The names follow each one.
    pub(crate) fn batch_rename_key(&mut self, key: &gpui::Keystroke, cx: &mut Context<Self>) -> bool {
        if self.tree_tools.renaming.is_none() {
            return false;
        }
        let current = self.number_input.as_ref().and_then(|input| if let InputTarget::BatchRename(field) = input.target { Some(field) } else { None });
        match key.key.as_str() {
            "escape" => self.close_batch_rename(),
            "enter" => self.rename_all(),
            "tab" => {
                let count = Field::ALL.len();
                let at = current.map_or(count - 1, |field| field as usize);
                let next = if key.modifiers.shift { at + count - 1 } else { at + 1 } % count;
                self.edit_rename_field(Field::ALL[next].0);
            }
            _ => {
                self.number_key(key, cx);
                if let (Some(field), Some(input), Some(dialog)) = (current, &self.number_input, &mut self.tree_tools.renaming) {
                    dialog.texts[field as usize].clone_from(&input.text);
                }
            }
        }
        true
    }

    pub(crate) fn batch_rename_dialog(&self, cx: &mut Context<Self>) -> Option<Div> {
        let dialog = self.tree_tools.renaming.as_ref()?;
        let palette = theme::get();
        let fields = Field::ALL.map(|(field, label)| {
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap_2()
                .child(div().w(px(theme::wide(150.))).flex_none().text_color(rgb(palette.muted)).child(label))
                .child(self.property_field(InputTarget::BatchRename(field), "", dialog.text(field).to_owned(), true, format!("rename:{field:?}"), cx))
        });
        let names = self.new_names();
        let count = names.iter().filter(|(_, old, new)| old != new).count();
        let list = names.into_iter().map(|(_, old, new)| {
            let same = old == new;
            div()
                .flex()
                .flex_none()
                .gap_2()
                .child(div().flex_1().min_w_0().truncate().text_color(rgb(palette.muted)).child(old))
                .child("→")
                .child(div().flex_1().min_w_0().truncate().when(same, |name| name.text_color(rgb(palette.disabled))).child(new))
        });
        let label = match count {
            0 => "Renommer".into(),
            1 => "Renommer 1 nœud".into(),
            count => format!("Renommer {count} nœuds"),
        };
        let window_box = div()
            .relative()
            .occlude()
            .w(px(theme::wide(460.)))
            .flex()
            .flex_col()
            .gap_2()
            .p_4()
            .rounded(theme::medium())
            .bg(rgb(palette.chrome))
            .border_1()
            .border_color(rgb(palette.border))
            .text_size(theme::text(12.))
            .child(self.cover(Cover::Dialog, cx))
            .children(self.point_of("floating:rename".into(), cx))
            .child(div().flex_none().font_weight(gpui::FontWeight::SEMIBOLD).child("Renommer en lot"))
            .children(fields)
            .child(div().id("rename-names").max_h(px(180.)).overflow_y_scroll().flex().flex_col().gap_1().p_2().rounded(theme::small()).bg(rgb(palette.field)).children(list))
            .children((!self.status.is_empty()).then(|| div().flex_none().text_color(rgb(palette.warning)).child(self.status.clone())))
            .child(
                div()
                    .flex()
                    .flex_none()
                    .justify_end()
                    .gap_2()
                    .child(self.tile_button("Annuler", "rename:cancel".into(), false, cx, Self::close_batch_rename))
                    .child(self.tile_button(label, "rename:apply".into(), count > 0, cx, Self::rename_all)),
            );
        Some(
            div()
                .absolute()
                .inset_0()
                .occlude()
                .flex()
                .items_center()
                .justify_center()
                .bg(rgba(0x0000_0080))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(window_box),
        )
    }

    /// Runs one of these commands, and says why it could not.
    pub(crate) fn try_tree(&mut self, act: impl FnOnce(&mut Self) -> Result<(), String>) {
        if let Err(error) = act(self) {
            self.status = error;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_names_replace_then_wrap_then_count() {
        let mut dialog = BatchRename::default();
        assert_eq!(dialog.name("Coin2", 0), "Coin2");
        dialog.texts = ["Coin", "Gem", "Big", "_", "8"].map(String::from);
        assert_eq!((dialog.name("Coin2", 0), dialog.name("CoinCoin", 3)), ("BigGem2_8".into(), "BigGemGem_11".into()));
        dialog.texts[Field::First as usize] = "x".into();
        assert_eq!(dialog.name("Lamp", 5), "BigLamp_", "no number without a first one");
    }
}
