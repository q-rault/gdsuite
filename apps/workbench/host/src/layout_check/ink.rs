//! The text that the window really paints. GPUI tells nobody that it shortened
//! a text to "…", nor that a box cuts it. So this stands between GPUI, macOS's
//! fonts and the renderer: it keeps every line that was shaped, and where each
//! of its glyphs is painted, with the box that clips it.

use gpui::{
    AtlasKey, AtlasTextureId, AtlasTile, Bounds, DevicePixels, Font, FontId, FontMetrics, FontRun, GlyphId, Hsla, LineLayout, Pixels, PlatformAtlas,
    PlatformHeadlessRenderer, PlatformTextSystem, Point, RenderGlyphParams, Result, ScaledPixels, Scene, Size, TextRenderingMode, point, px, size,
};
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, MutexGuard};

type Letter = (FontId, GlyphId);

/// A text as it was shaped: its glyphs, and where each one starts.
struct Line {
    text: String,
    letters: Vec<Letter>,
    starts: Vec<f32>,
    /// The byte of each glyph in the text.
    bytes: Vec<usize>,
    font_size: Pixels,
}

/// The texts that shortened ones stand for: see `State::shortened`.
type Answers<'a> = HashMap<&'a str, Option<Option<String>>>;

#[derive(Default)]
struct State {
    lines: Vec<Arc<Line>>,
    known: HashSet<(String, u32, Vec<usize>)>,
    /// Spaces: they have a picture too, an empty one.
    blanks: HashSet<Letter>,
    /// The lines that have this glyph.
    with: HashMap<Letter, Vec<usize>>,
    /// From the start of a glyph to the corner of its picture.
    corners: HashMap<RenderGlyphParams, Point<DevicePixels>>,
    tiles: HashMap<(AtlasTextureId, u32), RenderGlyphParams>,
    /// The next picture is asked for its glyphs only.
    reading: bool,
    glyphs: Vec<Glyph>,
}

/// Cheap to clone: every clone is the same.
#[derive(Clone, Default)]
pub(crate) struct Ink(Arc<Mutex<State>>);

#[derive(Clone, Copy, Debug)]
struct Glyph {
    letter: Letter,
    font_size: Pixels,
    start: f32,
    baseline: f32,
    /// Of its picture.
    left: f32,
    right: f32,
    clip: Bounds<Pixels>,
}

/// Glyphs next to each other, and the part of a line they are.
struct Piece<'a> {
    glyphs: &'a [Glyph],
    line: Option<&'a Line>,
    from: usize,
    /// No other text has this part.
    sure: bool,
}

/// What is wrong with a text.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Loss {
    /// It ends with "…" in place of its end.
    Shortened,
    /// Its box cuts it on the left or on the right.
    Clipped,
}

/// A text on one line, as a person sees it.
#[derive(Clone, Debug)]
pub(crate) struct Words {
    pub(crate) seen: String,
    /// The whole text, when only one can be meant.
    pub(crate) whole: Option<String>,
    pub(crate) bounds: Bounds<Pixels>,
    pub(crate) clip: Bounds<Pixels>,
    pub(crate) loss: Option<Loss>,
    /// How far the text goes past its box, on the left and on the right.
    pub(crate) past: [f32; 2],
    glyphs: Vec<Glyph>,
}

impl Words {
    pub(crate) fn font_size(&self) -> f32 {
        f32::from(self.glyphs[0].font_size)
    }

    /// On the same line of the window, in boxes of the same height.
    fn level(&self, other: &Self) -> bool {
        let near = |a: Pixels, b: Pixels| (f32::from(a) - f32::from(b)).abs() < 1.;
        (self.glyphs[0].baseline - other.glyphs[0].baseline).abs() < 1. && near(self.clip.top(), other.clip.top()) && near(self.clip.bottom(), other.clip.bottom())
    }

    fn stays(&self, others: &[&Self]) -> bool {
        others.iter().any(|other| other.seen == self.seen && other.glyphs.len() == self.glyphs.len() && (other.glyphs[0].start - self.glyphs[0].start).abs() < 0.5)
    }

