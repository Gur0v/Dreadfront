//! Drawing shapes, text and icons, and remembering what can be clicked.

use std::collections::HashMap;

use parley::{
    FontContext, FontWeight, GenericFamily, Layout, LayoutContext, PositionedLayoutItem, StyleProperty,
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
pub const NAVY: Color = rgb(0x0a1628);
pub const ACCENT: Color = rgb(0x0084d1);
pub const LIGHT: Color = rgb(0x3fa9f5);
pub const GOLD: Color = rgb(0xffd700);
pub const RED: Color = rgb(0xf87171);
pub const GREEN: Color = rgb(0x4ade80);
pub const ORANGE: Color = rgb(0xffa500);
pub const DIM: Color = Color::from_rgba8(0xff, 0xff, 0xff, 0xa6);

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

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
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
            Icon::City => "M-.85 .8V-.15H-.4V-.85H.2V-.4H.85V.8H.5V.45H.2V.8H-.15V.45H-.45V.8Z",
            Icon::Factory => "M-.9 .8V-.1L-.4 -.4V-.1L.1 -.4V-.1L.4 -.28V-.85H.75V.8Z",
            Icon::Port => {
                "M-.12 -.4H-.45V-.62H-.12V-.9H.12V-.62H.45V-.4H.12V.55Q.55 .45 .62 .05H.85Q.8 .8 0 .9Q-.8 .8 -.85 .05H-.62Q-.55 .45 -.12 .55Z"
            }
            Icon::Post => {
                "M-.75 -.75H-.4V-.5H-.18V-.75H.18V-.5H.4V-.75H.75V.1Q.65 .65 0 .9Q-.65 .65 -.75 .1Z"
            }
            Icon::Silo => {
                "M0 -.95Q.35 -.55 .3 .2L.65 .55V.85L.2 .6H-.2L-.65 .85V.55L-.3 .2Q-.35 -.55 0 -.95Z"
            }
            Icon::Sam => {
                "M-.8 .85V.55H-.25L-.75 -.35L-.45 -.52L.1 .55H.8V.85ZM-.1 -.55L.55 -.9L.75 -.2L.45 -.35L.3 -.05L.05 -.2L.2 -.48Z"
            }
            Icon::Warship => "M-.95 .2H-.5V-.2H-.2V-.65H.1V-.2H.45V.2H.95L.65 .7H-.7ZM.5 -.15H.95V.02H.5Z",
            Icon::Atom => {
                "M0 .9Q-.5 .35 -.42 -.1Q-.35 -.4 -.15 -.5L-.4 -.9H.4L.15 -.5Q.35 -.4 .42 -.1Q.5 .35 0 .9Z"
            }
            Icon::Hydrogen => {
                "M0 .95Q-.7 .5 -.65 -.05Q-.55 -.4 -.25 -.5L-.6 -.95H.6L.25 -.5Q.55 -.4 .65 -.05Q.7 .5 0 .95ZM-.3 -.2V.4H-.12V.17H.12V.4H.3V-.2H.12V.02H-.12V-.2Z"
            }
            Icon::Mirv => {
                "M0 -.95L.25 -.45V-.1H-.25V-.45ZM-.62 -.1L-.42 .3V.8H-.82V.3ZM0 .02L.2 .42V.92H-.2V.42ZM.62 -.1L.82 .3V.8H.42V.3Z"
            }
            Icon::Swords => {
                "M-.9 -.9L-.6 -.88L.32 .1L.52 -.1L.64 .02L.44 .3L.86 .72L.72 .86L.3 .44L.02 .64L-.1 .52L.1 .32L-.88 -.6ZM.9 -.9L.88 -.6L.28 .02L.0 -.27L.6 -.88ZM-.32 .1L-.02 .39L-.1 .52L-.02 .64L-.3 .44L-.72 .86L-.86 .72L-.44 .3L-.64 .02L-.52 -.1Z"
            }
            Icon::Boat => "M-.95 .3H.95L.6 .8H-.6ZM-.08 .18H-.7L-.08 -.75ZM.08 .18V-.9L.75 .18Z",
            Icon::Info => "M-.15 -.85H.15V-.55H-.15ZM-.35 -.35H.15V.55H.4V.8H-.4V.55H-.15V-.1H-.35Z",
            Icon::Ally => {
                "M-.95 -.45L-.5 -.6L-.1 -.45L.15 -.6L.55 -.55L.95 -.4V.3L.7 .35L.1 .85L-.1 .8L-.65 .3L-.95 .25ZM-.1 -.2L.15 -.05L.35 -.1L.62 .15L.72 -.25L.3 -.38Z"
            }
            Icon::Broken => {
                "M-.8 -.5L-.2 -.75L0 -.4L-.25 -.05L.05 .2L-.1 .75L-.75 .15ZM.15 -.7L.8 -.5L.75 .15L.1 .75L.3 .15L0 -.1L.25 -.4Z"
            }
            Icon::Build => {
                "M-.75 -.55L-.35 -.85L.25 -.7L.1 -.5L.15 -.35L.8 .6L.6 .82L-.18 .0L-.32 -.02L-.45 .12L-.85 -.3Z"
            }
            Icon::Trash => "M-.75 -.6H-.3V-.85H.3V-.6H.75V-.4H-.75ZM-.6 -.25H.6L.5 .9H-.5Z",
            Icon::Cross => {
                "M-.75 -.55L-.55 -.75L0 -.2L.55 -.75L.75 -.55L.2 0L.75 .55L.55 .75L0 .2L-.55 .75L-.75 .55L-.2 0Z"
            }
            Icon::Coin => "M0 -.85A.85 .85 0 1 1 0 .85A.85 .85 0 1 1 0 -.85ZM-.12 -.5V.5H.12V-.5Z",
            Icon::Crown => "M-.9 .65V-.5L-.42 -.05L0 -.8L.42 -.05L.9 -.5V.65Z",
            Icon::Target => {
                "M-.1 -.95H.1V-.62Q.55 -.55 .62 -.1H.95V.1H.62Q.55 .55 .1 .62V.95H-.1V.62Q-.55 .55 -.62 .1H-.95V-.1H-.62Q-.55 -.55 -.1 -.62ZM0 -.4A.4 .4 0 1 0 0 .4A.4 .4 0 1 0 0 -.4Z"
            }
            Icon::Lock => {
                "M-.65 -.1H-.45V-.35Q-.4 -.85 0 -.85Q.4 -.85 .45 -.35V-.1H.65V.85H-.65ZM-.22 -.1H.22V-.35Q.2 -.6 0 -.6Q-.2 -.6 -.22 -.35Z"
            }
            Icon::Pause => "M-.6 -.75H-.15V.75H-.6ZM.15 -.75H.6V.75H.15Z",
            Icon::Play => "M-.55 -.8L.8 0L-.55 .8Z",
            Icon::Back => "M-.85 0L-.1 -.7V-.28H.8V.28H-.1V.7Z",
        }
    }
}

