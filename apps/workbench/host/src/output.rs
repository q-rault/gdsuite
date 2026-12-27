use crate::{Workbench, layout::Panel, theme};
use gpui::{
    ClipboardItem, Context, Div, MouseButton, UniformListScrollHandle, div, prelude::*, rgb,
    uniform_list,
};
use std::collections::VecDeque;
use std::io::{BufRead, BufReader};
use std::path::Path;
use std::sync::{Arc, Mutex};

const LIMIT: usize = 2_000;
/// The preview writes these around the shader compilations it does for
/// the Script panel: what Godot prints between them stays out of Sortie.
const QUIET_BEGIN: &str = "__workbench_quiet_begin";
const QUIET_END: &str = "__workbench_quiet_end";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Level {
    Info,
    Warning,
    Error,
    /// Where an error comes from: the lines Godot indents under it.
    Detail,
}

impl Level {
    fn counts(self) -> bool {
        matches!(self, Self::Warning | Self::Error)
    }
}

#[derive(Clone)]
pub(crate) struct Line {
    pub(crate) text: Arc<str>,
    level: Level,
}

#[derive(Default)]
struct Buffer {
    lines: VecDeque<Line>,
    pending: bool,
    diagnostics: usize,
    /// Between the quiet marks, on stdout and on stderr.
    quiet: [bool; 2],
}

#[derive(Clone, Default)]
pub struct Stream(Arc<Mutex<Buffer>>);

impl Stream {
    /// A line that Godot printed. What it prints between the quiet marks stays out.
    pub fn push(&self, stderr: bool, text: String) -> bool {
        if text.is_empty() {
            return false;
        }
        let mut buffer = self.0.lock().unwrap();
        let quiet = &mut buffer.quiet[usize::from(stderr)];
        match text.as_str() {
            QUIET_BEGIN => *quiet = true,
            QUIET_END => *quiet = false,
            _ if !*quiet => return Self::add(&mut buffer, stderr, text),
            _ => {}
        }
        false
    }

    /// A message of the editor itself. Godot's quiet marks don't hide it: the
    /// pipes are read apart from the socket, so a mark can still be pending.
    pub fn note(&self, stderr: bool, text: String) -> bool {
        if text.is_empty() {
            return false;
        }
        Self::add(&mut self.0.lock().unwrap(), stderr, text)
    }

    fn add(buffer: &mut Buffer, stderr: bool, text: String) -> bool {
        let level = if text.starts_with("WARNING") {
            Level::Warning
        } else if stderr && text.starts_with([' ', '\t']) {
            Level::Detail
        } else if stderr || text.starts_with("ERROR") || text.starts_with("SCRIPT ERROR") {
            Level::Error
        } else {
            Level::Info
        };
        if buffer.lines.len() == LIMIT
            && let Some(oldest) = buffer.lines.pop_front()
            && oldest.level.counts()
        {
            buffer.diagnostics -= 1;
        }
        buffer.diagnostics += usize::from(level.counts());
        buffer.lines.push_back(Line {
            text: text.into(),
            level,
        });
        !std::mem::replace(&mut buffer.pending, true)
    }

    pub fn acknowledge(&self) {
        self.take_pending();
    }

    pub(super) fn take_pending(&self) -> bool {
        std::mem::take(&mut self.0.lock().unwrap().pending)
    }

    /// Whether a line holds `text`, for the tests.
    pub fn contains(&self, text: &str) -> bool {
        self.0.lock().unwrap().lines.iter().any(|line| line.text.contains(text))
    }

    pub(crate) fn diagnostics(&self) -> usize {
        self.0.lock().unwrap().diagnostics
    }

    fn clear(&self) {
        *self.0.lock().unwrap() = Buffer::default();
    }

    pub(crate) fn snapshot(&self, diagnostics: bool) -> Vec<Line> {
        self.0
            .lock()
            .unwrap()
            .lines
            .iter()
            .filter(|line| !diagnostics || line.level != Level::Info)
            .cloned()
            .collect()
    }
}

