//! Small layouts, each with one fault: `check.sh layout` first proves that
//! every kind of problem is found on them, and none on the sound ones. They
//! are drawn like the editor, without a scene and without Godot.

use super::reach::{FLOATING, Kind, Named, Problem};
use super::{Entry, Ink, Known, Report, Screens};
use crate::headless::Host;
use gpui::{Bounds, Context, Div, Hitbox, IntoElement, MouseButton, Pixels, Render, ScrollHandle, Window, div, point, prelude::*, px, rgb, size};
use std::collections::BTreeMap;

const ROOM: (f32, f32) = (400., 300.);
const LONG: &str = "Une phrase assez longue pour prendre plusieurs lignes dans une boîte étroite, sans jamais être coupée.";

#[derive(Clone, Copy, Debug)]
enum Layout {
    Sound,
    ScrollingTabs,
    TabsWithoutScroll,
    CoveredButton,
    ButtonUnderNamedTwin,
    ButtonUnderItsChild,
    OffScreen,
    DialogBehindPanel,
    DialogBehindTwin,
    DialogBehindView,
    MenuCutByItsPanel,
    DialogTooWide,
    ShortenedLabel,
    LabelsLikeFiles,
    CutLabel,
    NoSize,
    TabsWithArrows,
    TabsWithDeadArrow,
    ScrollingTexts,
    TextsWithoutScroll,
    CutTextThatScrolls,
    TextLongerThanItsScroll,
}

impl Layout {
    /// The problems it must give: a part of the control's name, the kind and whether it is serious.
    fn expected(self) -> &'static [(&'static str, Kind, bool)] {
        match self {
            Self::Sound | Self::ScrollingTabs | Self::TabsWithArrows | Self::ScrollingTexts => &[],
            Self::TabsWithoutScroll => &[("tab:2", Kind::Cut, true), ("tab:3", Kind::Hidden, true), ("tab:4", Kind::Hidden, true)],
            Self::CoveredButton => &[("button", Kind::Covered, true)],
            Self::ButtonUnderNamedTwin | Self::ButtonUnderItsChild => &[("button", Kind::Covered, true)],
            Self::DialogBehindTwin => &[("choice", Kind::Covered, true), ("floating:dialog", Kind::Covered, true)],
            Self::OffScreen => &[("button", Kind::OffScreen, true)],
            Self::DialogBehindPanel => &[("floating:dialog", Kind::Covered, true)],
            Self::DialogBehindView => &[("floating:dialog", Kind::BehindView, true)],
            Self::MenuCutByItsPanel => &[("floating:menu", Kind::Cut, true)],
            Self::DialogTooWide => &[("floating:dialog", Kind::TooLarge, true)],
            Self::ShortenedLabel => &[("text of button", Kind::TextShortened, true)],
            Self::LabelsLikeFiles => &[("Paramètres", Kind::TextShortened, true), ("Renommer", Kind::TextShortened, true)],
            Self::CutLabel => &[("text of button", Kind::TextCut, false)],
            Self::NoSize => &[("button", Kind::Squashed, true)],
            // The wheel still brings the tabs.
            Self::TabsWithDeadArrow => &[("strip:tabs:right", Kind::DeadArrow, true)],
            Self::TextsWithoutScroll => &[("in the window", Kind::TextCut, true), ("in the window", Kind::TextCut, true)],
            // Each row scrolls, and its text stays cut.
            Self::CutTextThatScrolls | Self::TextLongerThanItsScroll => &[("in the window", Kind::TextCut, true)],
        }
    }

    const ALL: [Self; 22] = [
        Self::Sound,
        Self::ScrollingTabs,
        Self::TabsWithoutScroll,
        Self::CoveredButton,
        Self::ButtonUnderNamedTwin,
        Self::ButtonUnderItsChild,
        Self::OffScreen,
        Self::DialogBehindPanel,
        Self::DialogBehindTwin,
        Self::DialogBehindView,
        Self::MenuCutByItsPanel,
        Self::DialogTooWide,
        Self::ShortenedLabel,
        Self::LabelsLikeFiles,
        Self::CutLabel,
        Self::NoSize,
        Self::TabsWithArrows,
        Self::TabsWithDeadArrow,
        Self::ScrollingTexts,
        Self::TextsWithoutScroll,
        Self::CutTextThatScrolls,
        Self::TextLongerThanItsScroll,
    ];
}

