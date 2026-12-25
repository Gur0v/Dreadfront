//! What a mod's folder holds besides its rules: looks, icons, sounds, a map and code. Each file is
//! checked here once, so that nothing in a match has to be.

use std::collections::BTreeMap;
use std::io::Cursor;
use std::rc::Rc;
use std::sync::Arc;

use rodio::Source;
use rodio::buffer::SamplesBuffer;
use serde::{Deserialize, Deserializer, de::Error};
use sim::MOST_TILES;
use spirv_std::glam::{Vec3, vec3};
use vello::kurbo::{Affine, BezPath, Cap, Join, Stroke, StrokeOpts};
use vello::peniko::Fill;

use crate::code::Code;

const MOST_ICON_BYTES: usize = 64 * 1024;
/// Lines and curves of an icon. It can be on the map hundreds of times.
const MOST_ICON_PARTS: usize = 5000;
/// Groups inside each other. Many more don't fit on the stack.
const MOST_ICON_DEPTH: u32 = 50;
/// A minute of stereo.
const MOST_SAMPLES: usize = 2 * 48_000 * 60;
/// Of all the sounds of a mod.
const MOST_SAMPLES_IN_ALL: usize = 3 * MOST_SAMPLES;

/// The files of a mod, by their paths in its folder.
pub type Files = BTreeMap<String, Vec<u8>>;

/// A drawing within one unit of the origin. Its parts are filled one after the other.
pub type Shape = Vec<(BezPath, Fill)>;

pub struct Content {
    pub rules: String,
    pub looks: LooksFile,
    pub icons: Vec<(String, Shape)>,
    pub sounds: Vec<(String, SamplesBuffer)>,
    /// The map's width and its tiles.
    pub map: Option<(u32, Rc<[u32]>)>,
    pub code: Option<Code>,
}

/// `looks.toml`
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields, expecting = "a table")]
pub struct LooksFile {
    pub names: Names,
    pub colors: Colors,
    /// Which sound plays when.
    pub sounds: BTreeMap<Cue, String>,
}

/// Handed out in this order. Empty ones leave the game's own.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields, expecting = "a table")]
pub struct Names {
    pub nations: Vec<String>,
    pub tribes: Vec<String>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields, expecting = "a table")]
pub struct Colors {
    pub humans: Vec<Rgb>,
    pub nations: Vec<Rgb>,
    pub tribes: Vec<Rgb>,
    pub water: Option<Rgb>,
    pub shore: Option<Rgb>,
    pub plains: Option<Rgb>,
    pub highland: Option<Rgb>,
    pub mountain: Option<Rgb>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rgb(pub Vec3);

impl<'de> Deserialize<'de> for Rgb {
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        let text = String::deserialize(from)?;
        let hex = text.strip_prefix('#').filter(|h| h.len() == 6 && h.bytes().all(|b| b.is_ascii_hexdigit()));
        let n = hex.and_then(|h| u32::from_str_radix(h, 16).ok());
        let n = n.ok_or_else(|| D::Error::custom(format!("{text:?} isn't a color such as \"#6db3f2\"")))?;
        let part = |shift: u32| ((n >> shift) & 0xff) as f32 / 255.0;
        Ok(Self(vec3(part(16), part(8), part(0))))
    }
}

/// What a sound can be for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Cue {
    Start,
    Attack,
    Conquest,
    Launch,
    Blast,
    Intercept,
    ShipSunk,
    BuildingLost,
    Alliance,
    Betrayal,
    Gift,
    Win,
    Lose,
}

impl Content {
    pub fn read(files: &Files) -> Result<Self, String> {
        // The libraries that read pictures and sounds aren't written for strangers' files.
        std::panic::catch_unwind(|| Self::parse(files)).unwrap_or(Err("Its files are broken".into()))
    }

