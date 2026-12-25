use super::{Document, FileText, SceneChange, SceneOperation, span};
use gdsyntax::resource::{self, Section};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Connection {
    pub signal: String,
    pub from: String,
    pub to: String,
    pub method: String,
}

fn connection(section: &Section) -> Option<Connection> {
    if section.name().as_deref() != Some("connection") {
        return None;
    }
    Some(Connection {
        signal: section.field_str("signal")?,
        from: section.field_str("from")?,
        to: section.field_str("to")?,
        method: section.field_str("method")?,
    })
}

impl Document {
    pub fn connections_from(&self, from: &str) -> Vec<Connection> {
        resource::parse(&self.text)
            .file()
            .sections()
            .filter_map(|section| connection(&section))
            .filter(|connection| connection.from == from)
            .collect()
    }

    pub fn set_connection(
        &self,
        connection: &Connection,
        connect: bool,
        file: Option<FileText>,
    ) -> Result<SceneChange, String> {
        let text = edit_connection(&self.text, connection, connect)?;
        let selection = vec![connection.from.clone()];
        Ok(SceneChange {
            text,
            before: selection.clone(),
            after: selection,
            operation: SceneOperation::Signal,
            file,
        })
    }

    pub fn script_history_current(&self, redo: bool) -> bool {
        let edit = if redo {
            self.redo.last()
        } else {
            self.undo.last()
        };
        edit.and_then(|edit| edit.file.as_ref())
            .is_some_and(|edit| {
                let tracked = &self.files[&edit.path];
                let expected = if redo { &edit.previous } else { &edit.next };
                tracked.text == *expected
                    && std::fs::read(&tracked.disk)
                        .is_ok_and(|bytes| bytes == tracked.saved.as_bytes())
            })
    }
}

fn edit_connection(text: &str, value: &Connection, connect: bool) -> Result<String, String> {
    let parsed = resource::parse(text);
    let sections: Vec<_> = parsed.file().sections().collect();
    let existing = sections
        .iter()
        .find(|section| connection(section).as_ref() == Some(value));
    let newline = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let mut output = text.to_owned();
    if connect {
        if existing.is_some() {
            return Err("Ce signal est déjà connecté à cette fonction.".into());
        }
        let quoted = |value: &str| serde_json::Value::String(value.to_owned()).to_string();
        let tag = format!(
            "[connection signal={} from={} to={} method={}]",
            quoted(&value.signal),
            quoted(&value.from),
            quoted(&value.to),
            quoted(&value.method)
        );
        if let Some(editable) = sections
            .iter()
            .find(|section| section.name().as_deref() == Some("editable"))
        {
            output.insert_str(span(editable).start, &format!("{tag}{newline}{newline}"));
        } else {
            if !output.ends_with(newline) {
                output.push_str(newline);
            }
            if !output.ends_with(&format!("{newline}{newline}")) {
                output.push_str(newline);
            }
            output.push_str(&format!("{tag}{newline}"));
        }
    } else {
        let section = existing.ok_or("Cette connexion n’existe plus dans la scène.")?;
        let range = span(section);
        let tail = &text[range.end..];
        let trim = if tail.starts_with(&format!("{newline}{newline}")) {
            2 * newline.len()
        } else if tail.starts_with(newline) {
            newline.len()
        } else {
            0
        };
        let start = if range.end + trim == text.len()
            && text[..range.start].ends_with(&format!("{newline}{newline}"))
        {
            range.start - newline.len()
        } else {
            range.start
        };
        output.replace_range(start..range.end + trim, "");
    }
    if resource::parse(&output).has_errors() {
        return Err("Impossible de générer une connexion valide.".into());
    }
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edits_only_the_connection_and_keeps_editable_tags_last() {
        let level =
            "[gd_scene format=3]\r\n\r\n[node name=\"Level\" type=\"Node3D\" unique_id=1]\r\n";
        let value = Connection {
            signal: "ready".into(),
            from: ".".into(),
            to: ".".into(),
            method: "_on_ready".into(),
        };
        for suffix in ["", "\r\n[editable path=\"Instance\"]\r\n"] {
            let original = format!("{level}{suffix}");
            let changed = edit_connection(&original, &value, true).unwrap();
            assert!(changed.contains(
                "[connection signal=\"ready\" from=\".\" to=\".\" method=\"_on_ready\"]\r\n"
            ));
            assert!(edit_connection(&changed, &value, true).is_err());
            assert_eq!(edit_connection(&changed, &value, false).unwrap(), original);
        }
    }
}
