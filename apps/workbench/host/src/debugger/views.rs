//! The other views of the Débogueur panel: the nodes of the running game with
//! their properties, and the profiler.

use super::panel::{column, row, title};
use super::profiler::{KEPT, TIMES};
use super::remote::{Field, Node};
use super::{Row, View};
use crate::inspector::{InputTarget, NumberInput};
use crate::{Workbench, icons, theme};
use gpui::{Bounds, Context, Div, MouseButton, MouseDownEvent, Pixels, Stateful, Window, canvas, div, fill, point, prelude::*, px, relative, rgb, size, uniform_list};

/// A frame at 60 images per second, in seconds: the line of the graph.
const SMOOTH: f64 = 1. / 60.;
/// The least height of the graph.
const GRAPH: f32 = 40.;
const NUMBER: f32 = 84.;

fn milliseconds(seconds: f64) -> String {
    format!("{:.2} ms", seconds * 1000.)
}

/// The time at the top of the graph: at least two smooth frames.
fn ceiling(times: impl Iterator<Item = f64>) -> f64 {
    times.fold(SMOOTH * 2., f64::max)
}

/// What the empty field of the expressions says while the game runs, then once it stopped.
const EXPRESSION_HINTS: [&str; 2] = ["Une expression s’évalue quand le jeu est arrêté.", "Évaluer une expression, comme health + 1"];