struct Planted {
    layout: Layout,
    /// A button that opens a menu, and whether its click does something.
    opener: Option<bool>,
    menu: bool,
    controls: BTreeMap<String, Hitbox>,
    scroll: ScrollHandle,
}

impl Named for Planted {
    fn controls(&mut self) -> &mut BTreeMap<String, Hitbox> {
        &mut self.controls
    }

    fn native(&self) -> Option<Bounds<Pixels>> {
        matches!(self.layout, Layout::DialogBehindView).then(|| Bounds::new(point(px(0.), px(0.)), size(px(200.), px(300.))))
    }

    fn own_part(control: &str, cover: &str) -> bool {
        (control, cover) == ("button", "button:close")
    }

    fn own_text(&self, _: &str, text: &str) -> bool {
        text.ends_with(".tscn")
    }
}

impl Planted {
    fn named(&self, name: impl Into<String>, cx: &mut Context<Self>) -> Div {
        let (name, entity) = (name.into(), cx.entity());
        div().relative().flex_none().h(px(24.)).child(crate::workspaces::hit_box(move |hitbox, cx| {
            entity.update(cx, |this, _| _ = this.controls.insert(name.clone(), hitbox));
        }))
    }

    /// Five tabs of 100 px.
    fn tabs(&self, cx: &mut Context<Self>) -> Vec<Div> {
        (0..5).map(|index| self.named(format!("tab:{index}"), cx).w(px(100.)).child(format!("Onglet {index}"))).collect()
    }
}

/// Texts without a name that start alike: the edge of a row of 250 px leaves
/// a few letters of the third one, which could be of any. In boxes of their own or not.
fn texts(boxed: bool) -> Vec<Div> {
    ["Lanterne", "Lancer", "Langage", "Exporter le projet…"].map(|text| div().flex_none().w(px(115.)).whitespace_nowrap().when(boxed, |text| text.overflow_hidden()).child(text)).into()
}

