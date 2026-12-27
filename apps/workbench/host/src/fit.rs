//! A text that shows whole or not at all. In a narrow panel, "I…" says less
//! than an icon, and "1…" says something wrong.

use gpui::{App, AnyElement, AvailableSpace, Bounds, Div, Element, ElementId, GlobalElementId, InspectorElementId, IntoElement, LayoutId, Pixels, SharedString, Style, Window, div, prelude::*, px, size};
use std::cell::Cell;
use std::rc::Rc;

/// What stays when no text fits.
enum Rest {
    Nothing,
    /// The height of the text goes too: what is next to it takes the place.
    Folded,
    /// This one, as wide as it is high.
    Icon(Option<AnyElement>, Pixels),
    /// The start of the text, as long as half of it shows.
    Start,
    /// The start of the text, unless less than this many letters or its first number shows.
    Cut(usize),
    /// The last text always has its place: what is beside it makes room.
    Last,
}

pub(crate) struct Fit {
    /// The first one that fits shows.
    texts: Vec<SharedString>,
    rest: Rest,
    /// What goes over each text, and only with it.
    over: Vec<(usize, AnyElement)>,
    replaced: Rc<Cell<bool>>,
    /// Cut before the icon takes its place.
    cut: bool,
}

/// Rounding never hides a text.
const SLACK: Pixels = px(0.5);

impl Fit {
    pub(crate) fn new(text: impl Into<SharedString>) -> Self {
        Self { texts: vec![text.into()], rest: Rest::Nothing, over: Vec::new(), replaced: Rc::default(), cut: false }
    }

    /// The line goes with the text.
    pub(crate) fn folded(self) -> Self {
        Self { rest: Rest::Folded, ..self }
    }

    pub(crate) fn or_icon(self, icon: impl IntoElement, side: Pixels) -> Self {
        Self { rest: Rest::Icon(Some(icon.into_any_element()), side), ..self }
    }

    /// Cut with "…", then this icon: a tooltip needs the whole text.
    pub(crate) fn or_cut_then_icon(self, icon: impl IntoElement, side: Pixels) -> Self {
        Self { cut: true, ..self.or_icon(icon, side) }
    }

    pub(crate) fn or_start(self) -> Self {
        Self { rest: Rest::Start, ..self }
    }

    /// Cut with "…". It takes no room from what is beside it, so it can go away:
    /// its tooltip needs the whole text, and so does another one for when it is `replaced`.
    pub(crate) fn or_cut(self) -> Self {
        Self { rest: Rest::Cut(2), ..self }
    }

    /// The same with one letter only, for names that would otherwise leave a list empty.
    pub(crate) fn or_letter(self) -> Self {
        Self { rest: Rest::Cut(1), ..self }
    }

    /// A shorter text, for when those before it do not fit.
    pub(crate) fn or_text(mut self, shorter: Option<impl Into<SharedString>>) -> Self {
        self.texts.extend(shorter.map(Into::into));
        self
    }

    /// Shorter texts, from the longest one. The last one always shows.
    pub(crate) fn or_texts(mut self, shorter: impl IntoIterator<Item = &'static str>) -> Self {
        self.texts.extend(shorter.into_iter().map(SharedString::from));
        self.rest = Rest::Last;
        self
    }

    /// Draws this over the text of this index when it shows, 0 for the whole one.
    pub(crate) fn over(mut self, index: usize, over: Option<impl IntoElement>) -> Self {
        self.over.extend(over.map(|over| (index, over.into_any_element())));
        self
    }

    /// Whether the whole text gave its place, once it is drawn: its tooltip then says it.
    pub(crate) fn replaced(&self) -> Rc<Cell<bool>> {
        Rc::clone(&self.replaced)
    }
}

/// What a cut text must keep: these letters, or the whole number it starts with, since "1…" says something wrong.
fn start(text: &str, letters: usize) -> String {
    let sign = usize::from(text.starts_with('-'));
    let digits = text.chars().skip(sign).take_while(char::is_ascii_digit).count();
    text.chars().take((sign + digits).max(letters)).chain(['…']).collect()
}

fn start_width(text: &str, letters: usize, window: &Window) -> Pixels {
    let (start, style) = (start(text, letters), window.text_style());
    let font_size = style.font_size.to_pixels(window.rem_size());
    window.text_system().layout_line(&start, font_size, &[style.to_run(start.len())], None).width.ceil()
}

/// The first of these widths that fits in this room.
fn first_fit(widths: &[Pixels], room: Pixels) -> Option<usize> {
    widths.iter().position(|width| *width <= room + SLACK)
}