    fn parse(files: &Files) -> Result<Self, String> {
        let text = |name: &str| match files.get(name) {
            Some(bytes) => std::str::from_utf8(bytes).map_err(|_| format!("{name} isn't UTF-8 text")),
            None => Ok(""),
        };
        let looks: LooksFile = toml::from_str(text("looks.toml")?).map_err(|e| format!("looks.toml: {e}"))?;
        for (names, what) in [(&looks.names.nations, "nations"), (&looks.names.tribes, "tribes")] {
            let fits =
                |n: &String| (1..=24).contains(&n.trim().chars().count()) && !n.contains(char::is_control);
            if names.len() > 2000 || !names.iter().all(fits) {
                return Err(format!(
                    "looks.toml: names.{what} need 1 to 24 letters each, and there can be 2000"
                ));
            }
        }
        let mut content = Self {
            rules: text("rules.toml")?.to_owned(),
            looks,
            icons: Vec::new(),
            sounds: Vec::new(),
            map: None,
            code: None,
        };
        let mut samples = 0;
        for (path, bytes) in files {
            let wrong = |why: String| format!("{path}: {why}");
            if let Some(name) = path.strip_prefix("icons/").and_then(|p| p.strip_suffix(".svg")) {
                content.icons.push((name.to_owned(), icon(bytes).map_err(wrong)?));
            } else if let Some(name) = path.strip_prefix("sounds/").and_then(|p| p.strip_suffix(".wav")) {
                let sound = sound(bytes).map_err(wrong)?;
                samples += sound.clone().count();
                if samples > MOST_SAMPLES_IN_ALL {
                    return Err("Its sounds are longer than three minutes of stereo together".into());
                }
                content.sounds.push((name.to_owned(), sound));
            } else if path == "map.png" {
                content.map = Some(map(bytes).map_err(wrong)?);
            } else if matches!(&**path, "code.wasm" | "code.wat") {
                content.code = Some(Code::read(bytes).map_err(wrong)?);
            }
        }
        // Actions and code may play others' sounds, too, but here it's most likely a typo.
        for name in content.looks.sounds.values() {
            if !content.sounds.iter().any(|s| s.0 == *name) {
                return Err(format!("looks.toml: there is no sound '{name}' in the folder sounds"));
            }
        }
        Ok(content)
    }

    /// Everything it brings that another mod could bring, too.
    pub fn keys(&self) -> Vec<String> {
        let mut keys: Vec<String> = Vec::new();
        keys.extend(self.icons.iter().map(|i| format!("the icon {}", i.0)));
        keys.extend(self.sounds.iter().map(|s| format!("the sound {}", s.0)));
        keys.extend(self.map.iter().map(|_| "the map".into()));
        keys.extend(self.looks.sounds.keys().map(|cue| format!("the sound for {cue:?}").to_lowercase()));
        let (names, colors) = (&self.looks.names, &self.looks.colors);
        let lists = [
            (names.nations.is_empty(), "the names of nations"),
            (names.tribes.is_empty(), "the names of tribes"),
            (colors.humans.is_empty(), "the colors of humans"),
            (colors.nations.is_empty(), "the colors of nations"),
            (colors.tribes.is_empty(), "the colors of tribes"),
            (colors.water.is_none(), "the color of water"),
            (colors.shore.is_none(), "the color of shores"),
            (colors.plains.is_none(), "the color of plains"),
            (colors.highland.is_none(), "the color of highland"),
            (colors.mountain.is_none(), "the color of mountains"),
        ];
        keys.extend(lists.iter().filter(|l| !l.0).map(|l| l.1.to_owned()));
        keys
    }
}

/// An SVG in one color: its fills, and its strokes as outlines.
fn icon(bytes: &[u8]) -> Result<Shape, String> {
    if bytes.len() > MOST_ICON_BYTES {
        return Err(format!("icons can have {} KB", MOST_ICON_BYTES / 1024));
    }
    let text = std::str::from_utf8(bytes).map_err(|_| "it isn't an SVG")?;
    // A few of these inside each other make a billion shapes.
    // The game draws none of the last three.
    let tags = ["use", "marker", "pattern", "mask", "clipPath", "filter"];
    let has = |tag: &str| text.contains(&format!("<{tag}")) || text.contains(&format!(":{tag}"));
    if let Some(tag) = tags.into_iter().find(|tag| has(tag)) {
        return Err(format!("icons can't have <{tag}>"));
    }
    if text.contains("<!ENTITY") {
        return Err("icons can't have entities".into());
    }
    let options = usvg::Options { max_depth: MOST_ICON_DEPTH, ..Default::default() };
    let mut resolvers = usvg::Resolvers::default();
    resolvers.image_href.resolve_string = Box::new(|_, _, _| None);
    resolvers.image_href.resolve_data = Box::new(|_, _, _, _| None);
    let tree = usvg::Tree::from_str(text, &options, &resolvers).map_err(|e| e.to_string())?;
    let (w, h) = (tree.size().width() as f64, tree.size().height() as f64);
    let fit = Affine::scale(2.0 / w.max(h)) * Affine::translate((-w / 2.0, -h / 2.0));
    let mut shape = Vec::new();
    let mut open: Vec<&usvg::Node> = tree.root().children().iter().rev().collect();
    while let Some(node) = open.pop() {
        match node {
            usvg::Node::Group(group) => open.extend(group.children().iter().rev()),
            usvg::Node::Path(path) if path.is_visible() => {
                let t = path.abs_transform();
                let t = Affine::new([t.sx, t.ky, t.kx, t.sy, t.tx, t.ty].map(f64::from));
                let drawn = outline(path.data());
                if let Some(fill) = path.fill() {
                    let rule = match fill.rule() {
                        usvg::FillRule::NonZero => Fill::NonZero,
                        usvg::FillRule::EvenOdd => Fill::EvenOdd,
                    };
                    shape.push((fit * t * drawn.clone(), rule));
                }
                if let Some(stroke) = path.stroke() {
                    let cap = match stroke.linecap() {
                        usvg::LineCap::Butt => Cap::Butt,
                        usvg::LineCap::Round => Cap::Round,
                        usvg::LineCap::Square => Cap::Square,
                    };
                    let join = match stroke.linejoin() {
                        usvg::LineJoin::Round => Join::Round,
                        usvg::LineJoin::Bevel => Join::Bevel,
                        _ => Join::Miter,
                    };
                    let style = Stroke::new(stroke.width().get() as f64).with_caps(cap).with_join(join);
                    let line = vello::kurbo::stroke(
                        drawn.elements().iter().copied(),
                        &style,
                        &StrokeOpts::default(),
                        0.05,
                    );
                    shape.push((fit * t * line, Fill::NonZero));
                }
            }
            _ => {}
        }
    }
    if shape.is_empty() {
        Err("it has no shapes".into())
    } else if shape.iter().map(|s| s.0.elements().len()).sum::<usize>() > MOST_ICON_PARTS {
        Err(format!("it has more than {MOST_ICON_PARTS} lines and curves, counting both sides of strokes"))
    } else if shape.iter().any(|s| !s.0.is_finite()) {
        Err("its numbers are too large".into())
    } else {
        Ok(shape)
    }
}