impl Render for Planted {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // The editor's own font: the system's has other widths on each system.
        let window = div().size_full().relative().font_family(crate::godot::FONT).bg(rgb(0x202020)).text_color(rgb(0xffffff)).text_size(px(13.));
        let button = |this: &Self, cx: &mut Context<Self>| this.named("button", cx).w(px(80.)).child("Annuler");
        let floating = |this: &Self, name: &str, cx: &mut Context<Self>| this.named(format!("{FLOATING}{name}"), cx).absolute().occlude().bg(rgb(0x404040));
        if let Some(works) = self.opener {
            let opener = self.named("opener", cx).w(px(80.)).on_mouse_down(MouseButton::Left, cx.listener(move |this, _, _, cx| {
                this.menu |= works;
                cx.notify();
            }));
            return window.child(opener).children(self.menu.then(|| floating(self, "menu", cx).left(px(20.)).top(px(40.)).size(px(120.))));
        }
        match self.layout {
            Layout::Sound => window
                .child(button(self, cx).child(self.named("button:close", cx).absolute().right_0().top_0().size(px(12.)).occlude()))
                // Wrapped, or shortened because it is the user's.
                .child(div().w(px(120.)).child(LONG))
                .child(div().w(px(60.)).truncate().child("une_scène_au_nom_long.tscn"))
                // Its name ends with these dots.
                .child(self.named("save", cx).w(px(200.)).child("Enregistrer sous…"))
                .child(
                    div().id("list").h(px(40.)).w(px(100.)).overflow_y_scroll().children((0..6).map(|index| self.named(format!("row:{index}"), cx).child(format!("Ligne {index}")))),
                )
                // Each row in a box of its own: those below have nothing left of it.
                .child(div().id("boxes").h(px(40.)).w(px(100.)).overflow_y_scroll().children((0..6).map(|index| div().flex_none().overflow_hidden().child(self.named(format!("box:{index}"), cx))))),
            Layout::ScrollingTabs => window.child(div().id("tabs").flex().w(px(250.)).overflow_x_scroll().children(self.tabs(cx))),
            Layout::TabsWithoutScroll => window.child(div().flex().w(px(250.)).overflow_hidden().children(self.tabs(cx))),
            Layout::CoveredButton => window.child(button(self, cx)).child(div().absolute().top_0().left_0().w(px(60.)).h(px(40.)).occlude().bg(rgb(0x404040))),
            Layout::ButtonUnderNamedTwin => window.child(button(self, cx).absolute()).child(self.named("twin", cx).absolute().w(px(80.)).occlude().bg(rgb(0x404040))),
            Layout::ButtonUnderItsChild => window.child(button(self, cx).child(self.named("inside", cx).absolute().inset_0().occlude().bg(rgb(0x404040)))),
            Layout::DialogBehindTwin => window
                .child(floating(self, "dialog", cx).left(px(50.)).top(px(50.)).size(px(200.)).child(self.named("choice", cx).w(px(80.))))
                .child(self.named("twin", cx).absolute().left(px(50.)).top(px(50.)).size(px(200.)).occlude().bg(rgb(0x404040))),
            Layout::OffScreen => window.child(button(self, cx).absolute().left(px(ROOM.0 + 20.)).top_0()),
            Layout::DialogBehindPanel => {
                window.child(floating(self, "dialog", cx).left(px(50.)).top(px(50.)).size(px(200.))).child(self.named("panel", cx).absolute().top(px(40.)).left_0().w_full().h(px(200.)).occlude())
            }
            Layout::DialogBehindView => window.child(floating(self, "dialog", cx).left(px(50.)).top(px(50.)).size(px(200.))),
            Layout::MenuCutByItsPanel => window.child(div().relative().size(px(150.)).overflow_hidden().child(floating(self, "menu", cx).left(px(60.)).top(px(20.)).size(px(120.)))),
            Layout::DialogTooWide => window.child(floating(self, "dialog", cx).left(px(-20.)).top(px(50.)).w(px(440.)).h(px(100.))),
            Layout::ShortenedLabel => window.child(self.named("button", cx).w(px(70.)).child(div().w_full().truncate().child("Réinitialiser la disposition"))),
            // Each label starts like the file next to it, which may be shortened: after it, then before.
            Layout::LabelsLikeFiles => {
                window.children(["Paysage_du_matin.tscn", "Paramètres avancés", "Renommer le nœud choisi", "Refuge_de_nuit.tscn"].map(|text| div().w(px(60.)).truncate().child(text)))
            }
            Layout::CutLabel => window.child(self.named("button", cx).w(px(70.)).child(div().w_full().overflow_hidden().whitespace_nowrap().child("Réinitialiser la disposition"))),
            Layout::NoSize => window.child(self.named("button", cx).w_0()),
            Layout::ScrollingTexts => window
                .child(div().id("texts").flex().w(px(250.)).overflow_x_scroll().children(texts(false)))
                .child(div().id("boxed").flex().w(px(250.)).overflow_x_scroll().children(texts(true)))
                // The label with its dots, at the edge, next to the same words without them.
                .child(div().id("dots").flex().w(px(250.)).overflow_x_scroll().children(["Lancer", "Exporter le projet…", "Exporter le projet"].map(|text| div().flex_none().w(px(135.)).child(text)))),
            Layout::TextsWithoutScroll => window.child(div().flex().w(px(250.)).overflow_hidden().children(texts(false))).child(div().flex().w(px(250.)).overflow_hidden().children(texts(true))),
            Layout::CutTextThatScrolls => window.child(
                div().id("texts").flex().w(px(250.)).overflow_x_scroll().child(div().flex_none().w(px(200.)).child("Lancer")).child(div().flex_none().w(px(70.)).overflow_hidden().whitespace_nowrap().child("Réinitialiser la disposition")),
            ),
            Layout::TextLongerThanItsScroll => window.child(div().id("texts").w(px(250.)).overflow_x_scroll().child(div().w(px(270.)).whitespace_nowrap().child(LONG))),
            Layout::TabsWithArrows | Layout::TabsWithDeadArrow => {
                let arrow = |side: &str, by: f32, cx: &mut Context<Self>| {
                    self.named(format!("strip:tabs:{side}"), cx).w(px(18.)).on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            this.scroll.set_offset(this.scroll.offset() + point(px(by), px(0.)));
                            cx.notify();
                        }),
                    )
                };
                let by = if matches!(self.layout, Layout::TabsWithArrows) { -100. } else { 0. };
                let row = div().id("tabs").flex().w(px(250.)).overflow_x_scroll().track_scroll(&self.scroll).children(self.tabs(cx));
                window.child(div().flex().child(row).child(arrow("left", 100., cx)).child(arrow("right", by, cx)))
            }
        }
    }
}