impl Element for Fit {
    type RequestLayoutState = Vec<Pixels>;
    type PrepaintState = Option<AnyElement>;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, window: &mut Window, _: &mut App) -> (LayoutId, Vec<Pixels>) {
        let text_style = window.text_style();
        let font_size = text_style.font_size.to_pixels(window.rem_size());
        let height = window.pixel_snap(text_style.line_height.to_pixels(font_size.into(), window.rem_size()));
        let widths: Vec<_> = self.texts.iter().map(|text| window.text_system().layout_line(text.as_ref(), font_size, &[text_style.to_run(text.len())], None).width.ceil()).collect();
        let least = match self.rest {
            Rest::Icon(_, side) => side,
            Rest::Last => widths[widths.len() - 1],
            Rest::Nothing | Rest::Folded | Rest::Start | Rest::Cut(_) => px(0.),
        };
        let mut style = Style::default();
        style.min_size.width = least.into();
        let (whole, folds, measured) = (widths[0], matches!(self.rest, Rest::Folded), widths.clone());
        let layout = window.request_measured_layout(style, move |known, available, _, _| {
            let width = known.width.unwrap_or(match available.width {
                AvailableSpace::Definite(room) => room.min(whole).max(least),
                AvailableSpace::MinContent => least,
                AvailableSpace::MaxContent => whole,
            });
            let folded = folds && first_fit(&measured, width).is_none();
            size(width, if folded { px(0.) } else { height })
        });
        (layout, widths)
    }

    fn prepaint(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, bounds: Bounds<Pixels>, widths: &mut Vec<Pixels>, window: &mut Window, cx: &mut App) -> Option<AnyElement> {
        let room = bounds.size.width;
        let starts = |letters| (room + SLACK >= start_width(&self.texts[0], letters, window)).then_some(0);
        let index = first_fit(widths, room).or_else(|| match self.rest {
            Rest::Start => (room * 2. >= widths[0]).then_some(0),
            Rest::Last => Some(widths.len() - 1),
            Rest::Cut(letters) => starts(letters),
            Rest::Icon(..) if self.cut => starts(2),
            _ => None,
        });
        self.replaced.set(index != Some(0));
        let shown: Div = match (index, &mut self.rest) {
            (Some(index), _) => div().relative().w_full().truncate().child(self.texts[index].clone()).children(self.over.drain(..).filter(|(over, _)| *over == index).map(|(_, over)| over)),
            (None, Rest::Icon(icon, _)) => div().size_full().flex().items_center().children(icon.take()),
            (None, _) => return None,
        };
        let mut shown = shown.into_any_element();
        shown.prepaint_as_root(bounds.origin, bounds.size.map(AvailableSpace::Definite), window, cx);
        Some(shown)
    }

    fn paint(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, _: Bounds<Pixels>, _: &mut Vec<Pixels>, shown: &mut Option<AnyElement>, window: &mut Window, cx: &mut App) {
        if let Some(shown) = shown {
            shown.paint(window, cx);
        }
    }
}

/// A row in several forms, from the roomiest one. Each has what of it cannot
/// shrink: the first form whose fixed parts fit shows, or the last one.
pub(crate) struct Forms {
    height: Pixels,
    forms: Vec<(AnyElement, AnyElement)>,
}

impl Forms {
    pub(crate) fn new(height: Pixels, forms: impl IntoIterator<Item = (Div, Div)>) -> Self {
        Self { height, forms: forms.into_iter().map(|(fixed, row)| (fixed.into_any_element(), row.into_any_element())).collect() }
    }
}

impl Element for Forms {
    type RequestLayoutState = ();
    type PrepaintState = AnyElement;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, window: &mut Window, cx: &mut App) -> (LayoutId, ()) {
        let style = Style { size: size(gpui::relative(1.).into(), self.height.into()), flex_shrink: 0., ..Style::default() };
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, bounds: Bounds<Pixels>, _: &mut (), window: &mut Window, cx: &mut App) -> AnyElement {
        let last = self.forms.len() - 1;
        let free = size(AvailableSpace::MaxContent, AvailableSpace::Definite(self.height));
        let chosen = self.forms[..last].iter_mut().position(|(fixed, _)| fixed.layout_as_root(free, window, cx).width <= bounds.size.width + SLACK).unwrap_or(last);
        let (_, mut row) = self.forms.swap_remove(chosen);
        row.prepaint_as_root(bounds.origin, bounds.size.map(AvailableSpace::Definite), window, cx);
        row
    }

    fn paint(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, _: Bounds<Pixels>, _: &mut (), row: &mut AnyElement, window: &mut Window, cx: &mut App) {
        row.paint(window, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_number_is_never_cut() {
        assert_eq!(["Lecture seule", "41 résultats", "1200 nœuds", "3 nœuds", "-128.500"].map(|text| start(text, 2)), ["Le…", "41…", "1200…", "3 …", "-128…"]);
        assert_eq!(["Reflection1", "12", "é"].map(|text| start(text, 1)), ["R…", "12…", "é…"]);
    }

    #[test]
    fn the_longest_text_that_fits_shows() {
        let widths = [px(300.), px(200.), px(100.)];
        let fit = |room| first_fit(&widths, px(room));
        assert_eq!([fit(400.), fit(299.6), fit(299.), fit(100.), fit(99.)], [Some(0), Some(0), Some(1), Some(2), None]);
    }
}
