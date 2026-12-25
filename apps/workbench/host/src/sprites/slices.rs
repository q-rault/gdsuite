//! Finds the images that a picture holds: the columns and rows of a sheet,
//! and the separate drawings, as Godot's "Auto Slice" does.

use image::RgbaImage;

/// A part of a picture: x, y, width and height, in pixels.
pub(super) type Area = [f64; 4];

/// The columns and rows of a sheet: what comes between bands of its background,
/// the color of its first pixel. Like Godot, 4 by 4 when nothing shows.
pub(super) fn guess(picture: &RgbaImage) -> [i64; 2] {
    let (width, height) = picture.dimensions();
    if width == 0 || height == 0 {
        return [1, 1];
    }
    let back = picture.get_pixel(0, 0).0;
    let empty = |x: u32, y: u32| {
        let pixel = picture.get_pixel(x, y).0;
        let away = |channel: usize| ((f32::from(pixel[channel]) - f32::from(back[channel])) / 255.).powi(2);
        pixel[3] == 0 && back[3] == 0 || (0..4).map(away).sum::<f32>() < 0.04
    };
    let bands = |lines: u32, line_empty: &dyn Fn(u32) -> bool| {
        let (mut count, mut before) = (0, true);
        for line in 0..lines {
            let now = line_empty(line);
            count += i64::from(before && !now);
            before = now;
        }
        count
    };
    let found = [bands(width, &|x| (0..height).all(|y| empty(x, y))), bands(height, &|y| (0..width).all(|x| empty(x, y)))];
    if found[0] * found[1] <= 1 { [4, 4] } else { found }
}

/// The boxes around the drawings that empty pixels separate.
pub(super) fn islands(picture: &RgbaImage) -> Vec<Area> {
    let (width, height) = (picture.width() as usize, picture.height() as usize);
    let mut left: Vec<bool> = picture.pixels().map(|pixel| pixel.0[3] > 25).collect();
    let mut found: Vec<[usize; 4]> = Vec::new();
    let mut pending = Vec::new();
    for start in 0..left.len() {
        if !std::mem::take(&mut left[start]) {
            continue;
        }
        let mut edges = [start % width, start / width, start % width, start / width];
        pending.push(start);
        while let Some(at) = pending.pop() {
            let (x, y) = (at % width, at / width);
            edges = [edges[0].min(x), edges[1].min(y), edges[2].max(x), edges[3].max(y)];
            // A drawing goes on over the corners too.
            for near_y in y.saturating_sub(1)..=(y + 1).min(height - 1) {
                for near_x in x.saturating_sub(1)..=(x + 1).min(width - 1) {
                    let near = near_y * width + near_x;
                    if std::mem::take(&mut left[near]) {
                        pending.push(near);
                    }
                }
            }
        }
        found.push(edges);
    }
    // Boxes that touch, or are one pixel apart, are one drawing.
    let mut kept: Vec<[usize; 4]> = Vec::new();
    for mut edges in found {
        while let Some(index) = kept.iter().position(|other| (0..2).all(|axis| edges[axis] <= other[axis + 2] + 2 && other[axis] <= edges[axis + 2] + 2)) {
            let other = kept.swap_remove(index);
            edges = [edges[0].min(other[0]), edges[1].min(other[1]), edges[2].max(other[2]), edges[3].max(other[3])];
        }
        kept.push(edges);
    }
    kept.sort_by_key(|edges| (edges[1], edges[0]));
    kept.into_iter().map(|[x, y, right, bottom]| [x as f64, y as f64, (right + 1 - x) as f64, (bottom + 1 - y) as f64]).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture(boxes: &[[u32; 4]]) -> RgbaImage {
        RgbaImage::from_fn(64, 48, |x, y| {
            let inside = boxes.iter().any(|[left, top, width, height]| x >= *left && x < left + width && y >= *top && y < top + height);
            image::Rgba(if inside { [200, 40, 40, 255] } else { [0, 0, 0, 0] })
        })
    }

    #[test]
    fn finds_the_columns_and_the_rows() {
        let boxes: Vec<[u32; 4]> = (0..12).map(|index| [index % 4 * 16 + 2, index / 4 * 16 + 3, 10, 9]).collect();
        assert_eq!(guess(&picture(&boxes)), [4, 3]);
        assert_eq!(guess(&picture(&[])), [4, 4]);
        assert_eq!(guess(&picture(&[[8, 8, 20, 20]])), [4, 4], "a lone drawing says nothing");
    }

    #[test]
    fn finds_the_drawings() {
        // The two pieces of a hat are one pixel apart.
        let found = islands(&picture(&[[2, 2, 10, 4], [2, 7, 10, 4], [30, 5, 8, 8], [40, 30, 1, 1]]));
        assert_eq!(found, [[2., 2., 10., 9.], [30., 5., 8., 8.], [40., 30., 1., 1.]]);
        assert!(islands(&picture(&[])).is_empty());
    }
}
