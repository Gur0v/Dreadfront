//! Drawing shapes, text and icons, and remembering what can be clicked.

use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use parley::fontique::{Blob, Collection, CollectionOptions, FontInfoOverride};
use parley::{
    FontContext, FontFamily, FontWeight, Layout, LayoutContext, PositionedLayoutItem, StyleProperty,
};
use vello::kurbo::{Affine, BezPath, Circle, Point, Rect, RoundedRect, Shape as Outline, Stroke};
use vello::peniko::{Color, Fill};
use vello::{Glyph, Scene};

use crate::content::Shape;
use crate::game::Action;
use crate::ui::look::Looks;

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
    Missile,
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
    /// From a mod.
    Added(u32),
}

impl Icon {
    /// The one the rules call by this name. If no mod has it, a hammer is drawn.
    pub fn named(name: &str) -> Self {
        match name {
            "city" => Self::City,
            "factory" => Self::Factory,
            "port" => Self::Port,
            "post" => Self::Post,
            "silo" => Self::Silo,
            "sam" => Self::Sam,
            "warship" => Self::Warship,
            "atom" => Self::Atom,
            "hydrogen" => Self::Hydrogen,
            "mirv" => Self::Mirv,
            "missile" => Self::Missile,
            "swords" => Self::Swords,
            "boat" => Self::Boat,
            "info" => Self::Info,
            "ally" => Self::Ally,
            "broken" => Self::Broken,
            "trash" => Self::Trash,
            "cross" => Self::Cross,
            "coin" => Self::Coin,
            "crown" => Self::Crown,
            "target" => Self::Target,
            "lock" => Self::Lock,
            "pause" => Self::Pause,
            "play" => Self::Play,
            "back" => Self::Back,
            "build" => Self::Build,
            _ => Self::added(name),
        }
    }