/// Fails the check when a fault is not found, or when a sound layout has one.
pub(crate) fn run() {
    let mut host = Host::new(size(px(ROOM.0), px(ROOM.1)), Some(Ink::default()), crate::godot::load_font, |_, _| Planted { layout: Layout::Sound, opener: None, menu: false, controls: BTreeMap::new(), scroll: ScrollHandle::new() });
    let mut wrong = 0;
    for layout in Layout::ALL {
        host.root.update(&mut host.cx, |view, cx| {
            view.layout = layout;
            cx.notify();
        });
        let look = host.look();
        let mut problems = host.problems(&look, None);
        problems.extend(host.dead_arrows(&look, |_| true));
        problems.sort_by(|a, b| a.control.cmp(&b.control));
        let expected = layout.expected();
        let same = |(problem, (control, kind, serious)): (&Problem, &(&str, Kind, bool))| problem.control.contains(control) && (problem.kind, problem.serious) == (*kind, *serious);
        if problems.len() != expected.len() || !problems.iter().zip(expected).all(same) {
            wrong += 1;
            println!("FAIL {layout:?}: expected {expected:?}, found {problems:#?}");
        }
    }
    println!("layout: {} of {} planted layouts give what they must", Layout::ALL.len() - wrong, Layout::ALL.len());
    wrong += a_dead_opener_is_found(&mut host) + the_known_list_only_shrinks() + nothing_is_lost_without_a_word();
    std::process::exit(i32::from(wrong > 0));
}

/// A click must open what it promises: how many times that is not seen.
fn a_dead_opener_is_found(host: &mut Host<Planted>) -> usize {
    let wrong = [true, false].into_iter().filter(|&works| {
        host.root.update(&mut host.cx, |view, cx| {
            (view.opener, view.menu) = (Some(works), false);
            cx.notify();
        });
        let base = host.look();
        host.click("opener", MouseButton::Left).expect("the opener takes the click");
        let opened = host.look().opened(&base, &["floating:menu".into()]);
        if opened.is_ok() != works {
            println!("FAIL an opener that {}: {opened:?}", if works { "works" } else { "does nothing" });
        }
        opened.is_ok() != works
    });
    wrong.count()
}

/// A screen, the index of a size, and the controls.
type Visit = (&'static str, usize, &'static [&'static str]);

/// A screen or a control that the visit no longer sees is told by its name.
fn nothing_is_lost_without_a_word() -> usize {
    let sizes = ["820×480".to_owned(), "1240×760".to_owned()];
    let report = |visits: &[Visit]| {
        let mut report = Report::default();
        for (screen, size, controls) in visits {
            report.visit(screen, &sizes[*size], true, controls.iter().map(|&control| control.into()).collect());
        }
        report
    };
    let all: [Visit; 4] = [("panel", 0, &["a"]), ("panel", 1, &["a", "b"]), ("menu", 0, &["c"]), ("menu", 1, &["c"])];
    let before: Screens = serde_json::from_str(&report(&all).as_screens(&sizes)).expect("the list can be read again");
    let cases: [(&str, Vec<Visit>, Option<&str>); 6] = [
        ("the same visit passes", all.to_vec(), None),
        ("a new control passes", [all[0], all[1], all[2], ("menu", 1, &["c", "d"])].into(), None),
        ("a screen that is not visited fails", [all[0], all[1]].into(), Some("the screen “menu” is no longer visited at 820×480")),
        ("a screen that misses one size fails", [all[0], all[1], all[2]].into(), Some("the screen “menu” is no longer visited at 1240×760")),
        ("a control that is gone at one size fails", [all[0], ("panel", 1, &["a"]), all[2], all[3]].into(), Some("the control “b” is no longer there: panel, 1240×760")),
        ("a screen that is not listed fails", [all[0], all[1], all[2], all[3], ("new", 0, &[])].into(), Some("the screen “new” is not in the list")),
    ];
    let broken = cases.into_iter().filter(|(what, visits, told)| {
        let (text, passes) = report(visits).against(&Known::default(), &before);
        let right = passes == told.is_none() && told.is_none_or(|told| text.contains(told));
        if !right {
            println!("FAIL {what}: {text}");
        }
        !right
    });
    // A screen that is only visited at one size.
    let once: Screens = serde_json::from_str(&report(&[("panel", 0, &["a"])]).as_screens(&sizes)).expect("the list can be read again");
    let wrong = [(0, true), (1, false)].into_iter().filter(|&(size, passes)| {
        let (text, passed) = report(&[("panel", size, &["a"])]).against(&Known::default(), &once);
        if passed != passes {
            println!("FAIL a screen of one size, visited at {}: {text}", sizes[size]);
        }
        passed != passes
    });
    broken.count() + wrong.count() + another_font_excuses_little()
}

/// What is tried, the screen, the controls of the list, those that show, and whether it passes.
type FontCase = (&'static str, &'static str, &'static [&'static str], &'static [&'static str], bool);

