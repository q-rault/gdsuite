//! Short GIF demonstrations recorded while an end-to-end test runs.
//! Build with `--features testing` and set WORKBENCH_DEMO_DIR. Frames come from
//! the window, with Godot's shared image composited where the 3D view is, and
//! a cursor drawn where the test clicks or drags.

#[cfg(feature = "testing")]
mod recorder {
    use crate::dimmed::Cover;
    use gpui::{Bounds, Pixels, Point, Window};
    use image::{Rgba, RgbaImage, imageops};
    use std::path::PathBuf;
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicU32, Ordering};

    /// GIF width in pixels. Height follows the window.
    const WIDTH: u32 = 960;

    struct Recording {
        name: String,
        frames: Vec<(RgbaImage, u32)>,
        view: Bounds<Pixels>,
        cover: Option<(Bounds<Pixels>, Cover)>,
        /// The last frame at the window's size in points, for a still image.
        still: Option<RgbaImage>,
        /// The part being recorded under its own name, and its first frame.
        clip: Option<(&'static str, usize)>,
    }

    static RECORDING: Mutex<Option<Recording>> = Mutex::new(None);
    static SURFACE: AtomicU32 = AtomicU32::new(0);

    fn directory() -> Option<PathBuf> {
        std::env::var_os("WORKBENCH_DEMO_DIR").filter(|value| !value.is_empty()).map(PathBuf::from)
    }

    pub fn enabled() -> bool {
        directory().is_some()
    }

    pub fn start(name: &str) {
        if enabled() {
            *RECORDING.lock().unwrap() = Some(Recording {
                name: name.replace([':', '/'], "-"),
                frames: Vec::new(),
                view: Bounds::default(),
                cover: None,
                still: None,
                clip: None,
            });
        }
    }

    /// Records a window that has no Godot view, so frames do not wait for one.
    pub fn start_without_view(name: &str) {
        start(name);
        // No surface has this id: nothing is drawn over the window.
        set_surface(u32::MAX);
    }

    pub fn recording() -> bool {
        RECORDING.lock().unwrap().is_some()
    }

    pub fn set_surface(id: u32) {
        SURFACE.store(id, Ordering::Relaxed);
    }

    /// What floats over the view, and shows through it.
    pub fn set_cover(cover: Option<(Bounds<Pixels>, Cover)>) {
        if let Some(recording) = RECORDING.lock().unwrap().as_mut() {
            recording.cover = cover;
        }
    }

    pub fn set_view(view: Bounds<Pixels>) {
        if let Some(recording) = RECORDING.lock().unwrap().as_mut() {
            recording.view = view;
        }
    }

    /// Adds the current window, shown for `hold` milliseconds.
    pub fn frame(window: &mut Window, hold: u32, cursor: Option<Point<Pixels>>) {
        // Wait for Godot's first image rather than show an empty view.
        if SURFACE.load(Ordering::Relaxed) == 0 {
            return;
        }
        let (view, cover) = match RECORDING.lock().unwrap().as_ref() {
            Some(recording) => (recording.view, recording.cover),
            None => return,
        };
        let Ok(mut image) = window.render_to_image() else {
            return;
        };
        let scale = window.scale_factor();
        under(&mut image, view, cover, scale);
        if let Some(cursor) = cursor {
            draw_cursor(&mut image, f32::from(cursor.x) * scale, f32::from(cursor.y) * scale, scale);
        }
        // WORKBENCH_STILL_FULL keeps every pixel, to compare closely with Godot.
        let still = if std::env::var_os("WORKBENCH_STILL_FULL").is_some() {
            image.clone()
        } else {
            let points = |side: u32| (side as f32 / scale).round() as u32;
            imageops::resize(&image, points(image.width()), points(image.height()), imageops::FilterType::Triangle)
        };
        let height = image.height() * WIDTH / image.width();
        let image = imageops::resize(&image, WIDTH, height, imageops::FilterType::Triangle);
        let mut guard = RECORDING.lock().unwrap();
        let Some(recording) = guard.as_mut() else {
            return;
        };
        recording.still = Some(still);
        match recording.frames.last_mut() {
            Some((last, time)) if *last == image => *time += hold,
            _ => recording.frames.push((image, hold)),
        }
    }

    /// Puts Godot's image where the view is, for a picture of the whole window.
    /// What floats over the view stays over it.
    pub fn under(image: &mut RgbaImage, view: Bounds<Pixels>, cover: Option<(Bounds<Pixels>, Cover)>, scale: f32) {
        let drawn = cover.map(|(dialog, _)| {
            let [x, y, width, height] = [dialog.left(), dialog.top(), dialog.size.width, dialog.size.height].map(|side| (f32::from(side) * scale).round() as u32);
            (x, y, imageops::crop_imm(image, x, y, width, height).to_image())
        });
        composite_view(image, view, scale, cover.is_some_and(|(_, cover)| cover == Cover::Dialog));
        if let Some((x, y, mut dialog)) = drawn {
            if cover.is_some_and(|(_, cover)| cover == Cover::Drop) {
                for (column, row, pixel) in dialog.enumerate_pixels_mut() {
                    let under = image.get_pixel(x + column, y + row);
                    *pixel = Rgba(std::array::from_fn(|channel| u8::midpoint(pixel[channel], under[channel])));
                }
            }
            imageops::replace(image, &dialog, x.into(), y.into());
        }
    }

    fn composite_view(image: &mut RgbaImage, view: Bounds<Pixels>, scale: f32, dimmed: bool) {
        let Some(surface) = shared::open_surface(SURFACE.load(Ordering::Relaxed)) else {
            return;
        };
        let width = (f32::from(view.size.width) * scale).round() as u32;
        let height = (f32::from(view.size.height) * scale).round() as u32;
        if width < 8 || height < 8 {
            return;
        }
        let frame = unsafe {
            use objc2::msg_send;
            let _: i32 = msg_send![&*surface, lockWithOptions: 1u32, seed: std::ptr::null_mut::<u32>()];
            let columns: usize = msg_send![&*surface, width];
            let rows: usize = msg_send![&*surface, height];
            let stride: usize = msg_send![&*surface, bytesPerRow];
            let base: std::ptr::NonNull<std::ffi::c_void> = msg_send![&*surface, baseAddress];
            let mut pixels = Vec::with_capacity(columns * rows * 4);
            for row in 0..rows {
                let line = std::slice::from_raw_parts(base.as_ptr().cast::<u8>().add(row * stride), columns * 4);
                // Godot leaves alpha at zero behind the sky. The view is opaque.
                let light = |value: u8| if dimmed { value / 2 } else { value };
                pixels.extend(line.chunks(4).flat_map(|pixel| [light(pixel[0]), light(pixel[1]), light(pixel[2]), 255]));
            }
            let _: i32 = msg_send![&*surface, unlockWithOptions: 1u32, seed: std::ptr::null_mut::<u32>()];
            RgbaImage::from_raw(columns as u32, rows as u32, pixels)
        };
        if let Some(frame) = frame {
            let frame = imageops::resize(&frame, width, height, imageops::FilterType::Triangle);
            imageops::replace(
                image,
                &frame,
                (f32::from(view.left()) * scale).round() as i64,
                (f32::from(view.top()) * scale).round() as i64,
            );
        }
    }

    /// A light disc with a dark ring, visible on any background.
    fn draw_cursor(image: &mut RgbaImage, x: f32, y: f32, scale: f32) {
        let radius = 9. * scale;
        let (width, height) = image.dimensions();
        let range = |center: f32, limit: u32| {
            ((center - radius - 2.).max(0.) as u32)..((center + radius + 2.).min(limit as f32) as u32)
        };
        for row in range(y, height) {
            for column in range(x, width) {
                let distance = ((column as f32 - x).powi(2) + (row as f32 - y).powi(2)).sqrt();
                if distance <= radius - 2. * scale {
                    let pixel = image.get_pixel_mut(column, row);
                    for channel in 0..3 {
                        pixel[channel] = ((pixel[channel] as u16 + 255 * 2) / 3) as u8;
                    }
                } else if distance <= radius {
                    image.put_pixel(column, row, Rgba([16, 26, 43, 255]));
                }
            }
        }
    }

    /// The smallest rectangle, end exclusive, where two frames differ.
    fn changed(before: &RgbaImage, after: &RgbaImage) -> Option<(u32, u32, u32, u32)> {
        let mut bounds: Option<(u32, u32, u32, u32)> = None;
        for (x, y, pixel) in after.enumerate_pixels() {
            if before.get_pixel(x, y) != pixel {
                bounds = Some(match bounds {
                    Some((left, top, right, bottom)) => (left.min(x), top.min(y), right.max(x + 1), bottom.max(y + 1)),
                    None => (x, y, x + 1, y + 1),
                });
            }
        }
        bounds
    }

    /// Saves the last frame as `file` in the demo folder, as a still image.
    pub fn save_last(file: &str) {
        let guard = RECORDING.lock().unwrap();
        let (Some(recording), Some(directory)) = (guard.as_ref(), directory()) else {
            return;
        };
        if let Some(image) = &recording.still {
            image.save(directory.join(file)).unwrap();
        }
    }

    /// From here to `clip_end`, the frames also make a GIF of their own.
    pub fn clip(name: &'static str) {
        if let Some(recording) = RECORDING.lock().unwrap().as_mut() {
            recording.clip = Some((name, recording.frames.len()));
        }
    }

    pub fn clip_end() {
        let mut guard = RECORDING.lock().unwrap();
        if let (Some(recording), Some(directory)) = (guard.as_mut(), directory())
            && let Some((name, first)) = recording.clip.take()
        {
            write(&directory, name, &recording.frames[first..]);
        }
    }

    /// Writes the GIF and forgets the frames.
    pub fn finish() {
        let (Some(recording), Some(directory)) = (RECORDING.lock().unwrap().take(), directory())
        else {
            return;
        };
        write(&directory, &recording.name, &recording.frames);
    }

    fn write(directory: &std::path::Path, name: &str, frames: &[(RgbaImage, u32)]) {
        if frames.is_empty() {
            return;
        }
        std::fs::create_dir_all(directory).unwrap();
        let path = directory.join(format!("{name}.gif"));
        let count = frames.len();
        if std::env::var_os("WORKBENCH_DEMO_SHEET").is_some() {
            // Every frame side by side, to review a recording as a still image.
            let (width, height) = (WIDTH / 2, frames[0].0.height() / 2);
            let columns = 4;
            let rows = count.div_ceil(columns) as u32;
            let mut sheet = RgbaImage::from_pixel(width * columns as u32, height * rows, Rgba([0, 0, 0, 255]));
            for (index, (image, _)) in frames.iter().enumerate() {
                let thumbnail = imageops::resize(image, width, height, imageops::FilterType::Triangle);
                let (column, row) = ((index % columns) as u32, (index / columns) as u32);
                imageops::replace(&mut sheet, &thumbnail, (column * width) as i64, (row * height) as i64);
            }
            sheet.save(directory.join(format!("{name}-sheet.png"))).unwrap();
        }
        let (width, height) = frames[0].0.dimensions();
        let file = std::io::BufWriter::new(std::fs::File::create(&path).unwrap());
        let mut encoder = gif::Encoder::new(file, width as u16, height as u16, &[]).unwrap();
        encoder.set_repeat(gif::Repeat::Infinite).unwrap();
        let mut previous: Option<&RgbaImage> = None;
        for (image, hold) in frames {
            // Later frames only store the rectangle that changed and keep the rest.
            let (left, top, right, bottom) = match previous {
                Some(previous) => changed(previous, image).unwrap_or((0, 0, 1, 1)),
                None => (0, 0, width, height),
            };
            let mut pixels = imageops::crop_imm(image, left, top, right - left, bottom - top)
                .to_image()
                .into_raw();
            let mut frame =
                gif::Frame::from_rgba_speed((right - left) as u16, (bottom - top) as u16, &mut pixels, 10);
            frame.left = left as u16;
            frame.top = top as u16;
            frame.delay = ((*hold).max(20) / 10) as u16;
            frame.dispose = gif::DisposalMethod::Keep;
            encoder.write_frame(&frame).unwrap();
            previous = Some(image);
        }
        drop(encoder);
        println!("DEMO {} frames {}", count, path.display());
    }
}

#[cfg(not(feature = "testing"))]
mod recorder {
    use gpui::{Bounds, Pixels, Point, Window};

    pub fn enabled() -> bool {
        false
    }
    pub fn start(_: &str) {}
    pub fn start_without_view(_: &str) {}
    pub fn recording() -> bool {
        false
    }
    pub fn set_surface(_: u32) {}
    pub fn set_cover(_: Option<(Bounds<Pixels>, crate::dimmed::Cover)>) {}
    pub fn set_view(_: Bounds<Pixels>) {}
    pub fn frame(_: &mut Window, _: u32, _: Option<Point<Pixels>>) {}
    pub fn save_last(_: &str) {}
    pub fn clip(_: &str) {}
    pub fn clip_end() {}
    pub fn finish() {}
}

pub use recorder::*;