    /// This text in another frame, once the wheel turned over its row, and how
    /// far it went: to the left when its right end was cut (`right`), by `most` at most.
    ///
    /// A few letters do not tell which text they are of. The whole row does:
    /// one distance only puts all its letters on those of the other frame,
    /// both ways. Without such a distance, or with several, the text is lost.
    pub(crate) fn follow(&self, before: &[Self], after: &[Self], right: bool, most: f32) -> Option<(f32, Self)> {
        let level = |all: &'_ [Self]| -> Vec<usize> { (0..all.len()).filter(|&index| self.level(&all[index])).collect() };
        let (before, after): (Vec<_>, Vec<_>) = (level(before).into_iter().map(|index| &before[index]).collect(), level(after).into_iter().map(|index| &after[index]).collect());
        // What is next to the row did not move.
        let from: Vec<_> = before.iter().filter(|words| !words.stays(&after)).collect();
        let to: Vec<_> = after.iter().filter(|words| !words.stays(&before)).collect();
        let clips = || from.iter().chain(&to).map(|words| words.clip);
        let (start, end) = (clips().map(|clip| f32::from(clip.left())).fold(f32::MAX, f32::min), clips().map(|clip| f32::from(clip.right())).fold(f32::MIN, f32::max));
        let letters = |words: &[&&Self]| words.iter().flat_map(|words| words.glyphs.iter().copied()).collect::<Vec<Glyph>>();
        let (old, new) = (letters(&from), letters(&to));
        let there = |glyph: &Glyph, by: f32, all: &[Glyph]| all.iter().any(|other| other.letter == glyph.letter && (other.start - glyph.start - by).abs() < 1.);
        // Those that the move leaves inside the row must be in the other frame.
        let all_there = |glyphs: &[Glyph], by: f32, others: &[Glyph]| glyphs.iter().filter(|glyph| glyph.left + by > start + 1. && glyph.right + by < end - 1.).all(|glyph| there(glyph, by, others));
        let mut moves: Vec<f32> = Vec::new();
        for (glyph, other) in self.glyphs.iter().flat_map(|glyph| new.iter().map(move |other| (glyph, other))).filter(|(glyph, other)| glyph.letter == other.letter) {
            let by = other.start - glyph.start;
            let gone = if right { -by } else { by };
            if gone > 0.5 && gone < most + 1. && moves.iter().all(|known| (known - by).abs() >= 1.) && all_there(&old, by, &new) && all_there(&new, -by, &old) {
                moves.push(by);
            }
        }
        let [by] = moves[..] else { return None };
        // By its end on the side that was cut: the other one may have left the row.
        let mut ends: Vec<_> = self.glyphs.iter().collect();
        if right {
            ends.reverse();
        }
        let found = ends.into_iter().find_map(|glyph| to.iter().find(|words| there(glyph, by, &words.glyphs)))?;
        Some((by.abs(), (**found).clone()))
    }
}

impl Ink {
    pub(crate) fn fonts(&self, fonts: Arc<dyn PlatformTextSystem>) -> Arc<dyn PlatformTextSystem> {
        Arc::new(Fonts { fonts, ink: self.clone() })
    }

    pub(crate) fn renderer(&self, renderer: Box<dyn PlatformHeadlessRenderer>) -> Box<dyn PlatformHeadlessRenderer> {
        Box::new(Renderer { renderer, ink: self.clone() })
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// The texts of the last frame. No picture is made.
    pub(crate) fn words(&self, window: &gpui::Window) -> Vec<Words> {
        self.state().reading = true;
        let read = window.render_to_image();
        let mut state = self.state();
        state.reading = false;
        read.expect("the renderer without a window reads the scene");
        let glyphs = std::mem::take(&mut state.glyphs);
        state.words(glyphs)
    }
}

impl State {
    fn shaped(&mut self, text: &str, font_size: Pixels, layout: &LineLayout) {
        let glyphs = || layout.runs.iter().flat_map(|run| run.glyphs.iter().map(move |glyph| (run.font_id, glyph)));
        let fonts = layout.runs.iter().map(|run| run.font_id.0).collect();
        if !self.known.insert((text.to_owned(), f32::from(font_size).to_bits(), fonts)) {
            return;
        }
        let index = self.lines.len();
        let mut line = Line { text: text.to_owned(), letters: Vec::new(), starts: Vec::new(), bytes: Vec::new(), font_size };
        for (font, glyph) in glyphs() {
            let letter = (font, glyph.id);
            if text[glyph.index..].starts_with(char::is_whitespace) {
                self.blanks.insert(letter);
                continue;
            }
            line.letters.push(letter);
            line.starts.push(f32::from(glyph.position.x));
            line.bytes.push(glyph.index);
            let with = self.with.entry(letter).or_default();
            if with.last() != Some(&index) {
                with.push(index);
            }
        }
        self.lines.push(Arc::new(line));
    }

