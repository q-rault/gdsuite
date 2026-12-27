use crate::{
    SceneNode, Workbench,
    document::{Connection, FileText},
    theme,
};
use gdsyntax::ast::Member;
use gpui::{Context, Div, div, prelude::*, px, rgb};
use serde::Deserialize;

#[derive(Clone, Deserialize)]
pub struct Signal {
    name: String,
    arguments: Vec<String>,
}

#[derive(Default)]
pub struct Picker {
    signal: Option<String>,
    target: Option<String>,
}

fn compatible_methods(text: &str, count: usize) -> Vec<String> {
    gdsyntax::parse(text)
        .file()
        .members()
        .filter_map(|member| {
            let Member::Func(method) = member else {
                return None;
            };
            if method.is_static() || method.body().is_none() {
                return None;
            }
            let mut required = 0;
            let mut positional = 0;
            let mut rest = false;
            if let Some(params) = method.params() {
                for param in params.params() {
                    if param.is_rest() {
                        rest = true;
                    } else {
                        positional += 1;
                        required += usize::from(param.default_value().is_none());
                    }
                }
            }
            if count < required || (!rest && count > positional) {
                return None;
            }
            method.name().map(|name| name.text().to_owned())
        })
        .collect()
}

fn callback(text: &str, node: &str, signal: &Signal, inherited: &[String]) -> (String, String) {
    let stem: String = crate::script::snake_case(node)
        .chars()
        .map(|ch| if ch.is_ascii_alphanumeric() { ch } else { '_' })
        .collect();
    let base = format!("_on_{stem}_{}", signal.name);
    let names: Vec<_> = gdsyntax::parse(text)
        .file()
        .members()
        .filter_map(|member| {
            match member {
                Member::Func(node) => node.name(),
                Member::Signal(node) => node.name(),
                Member::Var(node) => node.name(),
                Member::Const(node) => node.name(),
                Member::Class(node) => node.name(),
                Member::Enum(node) => node.name(),
                _ => None,
            }
            .map(|token| token.text().to_owned())
        })
        .collect();
    let method = (1..)
        .map(|index| {
            if index == 1 {
                base.clone()
            } else {
                format!("{base}_{index}")
            }
        })
        .find(|name| !names.contains(name) && !inherited.contains(name))
        .expect("free callback name");
    let newline = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let indent = text
        .lines()
        .find(|line| !line.trim().is_empty() && line.starts_with([' ', '\t']))
        .map_or("\t", |line| {
            &line[..line.len() - line.trim_start_matches([' ', '\t']).len()]
        });
    let arguments = (1..=signal.arguments.len())
        .map(|index| format!("_arg_{index}"))
        .collect::<Vec<_>>()
        .join(", ");
    let mut output = text.to_owned();
    if !text.is_empty() {
        if !text.ends_with(newline) {
            output.push_str(newline);
        }
        if !output.ends_with(&format!("{newline}{newline}")) {
            output.push_str(newline);
        }
    }
    output.push_str(&format!(
        "func {method}({arguments}) -> void:{newline}{indent}pass{newline}"
    ));
    (method, output)
}

impl SceneNode {
    fn gd_script(&self) -> Option<&str> {
        self.script_path
            .strip_prefix("res://")
            .filter(|path| path.ends_with(".gd"))?;
        Some(&self.script_path)
    }
}

impl Workbench {
    pub(super) fn signal_script_pending(&self, resource: &str) -> bool {
        let pending_file = self
            .pending_reload
            .as_ref()
            .and_then(|pending| match &pending.action {
                crate::ReloadAction::Edit(change)
                    if matches!(change.operation, crate::SceneOperation::Signal) =>
                {
                    change.file.as_ref().map(|file| file.path.as_str())
                }
                crate::ReloadAction::History {
                    redo,
                    operation: crate::SceneOperation::Signal,
                } => self.document.history_file(*redo),
                _ => None,
            });
        pending_file == Some(resource)
    }

    pub(super) fn check_signal_script(&self, resource: &str) -> Result<(), String> {
        self.check_file_free(resource)?;
        if self
            .script
            .every()
            .any(|open| open.resource == resource && open.buffer.dirty())
        {
            return Err("Enregistrez le script avant de modifier cette connexion.".into());
        }
        Ok(())
    }

    pub(super) fn restore_signal_preview(&self, resource: &str) {
        if let (Some(relative), Ok(text)) = (
            resource.strip_prefix("res://"),
            self.document.file_text(resource),
        )
            && let Err(error) = std::fs::write(self.preview.join(relative), text) {
                eprintln!("Impossible de rétablir {resource} dans la prévisualisation : {error}");
            }
    }

    pub(super) fn close_signal_script(&mut self, resource: &str) {
        self.drop_scripts(|open| open.resource == resource);
    }

