use crate::optics::{Optics, Property, PropertyValue, color_swatch};
use crate::fit::Fit;
use crate::transform::{Axes, Component};
use crate::{PendingEdit, SceneNode, Workbench, layout::Panel, panels::node_color, theme};
use gpui::{App, ClipboardItem, Context, Div, MouseButton, canvas, div, prelude::*, px, rgb};

/// Below this width, the sections of the Inspector leave less room around their texts.
const NARROW: gpui::Pixels = px(190.);
/// Below this one, their buttons do too.
const TIGHT: gpui::Pixels = px(150.);

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum InputTarget {
    Axis(Component, usize),
    Optic(Property, PropertyValue),
    /// A step of the snapping.
    SnapStep(Component),
    Daylight(crate::daylight::Field),
    /// One of the user's own colors.
    Own(crate::own_colors::Slot),
    CanvasSnap(crate::canvas_snapping::Field),
    /// The time of the selected animation key.
    KeyTime,
    /// One component of the selected animation key's value.
    KeyField(usize),
    /// The open animation's length or step.
    ClipSetting(crate::animation::ClipSetting),
    /// A name for a new, renamed or duplicated animation.
    ClipName(crate::animation::ClipName),
    /// A number or vector component of a generic property: class, property, component.
    NodeProperty(usize, usize, usize),
    /// A text or colour of a generic property: class, property.
    NodePropertyText(usize, usize),
    /// A filter over the properties a new animation track can target.
    TrackProperty,
    /// The method, the sound or the arguments of an animation key.
    AnimationCall(crate::animation::calls::Call),
    /// The file an embedded resource is saved to: class, property.
    ResourceSave(usize, usize),
    /// The file of a new shader: class, property.
    ShaderFile(usize, usize),
    /// The name of a layer: class, property, layer.
    LayerName(usize, usize, usize),
    InheritedSceneName,
    /// A new file, or another name for one, in Fichiers.
    FileName(crate::file_actions::FileName),
    /// The search of the Export panel.
    ExportSearch,
    /// A field of the Recherche panel.
    FindFiles(crate::find_files::Field),
    /// A field of the Débogueur panel.
    Debugger(crate::debugger::Field),
    /// A field of the TileSet panel.
    TileSet(crate::tile_set::Field),
    /// A field of the SpriteFrames panel, or of the window that cuts an image.
    Sprite(crate::sprites::Field),
    /// How many cells stay empty when the tiles are drawn at random.
    Scattering,
    BatchRename(crate::tree_tools::Field),
    /// How long to look for the area of particles.
    ParticleSeconds,
    /// The filters of the Scene and Inspector docks.
    NodeFilter,
    PropertyFilter,
    /// The filter of a long list of classes, for a new resource.
    ClassFilter,
    FileFilter,
    /// The filters of the script editor's lists, or of the shader editor's.
    CodeFilter(bool),
    MethodFilter,
    /// A field of the project's nodes.
    Batch(crate::batch::Field),
    /// The name or the volume of an audio bus.
    Audio(crate::audio::Field),
    /// A field of the Groupes panel.
    Groups(crate::groups::Field),
    /// A field of the Projet panel.
    Project(crate::project::Field),
}

pub struct NumberInput {
    pub(crate) target: InputTarget,
    pub(crate) text: String,
    pub(crate) select_all: bool,
}

fn rename_field(input: &crate::RenameInput) -> Div {
    div()
        .px_2()
        .py_1()
        .rounded(crate::theme::small())
        .border_1()
        .border_color(rgb(theme::get().accent))
        .bg(rgb(if input.select_all { theme::get().selected } else { theme::get().field }))
        .truncate()
        .child(if input.select_all { input.text.clone() } else { format!("{}▏", input.text) })
}

/// A number as Godot writes it: 17.0, 0.25, three decimals at most.
fn godot_number(value: f64) -> String {
    let text = format!("{:.3}", if value.abs() < 0.0005 { 0. } else { value });
    let text = text.trim_end_matches('0');
    if text.ends_with('.') { format!("{text}0") } else { text.to_owned() }
}

impl NumberInput {
    fn insert(&mut self, text: &str) {
        if matches!(self.target, InputTarget::ClipName(_) | InputTarget::TrackProperty | InputTarget::AnimationCall(_) | InputTarget::NodePropertyText(..) | InputTarget::ResourceSave(..) | InputTarget::ShaderFile(..) | InputTarget::LayerName(..) | InputTarget::InheritedSceneName | InputTarget::FileName(_) | InputTarget::NodeFilter | InputTarget::PropertyFilter | InputTarget::ClassFilter | InputTarget::FileFilter | InputTarget::CodeFilter(_) | InputTarget::MethodFilter | InputTarget::ExportSearch | InputTarget::Audio(crate::audio::Field::Name(_)) | InputTarget::Project(_) | InputTarget::Groups(_) | InputTarget::FindFiles(_) | InputTarget::Batch(_) | InputTarget::Debugger(_)) || matches!(self.target, InputTarget::TileSet(field) if field.text()) || matches!(self.target, InputTarget::Sprite(field) if field.text()) || matches!(self.target, InputTarget::BatchRename(_)) {
            if std::mem::take(&mut self.select_all) {
                self.text.clear();
            }
            // A setting may hold a sentence, such as the description of the game.
            let limit = if matches!(self.target, InputTarget::NodePropertyText(..) | InputTarget::AnimationCall(_) | InputTarget::FindFiles(_) | InputTarget::Batch(_) | InputTarget::Debugger(_)) { 1024usize } else { 64 };
            let room = limit.saturating_sub(self.text.chars().count());
            self.text.extend(text.chars().filter(|c| !c.is_control()).take(room));
            return;
        }
        let text = text.trim();
        let color = matches!(self.target, InputTarget::Optic(_, PropertyValue::Color(_))) || matches!(self.target, InputTarget::Own(_)) || matches!(self.target, InputTarget::Daylight(field) if field.is_color());
        let allowed = |c: char| {
            if color {
                c.is_ascii_hexdigit() || c == '#'
            } else {
                crate::numbers::takes(c)
            }
        };
        let limit = if color { 7 } else { crate::numbers::LONGEST };
        if text.is_empty()
            || !text.chars().all(allowed)
            || text.chars().count() + if self.select_all { 0 } else { self.text.chars().count() } > limit
        {
            return;
        }
        if std::mem::take(&mut self.select_all) {
            self.text.clear();
        }
        self.text.push_str(text);
    }
}