#[derive(Default)]
struct Text {
    fonts: FontContext,
    context: LayoutContext<()>,
    /// Laid out once at [`Text::SIZE`], drawn at any size.
    cache: HashMap<String, Layout<()>>,
}

impl Text {
    const SIZE: f64 = 32.0;

    fn layout(&mut self, text: &str) -> &Layout<()> {
        if self.cache.len() > 4000 {
            self.cache.clear();
        }
        if !self.cache.contains_key(text) {
            let mut builder = self.context.ranged_builder(&mut self.fonts, text, 1.0, false);
            builder.push_default(StyleProperty::FontSize(Self::SIZE as f32));
            builder.push_default(StyleProperty::FontWeight(FontWeight::BOLD));
            builder.push_default(GenericFamily::SansSerif);
            let mut layout = builder.build(text);
            layout.break_all_lines(None);
            self.cache.insert(text.to_owned(), layout);
        }
        &self.cache[text]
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

    /// A panel that swallows clicks.
    pub fn panel(&mut self, rect: Rect, s: f64) {
        self.hits.push((rect, Action::Nothing));
        let shape = RoundedRect::from_rect(rect, 8.0 * s);
        self.scene.draw_blurred_rounded_rect(Affine::IDENTITY, rect, BLACK.with_alpha(0.4), 8.0 * s, 6.0 * s);
        self.fill(NAVY.with_alpha(0.96), &shape);
        self.stroke(s, WHITE.with_alpha(0.1), &RoundedRect::from_rect(rect.inset(-0.5 * s), 8.0 * s));
    }

    pub fn icon(&mut self, icon: Icon, at: impl Into<Point>, size: f64, color: Color) {
        let path = self
            .icons
            .entry(icon)
            .or_insert_with(|| BezPath::from_svg(icon.path()).expect("the icons are valid"));
        let transform = Affine::translate(at.into().to_vec2()) * Affine::scale(size);
        self.scene.fill(Fill::EvenOdd, transform, color, None, path);
    }

    pub fn width(&mut self, text: &str, size: f64) -> f64 {
        self.text.layout(text).width() as f64 * size / Text::SIZE
    }

    /// Draws one line, centered on `at.y`.
    pub fn text(&mut self, text: &str, size: f64, at: impl Into<Point>, align: f64, color: Color) {
        self.outlined(text, size, at, align, color, None);
    }

    /// The same with a line around the letters: its width in pixels and color.
    pub fn outlined(
        &mut self,
        text: &str,
        size: f64,
        at: impl Into<Point>,
        align: f64,
        color: Color,
        outline: Option<(f64, Color)>,
    ) {
        let at = at.into();
        let layout = self.text.layout(text);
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

    pub fn disc(&mut self, color: Color, at: impl Into<Point>, radius: f64) {
        self.fill(color, &Circle::new(at, radius));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_cut_not_rounded() {
        let shown = [0, 999, 1_239, 12_399, 123_999, 1_239_999, 99_999_999, 1_500_000_000].map(short);
        assert_eq!(shown, ["0", "999", "1.23K", "12.3K", "123K", "1.23M", "99.9M", "1.50B"]);
        assert_eq!(troops(25_000), "2.50K");
    }
}
