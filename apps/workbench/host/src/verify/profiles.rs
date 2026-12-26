//! The test of the two interfaces: each one, chosen from the menu bar, must
//! paint the window with its own theme and none of the other's. The window
//! image comes from the test build, which can render the window to pixels.
//! Its recording, profiles.gif, shows the Godot interface then the Workbench one.

use crate::Workbench;
use crate::commands::{Command, KeymapId, ProfileId, RunCommand};
use crate::theme::{self, ColorsId};

/// The share of `pixels` within 2 of `color` on each channel. `pixels` holds
/// RGBA bytes.
fn share(pixels: &[u8], color: u32) -> f64 {
    let [r, g, b] = [(color >> 16) as u8, (color >> 8) as u8, color as u8];
    let near = |a: u8, b: u8| a.abs_diff(b) <= 2;
    let total = pixels.len() / 4;
    let matching = pixels
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|pixel| near(pixel[0], r) && near(pixel[1], g) && near(pixel[2], b))
        .count();
    matching as f64 / total.max(1) as f64
}

pub(crate) fn verify(entity: &gpui::WeakEntity<Workbench>, window: &mut gpui::Window, cx: &mut gpui::App) {
    let entity = entity.clone();
    window
        .spawn(cx, async move |cx| {
            // The icons load after the first frame that asks for them.
            for _ in 0..5 {
                cx.update(|window, cx| {
                    window.refresh();
                    window.draw(cx).clear(cx);
                })
                .unwrap();
                cx.background_executor().timer(std::time::Duration::from_millis(150)).await;
            }
            cx.update(|window, cx| verify_each(&entity, window, cx)).unwrap();
        })
        .detach();
}

fn verify_each(entity: &gpui::WeakEntity<Workbench>, window: &mut gpui::Window, cx: &mut gpui::App) {
    let focus = entity.update(cx, |this, _| this.focus.clone()).unwrap();
    for (profile, own, other) in [
        (ProfileId::Godot, ColorsId::Godot, ColorsId::Workbench),
        (ProfileId::Workbench, ColorsId::Workbench, ColorsId::Godot),
    ] {
        focus.dispatch_action(&RunCommand(Command::Profile(profile)), window, cx);
        window.draw(cx).clear(cx);
        window.draw(cx).clear(cx);
        let (_, layout, keymap) = profile.parts();
        entity
            .update(cx, |this, _| {
                assert_eq!(theme::current(), own);
                assert_eq!(this.layout.active(), layout);
                assert_eq!(this.keymap(), keymap);
            })
            .unwrap();
        // The demo shows each profile, with the 3D view, for the comparison with Godot.
        crate::demo::frame(window, 2500, None);
        if profile == ProfileId::Godot {
            crate::demo::save_last("profile-godot.png");
        }
        let pixels = render(window, profile);
        // Every layout shows the bars; Focus 3D shows no panel besides the 3D view.
        let [bars, stray_bars, stray_panels] = [
            share(&pixels, own.palette(true).chrome),
            share(&pixels, other.palette(true).chrome),
            share(&pixels, other.palette(true).panel),
        ];
        assert!(bars > 0.05, "{profile:?}: the bars use the theme's color ({bars:.3})");
        assert!(
            stray_bars < 0.002 && stray_panels < 0.002,
            "{profile:?}: nothing keeps the other theme's colors ({stray_bars:.4}, {stray_panels:.4})"
        );
        println!("PROFILE {} PASS bars {bars:.3}, other theme {:.4}", profile.label(), stray_bars + stray_panels);
    }
    assert_eq!(KeymapId::default(), KeymapId::Godot);
    println!("PROFILES PASS");
    focus.dispatch_action(&RunCommand(Command::Quit), window, cx);
}

/// The window's pixels, without the 3D view, which is a native layer.
#[cfg(feature = "testing")]
fn render(window: &mut gpui::Window, _: ProfileId) -> Vec<u8> {
    window.render_to_image().expect("the window renders to an image").into_raw()
}

#[cfg(not(feature = "testing"))]
fn render(_: &mut gpui::Window, _: ProfileId) -> Vec<u8> {
    panic!("the profiles test needs the test build, which platformer.sh selects for it")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_pixels_near_a_color() {
        let pixels = [0x29, 0x29, 0x29, 255, 0x2a, 0x28, 0x29, 255, 0x17, 0x18, 0x1a, 255, 0, 0, 0, 0];
        assert_eq!(share(&pixels, 0x292929), 0.5);
        assert_eq!(share(&pixels, 0x17181a), 0.25);
        assert_eq!(share(&[], 0x292929), 0.);
    }
}