    fn painted(&mut self, scene: &Scene) {
        let State { glyphs, tiles, corners, blanks, .. } = self;
        let letters = scene.monochrome_sprites.iter().map(|sprite| (sprite.tile, sprite.bounds, sprite.content_mask.bounds));
        let letters = letters.chain(scene.subpixel_sprites.iter().map(|sprite| (sprite.tile, sprite.bounds, sprite.content_mask.bounds)));
        glyphs.clear();
        for (tile, bounds, clip) in letters {
            // The others are icons.
            let Some(params) = tiles.get(&(tile.texture_id, tile.tile_id.0)) else { continue };
            let Some(corner) = corners.get(params) else { continue };
            if blanks.contains(&(params.font_id, params.glyph_id)) {
                continue;
            }
            let scale = params.scale_factor;
            let place = |value: ScaledPixels| value.0 / scale;
            let from = |value: DevicePixels| i32::from(value) as f32 / scale;
            glyphs.push(Glyph {
                letter: (params.font_id, params.glyph_id),
                font_size: params.font_size,
                start: place(bounds.origin.x) - from(corner.x),
                baseline: place(bounds.origin.y) - from(corner.y),
                left: place(bounds.left()),
                right: place(bounds.right()),
                clip: Bounds::new(point(px(place(clip.origin.x)), px(place(clip.origin.y))), size(px(place(clip.size.width)), px(place(clip.size.height)))),
            });
        }
    }

    /// Puts the glyphs back into lines, and says what each line lost.
    fn words(&self, mut glyphs: Vec<Glyph>) -> Vec<Words> {
        let row = |glyph: &Glyph| (glyph.baseline, f32::from(glyph.clip.origin.x), f32::from(glyph.clip.origin.y), f32::from(glyph.clip.size.width), f32::from(glyph.clip.size.height), f32::from(glyph.font_size));
        glyphs.sort_by(|a, b| {
            let key = |glyph| <[f32; 6]>::from(row(glyph));
            let (left, right) = (key(a), key(b));
            left.iter().zip(&right).map(|(a, b)| a.total_cmp(b)).find(|order| order.is_ne()).unwrap_or_else(|| a.start.total_cmp(&b.start))
        });
        let mut pieces = Vec::new();
        for same in glyphs.chunk_by(|a, b| row(a) == row(b)) {
            let mut rest = same;
            while !rest.is_empty() {
                let piece = self.line_of(rest);
                rest = &rest[piece.glyphs.len()..];
                pieces.push(piece);
            }
        }
        // The edge of a row that scrolls: nobody reads it there.
        let sliver = |words: &Words| words.bounds.intersect(&words.clip).size.height < words.bounds.size.height * 0.6;
        let mut answers = HashMap::new();
        pieces.iter().map(|piece| self.seen(piece, &pieces, &mut answers)).filter(|words| !sliver(words)).collect()
    }

    /// The line that the first glyphs come from: the whole line first, then the longest part of one.
    fn line_of<'a>(&'a self, glyphs: &'a [Glyph]) -> Piece<'a> {
        let mut best = Piece { glyphs: &glyphs[..1], line: None, from: 0, sure: false };
        let mut rank = (0, false);
        for &index in self.with.get(&glyphs[0].letter).into_iter().flatten() {
            let line = &*self.lines[index];
            if line.font_size != glyphs[0].font_size {
                continue;
            }
            for from in (0..line.letters.len()).filter(|&from| line.letters[from] == glyphs[0].letter) {
                let fits = |(glyph, at): &(&Glyph, usize)| {
                    line.letters[*at] == glyph.letter && ((glyph.start - glyphs[0].start) - (line.starts[*at] - line.starts[from])).abs() < 1.
                };
                let count = glyphs.iter().zip(from..line.letters.len()).take_while(fits).count();
                let new = (count, from == 0 && count == line.letters.len());
                if new > rank {
                    best = Piece { glyphs: &glyphs[..count], line: Some(line), from, sure: true };
                    rank = new;
                } else if new == rank {
                    best.sure &= best.line.is_some_and(|known| known.text == line.text);
                }
            }
        }
        best
    }

