//! The card of a proposal, over the corner of the view: it takes neither the focus nor room from
//! the view. And the button that says that an agent may come in.

use crate::commands::Command;
use crate::dimmed::Cover;
use crate::layout::Panel;
use crate::*;
use gpui::{FontWeight, Stateful};

const WIDTH: f32 = 330.;
const GAP: f32 = 10.;

impl Workbench {
    /// Shown as long as the connection is open. A click closes it.
    pub(crate) fn agent_button(&self, cx: &mut Context<Self>) -> Option<Stateful<gpui::Div>> {
        self.agent_allowed().then(|| {
            theme::control("Agent", true)
                .id("agent-access")
                .relative()
                .flex_none()
                .children(self.point_of("agent:access".into(), cx))
                .tooltip(theme::hint("Un agent de cet ordinateur peut lire et modifier cette scène.\nCliquez pour lui fermer l’accès"))
                .on_mouse_down(MouseButton::Left, cx.listener(|this, _, window, cx| {
                    cx.stop_propagation();
                    this.run_command(Command::AgentAccess, window, cx);
                    cx.notify();
                }))
        })
    }

    fn card_button(&self, button: gpui::Div, name: &'static str, cx: &mut Context<Self>, act: impl Fn(&mut Self) + 'static) -> Stateful<gpui::Div> {
        button.id(name).relative().flex_none().children(self.point_of(name.into(), cx)).on_mouse_down(MouseButton::Left, cx.listener(move |this, _, _, cx| {
            cx.stop_propagation();
            act(this);
            cx.notify();
        }))
    }

    pub(crate) fn proposal_card(&self, window: &Window, cx: &mut Context<Self>) -> Option<Stateful<gpui::Div>> {
        let proposal = self.agent.proposal.as_ref()?;
        let palette = theme::get();
        let room = window.viewport_size();
        let (right, bottom, width, height) = if self.panel_shown(Panel::Viewport) && self.view.size.width > px(0.) {
            (room.width - self.view.right(), room.height - self.view.bottom(), self.view.size.width, self.view.size.height)
        } else {
            (px(0.), px(STATUS_BAR), room.width, room.height)
        };
        // In a low view, it goes over what is above rather than cut its buttons, which may take two rows.
        let least = px(90.) + theme::tall(28.) * 2. + theme::text(11.) * 2.;
        let here = proposal.scene == self.scene;
        let note = match proposal.stale() {
            Some(reason) => Some(format!("Périmée. {reason}")),
            None if !here => Some(format!("Cette proposition concerne {}.", proposal.scene)),
            None if proposal.again => Some("La scène a changé : ces changements sont recalculés sur la scène actuelle.".into()),
            None => None,
        };
        let text = |size: f32, color: u32| div().flex_none().text_size(theme::text(size)).text_color(rgb(color));
        let changes = proposal.changes.iter().map(|change| text(11., palette.text).child(format!("• {change}")));
        let (open, ready) = (proposal.stale().is_none(), proposal.ready() && here);
        let side = |after: bool, label: &'static str, name: &'static str, cx: &mut Context<Self>| {
            self.card_button(theme::control(label, proposal.after == after), name, cx, move |this| this.show_after(after))
        };
        Some(
            div()
                .id("agent-card")
                .absolute()
                .right(right + px(GAP))
                .bottom(bottom + px(GAP))
                .w((width - px(2. * GAP)).min(px(theme::wide(WIDTH))))
                .max_h((height - px(2. * GAP)).max(least))
                .flex()
                .flex_col()
                .gap_2()
                .p_3()
                .occlude()
                .bg(rgb(palette.panel))
                .border_1()
                .border_color(rgb(if open { palette.accent } else { palette.warning }))
                .rounded(theme::medium())
                .child(self.cover(Cover::Menu, cx))
                .children(self.point_of("agent:card".into(), cx))
                .child(text(11., palette.muted).child("PROPOSITION DE L’AGENT"))
                // Long words scroll in a small window: the buttons always show.
                .child(
                    div()
                        .id("agent-why")
                        .flex()
                        .flex_col()
                        .gap_2()
                        .min_h(px(20.))
                        .overflow_y_scroll()
                        .child(text(13., palette.text).font_weight(FontWeight::SEMIBOLD).child(proposal.why.clone()))
                        .children(note.map(|note| text(11., palette.warning).child(note))),
                )
                .child(div().id("agent-changes").flex_1().min_h(px(20.)).max_h(px(170.)).overflow_y_scroll().flex().flex_col().gap_1().children(changes))
                .child(
                    div()
                        .flex()
                        .flex_none()
                        .flex_wrap()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .when(open, |row| {
                            row.child(div().flex().flex_none().gap_1().child(side(false, "Avant", "agent:before", cx)).child(side(true, "Après", "agent:after", cx))).child(
                                div()
                                    .flex()
                                    .flex_none()
                                    .gap_1()
                                    .child(self.card_button(theme::control("Refuser", false), "agent:refuse", cx, Self::refuse_proposal))
                                    .child(self.card_button(if ready { theme::control("Accepter", true) } else { theme::action("Accepter", false) }, "agent:accept", cx, Self::accept_proposal)),
                            )
                        })
                        .when(!open, |row| row.child(self.card_button(theme::control("Fermer", false), "agent:close", cx, Self::refuse_proposal))),
                ),
        )
    }
}