    fn connect_signal(
        &mut self,
        source: &str,
        signal: &Signal,
        target: &str,
        method: Option<&str>,
    ) -> Result<(), String> {
        if self.busy() || self.selected_paths.as_slice() != [source] {
            return Err("La sélection a changé ou la scène est occupée.".into());
        }
        let from = self
            .nodes
            .iter()
            .find(|row| row.path == source)
            .ok_or("Nœud source introuvable.")?;
        let to = self
            .nodes
            .iter()
            .find(|row| row.path == target)
            .ok_or("Nœud cible introuvable.")?;
        let resource = to
            .gd_script()
            .ok_or("Le nœud cible doit avoir un script GDScript dans le projet.")?
            .to_owned();
        self.check_signal_script(&resource)?;
        let text = self.document.file_text(&resource)?;
        if gdsyntax::parse(&text).has_errors() {
            return Err(
                "Corrigez les erreurs de syntaxe du script cible avant de connecter le signal."
                    .into(),
            );
        }
        let (method, file) = if let Some(method) = method {
            if !compatible_methods(&text, signal.arguments.len())
                .iter()
                .any(|name| name == method)
            {
                return Err("La fonction n’accepte pas les arguments du signal.".into());
            }
            (method.to_owned(), None)
        } else {
            let (method, text) = callback(&text, &from.name, signal, &to.script_methods);
            if gdsyntax::parse(&text).has_errors() {
                return Err("Impossible de générer la fonction de ce signal.".into());
            }
            (
                method,
                Some(FileText {
                    path: resource.clone(),
                    text,
                }),
            )
        };
        let value = Connection {
            signal: signal.name.clone(),
            from: source.to_owned(),
            to: target.to_owned(),
            method,
        };
        let generated = file.is_some();
        let change = self.document.set_connection(&value, true, file)?;
        if let Err(error) = self.stage_edit(change) {
            if generated {
                self.restore_signal_preview(&resource);
            }
            return Err(error);
        }
        if generated {
            self.close_signal_script(&resource);
        }
        self.signal_picker = None;
        Ok(())
    }

    pub(super) fn verify_launch_connection(&mut self) {
        let source = self.selection.clone();
        let node = self.nodes.iter().find(|row| row.path == source).unwrap();
        let signal = node.signals.iter().find(|signal| signal.name == "launched").unwrap().clone();
        self.connect_signal(&source, &signal, &source, Some("report_launch")).unwrap();
    }

    pub(super) fn verify_signal_step(&mut self) -> bool {
        let source = "ExtraFloor1";
        let script = "res://stage/workbench_signal.gd";
        let node = self.nodes.iter().find(|row| row.path == source).unwrap();
        let signal = node
            .signals
            .iter()
            .find(|signal| signal.name == "changed_value")
            .unwrap()
            .clone();
        assert_eq!(signal.arguments, ["value"]);
        assert!(
            node.signals
                .iter()
                .any(|signal| signal.name == "tree_entered")
        );
        let connections = self.document.connections_from(source);
        let callback = "_on_extra_floor_1_changed_value";
        match self.test.step {
            1 => {
                assert!(connections.is_empty());
                self.connect_signal(source, &signal, source, None).unwrap();
            }
            2 => {
                assert_eq!(connections[0].method, callback);
                assert!(self.document.file_changed(script));
                self.history(false);
            }
            3 => {
                assert!(connections.is_empty());
                assert!(!self.document.file_changed(script));
                self.history(true);
            }
            4 | 6 => {
                assert_eq!(
                    connections[0].method,
                    if self.test.step == 4 {
                        callback
                    } else {
                        "existing"
                    }
                );
                let change = self
                    .document
                    .set_connection(&connections[0], false, None)
                    .unwrap();
                self.stage_edit(change).unwrap();
            }
            5 | 7 => {
                assert!(connections.is_empty());
                let method = if self.test.step == 5 {
                    "existing"
                } else {
                    callback
                };
                self.connect_signal(source, &signal, source, Some(method))
                    .unwrap();
            }
            8 => {
                assert_eq!(connections.len(), 1);
                assert_eq!(connections[0].method, callback);
                self.save();
                assert!(!self.document.dirty(), "{}", self.status);
                println!(
                    "SIGNALS PASS native and script signals, generated and existing callbacks, undo, redo, disconnect, save"
                );
                return true;
            }
            _ => unreachable!(),
        }
        assert!(self.busy(), "{}", self.status);
        self.test.step += 1;
        false
    }