    fn seen<'a>(&'a self, piece: &Piece<'a>, all: &[Piece<'a>], answers: &mut Answers<'a>) -> Words {
        let Piece { glyphs, line, from, sure } = *piece;
        let (first, last) = (glyphs[0], glyphs[glyphs.len() - 1]);
        let clip = first.clip;
        let size = f32::from(first.font_size);
        let bounds = Bounds::new(point(px(first.left), px(first.baseline - size)), gpui::size(px(last.right - first.left), px(size * 1.25)));
        let mut words = Words { seen: String::new(), whole: None, bounds, clip, loss: None, past: [0.; 2], glyphs: glyphs.to_vec() };
        let Some(line) = line else { return words };
        let to = from + glyphs.len();
        let end = line.bytes.get(to).copied().unwrap_or(line.text.len());
        words.seen = line.text[line.bytes[from]..end].trim_end().to_owned();
        // Where the line would go without its box, unless it goes on in another row.
        let row = |other: &&Piece| other.line.is_some_and(|other| std::ptr::eq(other, line)) && other.glyphs[0].clip == clip && other.glyphs[0].baseline != first.baseline;
        let wrapped = all.iter().filter(row).any(|other| other.from == to || other.from + other.glyphs.len() == from);
        let origin = first.start - line.starts[from];
        let (start, end) = (f32::from(clip.left()), f32::from(clip.right()));
        let left = if from > 0 && !wrapped { start - origin } else { start - first.left };
        let right = match line.starts.get(to) {
            Some(next) if !wrapped && origin + next >= end - 1. => origin + line.starts[line.starts.len() - 1] + size * 0.5 - end,
            _ => last.right - end,
        };
        // The edge of a curve can pass by a pixel.
        words.past = [left, right].map(|past| if past > 1. { past } else { 0. });
        if words.past != [0.; 2] {
            words.loss = Some(Loss::Clipped);
        }
        words.whole = sure.then(|| line.text.clone());
        if let Some(whole) = self.shortened(&line.text, answers) {
            words.loss = Some(Loss::Shortened);
            words.whole = whole;
        }
        words
    }

    /// GPUI shapes a text whole before it shortens it: "Dup…" is shortened when
    /// a longer text starts with "Dup". A label written with "…" has none.
    /// The text it stands for, when only one can be.
    ///
    /// `answers` keeps those of this frame: narrow panels leave hundreds of
    /// shortened forms, and each one asks about all those that are longer.
    fn shortened<'a>(&'a self, text: &'a str, answers: &mut Answers<'a>) -> Option<Option<String>> {
        let (start, end) = text.split_once('…')?;
        if let Some(answer) = answers.get(text) {
            return answer.clone();
        }
        let longer = |line: &&str| *line != text && line.len() > text.len() - '…'.len_utf8() && line.starts_with(start) && line.ends_with(end);
        // Another shortened form of the same text says nothing.
        let whole: Vec<&str> = self.lines.iter().map(|line| line.text.as_str()).filter(longer).filter(|line| self.shortened(line, answers).is_none()).collect();
        let answer = whole.first().map(|first| whole.iter().all(|other| other == first).then(|| (*first).to_owned()));
        answers.insert(text, answer.clone());
        answer
    }
}

/// macOS's fonts, with a note of each line shaped.
struct Fonts {
    fonts: Arc<dyn PlatformTextSystem>,
    ink: Ink,
}

impl PlatformTextSystem for Fonts {
    fn layout_line(&self, text: &str, font_size: Pixels, runs: &[FontRun]) -> LineLayout {
        let layout = self.fonts.layout_line(text, font_size, runs);
        self.ink.state().shaped(text, font_size, &layout);
        layout
    }

    fn glyph_raster_bounds(&self, params: &RenderGlyphParams) -> Result<Bounds<DevicePixels>> {
        let bounds = self.fonts.glyph_raster_bounds(params)?;
        self.ink.state().corners.insert(params.clone(), bounds.origin);
        Ok(bounds)
    }