fn outline(data: &usvg::tiny_skia_path::Path) -> BezPath {
    use usvg::tiny_skia_path::PathSegment as Part;
    let at = |p: usvg::tiny_skia_path::Point| (p.x as f64, p.y as f64);
    let mut path = BezPath::new();
    for part in data.segments() {
        match part {
            Part::MoveTo(p) => path.move_to(at(p)),
            Part::LineTo(p) => path.line_to(at(p)),
            Part::QuadTo(a, p) => path.quad_to(at(a), at(p)),
            Part::CubicTo(a, b, p) => path.curve_to(at(a), at(b), at(p)),
            Part::Close => path.close_path(),
        }
    }
    path
}

/// A WAV file, ready to play.
// shortcut: no Ogg or MP3, as their decoder trusts the sizes a file claims and can take all memory;
// add them once there's a decoder that doesn't
fn sound(bytes: &[u8]) -> Result<SamplesBuffer, String> {
    let bytes: Arc<[u8]> = bytes.into();
    let sound = rodio::Decoder::new(Cursor::new(bytes)).map_err(|_| "it isn't a WAV sound")?;
    let (channels, rate) = (sound.channels(), sound.sample_rate());
    if channels.get() > 2 || !(4000..=192_000).contains(&rate.get()) {
        return Err("sounds need one or two channels and 4,000 to 192,000 samples a second".into());
    }
    // Files can have numbers far too loud for any ear, or none at all.
    let safe = |s: f32| if s.is_nan() { 0.0 } else { s.clamp(-1.0, 1.0) };
    let samples: Vec<_> = sound.take(MOST_SAMPLES + 1).map(safe).collect();
    if samples.len() > MOST_SAMPLES {
        return Err("sounds can take a minute".into());
    }
    Ok(SamplesBuffer::new(channels, rate, samples))
}

