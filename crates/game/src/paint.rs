//! Drawing shapes, text and icons, and remembering what can be clicked.

use std::collections::HashMap;
use std::sync::Arc;

use parley::fontique::{Blob, Collection, CollectionOptions, FontInfoOverride};
use parley::{
    FontContext, FontFamily, FontWeight, Layout, LayoutContext, PositionedLayoutItem, StyleProperty,
};
use vello::kurbo::{Affine, BezPath, Circle, Point, Rect, RoundedRect, Shape, Stroke};
use vello::peniko::{Color, Fill};
use vello::{Glyph, Scene};

use crate::game::Action;

pub const fn rgb(hex: u32) -> Color {
    Color::from_rgb8((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

pub const WHITE: Color = rgb(0xffffff);
pub const BLACK: Color = rgb(0x000000);

// Panels are graphite, so that color always means something: ours, hostile, allied or gold.
pub const PANEL: Color = rgb(0x19191b);
pub const RAISED: Color = rgb(0x2b2b2e);
pub const INK: Color = rgb(0xededed);
pub const SOFT: Color = rgb(0xa1a1a6);
pub const MUTED: Color = rgb(0x919197);
pub const OURS: Color = rgb(0x6db3f2);
/// The same as an area under light text.
pub const OURS_AREA: Color = rgb(0x2a69a8);
pub const HOSTILE: Color = rgb(0xf0625f);
pub const ALLIED: Color = rgb(0x4cc38a);
pub const GOLD: Color = rgb(0xf0c541);
pub const WARNING: Color = rgb(0xf0a04b);

/// Where the text goes, as shares of its width left of the point.
pub const LEFT: f64 = 0.0;
pub const CENTER: f64 = 0.5;
pub const RIGHT: f64 = 1.0;

/// 12345 as "12.3K": three digits, cut off rather than rounded.
pub fn short(n: u64) -> String {
    let (unit, name) = match n {
        0..1_000 => return n.to_string(),
        1_000..1_000_000 => (1_000, "K"),
        1_000_000..1_000_000_000 => (1_000_000, "M"),
        _ => (1_000_000_000, "B"),
    };
    let hundredths = n * 100 / unit;
    let (whole, rest) = (hundredths / 100, hundredths % 100);
    match whole {
        0..10 => format!("{whole}.{rest:02}{name}"),
        10..100 => format!("{whole}.{}{name}", rest / 10),
        _ => format!("{whole}{name}"),
    }
}

/// Armies are shown in tens.
pub fn troops(n: u64) -> String {
    short(n / 10)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Icon {
    City,
    Factory,
    Port,
    Post,
    Silo,
    Sam,
    Warship,
    Atom,
    Hydrogen,
    Mirv,
    Swords,
    Boat,
    Info,
    Ally,
    Broken,
    Build,
    Trash,
    Cross,
    Coin,
    Crown,
    Target,
    Lock,
    Pause,
    Play,
    Back,
}

impl Icon {
    /// Drawn within one unit of the origin.
    fn path(self) -> &'static str {
        match self {
            Icon::City => {
                "M-.92 .86V-.2H-.44V-.9H.44V.1H.92V.86ZM-.3 -.66H-.06V-.4H-.3ZM.06 -.66H.3V-.4H.06ZM-.3 -.16H-.06V.1H-.3ZM.06 -.16H.3V.1H.06ZM-.8 .14H-.56V.4H-.8ZM.56 .4H.8V.66H.56Z"
            }
            Icon::Factory => {
                "M-.92 .74V-.06L-.4 -.4V-.06L.12 -.4V-.06L.42 -.26L.5 -.9H.8L.92 .74Q.92 .86 .8 .86H-.8Q-.92 .86 -.92 .74ZM-.64 .24H-.4V.5H-.64ZM-.16 .24H.08V.5H-.16ZM.32 .24H.56V.5H.32Z"
            }
            Icon::Port => {
                "M-.11 -.46A.25 .25 0 1 1 .11 -.46V-.32H.42A.11 .11 0 0 1 .42 -.1H.11V.62C.38 .57 .56 .38 .6 .14L.42 .2L.72 -.18L.95 .24L.83 .17C.76 .6 .42 .89 0 .94C-.42 .89 -.76 .6 -.83 .17L-.95 .24L-.72 -.18L-.42 .2L-.6 .14C-.56 .38 -.38 .57 -.11 .62V-.1H-.42A.11 .11 0 0 1 -.42 -.32H-.11ZM-.1 -.68A.1 .1 0 1 1 .1 -.68A.1 .1 0 1 1 -.1 -.68Z"
            }
            Icon::Post => {
                "M-.8 -.88H-.48V-.62H-.17V-.88H.17V-.62H.48V-.88H.8V-.3L.58 -.08V.6H.74V.88H.22V.46A.22 .22 0 0 0 -.22 .46V.88H-.74V.6H-.58V-.08L-.8 -.3Z"
            }
            Icon::Silo => {
                "M0 -.95C.24 -.74 .32 -.46 .32 -.14V.42H-.32V-.14C-.32 -.46 -.24 -.74 0 -.95ZM-.13 -.3A.13 .13 0 1 1 .13 -.3A.13 .13 0 1 1 -.13 -.3ZM-.92 .14H-.48V.58H.48V.14H.92V.76Q.92 .88 .8 .88H-.8Q-.92 .88 -.92 .76Z"
            }
            Icon::Sam => {
                "M.851 -.931Q.836 -.634 .624 -.421L.158 .045L.172 .342L.002 .512L-.592 -.082L-.422 -.252L-.125 -.238L.341 -.704Q.554 -.916 .851 -.931ZM-.92 .8Q-.92 .66 -.8 .66H.8Q.92 .66 .92 .8V.92H-.92Z"
            }
            Icon::Warship => {
                "M-.95 .24H.95L.74 .68Q.69 .78 .58 .78H-.62Q-.74 .78 -.78 .67ZM-.36 .1V-.22H-.22V-.5H-.11V-.9H.11V-.5H.22V-.22H.36V.1ZM.54 .1V-.2H.95V.04H.8V.1ZM-.54 .1V-.2H-.95V.04H-.8V.1Z"
            }
            Icon::Atom => {
                "M-.52 -.94H-.26V-.74H.26V-.94H.52V-.62L.24 -.4C.4 -.26 .48 -.08 .48 .1H-.48C-.48 -.08 -.4 -.26 -.24 -.4L-.52 -.62ZM-.47 .24H.47C.43 .52 .28 .77 0 .95C-.28 .77 -.43 .52 -.47 .24Z"
            }
            Icon::Hydrogen => {
                "M-.62 -.95H-.32V-.76H.32V-.95H.62V-.66L.36 -.48C.6 -.32 .74 -.1 .74 .16C.74 .52 .44 .8 0 .95C-.44 .8 -.74 .52 -.74 .16C-.74 -.1 -.6 -.32 -.36 -.48L-.62 -.66ZM-.34 -.24V.5H-.14V.22H.14V.5H.34V-.24H.14V.04H-.14V-.24Z"
            }
            Icon::Mirv => {
                "M-.3 -.95H.3Q.4 -.95 .4 -.85V-.6L.56 -.28H-.56L-.4 -.6V-.85Q-.4 -.95 -.3 -.95ZM-.17 .02L.17 .02L.2 .14L.07 .84Q0 .96 -.07 .84L-.2 .14ZM.357 .022L.741 -.149L.817 -.052L.956 .653Q.932 .795 .81 .718L.379 .144ZM-.741 -.149L-.357 .022L-.379 .144L-.81 .718Q-.932 .795 -.956 .653L-.817 -.052Z"
            }
            Icon::Swords => {
                "M.933 -.933L.757 -.573L-.212 .382L-.042 .552L-.17 .679L-.354 .495L-.537 .679Q-.523 .778 -.594 .849Q-.721 .948 -.834 .834Q-.948 .721 -.849 .594Q-.778 .523 -.679 .537L-.495 .354L-.679 .17L-.552 .042L-.382 .212L.573 -.757ZM-.933 -.933L-.573 -.757L-.085 -.255L-.255 -.085L-.757 -.573ZM.255 .085L.382 .212L.552 .042L.679 .17L.495 .354L.679 .537Q.778 .523 .849 .594Q.948 .721 .834 .834Q.721 .948 .594 .849Q.523 .778 .537 .679L.354 .495L.17 .679L.042 .552L.212 .382L.085 .255Z"
            }
            Icon::Boat => {
                "M.06 -.92C.5 -.62 .8 -.2 .84 .2H.06ZM-.1 -.6V.2H-.74C-.48 0 -.22 -.28 -.1 -.6ZM-.95 .36H.95C.86 .7 .66 .86 .4 .86H-.4C-.66 .86 -.86 .7 -.95 .36Z"
            }
            Icon::Info => {
                "M-.22 -.68A.22 .22 0 1 1 .22 -.68A.22 .22 0 1 1 -.22 -.68ZM-.36 -.3H.08Q.2 -.3 .2 -.18V.62H.4V.9H-.4V.62H-.12V-.02H-.36Z"
            }
            Icon::Ally => {
                "M-.95 -.5H-.72V.32H-.95ZM.72 -.5H.95V.32H.72ZM-.6 -.4L-.3 -.5Q-.12 -.54 .02 -.45Q.16 -.54 .32 -.5L.6 -.4V.2L.5 .3Q.5 .46 .36 .48Q.32 .62 .18 .62Q.1 .74 -.04 .7Q-.14 .72 -.22 .64L-.6 .24ZM.02 -.32L-.3 -.02Q-.36 .06 -.28 .14Q-.18 .22 -.06 .14L.12 0L.46 .3L.54 .2L.14 -.16L-.12 .02L-.18 .02L.12 -.26Z"
            }
            Icon::Broken => {
                "M-.76 -.7Q-.38 -.72 -.1 -.9L.04 -.46L-.2 -.1L.02 .22L-.14 .84Q-.76 .5 -.76 -.08ZM.1 -.89Q.4 -.72 .76 -.7V-.08Q.76 .48 .06 .92L.24 .2L.02 -.1L.26 -.46Z"
            }
            Icon::Build => {
                "M.058 -.939L.269 -.761L.276 -.684L.629 -.388Q.887 -.123 .714 .284Q.61 .005 .293 -.046L-.547 .955Q-.754 .974 -.772 .766L.068 -.235L-.031 -.318L-.109 -.311L-.32 -.488Z"
            }
            Icon::Trash => {
                "M-.26 -.92H.26L.34 -.76H.8V-.52H-.8V-.76H-.34ZM-.66 -.38H.66L.56 .8Q.55 .92 .42 .92H-.42Q-.55 .92 -.56 .8ZM-.3 -.16L-.25 .68H-.09L-.12 -.16ZM.3 -.16L.25 .68H.09L.12 -.16Z"
            }
            Icon::Cross => {
                "M0 -.198L.502 -.7Q.721 -.721 .7 -.502L.198 0L.7 .502Q.721 .721 .502 .7L0 .198L-.502 .7Q-.721 .721 -.7 .502L-.198 0L-.7 -.502Q-.721 -.721 -.502 -.7Z"
            }
            Icon::Coin => "M-.92 0A.92 .92 0 1 1 .92 0A.92 .92 0 1 1 -.92 0ZM0 -.56L.36 0L0 .56L-.36 0Z",
            Icon::Crown => {
                "M-.74 .36L-.94 -.5L-.44 -.14L0 -.84L.44 -.14L.94 -.5L.74 .36ZM-.74 .52H.74V.8H-.74Z"
            }
            Icon::Target => {
                "M-.11 -.95H.11V-.69A.7 .7 0 0 1 .69 -.11H.95V.11H.69A.7 .7 0 0 1 .11 .69V.95H-.11V.69A.7 .7 0 0 1 -.69 .11H-.95V-.11H-.69A.7 .7 0 0 1 -.11 -.69ZM-.46 0A.46 .46 0 1 1 .46 0A.46 .46 0 1 1 -.46 0ZM-.2 0A.2 .2 0 1 1 .2 0A.2 .2 0 1 1 -.2 0Z"
            }
            Icon::Lock => {
                "M-.7 -.1H-.48V-.42A.48 .48 0 0 1 .48 -.42V-.1H.7V.78Q.7 .9 .58 .9H-.58Q-.7 .9 -.7 .78ZM-.24 -.1H.24V-.42A.24 .24 0 0 0 -.24 -.42Z"
            }
            Icon::Pause => {
                "M-.6 -.8H-.26Q-.18 -.8 -.18 -.72V.72Q-.18 .8 -.26 .8H-.6Q-.68 .8 -.68 .72V-.72Q-.68 -.8 -.6 -.8ZM.26 -.8H.6Q.68 -.8 .68 -.72V.72Q.68 .8 .6 .8H.26Q.18 .8 .18 .72V-.72Q.18 -.8 .26 -.8Z"
            }
            Icon::Play => "M-.6 -.74Q-.6 -.9 -.45 -.82L.78 -.1Q.9 0 .78 .1L-.45 .82Q-.6 .9 -.6 .74Z",
            Icon::Back => "M-.88 0L-.14 -.74V-.3H.8Q.9 -.3 .9 -.2V.2Q.9 .3 .8 .3H-.14V.74Z",
        }
    }
}

struct Text {
    fonts: FontContext,
    context: LayoutContext<()>,
    /// Laid out once at [`Text::SIZE`], drawn at any size: regular, then medium weight.
    cache: [HashMap<String, Layout<()>>; 2],
}

impl Default for Text {
    fn default() -> Self {
        // Only our own fonts, so that the game looks the same on every computer.
        let options = CollectionOptions { system_fonts: false, ..Default::default() };
        let mut collection = Collection::new(options);
        for (family, file) in [
            ("Sans", &include_bytes!("../../../assets/fonts/IBMPlexSans-Regular.ttf")[..]),
            ("Sans", &include_bytes!("../../../assets/fonts/IBMPlexSans-Medium.ttf")[..]),
            ("Mono", &include_bytes!("../../../assets/fonts/IBMPlexMono-Regular.ttf")[..]),
            ("Mono", &include_bytes!("../../../assets/fonts/IBMPlexMono-Medium.ttf")[..]),
        ] {
            let name = FontInfoOverride { family_name: Some(family), ..Default::default() };
            collection.register_fonts(Blob::new(Arc::new(file)), Some(name));
        }
        let fonts = FontContext { collection, source_cache: Default::default() };
        Self { fonts, context: LayoutContext::new(), cache: Default::default() }
    }
}

/// Figures are set in the mono font: "+504/s", "5.30K / 18.1K", "1.38%".
fn is_figure(text: &str) -> bool {
    text.contains(|c: char| c.is_ascii_digit())
        && text.chars().all(|c| "0123456789.+-/:% KMBsx()".contains(c))
}

impl Text {
    const SIZE: f64 = 32.0;

    fn layout(&mut self, text: &str, medium: bool) -> &Layout<()> {
        let cache = &mut self.cache[medium as usize];
        if cache.len() > 4000 {
            cache.clear();
        }
        if !cache.contains_key(text) {
            let mut builder = self.context.ranged_builder(&mut self.fonts, text, 1.0, false);
            builder.push_default(StyleProperty::FontSize(Self::SIZE as f32));
            let weight = if medium { FontWeight::MEDIUM } else { FontWeight::NORMAL };
            builder.push_default(StyleProperty::FontWeight(weight));
            builder.push_default(FontFamily::named(if is_figure(text) { "Mono" } else { "Sans" }));
            let mut layout = builder.build(text);
            layout.break_all_lines(None);
            cache.insert(text.to_owned(), layout);
        }
        &cache[text]
    }
}

/// What a click on part of the screen does. Later ones lie on top.
pub type Hits = Vec<(Rect, Action)>;

#[derive(Default)]
pub struct Painter {
    pub scene: Scene,
    pub hits: Hits,
    text: Text,
    icons: HashMap<Icon, BezPath>,
}

impl Painter {
    pub fn fill(&mut self, color: Color, shape: &impl Shape) {
        self.scene.fill(Fill::NonZero, Affine::IDENTITY, color, None, shape);
    }

    pub fn stroke(&mut self, width: f64, color: Color, shape: &impl Shape) {
        self.scene.stroke(&Stroke::new(width), Affine::IDENTITY, color, None, shape);
    }

    pub fn dashes(&mut self, width: f64, dash: f64, turn: f64, color: Color, shape: &impl Shape) {
        let stroke = Stroke::new(width).with_dashes(turn, [dash, dash]);
        self.scene.stroke(&stroke, Affine::IDENTITY, color, None, shape);
    }

    /// What follows is see-through, until [`Painter::end_fade`].
    pub fn fade(&mut self, alpha: f64, area: Rect) {
        let blend = vello::peniko::BlendMode::default();
        self.scene.push_layer(Fill::NonZero, blend, alpha as f32, Affine::IDENTITY, &area);
    }

    pub fn end_fade(&mut self) {
        self.scene.pop_layer();
    }

    /// A panel that swallows clicks.
    pub fn panel(&mut self, rect: Rect, radius: f64, s: f64) {
        self.hits.push((rect, Action::Nothing));
        self.scene.draw_blurred_rounded_rect(
            Affine::translate((0.0, 2.0 * s)),
            rect,
            BLACK.with_alpha(0.35),
            radius * s,
            6.0 * s,
        );
        self.fill(PANEL, &RoundedRect::from_rect(rect, radius * s));
        let line = RoundedRect::from_rect(rect.inset(-0.5 * s), (radius - 0.5) * s);
        self.stroke(s, INK.with_alpha(0.1), &line);
    }

    pub fn icon(&mut self, icon: Icon, at: impl Into<Point>, size: f64, color: Color) {
        self.rimmed(icon, at, size, color, None);
    }

    /// The same with a line around the shape: its width in pixels and color.
    pub fn rimmed(
        &mut self,
        icon: Icon,
        at: impl Into<Point>,
        size: f64,
        color: Color,
        rim: Option<(f64, Color)>,
    ) {
        let path = self
            .icons
            .entry(icon)
            .or_insert_with(|| BezPath::from_svg(icon.path()).expect("the icons are valid"));
        let transform = Affine::translate(at.into().to_vec2()) * Affine::scale(size);
        if let Some((width, color)) = rim {
            self.scene.stroke(&Stroke::new(2.0 * width / size), transform, color, None, path);
        }
        self.scene.fill(Fill::EvenOdd, transform, color, None, path);
    }

    pub fn width(&mut self, text: &str, size: f64) -> f64 {
        self.text.layout(text, true).width() as f64 * size / Text::SIZE
    }

    /// Draws one line, centered on `at.y`.
    pub fn text(&mut self, text: &str, size: f64, at: impl Into<Point>, align: f64, color: Color) {
        self.letters(text, false, size, at.into(), align, color, None);
    }

    /// The same in medium weight.
    pub fn strong(&mut self, text: &str, size: f64, at: impl Into<Point>, align: f64, color: Color) {
        self.outlined(text, size, at, align, color, None);
    }

    /// The same in medium weight, with a line around the letters: its width in pixels and color.
    pub fn outlined(
        &mut self,
        text: &str,
        size: f64,
        at: impl Into<Point>,
        align: f64,
        color: Color,
        outline: Option<(f64, Color)>,
    ) {
        self.letters(text, true, size, at.into(), align, color, outline);
    }

    #[expect(clippy::too_many_arguments, reason = "only the ones above call it")]
    fn letters(
        &mut self,
        text: &str,
        medium: bool,
        size: f64,
        at: Point,
        align: f64,
        color: Color,
        outline: Option<(f64, Color)>,
    ) {
        let layout = self.text.layout(text, medium);
        let zoom = size / Text::SIZE;
        let corner =
            (at.x - layout.width() as f64 * zoom * align, at.y - layout.height() as f64 * zoom / 2.0);
        let transform = Affine::translate(corner) * Affine::scale(zoom);
        for line in layout.lines() {
            for item in line.items() {
                let PositionedLayoutItem::GlyphRun(glyphs) = item else { continue };
                let run = glyphs.run();
                let letters = || glyphs.positioned_glyphs().map(|g| Glyph { id: g.id, x: g.x, y: g.y });
                let mut draw = |color, stroke: Option<Stroke>| {
                    let builder = self
                        .scene
                        .draw_glyphs(run.font())
                        .font_size(run.font_size())
                        .normalized_coords(bytemuck::cast_slice(run.normalized_coords()))
                        .transform(transform)
                        .brush(color);
                    match stroke {
                        Some(stroke) => builder.draw(&stroke, letters()),
                        None => builder.draw(Fill::NonZero, letters()),
                    }
                };
                if let Some((width, paint)) = outline {
                    draw(paint, Some(Stroke::new(2.0 * width / zoom)));
                }
                draw(color, None);
            }
        }
    }

    /// A small label with its middle at the point. Clicks go through it.
    pub fn tag(&mut self, text: &str, size: f64, at: impl Into<Point>, color: Color, s: f64) {
        let (at, wide) = (at.into(), self.width(text, size) + 12.0 * s);
        let area = Rect::from_center_size(at, (wide, size + 8.0 * s));
        self.fill(PANEL.with_alpha(0.92), &RoundedRect::from_rect(area, crate::hud::RADIUS * s));
        self.strong(text, size, at, CENTER, color);
    }

    /// A front line as on staff maps, with teeth pointing down.
    pub fn front(&mut self, color: Color, x: std::ops::Range<f64>, y: f64, s: f64) {
        self.fill(color, &Rect::new(x.start, y - s, x.end, y + s));
        // As many as fit, with the same room at both ends.
        let mut at = x.start + (x.end - x.start - 10.0 * s).max(0.0) % (24.0 * s) / 2.0;
        while at + 10.0 * s <= x.end {
            let mut tooth = BezPath::new();
            tooth.move_to((at, y));
            tooth.line_to((at + 10.0 * s, y));
            tooth.line_to((at + 5.0 * s, y + 7.0 * s));
            tooth.close_path();
            self.fill(color, &tooth);
            at += 24.0 * s;
        }
    }

    pub fn disc(&mut self, color: Color, at: impl Into<Point>, radius: f64) {
        self.fill(color, &Circle::new(at, radius));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ICONS: [Icon; 25] = [
        Icon::City,
        Icon::Factory,
        Icon::Port,
        Icon::Post,
        Icon::Silo,
        Icon::Sam,
        Icon::Warship,
        Icon::Atom,
        Icon::Hydrogen,
        Icon::Mirv,
        Icon::Swords,
        Icon::Boat,
        Icon::Info,
        Icon::Ally,
        Icon::Broken,
        Icon::Build,
        Icon::Trash,
        Icon::Cross,
        Icon::Coin,
        Icon::Crown,
        Icon::Target,
        Icon::Lock,
        Icon::Pause,
        Icon::Play,
        Icon::Back,
    ];

    #[test]
    fn icons_fill_their_square() {
        for icon in ICONS {
            let path = BezPath::from_svg(icon.path()).expect("a valid path");
            let b = path.bounding_box();
            assert!(b.max_x() <= 1.0 && b.min_x() >= -1.0, "{icon:?} is too wide: {b:?}");
            assert!(b.max_y() <= 1.0 && b.min_y() >= -1.0, "{icon:?} is too tall: {b:?}");
            assert!(b.width().max(b.height()) >= 1.4, "{icon:?} is too small: {b:?}");
            assert!(b.center().to_vec2().hypot() < 0.15, "{icon:?} is off center: {b:?}");
        }
    }

    #[test]
    fn numbers_are_cut_not_rounded() {
        let shown = [0, 999, 1_239, 12_399, 123_999, 1_239_999, 99_999_999, 1_500_000_000].map(short);
        assert_eq!(shown, ["0", "999", "1.23K", "12.3K", "123K", "1.23M", "99.9M", "1.50B"]);
        assert_eq!(troops(25_000), "2.50K");
    }

    #[test]
    fn our_fonts_are_used() {
        let mut painter = Painter::default();
        // In the mono font, every figure is as wide as any other.
        assert_eq!(painter.width("111", 14.0), painter.width("888", 14.0));
        assert_eq!(painter.width("1.1K", 14.0), painter.width("8888", 14.0));
        assert!(painter.width("Will", 14.0) < painter.width("Maps", 14.0));
        assert!(is_figure("5.30K / 18.1K") && !is_figure("40 Free land") && !is_figure("Kss"));
    }
}