    fn add_fonts(&self, fonts: Vec<Cow<'static, [u8]>>) -> Result<()> {
        self.fonts.add_fonts(fonts)
    }

    fn all_font_names(&self) -> Vec<String> {
        self.fonts.all_font_names()
    }

    fn font_id(&self, descriptor: &Font) -> Result<FontId> {
        self.fonts.font_id(descriptor)
    }

    fn prewarm_fonts(&self, fonts: &[FontId]) {
        self.fonts.prewarm_fonts(fonts);
    }

    fn font_metrics(&self, font: FontId) -> FontMetrics {
        self.fonts.font_metrics(font)
    }

    fn typographic_bounds(&self, font: FontId, glyph: GlyphId) -> Result<Bounds<f32>> {
        self.fonts.typographic_bounds(font, glyph)
    }

    fn advance(&self, font: FontId, glyph: GlyphId) -> Result<Size<f32>> {
        self.fonts.advance(font, glyph)
    }

    fn glyph_for_char(&self, font: FontId, c: char) -> Option<GlyphId> {
        self.fonts.glyph_for_char(font, c)
    }

    fn rasterize_glyph(&self, params: &RenderGlyphParams, bounds: Bounds<DevicePixels>) -> Result<(Size<DevicePixels>, Vec<u8>)> {
        self.fonts.rasterize_glyph(params, bounds)
    }

    fn recommended_rendering_mode(&self, font: FontId, size: Pixels) -> TextRenderingMode {
        self.fonts.recommended_rendering_mode(font, size)
    }

    fn glyph_dilation_for_color(&self, color: Hsla) -> u8 {
        self.fonts.glyph_dilation_for_color(color)
    }
}

/// Metal, or only a note of the glyphs when `Ink::words` asks for them.
struct Renderer {
    renderer: Box<dyn PlatformHeadlessRenderer>,
    ink: Ink,
}

impl PlatformHeadlessRenderer for Renderer {
    fn render_scene_to_image(&mut self, scene: &Scene, size: Size<DevicePixels>) -> Result<image::RgbaImage> {
        let mut state = self.ink.state();
        if state.reading {
            state.painted(scene);
            return Ok(image::RgbaImage::new(1, 1));
        }
        drop(state);
        self.renderer.render_scene_to_image(scene, size)
    }

    fn render_scene(&mut self, scene: &Scene, size: Size<DevicePixels>) -> Result<()> {
        self.renderer.render_scene(scene, size)
    }

    #[expect(clippy::arc_with_non_send_sync, reason = "GPUI wants an Arc, and keeps it on one thread")]
    fn sprite_atlas(&self) -> Arc<dyn PlatformAtlas> {
        Arc::new(Atlas { atlas: self.renderer.sprite_atlas(), ink: self.ink.clone() })
    }
}

/// The pictures of the glyphs, with a note of which is which.
struct Atlas {
    atlas: Arc<dyn PlatformAtlas>,
    ink: Ink,
}

impl PlatformAtlas for Atlas {
    fn get_or_insert_with<'a>(&self, key: AtlasKey, build: &mut dyn FnMut() -> Result<Option<(Size<DevicePixels>, Cow<'a, [u8]>)>>) -> Result<Option<AtlasTile>> {
        let glyph = if let AtlasKey::Glyph(params) = &key { Some(params.clone()) } else { None };
        let tile = self.atlas.get_or_insert_with(key, build)?;
        if let (Some(tile), Some(params)) = (&tile, glyph) {
            self.ink.state().tiles.insert((tile.texture_id, tile.tile_id.0), params);
        }
        Ok(tile)
    }

    fn remove(&self, key: &AtlasKey) {
        self.atlas.remove(key);
    }

    fn remove_where(&self, predicate: &mut dyn FnMut(&AtlasKey) -> bool) {
        self.atlas.remove_where(predicate);
    }

    fn texture_bytes(&self, texture: AtlasTextureId) -> usize {
        self.atlas.texture_bytes(texture)
    }

    fn take_glyphs_invalidated(&self) -> bool {
        self.atlas.take_glyphs_invalidated()
    }

    fn contains(&self, key: &AtlasKey) -> bool {
        self.atlas.contains(key)
    }
}