impl Workbench {
    fn step(&self, component: Component) -> f64 {
        component.steps()[self.step_indices[component.index()]]
    }

    pub(super) fn set_transform(&mut self, component: Component, value: Axes) {
        if !self.editable(component) || !value.iter().all(|value| value.is_finite()) {
            return;
        }
        let Some(before) = self.pose else { return };
        if before.axes(component) == Some(value) {
            return;
        }
        let command = format!(
            "edit {}",
            serde_json::json!({"path": self.selection, "component": component.key(), "value": value})
        );
        if self.send_pose(&command) {
            self.pending_edit = Some(PendingEdit {
                path: self.selection.clone(),
                component,
                before,
            });
        }
    }

    fn change_axis(&mut self, component: Component, axis: usize, change: impl FnOnce(f64) -> f64) {
        if let Some(mut values) = self.pose.and_then(|pose| pose.axes(component)) {
            values[axis] = change(values[axis]);
            self.set_transform(component, values);
        }
    }

    pub(super) fn number_key(&mut self, key: &gpui::Keystroke, cx: &mut App) -> bool {
        let Some(input) = &mut self.number_input else {
            return false;
        };
        match key.key.as_str() {
            "escape" => {
                if input.target == InputTarget::ClassFilter {
                    self.properties.choosing = None;
                }
                self.number_input = None;
                self.status.clear();
            }
            "enter" => {
                let target = input.target;
                // The text still selected, as the field opened.
                let untouched = input.select_all;
                let result = match target {
                    InputTarget::Axis(component, axis) => crate::numbers::evaluate(&input.text)
                        .ok_or("Entrez une valeur numérique valide.".to_owned())
                        .map(|value| {
                            self.change_axis(component, axis, |_| value);
                        }),
                    InputTarget::SnapStep(component) => {
                        let text = input.text.clone();
                        self.finish_snap_step(component, &text)
                    }
                    InputTarget::Daylight(field) => {
                        let text = input.text.clone();
                        self.finish_daylight(field, &text)
                    }
                    InputTarget::Own(slot) => {
                        let text = input.text.clone();
                        self.finish_own(slot, &text, cx)
                    }
                    InputTarget::CanvasSnap(field) => {
                        let text = input.text.clone();
                        self.finish_canvas_snap(field, &text)
                    }
                    InputTarget::ClipName(mode) => {
                        let name = input.text.clone();
                        self.finish_clip_name(mode, &name)
                    }
                    InputTarget::NodeProperty(group, index, component) => {
                        let text = input.text.clone();
                        self.finish_property_input(group, index, component, &text, untouched)
                    }
                    InputTarget::NodePropertyText(group, index) => {
                        let text = input.text.clone();
                        self.finish_property_input(group, index, 0, &text, untouched)
                    }
                    InputTarget::InheritedSceneName => {
                        let name = input.text.clone();
                        self.create_inherited_scene(&name)
                    }
                    InputTarget::FileName(name) => {
                        let text = input.text.clone();
                        self.finish_file_name(name, &text)
                    }
                    InputTarget::NodeFilter | InputTarget::PropertyFilter | InputTarget::FileFilter | InputTarget::CodeFilter(_) | InputTarget::MethodFilter => {
                        let text = input.text.clone();
                        self.set_filter(target, &text);
                        Ok(())
                    }
                    InputTarget::ClassFilter => {
                        let text = input.text.clone();
                        self.take_first_class(&text)
                    }
                    InputTarget::ExportSearch => {
                        self.exports.search = input.text.trim().to_owned();
                        Ok(())
                    }
                    InputTarget::FindFiles(field) => {
                        let text = input.text.clone();
                        self.finish_find_field(field, &text)
                    }
                    InputTarget::Batch(field) => {
                        let text = input.text.clone();
                        self.finish_batch_field(field, &text)
                    }
                    InputTarget::Debugger(field) => {
                        let text = input.text.clone();
                        self.finish_debugger_field(field, &text)
                    }
                    InputTarget::TileSet(field) => {
                        let text = input.text.clone();
                        if untouched { Ok(()) } else { self.finish_tile_field(field, &text) }
                    }
                    InputTarget::Scattering => {
                        let text = input.text.clone();
                        self.finish_scattering(&text)
                    }
                    // Each key is already taken into account.
                    InputTarget::BatchRename(_) => Ok(()),
                    InputTarget::ParticleSeconds => {
                        let text = input.text.clone();
                        if untouched { Ok(()) } else { self.finish_particle_seconds(&text) }
                    }
                    InputTarget::Sprite(field) => {
                        let text = input.text.clone();
                        if untouched { Ok(()) } else { self.finish_sprite_field(field, &text) }
                    }
                    InputTarget::Audio(field) => {
                        let text = input.text.clone();
                        if untouched { Ok(()) } else { self.finish_audio_field(field, &text) }
                    }
                    InputTarget::Project(field) => {
                        let text = input.text.clone();
                        self.finish_project_field(field, &text)
                    }
                    InputTarget::Groups(field) => {
                        let text = input.text.clone();
                        self.finish_group_field(field, &text)
                    }
                    InputTarget::ResourceSave(group, index) => {
                        let text = input.text.clone();
                        self.save_resource(group, index, &text)
                    }
                    InputTarget::ShaderFile(group, index) => {
                        let text = input.text.clone();
                        self.create_shader(group, index, &text)
                    }
                    InputTarget::LayerName(group, index, layer) => {
                        let text = input.text.clone();
                        self.finish_layer_name(group, index, layer, &text)
                    }
                    InputTarget::TrackProperty => {
                        let filter = input.text.clone();
                        self.add_property_track(&filter)
                    }
                    InputTarget::AnimationCall(call) => {
                        let text = input.text.clone();
                        self.finish_call(call, &text)
                    }
                    InputTarget::ClipSetting(setting) => crate::numbers::evaluate(&input.text)
                        .ok_or("Entrez une durée en secondes.".to_owned())
                        .and_then(|value| {
                            if self.edit_clip("settings", serde_json::json!({ "field": setting.key(), "value": value })) {
                                Ok(())
                            } else {
                                Err("Une modification est déjà en cours.".to_owned())
                            }
                        }),
                    InputTarget::KeyTime | InputTarget::KeyField(_) => {
                        let field = match target {
                            InputTarget::KeyField(field) => field as i64,
                            _ => -1,
                        };
                        crate::numbers::evaluate(&input.text)
                            .ok_or("Entrez une valeur numérique valide.".to_owned())
                            .and_then(|value| self.set_key_field(field, value))
                    }
                    InputTarget::Optic(property, current) => {
                        if input.text == current.display(property) {
                            Ok(())
                        } else {
                            current
                                .parse(&input.text)
                                .ok_or("Entrez un nombre valide ou une couleur #RRGGBB.".to_owned())
                                .and_then(|value| self.set_optic(property, value))
                        }
                    }
                };
                match result {
                    Ok(()) => {
                        self.number_input = None;
                        // A file says what it became.
                        if !matches!(target, InputTarget::FileName(_)) {
                            self.status.clear();
                        }
                    }
                    Err(error) => self.status = error,
                }
            }
            "backspace" | "delete" => {
                if std::mem::take(&mut input.select_all) {
                    input.text.clear();
                } else {
                    input.text.pop();
                }
            }
            "a" if crate::keys::command(key.modifiers) => input.select_all = true,
            "v" if crate::keys::command(key.modifiers) => {
                if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                    input.insert(&text);
                }
            }
            _ if !key.modifiers.platform && !key.modifiers.control => {
                if let Some(text) = &key.key_char {
                    input.insert(text);
                }
            }
            _ => {}
        }
        // The files follow the filter as it is typed.
        if let Some(text) = self.number_input.as_ref().filter(|input| input.target == InputTarget::FileFilter && !input.select_all).map(|input| input.text.clone()) {
            self.files.filter_by(&text);
        }
        true
    }

    pub(super) fn set_optic(
        &mut self,
        property: Property,
        value: PropertyValue,
    ) -> Result<(), String> {
        if self.busy() || self.selected_paths.len() != 1 {
            return Err("Sélectionnez un seul nœud local.".into());
        }
        let row = self.nodes.iter()
            .find(|row| row.path == self.selection && (row.local || row.inherited))
            .ok_or("Cette propriété est en lecture seule.")?;
        let optics = row.optics.as_ref().ok_or("Cette propriété est en lecture seule.")?;
        let current = optics
            .fields()
            .into_iter()
            .find_map(|(key, value)| (key == property).then_some(value))
            .ok_or("Cette propriété n’est pas disponible pour ce nœud.")?;
        if current == value {
            return Ok(());
        }
        optics.allows(property, value)?;
        if row.inherited {
            let value = match value {
                PropertyValue::Number(number) => serde_json::json!(number),
                PropertyValue::Color(color) => serde_json::json!(color),
                PropertyValue::Toggle(toggle) => serde_json::json!(toggle),
                PropertyValue::Projection(projection) => serde_json::json!(projection),
            };
            return self.edit_property(property.key(), value);
        }
        let change = self.document.set_optic(&self.selection, property, value)?;
        self.stage_edit(change)
    }

    fn optics_section(&self, optics: &Optics, local: bool, inherited: bool, cx: &mut Context<Self>) -> Div {
        let fields = optics.fields();
        let writable = if inherited && !self.busy() {
            fields.iter().map(|(property, _)| *property).collect()
        } else if local && !self.busy() {
            self.document.editable_optics(&self.selection, &fields)
        } else {
            Default::default()
        };
        div()
            .flex()
            .flex_none()
            .flex_col()
            .gap_1()
            .p_1()
            .rounded(crate::theme::medium())
            .bg(rgb(theme::get().chrome))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .px_1()
                    .child(
                        div()
                            .text_size(theme::text(12.))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .child(match optics {
                                Optics::Light { .. } => "Lumière",
                                Optics::Camera { .. } => "Caméra",
                            }),
                    )
                    .children(
                        matches!(optics, Optics::Camera { .. })
                            .then(|| self.camera_view_button(cx)),
                    ),
            )
            .children(fields.into_iter().map(|(property, value)| {
                let editable = writable.contains(&property);
                let target = InputTarget::Optic(property, value);
                let input = self
                    .number_input
                    .as_ref()
                    .filter(|input| input.target == target);
                let label = match input {
                    Some(input) if input.select_all => input.text.clone(),
                    Some(input) => format!("{}▏", input.text),
                    None => value.display(property),
                };
                let control = theme::action(label, editable)
                    .h(theme::tall(23.))
                    .text_size(theme::text(11.))
                    .when(input.is_some(), |control| control.bg(rgb(theme::get().selected)))
                    .id(property.key())
                    .relative()
                    .children(self.point_of(format!("optics:{}", property.key()), cx))
                    .children(self.modes.optics.then(|| {
                        let entity = cx.entity();
                        canvas(
                            move |bounds, _, cx| {
                                entity.update(cx, |this, _| {
                                    this.test.optic_buttons.insert(property, bounds.center());
                                });
                            },
                            |_, _, _, _| {},
                        )
                        .absolute()
                        .inset_0()
                    }))
                    .tooltip(move |_, cx| theme::tooltip(cx, property.key()))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, window, cx| {
                            if !editable || this.busy() {
                                return;
                            }
                            let next = match value {
                                PropertyValue::Toggle(value) => Some(PropertyValue::Toggle(!value)),
                                PropertyValue::Projection(value) => {
                                    Some(PropertyValue::Projection((value + 1) % 3))
                                }
                                _ => None,
                            };
                            if let Some(next) = next {
                                this.number_input = None;
                                if let Err(error) = this.set_optic(property, next) {
                                    this.status = error;
                                }
                            } else {
                                let text = match value {
                                    PropertyValue::Number(value) => value.to_string(),
                                    _ => value.display(property),
                                };
                                this.number_input = Some(NumberInput {
                                    target,
                                    text,
                                    select_all: true,
                                });
                                window.focus(&this.focus, cx);
                                this.status = "Entrée pour valider · Échap pour annuler".into();
                            }
                            cx.notify();
                        }),
                    );
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .px_1()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(theme::text(11.))
                            .text_color(rgb(theme::get().muted))
                            .child(property.label()),
                    )
                    .children(match value {
                        PropertyValue::Color(color) => Some(
                            div()
                                .size(px(12.))
                                .flex_none()
                                .rounded(crate::theme::small())
                                .bg(rgb(color_swatch(color))),
                        ),
                        _ => None,
                    })
                    .child(control)
            }))
    }

    fn camera_view_button(&self, cx: &mut Context<Self>) -> gpui::Stateful<Div> {
        let active = self.camera_view.is_some();
        theme::control("Aperçu", active)
            .h(theme::tall(23.))
            .text_size(theme::text(11.))
            .id("inspect-camera-view")
            .relative()
            .children(self.point_of("camera:preview".into(), cx))
            .tooltip(|_, cx| theme::tooltip(cx, "Voir depuis la caméra sélectionnée"))
            .children(self.modes.optics.then(|| {
                let entity = cx.entity();
                canvas(
                    move |bounds, _, cx| {
                        entity.update(cx, |this, _| {
                            this.test.camera_view_button = Some(bounds.center())
                        });
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .inset_0()
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, _, cx| {
                    if !this.busy() {
                        let path = if active {
                            String::new()
                        } else {
                            this.selection.clone()
                        };
                        this.reveal_panel(Panel::Viewport, cx);
                        this.set_camera_view(&path);
                        cx.notify();
                    }
                }),
            )
    }

    fn inspector_node(&self, row: &SceneNode, cx: &mut Context<Self>) -> Div {
        let path = row.path.clone();
        let rename = self.rename_input.is_none() && self.can_rename();
        let class = Fit::new(row.class.clone()).folded();
        // A narrow panel shows no class.
        let about = format!("{} · {}", row.name, row.class);
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap_1()
            .child(theme::dot(node_color(row)))
            .child(
                div()
                    .id("inspected-node")
                    .min_w_0()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .relative()
                            .children(self.point_of("name:node".into(), cx))
                            .child(div().truncate().child(row.name.clone())),
                    )
                    .child(div().text_size(theme::text(11.)).text_color(rgb(theme::get().muted)).child(class))
                    .tooltip(move |_, cx| theme::tooltip(cx, about.clone())),
            )
            .child(
                theme::icon_quiet(crate::icons::COPY)
                    .size(theme::tall(24.))
                    .id("copy-node-path")
                    .relative()
                    .children(self.point_of("node:copy-path".into(), cx))
                    .tooltip(move |_, cx| {
                        theme::tooltip(cx, format!("Copier le chemin du nœud ({path})"))
                    })
                    .on_click(cx.listener(|this, _, _, cx| {
                        let path = this.selection.clone();
                        cx.write_to_clipboard(ClipboardItem::new_string(path.clone()));
                        this.status = format!("Chemin du nœud copié · {path}");
                        cx.notify();
                    })),
            )
            .children(rename.then(|| {
                theme::icon_quiet(crate::icons::RENAME)
                    .size(theme::tall(24.))
                    .id("rename-node")
                    .relative()
                    .children(self.point_of("node:rename".into(), cx))
                    .tooltip(theme::hint(self.tip("Renommer le nœud", crate::commands::Command::Rename)))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, window, cx| {
                            this.begin_rename(window, cx);
                            cx.notify();
                        }),
                    )
            }))
    }

    pub(super) fn inspector_panel(&self, cx: &mut Context<Self>) -> Div {
        if let Some(effect) = self.effect_inspector(cx) {
            return effect;
        }
        let geometry = cx.entity();
        let inspected = self.inspected();
        let selected = self.nodes.iter().find(|row| row.path == inspected.path);
        let count = inspected.paths.len();
        let (permissions, visibility) = selected
            .filter(|row| count == 1 && (row.local || row.editable || row.inherited) && row.spatial)
            .map(|row| {
                if row.inherited {
                    ([true; 3], true)
                } else {
                    self.document.inspector_permissions(&row.path)
                }
            })
            .unwrap_or_default();
        let transform_editable = |component: Component| {
            permissions[component.index()]
                && inspected.pose.and_then(|pose| pose.axes(component)).is_some()
                && !self.busy()
        };
        let detail = if count == 1
            && !self.busy()
            && !self.selecting.awaiting()
            && !visibility
            && !selected.is_some_and(|row| row.canvas && (row.local || row.editable || row.inherited))
            && !Component::ALL.into_iter().any(transform_editable)
        {
            "Lecture seule"
        } else {
            ""
        };
        let content = match selected {
            Some(_) if count > 1 => div()
                .flex()
                .flex_col()
                .gap_2()
                .child(
                    div()
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .child(format!("{count} nœuds sélectionnés")),
                )
                .child(
                    div()
                        .text_size(theme::text(11.))
                        .text_color(rgb(theme::get().muted))
                        .child(if self.canvas_scene() {
                            "Déplacez, tournez ou redimensionnez-les ensemble dans la vue."
                        } else if self.group_editable {
                            "Utilisez les gizmos pour modifier la sélection."
                        } else {
                            "Le groupe contient un nœud en lecture seule."
                        }),
                ),
            Some(row) => self.inspector_node(row, cx),
            None => div()
                .text_color(rgb(theme::get().muted))
                .child("Sélectionnez un nœud dans la scène."),
        };
        let godot = theme::godot_style();
        let single = selected.filter(|_| count == 1);
        if godot {
            let signals = self.signals_shown();
            let body = match single {
                _ if signals && single.is_none() => vec![div().text_color(rgb(theme::get().muted)).child("Sélectionnez un seul nœud pour voir ses signaux.")],
                Some(row) if signals => vec![self.signal_section(row, cx)],
                Some(row) => {
                    let transform = inspected.pose.map(|pose| Component::ALL.map(|component| self.godot_transform(component, pose.axes(component), transform_editable(component), cx)));
                    let mut body: Vec<Div> = Vec::new();
                    body.extend(self.rename_input.as_ref().map(rename_field));
                    body.extend((row.local && self.document.is_instance_root(&row.path)).then(|| self.editable_children_row(&row.path, cx)));
                    body.extend(row.optics.as_ref().map(|optics| self.optics_section(optics, row.local, row.inherited, cx)));
                    body.extend(self.godot_properties(row, transform, visibility, cx));
                    body
                }
                None => vec![content],
            };
            return div()
                .size_full()
                .relative()
                .flex()
                .flex_col()
                .overflow_hidden()
                .bg(rgb(theme::get().panel))
                .children((!signals).then(|| self.godot_object(single, cx)))
                .child(self.pane_header(Panel::Inspector, detail, None, cx))
                .child(
                    div()
                        .id("inspecteur-contenu")
                        .flex_1()
                        .min_h_0()
                        .overflow_y_scroll()
                        .track_scroll(&self.properties.scroll)
                        .pl(px(6.))
                        .pr(px(14.))
                        .pt(px(6.))
                        .flex()
                        .flex_col()
                        .gap(px(3.))
                        .children(body)
                        .child(self.value_mouse(cx)),
                )
                .child(canvas(move |bounds, _, cx| geometry.update(cx, |this, _| this.inspector_pane = bounds), |_, _, _, _| {}).absolute().inset_0());
        }
        // Autour de l’objet has them in their own tab.
        let object = self.layout.interface() == crate::commands::ProfileId::Object;
        if self.signals_shown() {
            let body = match single {
                Some(row) => self.signal_section(row, cx),
                None => div().text_color(rgb(theme::get().muted)).child("Sélectionnez un seul nœud pour voir ses signaux."),
            };
            return div()
                .size_full()
                .flex()
                .flex_col()
                .overflow_hidden()
                .bg(rgb(theme::get().panel))
                .child(self.pane_header(Panel::Inspector, detail, None, cx))
                .child(div().id("object-signals").flex_1().min_h_0().overflow_y_scroll().p_2().child(body));
        }
        div()
            .size_full()
            .relative()
            .flex()
            .flex_col()
            .overflow_hidden()
            .bg(rgb(theme::get().panel))
            .child(self.pane_header(Panel::Inspector, detail, None, cx))
            .child(
                div()
                    .id("inspecteur-contenu")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_scroll(&self.properties.scroll)
                    .p_2()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(content)
                    .children(selected.filter(|_| count == 1 && !object).map(|row| self.signal_section(row, cx)))
                    .children(self.rename_input.as_ref().map(rename_field))
                    .children(
                        selected
                            .filter(|_| count == 1)
                            .and_then(|row| row.visible)
                            .map(|visible| {
                                self.visibility_row(visible, visibility && !self.busy(), cx)
                            }),
                    )
                    .children(
                        selected
                            .filter(|row| count == 1 && row.local && self.document.is_instance_root(&row.path))
                            .map(|row| self.editable_children_row(&row.path, cx)),
                    )
                    .children(selected.filter(|_| count == 1).and_then(|row| {
                        row.optics
                            .as_ref()
                            .map(|optics| self.optics_section(optics, row.local, row.inherited, cx))
                    }))
                    .children(
                        inspected.pose
                            .map(|pose| {
                                Component::ALL.map(|component| {
                                    self.transform_section(
                                        component,
                                        pose.axes(component),
                                        transform_editable(component),
                                        cx,
                                    )
                                })
                            })
                            .into_iter()
                            .flatten(),
                    )
                    .children(self.property_sections(cx))
                    .child(self.value_mouse(cx)),
            )
            .child(
                canvas(
                    move |bounds, _, cx| {
                        geometry.update(cx, |this, _| this.inspector_pane = bounds)
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .inset_0(),
            )
    }

    /// Godot's "Editable Children" for an instance: its children then take overrides.
    fn editable_children_row(&self, path: &str, cx: &mut Context<Self>) -> Div {
        let on = self.document.editable_children(path);
        let enabled = !self.busy();
        let path = path.to_owned();
        div()
            .flex()
            .flex_none()
            .items_center()
            .justify_between()
            .px_1()
            .gap_1()
            .child(self.row_name("Enfants modifiables", cx))
            .child(
                theme::action(if on { "Oui" } else { "Non" }, enabled)
                    .flex_none()
                    .text_size(theme::text(11.))
                    .h(theme::tall(21.))
                    .relative()
                    .children(self.point_of("editable-children".into(), cx))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            if enabled && !this.busy() {
                                this.number_input = None;
                                let result = this.document.set_editable_children(&path, !on).and_then(|change| match change {
                                    Some(change) => this.stage_edit(change),
                                    None => Ok(()),
                                });
                                if let Err(error) = result {
                                    this.status = error;
                                }
                                cx.notify();
                            }
                        }),
                    ),
            )
    }

    /// The name of a row, cut before its button and whole in a tooltip.
    fn row_name(&self, name: &'static str, cx: &mut Context<Self>) -> gpui::Stateful<Div> {
        div()
            .id(name)
            .relative()
            .min_w_0()
            .text_size(theme::text(11.))
            .text_color(rgb(theme::get().muted))
            .children(self.point_of(format!("name:{name}"), cx))
            .tooltip(theme::hint(name))
            .child(div().truncate().child(name))
    }

    pub(super) fn visibility_row(&self, visible: bool, editable: bool, cx: &mut Context<Self>) -> Div {
        let verify = self.verify.is_some() && (self.test.step == 11 && !self.modes.gizmo || self.modes.late);
        div()
            .flex()
            .flex_none()
            .items_center()
            .justify_between()
            .px_1()
            .gap_1()
            .child(self.row_name("Visibilité locale", cx))
            .child(
                theme::action(if visible { "Visible" } else { "Masqué" }, editable)
                    .flex_none()
                    .text_size(theme::text(11.))
                    .h(theme::tall(21.))
                    .relative()
                    .children(self.point_of("visibility".into(), cx))
                    .children(verify.then(|| {
                        let entity = cx.entity();
                        canvas(
                            move |bounds, _, cx| {
                                entity.update(cx, |this, _| {
                                    this.test.visibility_button = Some(bounds.center())
                                });
                            },
                            |_, _, _, _| {},
                        )
                        .absolute()
                        .inset_0()
                    }))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            if editable && !this.busy() {
                                this.number_input = None;
                                let result = if this.nodes.iter().any(|row| row.path == this.selection && row.inherited) {
                                    this.edit_property("visible", serde_json::json!(!visible))
                                } else {
                                    this.document
                                        .set_visibility(&this.selection, !visible)
                                        .and_then(|change| match change {
                                            Some(change) => this.stage_edit(change),
                                            None => Ok(()),
                                        })
                                };
                                if let Err(error) = result {
                                    this.status = error;
                                }
                                cx.notify();
                            }
                        }),
                    ),
            )
    }

    /// Position, rotation or scale as Godot shows them: a name, then X, Y and Z.
    fn godot_transform(&self, component: Component, axes: Option<Axes>, editable: bool, cx: &mut Context<Self>) -> Div {
        let label = match component {
            Component::Position => "Position",
            Component::Rotation => "Rotation",
            Component::Scale => "Scale",
        };
        div()
            .flex()
            .flex_none()
            .flex_col()
            .pl(px(12.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .h(theme::tall(28.))
                    .pl(px(8.))
                    .child(label)
                    .children((editable && axes != Some(component.defaults())).then(|| {
                        theme::icon_quiet(crate::icons::REVERT)
                            .size(theme::tall(24.))
                            .id(format!("reset-{}", component.key()))
                            .relative()
                            .children(self.point_of(format!("reset:{}", component.label()), cx))
                            .tooltip(move |_, cx| theme::tooltip(cx, format!("Réinitialiser la propriété {label}")))
                            .on_mouse_down(MouseButton::Left, cx.listener(move |this, _, _, cx| {
                                this.number_input = None;
                                this.set_transform(component, component.defaults());
                                cx.notify();
                            }))
                    })),
            )
            .child(match axes {
                Some(axes) => {
                    // One under the other when a number has no room beside the others.
                    let stacked = self.inspector_pane.size.width < px(220.);
                    let fields = axes.into_iter().enumerate().map(|(axis, value)| self.axis_input(component, axis, value, editable, cx));
                    let fields = fields.map(|field| div().flex().when(!stacked, |place| place.flex_1().min_w_0()).child(field));
                    div().flex().when(stacked, |list| list.flex_col()).rounded(px(3.)).bg(rgb(theme::get().field)).children(fields)
                }
                None => div().pl(px(8.)).text_color(rgb(theme::get().muted)).child("Cette base ne peut pas être décomposée."),
            })
    }

    fn transform_section(
        &self,
        component: Component,
        axes: Option<Axes>,
        editable: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let step = self.step(component);
        let unit = if component == Component::Rotation {
            "°"
        } else {
            ""
        };
        let narrow = self.inspector_pane.size.width < NARROW;
        let tight = self.inspector_pane.size.width < TIGHT;
        div()
            .flex()
            .flex_none()
            .flex_col()
            .px_1()
            .pb_1()
            .gap(px(2.))
            .bg(rgb(theme::get().chrome))
            .rounded(crate::theme::medium())
            .child(
                div()
                    .h(theme::tall(24.))
                    .flex()
                    .items_center()
                    .gap_1()
                    .px_1()
                    .child(
                        div()
                            .id(format!("title-{}", component.key()))
                            .flex_1()
                            .min_w_0()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .when(narrow, |title| title.tooltip(theme::hint(component.label())))
                            .child(Fit::new(component.label()).or_cut().over(0, self.point_of(format!("name:{}", component.label()), cx).filter(|_| narrow))),
                    )
                    .children(editable.then(|| {
                        theme::quiet(if tight { format!("{step}{unit}") } else { format!("Pas {step}{unit}") })
                            // The name of the row needs the room in a narrow panel.
                            .when(narrow, |button| button.px(px(2.)))
                            .flex_none()
                            .text_size(theme::text(10.))
                            .h(theme::tall(21.))
                            .id(format!("step-{}", component.key()))
                            .relative()
                            .children(self.point_of(format!("step:{}", component.label()), cx))
                            .tooltip(|_, cx| {
                                theme::tooltip(cx, "Changer le pas des boutons − et +")
                            })
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _, _, cx| {
                                    let index = &mut this.step_indices[component.index()];
                                    *index = (*index + 1) % component.steps().len();
                                    cx.notify();
                                }),
                            )
                    }))
                    .children((editable && axes != Some(component.defaults())).then(|| {
                        theme::icon_quiet(crate::icons::REVERT)
                            .size(theme::tall(21.))
                            .id(format!("reset-{}", component.key()))
                            .relative()
                            .children(self.point_of(format!("reset:{}", component.label()), cx))
                            .tooltip(move |_, cx| {
                                theme::tooltip(
                                    cx,
                                    format!("Réinitialiser la propriété {}", component.label()),
                                )
                            })
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _, _, cx| {
                                    this.number_input = None;
                                    this.set_transform(component, component.defaults());
                                    cx.notify();
                                }),
                            )
                    })),
            )
            .children(
                axes.map(|axes| {
                    axes.into_iter()
                        .enumerate()
                        .map(|(axis, value)| {
                            let verify = self.verify.is_some()
                                && !self.modes.gizmo
                                && editable
                                && (2..=4).contains(&self.test.step)
                                && self.test.step - 2 == component.index()
                                && axis == usize::from(component == Component::Scale);
                            div()
                                .flex()
                                .items_center()
                                .gap(px(if tight { 2. } else { 4. }))
                                .child(self.axis_input(component, axis, value, editable, cx))
                                .child(
                                    theme::action("−", editable)
                                        .flex_none()
                                        .px(px(if tight { 2. } else { 8. }))
                                        .h(theme::tall(21.))
                                        .relative()
                                        .children(self.point_of(format!("less:{}:{axis}", component.label()), cx))
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(move |this, _, _, cx| {
                                                this.number_input = None;
                                                this.change_axis(component, axis, |value| {
                                                    value - step
                                                });
                                                cx.notify();
                                            }),
                                        ),
                                )
                                .child(
                                    theme::action("+", editable)
                                        .flex_none()
                                        .px(px(if tight { 2. } else { 8. }))
                                        .h(theme::tall(21.))
                                        .relative()
                                        .children(self.point_of(format!("more:{}:{axis}", component.label()), cx))
                                        .children(verify.then(|| {
                                            let entity = cx.entity();
                                            canvas(
                                                move |bounds, _, cx| {
                                                    entity.update(cx, |this, _| {
                                                        this.test.button =
                                                            Some((component, bounds.center()))
                                                    });
                                                },
                                                |_, _, _, _| {},
                                            )
                                            .absolute()
                                            .inset_0()
                                        }))
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(move |this, _, _, cx| {
                                                this.number_input = None;
                                                this.change_axis(component, axis, |value| {
                                                    value + step
                                                });
                                                cx.notify();
                                            }),
                                        ),
                                )
                        })
                        .collect::<Vec<_>>()
                })
                .into_iter()
                .flatten(),
            )
            .children(axes.is_none().then(|| {
                div()
                    .px_1()
                    .pb_1()
                    .text_size(theme::text(11.))
                    .text_color(rgb(theme::get().muted))
                    .child("Cette base ne peut pas être décomposée.")
            }))
    }

    fn axis_input(
        &self,
        component: Component,
        axis: usize,
        value: f64,
        editable: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let input = self
            .number_input
            .as_ref()
            .filter(|input| input.target == InputTarget::Axis(component, axis));
        let caption = match input {
            Some(input) if input.select_all => input.text.clone(),
            Some(input) => format!("{}▏", input.text),
            None if theme::godot_style() => godot_number(value),
            None if component == Component::Rotation => format!("{value:.3}°"),
            None => format!("{value:.3}"),
        };
        let tint = theme::get().axes[axis];
        let tight = self.inspector_pane.size.width < TIGHT;
        let angle = theme::godot_style() && component == Component::Rotation && input.is_none();
        div()
            .relative()
            .children(self.point_of(format!("axis:{}:{axis}", component.label()), cx))
            .flex()
            .flex_1()
            .min_w_0()
            .h(px(if theme::godot_style() { 28. } else { 21. }))
            .items_center()
            .gap(px(if tight { 2. } else { 4. }))
            .px(px(if tight { 4. } else { 8. }))
            .rounded(crate::theme::small())
            .border_1()
            .border_color(rgb(if input.is_some() {
                theme::get().accent
            } else if theme::godot_style() {
                theme::get().field
            } else {
                theme::get().border
            }))
            .bg(rgb(if input.is_some_and(|input| input.select_all) {
                theme::get().selected
            } else {
                theme::get().field
            }))
            .text_color(rgb(if editable { theme::get().text } else { theme::get().muted }))
            .text_size(px(theme::field().1))
            .when(editable, |field| {
                field
                    .hover(|style| style.bg(rgb(theme::get().control)))
                    .cursor_pointer()
            })
            .child(
                div()
                    .map(|name| if theme::godot_style() { name.flex_none().w(px(16.)).opacity(0.5) } else { name.font_weight(gpui::FontWeight::SEMIBOLD) })
                    .text_color(rgb(tint))
                    .child(if theme::godot_style() { ["x", "y", "z"][axis] } else { ["X", "Y", "Z"][axis] }),
            )
            .child(
                div()
                    .id(format!("value-{}-{axis}", component.key()))
                    .flex_1()
                    .min_w_0()
                    .when(self.inspector_pane.size.width < NARROW && input.is_none(), |value| value.tooltip(theme::hint(caption.clone())))
                    .when(!theme::godot_style(), |value| value.text_right())
                    .truncate()
                    .map(|text| if angle {
                        text.flex().gap(px(2.)).child(caption).child(div().text_color(rgb(theme::get().disabled)).child("°"))
                    } else if input.is_some() {
                        text.child(caption)
                    } else {
                        text.child(Fit::new(caption).or_cut())
                    }),
            )
            // Godot marks the angle between -360° and 360° under its value.
            .children(angle.then(|| {
                div().absolute().left(px(7.)).right(px(12.)).bottom(px(2.)).h(px(2.)).bg(rgb(theme::get().control)).child(
                    div().absolute().left(gpui::relative(((value + 360.) / 720.).clamp(0., 1.) as f32)).top(px(-1.)).w(px(4.)).h(px(4.)).bg(rgb(theme::get().text)),
                )
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, window, cx| {
                    if this.editable(component) {
                        this.number_input = Some(NumberInput {
                            target: InputTarget::Axis(component, axis),
                            text: value.to_string(),
                            select_all: true,
                        });
                        this.status = "Entrée pour valider · Échap pour annuler".into();
                        window.focus(&this.focus, cx);
                        cx.notify();
                    }
                }),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numeric_input_replaces_the_selection_and_accepts_a_decimal_comma() {
        let mut input = NumberInput {
            target: InputTarget::Axis(Component::Scale, 1),
            text: "1".into(),
            select_all: true,
        };
        input.insert("a = 1;");
        assert_eq!(input.text, "1");
        assert!(input.select_all);
        input.insert(" -0,25 ");
        assert_eq!(crate::numbers::evaluate(&input.text), Some(-0.25));
        assert!(!input.select_all);
        input.insert("*(2+2)");
        assert_eq!(crate::numbers::evaluate(&input.text), Some(-1.));
    }
}