#[derive(Default)]
pub struct Output {
    pub stream: Stream,
    diagnostics_only: bool,
    scroll: UniformListScrollHandle,
    verify_button: Option<gpui::Point<gpui::Pixels>>,
}

impl Output {
    pub(super) fn follow_launch(&self) {
        self.scroll.scroll_to_bottom();
    }

    pub fn new(preview: &Path) -> Self {
        let output = Self::default();
        if let Some(scratch) = preview.parent()
            && let Ok(import) = std::fs::File::open(scratch.join("import-output.log"))
        {
            for line in BufReader::new(import).lines().map_while(Result::ok) {
                if line.starts_with("ERROR")
                    || line.starts_with("SCRIPT ERROR")
                    || line.starts_with("WARNING")
                {
                    output.stream.push(false, format!("{line} · import"));
                }
            }
            output.stream.acknowledge();
        }
        output
    }
}

impl Workbench {
    pub(super) fn output_button(&self, cx: &mut Context<Self>) -> Div {
        let active = self.panel_shown(Panel::Output);
        let diagnostics = self.output.stream.diagnostics();
        let label = if diagnostics == 0 {
            "Sortie".into()
        } else {
            format!("Sortie · {diagnostics}")
        };
        theme::control(label, active)
            .relative()
            .children(self.verify.is_some().then(|| {
                let entity = cx.entity();
                gpui::canvas(
                    move |bounds, _, cx| {
                        entity.update(cx, |this, _| {
                            this.output.verify_button = Some(bounds.center())
                        });
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .inset_0()
            }))
            .relative()
            .children(self.point_of("status:Output".into(), cx))
            .flex_none()
            .h(theme::tall(23.))
            .text_size(theme::text(11.))
            .when(diagnostics > 0, |button| {
                button.text_color(rgb(theme::get().warning))
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, _, cx| {
                    if active {
                        this.update_layout(cx, |layout| layout.toggle(Panel::Output));
                    } else {
                        this.reveal_panel(Panel::Output, cx);
                        this.output.scroll.scroll_to_bottom();
                    }
                }),
            )
    }

    pub(super) fn output_panel(&self, cx: &mut Context<Self>) -> Div {
        let stream = &self.output.stream;
        let lines = stream.snapshot(self.output.diagnostics_only);
        let empty = lines.is_empty();
        let controls = theme::tool_group()
            .child(
                theme::control("Diagnostics", self.output.diagnostics_only).relative().children(self.point_of("output:diagnostics".into(), cx)).on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| {
                        this.output.diagnostics_only = !this.output.diagnostics_only;
                        this.output.scroll.scroll_to_bottom();
                        cx.notify();
                    }),
                ),
            )
            .child(theme::icon_action(crate::icons::COPY, !empty).id("output-copy").relative().children(self.point_of("output:copy".into(), cx)).tooltip(theme::hint("Copier")).on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    let lines = this.output.stream.snapshot(this.output.diagnostics_only);
                    if !lines.is_empty() {
                        let text = lines
                            .iter()
                            .map(|line| line.text.as_ref())
                            .collect::<Vec<_>>()
                            .join("\n");
                        cx.write_to_clipboard(ClipboardItem::new_string(text));
                    }
                }),
            ))
            .child(theme::icon_action(crate::icons::CLEAR, !empty).id("output-clear").relative().children(self.point_of("output:clear".into(), cx)).tooltip(theme::hint("Effacer la sortie")).on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.output.stream.clear();
                    cx.notify();
                }),
            ));
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(theme::get().field))
            .child(self.pane_header(Panel::Output, "", Some([controls, self.launch_controls(cx)]), cx))
            .children(empty.then(|| {
                div()
                    .px_3()
                    .py_2()
                    .text_size(theme::text(12.))
                    .text_color(rgb(theme::get().muted))
                    .child(if self.output.diagnostics_only {
                        "Aucun avertissement ni erreur."
                    } else {
                        "Aucun message."
                    })
            }))
            .child(
                uniform_list("output-messages", lines.len(), move |range, _, _| {
                    range
                        .map(|index| {
                            let line = &lines[index];
                            div()
                                .h(theme::tall(22.))
                                .w_full()
                                .px_3()
                                .flex()
                                .items_center()
                                .font_family("Menlo")
                                .text_size(theme::text(11.))
                                .text_color(rgb(match line.level {
                                    Level::Info | Level::Detail => theme::get().muted,
                                    Level::Warning => theme::get().warning,
                                    Level::Error => theme::get().error,
                                }))
                                .child(div().min_w_0().truncate().child(line.text.to_string()))
                        })
                        .collect()
                })
                .track_scroll(&self.output.scroll)
                .flex_1()
                .min_h_0()
                .w_full(),
            )
    }
}

