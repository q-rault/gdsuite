//! The view of Godot where GPUI paints it with the rest of the window. What floats
//! over it is painted after it, so it needs no hole: only a dialog dims it.

use crate::dimmed::Cover;
use futures::{StreamExt, channel::mpsc};
use gpui::{AppContext as _, Bounds, Context, Entity, IntoElement, Pixels, Render, RenderImage, Styled, Window, canvas, fill, rgba};
use std::sync::{Arc, Mutex};

pub(crate) type View = Entity<Painted>;

#[derive(Default)]
struct Shown {
    image: Option<shared::SharedImage>,
    /// Changes with each image.
    serial: u64,
    cover: Option<Cover>,
}

#[derive(Clone)]
pub(crate) struct Layer {
    shown: Arc<Mutex<Shown>>,
    wake: mpsc::UnboundedSender<()>,
}

pub(crate) struct Painted {
    layer: Layer,
    /// The image on the graphics card, and its serial.
    uploaded: Option<(u64, Arc<RenderImage>)>,
}

pub(crate) fn view<T: 'static>(_: &mut Window, cx: &mut Context<T>) -> Result<(View, Layer), String> {
    let (wake, mut woken) = mpsc::unbounded();
    let layer = Layer { shown: Arc::default(), wake };
    let view = cx.new(|_| Painted { layer: layer.clone(), uploaded: None });
    let weak = view.downgrade();
    cx.spawn(async move |_, cx| {
        while woken.next().await.is_some() {
            // Only the last image counts.
            while woken.try_recv().is_ok() {}
            if weak.update(cx, |_, cx| cx.notify()).is_err() {
                break;
            }
        }
    })
    .detach();
    Ok((view, layer))
}

/// Called from the thread that listens to Godot.
pub(crate) fn show(layer: &Layer, image: &shared::SharedImage) {
    {
        let mut shown = layer.shown.lock().unwrap();
        shown.image = Some(image.clone());
        shown.serial += 1;
    }
    // Without a window, `demo::under` puts the image in the pictures, as on macOS.
    if !crate::windowless() {
        let _ = layer.wake.unbounded_send(());
    }
}

/// The image that shows, for the tests.
pub(crate) fn shown(layer: &Layer) -> Option<shared::SharedImage> {
    layer.shown.lock().unwrap().image.clone()
}

/// What floats over the view: it only changes how the view is painted.
pub(crate) fn cut(layer: &Layer, _: Bounds<Pixels>, cover: Option<(Bounds<Pixels>, Cover)>) {
    layer.shown.lock().unwrap().cover = cover.map(|(_, cover)| cover);
}

/// For the tests: whether something floats over the view.
pub(crate) fn is_dimmed(layer: &Layer) -> bool {
    layer.shown.lock().unwrap().cover.is_some()
}

impl Painted {
    fn paint(&mut self, bounds: Bounds<Pixels>, window: &mut Window) {
        let (image, serial, cover) = {
            let shown = self.layer.shown.lock().unwrap();
            (shown.image.clone(), shown.serial, shown.cover)
        };
        if let Some(image) = image
            && self.uploaded.as_ref().is_none_or(|(uploaded, _)| *uploaded != serial)
        {
            let (width, height) = shared::image_size(&image);
            let mut pixels = shared::read_rgba(&image);
            // GPUI takes BGRA. Godot leaves alpha at zero behind the sky, and the view is opaque.
            for pixel in pixels.as_chunks_mut::<4>().0 {
                pixel.swap(0, 2);
                pixel[3] = 255;
            }
            if let Some(pixels) = image::RgbaImage::from_raw(width as u32, height as u32, pixels) {
                let next = Arc::new(RenderImage::new(vec![image::Frame::new(pixels)]));
                if let Some((_, last)) = self.uploaded.replace((serial, next)) {
                    let _ = window.drop_image(last);
                }
            }
        }
        if let Some((_, image)) = &self.uploaded {
            let _ = window.paint_image(bounds, bounds, Default::default(), image.clone(), 0, false);
        }
        if cover == Some(Cover::Dialog) {
            window.paint_quad(fill(bounds, rgba(0x00000080)));
        }
    }
}

impl Render for Painted {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let entity = cx.entity();
        canvas(
            |_, _, _| {},
            move |bounds, (), window, cx| {
                if !crate::windowless() {
                    entity.update(cx, |this, _| this.paint(bounds, window));
                }
            },
        )
        .size_full()
    }
}