impl Workbench {
    /// The buttons that change what the panel shows.
    pub(super) fn debugger_views(&self, cx: &mut Context<Self>) -> Div {
        let views = [(View::Stop, "Arrêt"), (View::Game, "Scène du jeu"), (View::Profiler, "Profileur")];
        div().flex().flex_none().gap_1().children(views.map(|(view, label)| {
            theme::control(label, self.debugger.view == view)
                .relative()
                .h(theme::tall(22.))
                .text_size(theme::text(11.))
                .children(self.debug_point(format!("debug:view:{view:?}"), cx))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| {
                        this.debugger.view = view;
                        cx.notify();
                    }),
                )
        }))
    }

    pub(super) fn game_view(&self, cx: &mut Context<Self>) -> Div {
        let palette = theme::get();
        let game = &self.debugger.game;
        let about = match (game.chosen(), game.chosen) {
            (Some(node), _) => format!("{} · {}", game.path(node.id), short_class(node)),
            (None, Some(_)) => "Ce nœud n’est plus dans le jeu.".into(),
            _ => "Choisissez un nœud du jeu.".into(),
        };
        let nodes = match (self.debugger.connected, game.nodes.len()) {
            (true, 0) => "Nœuds".into(),
            (true, count) => format!("Nœuds ({count})"),
            _ => "Lancez le jeu pour voir ses nœuds.".into(),
        };
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .child(column().w(relative(0.42)).child(title(&nodes)).child(self.node_rows(cx)))
            .child(column().flex_1().border_l_1().border_color(rgb(palette.border)).child(title(&about)).child(self.property_rows(cx)))
    }

    fn node_rows(&self, cx: &mut Context<Self>) -> impl IntoElement {
        uniform_list(
            "game-nodes",
            self.debugger.game.shown().len(),
            cx.processor(move |this, range: std::ops::Range<usize>, _: &mut Window, cx| {
                let shown = this.debugger.game.shown();
                shown.get(range).unwrap_or_default().iter().map(|node| this.node_row(node, cx)).collect()
            }),
        )
        .track_scroll(&self.debugger.game.scroll)
        .flex_1()
        .min_h_0()
        .w_full()
    }

    fn node_row(&self, node: &Node, cx: &mut Context<Self>) -> Stateful<Div> {
        let palette = theme::get();
        let (id, open) = (node.id, self.debugger.game.opened(node));
        let icon = icons::path(&node.class).map(|_| node.class.as_str()).unwrap_or(if node.class.starts_with("res://") { "GDScript" } else { "Node" });
        let about = if node.scene.is_empty() { node.class.clone() } else { format!("{} · {}", node.class, node.scene) };
        let fold = div().w(px(14.)).flex_none().text_color(rgb(palette.muted)).when(node.children > 0, |fold| {
            fold.relative().children(self.debug_point(format!("game:fold:{}", node.name), cx)).child(theme::fold_arrow(open)).on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, _, cx| {
                    this.debugger.game.folds.insert(id, !open);
                    cx.stop_propagation();
                    cx.notify();
                }),
            )
        });
        let eye = node.visible.map(|visible| {
            theme::icon("GuiVisibilityVisible", if visible { palette.text } else { palette.disabled })
                .size(px(14.))
                .into_any_element()
        });
        row(self.debugger.game.chosen == Some(id))
            .id(("game-node", id))
            .relative()
            .w_full()
            .pl(px(6. + 14. * node.depth as f32))
            .pr_2()
            .gap_1()
            .cursor_pointer()
            .tooltip(theme::hint(about))
            .children(self.debug_point(format!("game:node:{}", node.name), cx))
            .child(fold)
            .child(theme::icon(icon, palette.text).size(px(14.)))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .when(node.visible == Some(false), |name| name.text_color(rgb(palette.disabled)))
                    .child(node.name.clone()),
            )
            .children(eye.map(|eye| {
                div()
                    .id("eye")
                    .relative()
                    .flex_none()
                    .tooltip(theme::hint("Afficher ou masquer dans le jeu"))
                    .children(self.debug_point(format!("game:eye:{}", node.name), cx))
                    .child(eye)
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            this.debugger.toggle_node(id);
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    )
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, window, cx| {
                    window.focus(&this.focus, cx);
                    this.number_input = None;
                    this.debugger.choose_node(id);
                    cx.stop_propagation();
                    cx.notify();
                }),
            )
    }

    fn property_rows(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let rows = self.debugger.remote_rows().0;
        uniform_list(
            "game-properties",
            rows.len(),
            cx.processor(move |this, range: std::ops::Range<usize>, _: &mut Window, cx| {
                rows[range].iter().map(|row| this.variable_row(row, cx)).collect()
            }),
        )
        .track_scroll(&self.debugger.game.properties)
        .flex_1()
        .min_h_0()
        .w_full()
    }

    /// The text being typed in a row, when it is the one that is edited.
    pub(super) fn typed_value(&self, line: &Row) -> Option<Div> {
        let field = line.field.as_ref()?;
        let input = self.number_input.as_ref().filter(|input| input.target == InputTarget::Debugger(Field::Property))?;
        (self.debugger.game.editing.as_ref() == Some(field)).then(|| typed(input))
    }

    /// Whether this is the hint of the empty field, whole or not.
    #[cfg(feature = "testing")]
    pub(crate) fn expression_hint(&self, text: &str) -> bool {
        let typing = self.number_input.as_ref().is_some_and(|input| input.target == InputTarget::Debugger(Field::Expression));
        !typing && EXPRESSION_HINTS[usize::from(self.debugger.stopped())].starts_with(text.trim_end_matches('…'))
    }

    /// The field of the expressions, under the variables.
    pub(super) fn expression_field(&self, cx: &mut Context<Self>) -> Div {
        let palette = theme::get();
        let stopped = self.debugger.stopped();
        let input = self.number_input.as_ref().filter(|input| input.target == InputTarget::Debugger(Field::Expression));
        let hint = EXPRESSION_HINTS[usize::from(stopped)];
        div()
            .relative()
            .flex_none()
            .m_1()
            .h(theme::tall(22.))
            .px_1()
            .flex()
            .items_center()
            .overflow_hidden()
            .rounded(crate::theme::small())
            .border_1()
            .border_color(rgb(if input.is_some() { palette.accent } else { palette.border }))
            .text_size(theme::text(11.))
            .children(self.debug_point("debug:expression".into(), cx))
            .child(input.map(|input| typed(input).into_any_element()).unwrap_or_else(|| div().id("expression-hint").tooltip(theme::hint(hint)).truncate().text_color(rgb(if stopped { palette.muted } else { palette.disabled })).child(hint).into_any_element()))
            .when(stopped, |field| {
                field.cursor_pointer().on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, window, cx| {
                        // The last expression again, to change it.
                        let text = this.debugger.evaluated.first().map(|last| last.name.clone()).unwrap_or_default();
                        this.number_input = Some(NumberInput { target: InputTarget::Debugger(Field::Expression), select_all: !text.is_empty(), text });
                        this.status = "Entrée pour évaluer · Échap pour annuler".into();
                        window.focus(&this.focus, cx);
                        cx.stop_propagation();
                        cx.notify();
                    }),
                )
            })
    }

    pub(super) fn profiler_view(&self, cx: &mut Context<Self>) -> Div {
        let palette = theme::get();
        let profiler = &self.debugger.profiler;
        let on = profiler.on;
        let record = theme::control("", on)
            .gap_1()
            .child(theme::icon(if on { "Stop" } else { "Play" }, palette.muted).size(px(12.)))
            .child(if on { "Arrêter" } else { "Mesurer" })
            .relative()
            .h(theme::tall(22.))
            .text_size(theme::text(11.))
            .when(!self.debugger.connected, |button| button.text_color(rgb(palette.disabled)))
            .children(self.debug_point("profiler:record".into(), cx))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, _, cx| {
                    if this.debugger.connected {
                        this.debugger.profile(!on);
                    } else {
                        this.status = "Lancez le jeu pour le mesurer.".into();
                    }
                    cx.notify();
                }),
            );
        let counters = profiler.counters().into_iter().map(|(name, value)| {
            div().flex().flex_none().gap_1().child(div().text_color(rgb(palette.muted)).child(name)).child(value)
        });
        let picked = profiler.picked.is_some();
        let what = match (profiler.frames.len(), profiler.picked) {
            (0, _) => "Mesurez pour voir les fonctions les plus lentes.".to_owned(),
            (_, Some(number)) => format!("Image {number}"),
            (count, None) => format!("Moyenne de {count} images"),
        };
        let times = profiler.times().map(|times| {
            div().flex().flex_wrap().gap_x_3().children(TIMES.into_iter().zip(times).map(|(name, time)| {
                div().flex().flex_none().gap_1().child(div().text_color(rgb(palette.muted)).child(name)).child(milliseconds(time))
            }))
        });
        let what = div().flex_none().h(theme::tall(22.)).flex().items_center().gap_2().child(what).when(picked, |bar| {
            bar.child(theme::quiet("Toutes les images").h(theme::tall(18.)).text_size(theme::text(11.)).relative().children(self.point_of("profiler:all".into(), cx)).on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.debugger.profiler.picked = None;
                    cx.notify();
                }),
            ))
        });
        let heads = div()
            .flex_none()
            .flex()
            .px_2()
            .text_color(rgb(palette.muted))
            .child(div().flex_1().child("Fonction"))
            .children(["Appels", "Propre", "Total"].map(|name| div().w(px(NUMBER)).flex_none().text_right().child(name)));
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .text_size(theme::text(11.))
            .child(div().flex_none().flex().items_center().overflow_hidden().gap_3().px_2().py_1().child(record).children(counters))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .child(column().w(relative(0.42)).px_2().pb_1().child(self.profiler_graph(cx)).child(what).children(times))
                    .child(column().flex_1().border_l_1().border_color(rgb(palette.border)).child(heads).child(self.profiler_rows(cx))),
            )
    }

    /// One bar per frame. A click picks the frame.
    fn profiler_graph(&self, cx: &mut Context<Self>) -> Div {
        let palette = theme::get();
        let profiler = &self.debugger.profiler;
        let bars: Vec<_> = profiler.frames.iter().map(|frame| (frame.times[1] + frame.times[2], frame.times[4], Some(frame.number) == profiler.picked)).collect();
        let entity = cx.entity();
        div()
            .relative()
            .flex_1()
            .min_h(px(GRAPH))
            .border_1()
            .border_color(rgb(palette.border))
            .children(self.debug_point("profiler:graph".into(), cx))
            .child(
                canvas(
                    move |bounds, _, cx| {
                        entity.update(cx, |this, _| this.debugger.profiler.graph = bounds);
                        bounds
                    },
                    move |bounds: Bounds<Pixels>, _, window, _| {
                        let (width, height) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
                        let top = ceiling(bars.iter().map(|bar| bar.0));
                        let bar = width / KEPT as f32;
                        let mut paint = |x: f32, time: f64, width: f32, color: u32| {
                            let tall = (time / top) as f32 * height;
                            window.paint_quad(fill(Bounds::new(bounds.origin + point(px(x), px(height - tall)), size(px(width), px(tall))), rgb(color)));
                        };
                        for (index, (time, scripts, picked)) in bars.iter().enumerate() {
                            let x = index as f32 * bar;
                            if *picked {
                                paint(x, top, bar.max(1.), palette.selected);
                            }
                            paint(x, *time, bar.max(1.), palette.accent);
                            paint(x, scripts.min(*time), bar.max(1.), palette.warning);
                        }
                        let line = height - (SMOOTH / top) as f32 * height;
                        window.paint_quad(fill(Bounds::new(bounds.origin + point(px(0.), px(line)), size(bounds.size.width, px(1.))), rgb(palette.muted)));
                    },
                )
                .size_full(),
            )
            .child(
                div().absolute().top_0().left_1().text_size(theme::text(10.)).text_color(rgb(palette.muted)).child("Calcul par image, scripts en orange. Trait : 16,7 ms"),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, _, cx| {
                    let profiler = &mut this.debugger.profiler;
                    let across = f32::from(event.position.x - profiler.graph.origin.x) / f32::from(profiler.graph.size.width).max(1.);
                    let index = (across.clamp(0., 0.9999) * KEPT as f32) as usize;
                    profiler.picked = profiler.frames.get(index).map(|frame| frame.number);
                    cx.notify();
                }),
            )
    }

    fn profiler_rows(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = theme::get();
        let lines = self.debugger.profiler.lines();
        uniform_list(
            "profiler-functions",
            lines.len(),
            cx.processor(move |this, range: std::ops::Range<usize>, _: &mut Window, cx| {
                let first = range.start;
                lines[range]
                    .iter()
                    .enumerate()
                    .map(|(index, line)| {
                        let number = |text: String| div().w(px(NUMBER)).flex_none().text_right().font_family("Menlo").child(text);
                        let place = line.place.clone();
                        let about = place.as_ref().map(|(script, at)| format!("{script}, ligne {at}")).unwrap_or_else(|| line.name.clone());
                        row(false)
                            .id(("function", first + index))
                            .relative()
                            .w_full()
                            .px_2()
                            .text_size(theme::text(11.))
                            .tooltip(theme::hint(about))
                            .children(this.debug_point(format!("profiler:line:{}", line.name), cx))
                            .child(div().flex_1().min_w_0().truncate().when(place.is_none(), |name| name.text_color(rgb(palette.muted))).child(line.name.clone()))
                            .child(number(line.calls.map(calls).unwrap_or_default()))
                            .child(number(milliseconds(line.own)))
                            .child(number(milliseconds(line.total)))
                            .when_some(place, |row, (script, at)| {
                                row.cursor_pointer().on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _, _, cx| {
                                        this.show_script_line(&script, at.saturating_sub(1), cx);
                                        cx.stop_propagation();
                                        cx.notify();
                                    }),
                                )
                            })
                    })
                    .collect()
            }),
        )
        .track_scroll(&self.debugger.profiler.scroll)
        .flex_1()
        .min_h_0()
        .w_full()
    }
}

/// The calls by frame: whole when it is always the same number.
fn calls(calls: f64) -> String {
    if (calls - calls.round()).abs() < 0.005 { format!("{calls:.0}") } else { format!("{calls:.2}") }
}

/// The file of a script stands for the class it does not name.
fn short_class(node: &Node) -> &str {
    node.class.rsplit('/').next().unwrap_or(&node.class)
}

fn typed(input: &NumberInput) -> Div {
    let text = if input.select_all { input.text.clone() } else { format!("{}▏", input.text) };
    div().min_w_0().truncate().font_family("Menlo").when(input.select_all, |field| field.bg(rgb(theme::get().selected))).child(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_times_and_calls() {
        assert_eq!((milliseconds(0.00125), calls(3.), calls(1.5)), ("1.25 ms".into(), "3".into(), "1.50".into()));
        assert_eq!(ceiling([0.001].into_iter()), SMOOTH * 2.);
        assert_eq!(ceiling([0.001, 0.1].into_iter()), 0.1);
    }
}