pub(super) fn verify_output(
    entity: &gpui::WeakEntity<Workbench>,
    window: &mut gpui::Window,
    cx: &mut gpui::App,
) {
    use crate::{TestInput, run_test_input};
    let button = entity
        .update(cx, |this, _| {
            assert!(!this.panel_shown(Panel::Output));
            assert!(
                this.output
                    .stream
                    .snapshot(false)
                    .iter()
                    .any(|line| line.text.contains("Godot Engine"))
            );
            this.output.verify_button.unwrap()
        })
        .unwrap();
    run_test_input(TestInput::Click(button), window, cx);
    window.draw(cx).clear(cx);
    let button = entity
        .update(cx, |this, _| {
            assert!(this.panel_shown(Panel::Output));
            assert!(this.document.dirty() && this.document.can_undo());
            this.output.verify_button.unwrap()
        })
        .unwrap();
    run_test_input(TestInput::Click(button), window, cx);
    window.draw(cx).clear(cx);
    entity
        .update(cx, |this, _| assert!(!this.panel_shown(Panel::Output)))
        .unwrap();
    println!("OUTPUT PANEL PASS captured Godot stdout and toggled during an edit");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_an_error_once_whatever_its_trace() {
        let stream = Stream::default();
        for line in ["SCRIPT ERROR: Parse Error", "          at: GDScript::reload (res://a.gd:7)", "          GDScript backtrace", "              [0] _ready"] {
            stream.push(true, line.into());
        }
        assert_eq!((stream.diagnostics(), stream.snapshot(true).len()), (1, 4));
    }

    #[test]
    fn leaves_out_what_the_preview_prints_between_quiet_marks() {
        let stream = Stream::default();
        assert!(!stream.push(true, QUIET_BEGIN.into()));
        assert!(!stream.push(true, "SHADER ERROR: Unknown identifier".into()));
        assert!(stream.push(false, "on stdout".into()), "each stream has its own marks");
        assert!(!stream.push(true, QUIET_END.into()));
        assert!(!stream.push(true, "ERROR: after".into()), "the update is already pending");
        assert!(stream.contains("ERROR: after") && stream.contains("on stdout"));
        assert!(!stream.contains("SHADER ERROR"));
    }

    #[test]
    fn shows_the_editor_messages_while_godot_is_quiet() {
        let stream = Stream::default();
        stream.push(false, QUIET_BEGIN.into());
        assert!(stream.note(false, "SHADER ERROR: res://tint.gdshader:5 - Unknown identifier".into()));
        assert!(!stream.push(false, "SHADER ERROR: Unknown identifier".into()));
        assert!(stream.contains("tint.gdshader:5"));
        assert!(!stream.contains("SHADER ERROR: Unknown"));
    }

    #[test]
    fn keeps_recent_messages_and_coalesces_updates() {
        let stream = Stream::default();
        assert!(stream.push(true, "Error".into()));
        assert!(!stream.push(false, "WARNING: check".into()));
        assert_eq!(stream.diagnostics(), 2);
        stream.acknowledge();
        assert!(stream.push(false, "ready".into()));
        for index in 0..LIMIT {
            stream.push(false, format!("line {index}"));
        }
        assert_eq!(stream.snapshot(false).len(), LIMIT);
        assert!(stream.snapshot(true).is_empty());
        assert_eq!(stream.diagnostics(), 0);
        stream.clear();
        assert!(stream.snapshot(false).is_empty());
    }
}