/// The list comes from macOS: what the font of another system changes passes
/// there only, and nothing else does.
fn another_font_excuses_little() -> usize {
    let size = "820×480".to_owned();
    let report = |screen: &str, controls: &[&str]| {
        let mut report = Report::default();
        report.visit(screen, &size, true, controls.iter().map(|&control| control.into()).collect());
        report
    };
    let arrows: &'static [&'static str] = &["strip:tabs:left", "strip:tabs:right"];
    let cases: [FontCase; 6] = [
        ("a row that fits has no arrows", "Object, panel", arrows, &[], true),
        ("a row with one arrow fails", "Object, panel", arrows, &arrows[..1], false),
        ("another name of the panel passes", "Object, panel", &["title:Scene:Scène"], &["title:Scene:Arbre de scène"], true),
        ("a header without a name fails", "Object, panel", &["title:Scene:Scène"], &["title:Files:Fichiers"], false),
        ("the Godot interface has its own font", "Godot, panel", arrows, &[], false),
        ("another control fails", "Object, panel", &["button"], &[], false),
    ];
    let broken = cases.into_iter().filter(|(what, screen, listed, seen, passes)| {
        let before: Screens = serde_json::from_str(&report(screen, listed).as_screens(std::slice::from_ref(&size))).expect("the list can be read again");
        let lost = |other_font| !report(screen, seen).lost(&before, other_font).0.is_empty();
        let right = lost(true) != *passes && lost(false);
        if !right {
            println!("FAIL {what}: {:?}", report(screen, seen).lost(&before, true).0);
        }
        !right
    });
    broken.count()
}

/// The rules of the list itself: how many are broken.
fn the_known_list_only_shrinks() -> usize {
    let cut = Problem { control: "tab".into(), kind: Kind::Cut, serious: true, detail: String::new(), bounds: Bounds::default() };
    let mut report = Report::default();
    report.add("Godot 820×480", "panel Scene", vec![cut]);
    let entry = |control: &str, places: &[&str], why: &str| Entry { control: control.into(), problem: "cut".into(), places: places.iter().map(|place| (*place).to_owned()).collect(), why: why.into() };
    let here = || entry("tab", &["Godot 820×480"], "a reason");
    let cases = [
        ("a known problem passes", vec![here()], true),
        ("a new problem fails", vec![], false),
        ("a new place fails", vec![entry("tab", &["Godot 1240×760"], "a reason")], false),
        ("a place that is fixed fails", vec![entry("tab", &["Godot 820×480", "Godot 1240×760"], "a reason")], false),
        ("a problem that is fixed fails", vec![here(), entry("other", &["Godot 820×480"], "a reason")], false),
        ("a problem without a reason fails", vec![entry("tab", &["Godot 820×480"], " ")], false),
    ];
    let broken = cases.into_iter().filter(|(what, known, passes)| {
        let known = Known { known: known.clone() };
        let (text, passed) = report.against(&known, &Screens::default());
        if passed != *passes {
            println!("FAIL {what}: {text}");
        }
        passed != *passes
    });
    broken.count()
}