    pub(super) fn signal_section(&self, node: &SceneNode, cx: &mut Context<Self>) -> Div {
        let mut section = div().flex().flex_col().gap_1().child(
            theme::quiet(if self.signal_picker.is_some() {
                "Masquer les signaux"
            } else {
                "Signaux"
            })
            .id("signals-toggle")
            .relative()
            .children(self.point_of("signals:toggle".into(), cx))
            .on_click(cx.listener(|this, _, _, cx| {
                this.signal_picker = this.signal_picker.is_none().then(Picker::default);
                cx.notify();
            })),
        );
        let Some(picker) = &self.signal_picker else {
            return section;
        };
        let connections = self.document.connections_from(&node.path);
        let mut available = node.signals.clone();
        for connection in &connections {
            if !available
                .iter()
                .any(|signal| signal.name == connection.signal)
            {
                available.push(Signal {
                    name: connection.signal.clone(),
                    arguments: Vec::new(),
                });
            }
        }
        for signal in &available {
            let active = picker.signal.as_deref() == Some(&signal.name);
            let name = signal.name.clone();
            section = section.child(
                theme::quiet(format!("{}({})", signal.name, signal.arguments.join(", ")))
                    .id(format!("signal-{}", signal.name))
                    .relative()
                    .children(self.point_of(format!("signals:signal:{}", signal.name), cx))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(picker) = &mut this.signal_picker {
                            picker.signal = (!active).then(|| name.clone());
                            picker.target = None;
                        }
                        cx.notify();
                    })),
            );
            if !active {
                continue;
            }
            for (index, value) in connections
                .iter()
                .filter(|value| value.signal == signal.name)
                .cloned()
                .enumerate()
            {
                let same = value.clone();
                section = section.child(
                    div()
                        .flex()
                        .items_center()
                        .gap_1()
                        .child(
                            div()
                                .min_w_0()
                                .flex_1()
                                .truncate()
                                .child(format!("{} → {}", value.to, value.method)),
                        )
                        .child(
                            theme::quiet("Déconnecter")
                                .id(("disconnect-signal", index))
                                .relative()
                                .children(self.point_of(format!("signals:disconnect:{index}"), cx))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if !this.busy()
                                        && this.selected_paths.as_slice() == [same.from.as_str()]
                                        && let Err(error) = this
                                            .document
                                            .set_connection(&same, false, None)
                                            .and_then(|change| this.stage_edit(change))
                                        {
                                            this.status = error;
                                        }
                                    cx.notify();
                                })),
                        ),
                );
            }
            if !node
                .signals
                .iter()
                .any(|candidate| candidate.name == signal.name)
            {
                continue;
            }
            let targets = self.nodes.iter().filter(|row| row.gd_script().is_some());
            if targets.clone().next().is_none() {
                section = section.child(
                    div()
                        .text_color(rgb(theme::get().muted))
                        .child("Attachez un script à un nœud cible."),
                );
            }
            for target in targets {
                let selected = picker.target.as_deref() == Some(&target.path);
                let path = target.path.clone();
                section = section.child(
                    theme::quiet(format!(
                        "Cible · {}",
                        if path == "." { &target.name } else { &path }
                    ))
                    .id(format!("signal-target-{path}"))
                    .relative()
                    .children(self.point_of(format!("signals:target:{path}"), cx))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(picker) = &mut this.signal_picker {
                            picker.target = (!selected).then(|| path.clone());
                        }
                        cx.notify();
                    })),
                );
                if !selected {
                    continue;
                }
                let resource = target.gd_script().expect("target has script");
                let methods = self.document.file_text(resource).map_or_else(
                    |_| Vec::new(),
                    |text| compatible_methods(&text, signal.arguments.len()),
                );
                for (index, method) in methods.into_iter().map(Some).chain([None]).enumerate() {
                    let source = node.path.clone();
                    let path = target.path.clone();
                    let signal = signal.clone();
                    let label = method.as_ref().map_or_else(
                        || "Créer et connecter une fonction".to_owned(),
                        |name| format!("Connecter à {name}"),
                    );
                    section = section.child(
                        theme::quiet(label)
                            .id(("connect-signal", index))
                            .relative()
                            .children(self.point_of(format!("signals:connect:{index}"), cx))
                            .pl(px(12.))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if let Err(error) =
                                    this.connect_signal(&source, &signal, &path, method.as_deref())
                                {
                                    this.status = error;
                                }
                                cx.notify();
                            })),
                    );
                }
            }
        }
        section
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn creates_a_unique_callback_with_the_signal_arity_and_original_indentation() {
        let signal = Signal {
            name: "pressed".into(),
            arguments: vec!["button".into()],
        };
        let script = "extends Node3D\r\nfunc _on_button_pressed():\r\n    pass";
        let (name, generated) =
            callback(script, "Button", &signal, &["_on_button_pressed_2".into()]);
        assert_eq!(name, "_on_button_pressed_3");
        assert!(generated.starts_with(script));
        assert!(generated.ends_with("func _on_button_pressed_3(_arg_1) -> void:\r\n    pass\r\n"));
        assert!(!gdsyntax::parse(&generated).has_errors());
        assert_eq!(compatible_methods(&generated, 1), [name]);
    }
}