    /// Drawn within one unit of the origin, as stencils: straight edges, cut by gaps of 0.13. The
    /// pieces must not overlap, since what lies in two of them stays empty.
    fn path(self) -> &'static str {
        match self {
            Self::City => {
                "M-.913 -.043L-.448 -.043L-.448 .913L-.913 .913ZM.5 -.304L.696 -.304L.913 -.087L.913 .913L.5 .913ZM-.317 -.813L-.217 -.913L.37 -.913L.37 .913L-.317 .913ZM-.157 -.591L.209 -.591L.209 -.452L-.157 -.452ZM-.157 -.226L.209 -.226L.209 -.087L-.157 -.087ZM-.157 .139L.209 .139L.209 .278L-.157 .278ZM-.157 .504L.209 .504L.209 .643L-.157 .643Z"
            }
            Self::Factory => {
                "M-.913 .23L-.913 -.043L-.348 -.435L-.348 -.043L.213 -.435L.213 .23ZM.343 .23L.343 -.913L.739 -.913L.739 -.043L.913 .087L.913 .23ZM-.913 .361L-.465 .361L-.465 .913L-.913 .913ZM-.335 .361L.335 .361L.335 .913L-.335 .913ZM.465 .361L.913 .361L.913 .913L.465 .913Z"
            }
            Self::Port => {
                "M0 -.991L.374 -.617L.148 -.391L.148 -.183L.522 -.183L.522 .113L.148 .113L.148 .913L-.148 .913L-.148 .113L-.522 .113L-.522 -.183L-.148 -.183L-.148 -.391L-.374 -.617ZM0 -.757L.139 -.617L0 -.478L-.139 -.617ZM-.948 .104L-.652 .104L-.652 .322L-.278 .643L-.278 .913L-.443 .913L-.948 .461ZM.948 .104L.652 .104L.652 .322L.278 .643L.278 .913L.443 .913L.948 .461Z"
            }
            Self::Post => {
                "M-.826 -.913L-.435 -.913L-.435 -.626L-.191 -.626L-.191 -.913L.191 -.913L.191 -.626L.435 -.626L.435 -.913L.826 -.913L.826 -.261L-.826 -.261ZM-.704 -.13L.704 -.13L.609 -.026L.609 .913L.174 .913L.174 .261L-.174 .261L-.174 .913L-.609 .913L-.609 -.026Z"
            }
            Self::Silo => {
                "M0 -.974L.296 -.557L.296 .043L.522 .261L.522 .487L-.522 .487L-.522 .261L-.296 .043L-.296 -.557ZM-.913 .626L-.313 .626L-.313 .922L-.913 .922ZM.313 .626L.913 .626L.913 .922L.313 .922ZM-.183 .626L.183 .626L0 .991Z"
            }
            Self::Sam => {
                "M-.331 -.408L-.018 -.781L.28 -.94L.175 -.619L-.138 -.246ZM-.044 -.168L.269 -.541L.566 -.7L.462 -.379L.149 -.006ZM.242 .072L.555 -.301L.853 -.459L.748 -.139L.435 .234ZM-.415 -.308L.351 .334L.145 .581L-.622 -.062ZM-.261 .643L.783 .643L.913 .93L-.435 .93Z"
            }
            Self::Warship => {
                "M-.522 .087L-.522 -.191L-.261 -.191L-.261 -.522L-.113 -.522L-.113 -.913L.113 -.913L.113 -.522L.261 -.522L.261 -.191L.522 -.191L.522 .087ZM-.248 .217L.248 .217L.248 .826L-.248 .826ZM-.913 -.157L-.652 -.157L-.652 .087L-.913 .087ZM.913 -.157L.652 -.157L.652 .087L.913 .087ZM-.957 .217L-.378 .217L-.378 .826L-.609 .826ZM.957 .217L.378 .217L.378 .826L.609 .826Z"
            }
            Self::Atom => {
                "M-.522 -.939L-.157 -.939L-.157 -.678L.157 -.678L.157 -.939L.522 -.939L.522 -.661L.261 -.4L-.261 -.4L-.522 -.661ZM-.27 -.27L.27 -.27L.487 0L.487 .435L.191 .939L-.191 .939L-.487 .435L-.487 0Z"
            }
            Self::Hydrogen => {
                "M-.661 -.974L-.226 -.974L-.226 -.765L.226 -.765L.226 -.974L.661 -.974L.661 -.73L.435 -.522L-.435 -.522L-.661 -.73ZM-.47 -.391L.47 -.391L.87 -.035L.87 .47L.383 .957L-.383 .957L-.87 .47L-.87 -.035ZM-.435 -.174L-.174 -.174L-.174 .139L.174 .139L.174 -.174L.435 -.174L.435 .696L.174 .696L.174 .383L-.174 .383L-.174 .696L-.435 .696Z"
            }
            Self::Mirv => {
                "M-.452 -.957L.452 -.957L.452 -.696L-.452 -.696ZM-.487 -.565L.487 -.565L.696 -.261L-.696 -.261ZM0 -.087L.2 .139L.078 .922L-.078 .922L-.2 .139ZM-.336 -.168L-.26 .125L-.724 .767L-.863 .696L-.616 -.057ZM.336 -.168L.616 -.057L.863 .696L.724 .767L.26 .125Z"
            }
            Self::Missile => {
                "M-.6 -.96L.6 -.96L.6 -.75L.3 -.53L-.3 -.53L-.6 -.75ZM-.25 -.4L.25 -.4L.25 .45L0 .98L-.25 .45Z"
            }
            Self::Swords => {
                "M.601 -.798L.847 -.847L.798 -.601L-.346 .542L-.137 .752L-.309 .924L-.518 .715L-.776 .973L-.973 .776L-.715 .518L-.924 .309L-.752 .137L-.542 .346ZM-.798 -.601L-.847 -.847L-.601 -.798L-.097 -.294L-.294 -.097ZM.1 .297L.297 .1L.542 .346L.752 .137L.924 .309L.715 .518L.973 .776L.776 .973L.518 .715L.309 .924L.137 .752L.346 .542Z"
            }
            Self::Boat => {
                "M.07 -.957L.783 .174L.07 .174ZM-.07 -.643L-.07 .174L-.73 .174ZM-.283 .313L.283 .313L.283 .913L-.283 .913ZM-.913 .313L-.413 .313L-.413 .913L-.574 .913ZM.913 .313L.413 .313L.413 .913L.574 .913Z"
            }
            Self::Info => {
                "M-.209 -.93L.209 -.93L.209 -.522L-.209 -.522ZM-.435 -.348L.209 -.348L.209 .609L.452 .609L.452 .93L-.452 .93L-.452 .609L-.209 .609L-.209 -.026L-.435 -.026Z"
            }
            Self::Ally => {
                "M-.516 -.344L-.885 .025L-.885 .566L-.566 .885L-.025 .885L.344 .516L.135 .307L-.148 .59L-.443 .59L-.59 .443L-.59 .148L-.307 -.135ZM-.344 -.516L.025 -.885L.566 -.885L.885 -.566L.885 -.025L.516 .344L.307 .135L.59 -.148L.59 -.443L.443 -.59L.148 -.59L-.135 -.307ZM-.443 .221L.221 -.443L.443 -.221L-.221 .443Z"
            }
            Self::Broken => {
                "M-.8 -.748L-.139 -.939L.035 -.435L-.226 -.035L.017 .243L-.157 .887L-.574 .557L-.8 .087ZM.035 -.939L.8 -.748L.8 .087L.574 .557L.026 .939L.2 .209L-.035 -.052L.217 -.435Z"
            }
            Self::Build | Self::Added(_) => {
                "M.088 -.998L.801 -.285L.801 .133L.666 .268L-.256 -.654ZM-.016 -.217L.217 .016L-.656 .889L-.889 .656Z"
            }
            Self::Trash => {
                "M-.304 -.93L.304 -.93L.304 -.757L.826 -.757L.826 -.47L-.826 -.47L-.826 -.757L-.304 -.757ZM-.183 -.33L.183 -.33L.183 .93L-.183 .93ZM-.73 -.33L-.322 -.33L-.322 .93L-.617 .93ZM.73 -.33L.322 -.33L.322 .93L.617 .93Z"
            }
            Self::Cross => {
                "M0 -.226L.557 -.783L.783 -.557L.226 0L.783 .557L.557 .783L0 .226L-.557 .783L-.783 .557L-.226 0L-.783 -.557L-.557 -.783Z"
            }
            Self::Coin => {
                "M-.087 -.957L-.391 -.957L-.957 -.391L-.957 .391L-.391 .957L-.087 .957L-.087 .522L-.417 0L-.087 -.522ZM.087 -.957L.391 -.957L.957 -.391L.957 .391L.391 .957L.087 .957L.087 .522L.417 0L.087 -.522Z"
            }
            Self::Crown => {
                "M-.939 -.652L-.435 -.226L0 -.87L.435 -.226L.939 -.652L.748 .313L-.748 .313ZM-.748 .47L.748 .47L.748 .817L-.748 .817Z"
            }
            Self::Target => {
                "M-.122 -.913L-.383 -.913L-.913 -.383L-.913 -.122L-.609 -.122L-.609 -.252L-.252 -.609L-.122 -.609ZM.913 -.122L.913 -.383L.383 -.913L.122 -.913L.122 -.609L.252 -.609L.609 -.252L.609 -.122ZM.122 .913L.383 .913L.913 .383L.913 .122L.609 .122L.609 .252L.252 .609L.122 .609ZM-.913 .122L-.913 .383L-.383 .913L-.122 .913L-.122 .609L-.252 .609L-.609 .252L-.609 .122ZM0 -.313L.313 0L0 .313L-.313 0Z"
            }
            Self::Lock => {
                "M-.748 -.122L-.522 -.122L-.522 -.626L-.226 -.922L.226 -.922L.522 -.626L.522 -.122L.748 -.122L.748 .922L-.748 .922ZM-.226 -.122L.226 -.122L.226 -.504L.104 -.626L-.104 -.626L-.226 -.504ZM-.113 .174L.113 .174L.113 .626L-.113 .626Z"
            }
            Self::Pause => {
                "M-.696 -.826L-.174 -.826L-.174 .826L-.696 .826ZM.174 -.826L.696 -.826L.696 .826L.174 .826Z"
            }
            Self::Play => "M-.652 -.887L.826 0L-.652 .887Z",
            Self::Back => "M-.957 0L-.209 -.748L-.209 .748ZM-.07 -.261L.939 -.261L.939 .261L-.07 .261Z",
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
            ("Sans", &include_bytes!("../../../../assets/fonts/IBMPlexSans-Regular.ttf")[..]),
            ("Sans", &include_bytes!("../../../../assets/fonts/IBMPlexSans-Medium.ttf")[..]),
            ("Mono", &include_bytes!("../../../../assets/fonts/IBMPlexMono-Regular.ttf")[..]),
            ("Mono", &include_bytes!("../../../../assets/fonts/IBMPlexMono-Medium.ttf")[..]),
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
    /// The game's own icons, and those of mods, which come first.
    icons: HashMap<Icon, Shape>,
    pub looks: Rc<Looks>,
}

impl Painter {
    pub fn fill(&mut self, color: Color, shape: &impl Outline) {
        self.scene.fill(Fill::NonZero, Affine::IDENTITY, color, None, shape);
    }