/// The width and tiles of a map from its picture.
fn map(bytes: &[u8]) -> Result<(u32, Rc<[u32]>), String> {
    let unreadable = |e: png::DecodingError| format!("it can't be read: {e}");
    let mut picture = png::Decoder::new(Cursor::new(bytes));
    picture.set_transformations(png::Transformations::normalize_to_color8() | png::Transformations::ALPHA);
    let mut picture = picture.read_info().map_err(unreadable)?;
    let (width, height) = (picture.info().width, picture.info().height);
    let most = 4096;
    if !(128..=most).contains(&width) || !(128..=most).contains(&height) || width * height > MOST_TILES {
        return Err(format!(
            "it's {width} by {height}, but maps have from 128 to {most} pixels a side and {MOST_TILES} in all"
        ));
    }
    let mut data = vec![0; picture.output_buffer_size().ok_or("it's too large")?];
    let info = picture.next_frame(&mut data).map_err(unreadable)?;
    let pixels: Vec<[u8; 4]> = match info.color_type {
        png::ColorType::Rgba => data.as_chunks().0.to_vec(),
        png::ColorType::GrayscaleAlpha => {
            data.as_chunks().0.iter().map(|&[light, alpha]| [light, light, light, alpha]).collect()
        }
        other => return Err(format!("it has colors of the kind {other:?}")),
    };
    let tiles = sim::paint_map(width, &pixels);
    let land = tiles.iter().filter(|&&t| tile::is_land(t)).count();
    if land < 1000 {
        return Err(
            "it has hardly any land: that's everything lighter than a dark gray that isn't blue".into()
        );
    }
    Ok((width, tiles.into()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use vello::kurbo::Shape as _;

    #[test]
    fn icons_fill_their_box() {
        let line = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor"
            stroke-width="2"><g transform="translate(2 2)"><path d="M0 0H20V20"/></g><circle cx="12" cy="12" r="4" fill="#f00"/></svg>"##;
        let shape = icon(line.as_bytes()).unwrap();
        assert_eq!(shape.len(), 3, "a line, a disc and its rim");
        let bounds = shape[0].0.bounding_box();
        assert!(
            (bounds.x0 + 10.0 / 12.0).abs() < 0.01 && (bounds.y0 + 11.0 / 12.0).abs() < 0.01,
            "{bounds:?}"
        );
        for bad in [
            "",
            "<svg",
            "<svg xmlns='http://www.w3.org/2000/svg'/>",
            "<svg><use href='#a'/></svg>",
            "<svg xmlns='http://www.w3.org/2000/svg'><mask id='a'/><path d='M0 0H1V1'/></svg>",
        ] {
            assert!(icon(bad.as_bytes()).is_err(), "{bad}");
        }
    }

    #[test]
    fn icons_that_would_stall_or_crash_the_game_are_refused() {
        let svg = |inner: &str| {
            format!("<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24'>{inner}</svg>")
        };
        let points = "0 0 6 4 3 1 ".repeat(3000);
        let nested = move |n| svg(&format!("{}<path d='M0 0H1V1'/>{}", "<g>".repeat(n), "</g>".repeat(n)));
        // As much stack as the main thread has on Windows.
        let check = move || {
            assert!(icon(nested(20).as_bytes()).is_ok());
            assert!(icon(nested(8000).as_bytes()).is_err());
            let many = icon(svg(&format!("<path stroke='#000' d='M{points}'/>")).as_bytes());
            assert!(many.unwrap_err().contains("more than 5000"));
        };
        std::thread::Builder::new().stack_size(1 << 20).spawn(check).unwrap().join().unwrap();
    }

    #[test]
    fn sounds_are_never_too_loud_or_endless() {
        let wav = |rate: u32, value: f32| {
            let mut wav = b"RIFF".to_vec();
            wav.extend((36u32 + 1600).to_le_bytes());
            wav.extend(b"WAVEfmt \x10\0\0\0\x03\0\x01\0");
            wav.extend(rate.to_le_bytes());
            wav.extend((4 * rate).to_le_bytes());
            wav.extend(b"\x04\0\x20\0data");
            wav.extend(1600u32.to_le_bytes());
            (0..400).for_each(|_| wav.extend(value.to_le_bytes()));
            sound(&wav)
        };
        for (value, heard) in [(1e30, 1.0), (f32::NAN, 0.0), (-0.5, -0.5)] {
            assert!(wav(8000, value).unwrap().all(|s| (s - heard).abs() < 1e-6));
        }
        assert!(wav(1, 0.0).unwrap_err().contains("samples a second"));
    }

    #[test]
    fn pictures_become_maps() {
        let mut bytes = Vec::new();
        let mut file = png::Encoder::new(&mut bytes, 200, 128);
        file.set_color(png::ColorType::Rgb);
        let pixel = |i: usize| match i % 200 {
            0..50 => [30, 60, 200],
            50..100 => [80, 110, 60],
            _ => [240, 240, 240],
        };
        file.write_header()
            .unwrap()
            .write_image_data(&(0..200 * 128).flat_map(pixel).collect::<Vec<u8>>())
            .unwrap();
        let (width, tiles) = map(&bytes).unwrap();
        assert_eq!((width, tiles.len()), (200, 200 * 128));
        let kind = |x: usize| tile::terrain(tiles[64 * 200 + x]);
        use tile::Terrain::{Mountain, Plains, Water};
        assert_eq!([20, 70, 150, 199].map(kind), [Water, Plains, Mountain, Water]);
        assert!(map(&bytes[..100]).is_err());
        assert!(sound(&bytes).is_err());
    }
}