    pub fn stroke(&mut self, width: f64, color: Color, shape: &impl Outline) {
        self.scene.stroke(&Stroke::new(width), Affine::IDENTITY, color, None, shape);
    }

    pub fn dashes(&mut self, width: f64, dash: f64, turn: f64, color: Color, shape: &impl Outline) {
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
        self.turned(icon, at, size, 0.0, color, rim);
    }

    /// The same turned clockwise, in radians.
    pub fn turned(
        &mut self,
        icon: Icon,
        at: impl Into<Point>,
        size: f64,
        turn: f64,
        color: Color,
        rim: Option<(f64, Color)>,
    ) {
        let shape = self.looks.icons.get(&icon).unwrap_or_else(|| {
            let own =
                |i: Icon| vec![(BezPath::from_svg(i.path()).expect("the icons are valid"), Fill::EvenOdd)];
            self.icons.entry(icon).or_insert_with(|| own(icon))
        });
        let transform = Affine::translate(at.into().to_vec2()) * Affine::rotate(turn) * Affine::scale(size);
        if let Some((width, color)) = rim {
            for (path, _) in shape {
                self.scene.stroke(&Stroke::new(2.0 * width / size), transform, color, None, path);
            }
        }
        for (path, rule) in shape {
            self.scene.fill(*rule, transform, color, None, path);
        }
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
        self.fill(PANEL, &RoundedRect::from_rect(area, crate::ui::hud::RADIUS * s));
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

    const ICONS: [Icon; 26] = [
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
        Icon::Missile,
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
