//! Pictures in a diff: both versions of an image file, decoded away from the UI thread.

use std::io::Cursor;
use std::path::Path;
use std::sync::{Arc, OnceLock};

use egui::{ColorImage, Context, TextureFilter, TextureHandle, TextureOptions};
use image::{DynamicImage, ImageDecoder, ImageReader, Limits};
use mergecraft_core::model::FileVersion;

/// The longest side kept, which every graphics card can show; larger pictures are scaled down.
const MAX_SIDE: u32 = 4096;
/// The longest side decoded at all.
const MAX_SOURCE_SIDE: u32 = 20_000;
/// The most memory decoding one picture may take.
const MAX_MEMORY: u64 = 512 * 1024 * 1024;

/// Whether the file's name is that of a picture this can show.
pub fn is_picture(path: &str) -> bool {
    const NAMES: [&str; 8] = ["png", "jpg", "jpeg", "gif", "webp", "bmp", "ico", "jfif"];
    Path::new(path)
        .extension()
        .and_then(|name| name.to_str())
        .is_some_and(|name| NAMES.iter().any(|known| name.eq_ignore_ascii_case(known)))
}

pub struct Picture {
    /// Its size in the file, in pixels.
    pub size: [u32; 2],
    /// The file's size.
    pub bytes: u64,
    pixels: Arc<ColorImage>,
    texture: OnceLock<TextureHandle>,
}

impl std::fmt::Debug for Picture {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Picture")
            .field("size", &self.size)
            .field("bytes", &self.bytes)
            .finish_non_exhaustive()
    }
}

impl Picture {
    /// The picture on the graphics card, put there the first time it is drawn.
    pub fn texture(&self, ctx: &Context) -> &TextureHandle {
        self.texture.get_or_init(|| {
            let options = TextureOptions {
                // Enlarged icons keep their pixels sharp; large pictures shrink smoothly.
                magnification: TextureFilter::Nearest,
                ..TextureOptions::LINEAR
            }
            .with_mipmap_mode(Some(TextureFilter::Linear));
            ctx.load_texture("diff-picture", Arc::clone(&self.pixels), options)
        })
    }
}

/// One side of a picture's diff.
#[derive(Debug)]
pub enum Side {
    /// The file doesn't exist on this side.
    Absent,
    Shown(Picture),
    /// Damaged, too large, or not a picture after all.
    Unreadable,
}

impl Side {
    pub fn picture(&self) -> Option<&Picture> {
        match self {
            Self::Shown(picture) => Some(picture),
            _ => None,
        }
    }
}

/// Both versions of a picture.
#[derive(Debug)]
pub struct Pictures {
    pub old: Side,
    pub new: Side,
}

impl Pictures {
    /// Decodes both versions; slow, so not for the UI thread.
    pub fn read(old: FileVersion, new: FileVersion) -> Self {
        Self {
            old: side(old),
            new: side(new),
        }
    }

    /// The status letter whose colour frames the pictures: added, deleted or modified.
    pub fn status(&self) -> &'static str {
        match (&self.old, &self.new) {
            (Side::Absent, _) => "A",
            (_, Side::Absent) => "D",
            _ => "M",
        }
    }
}

fn side(version: FileVersion) -> Side {
    match version {
        FileVersion::Absent => Side::Absent,
        FileVersion::Bytes(bytes) => decode(&bytes).map_or(Side::Unreadable, Side::Shown),
        FileVersion::TooLarge(_) | FileVersion::Unavailable => Side::Unreadable,
    }
}

fn decode(bytes: &[u8]) -> Option<Picture> {
    let mut reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_SOURCE_SIDE);
    limits.max_image_height = Some(MAX_SOURCE_SIDE);
    limits.max_alloc = Some(MAX_MEMORY);
    reader.limits(limits);
    let mut decoder = reader.into_decoder().ok()?;
    // Photos are often stored on their side, with a note on how to turn them.
    let orientation = decoder.orientation().ok();
    let mut image = DynamicImage::from_decoder(decoder).ok()?;
    if let Some(orientation) = orientation {
        image.apply_orientation(orientation);
    }
    let size = [image.width(), image.height()];
    if size.contains(&0) {
        return None;
    }
    if size.iter().any(|side| *side > MAX_SIDE) {
        image = image.thumbnail(MAX_SIDE, MAX_SIDE);
    }
    let pixels = image.into_rgba8();
    let shown = [pixels.width() as usize, pixels.height() as usize];
    Some(Picture {
        size,
        bytes: bytes.len() as u64,
        pixels: Arc::new(ColorImage::from_rgba_unmultiplied(shown, pixels.as_raw())),
        texture: OnceLock::new(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png(width: u32, height: u32) -> Vec<u8> {
        let mut out = Cursor::new(Vec::new());
        image::RgbaImage::from_pixel(width, height, image::Rgba([200, 30, 30, 255]))
            .write_to(&mut out, image::ImageFormat::Png)
            .unwrap();
        out.into_inner()
    }

    #[test]
    fn knows_pictures_by_their_name() {
        assert!(is_picture("docs/Logo.PNG"));
        assert!(is_picture("a.b.jpeg"));
        assert!(!is_picture("png"));
        assert!(!is_picture("archive.zip"));
    }

    #[test]
    fn reads_both_sides_and_tells_what_happened() {
        let bytes = png(6, 4);
        let length = bytes.len() as u64;
        let added = Pictures::read(FileVersion::Absent, FileVersion::Bytes(bytes.clone()));
        assert_eq!(added.status(), "A");
        let picture = added.new.picture().unwrap();
        assert_eq!((picture.size, picture.bytes), ([6, 4], length));
        let deleted = Pictures::read(FileVersion::Bytes(bytes.clone()), FileVersion::Absent);
        assert_eq!(deleted.status(), "D");
        let damaged = Pictures::read(
            FileVersion::Bytes(bytes[..20].to_vec()),
            FileVersion::Bytes(bytes),
        );
        assert_eq!(damaged.status(), "M");
        assert!(matches!(damaged.old, Side::Unreadable));
    }

    #[test]
    fn a_huge_picture_is_scaled_down_but_keeps_its_size() {
        let picture = decode(&png(MAX_SIDE * 2, 8)).unwrap();
        assert_eq!(picture.size, [MAX_SIDE * 2, 8]);
        assert_eq!(picture.pixels.size, [MAX_SIDE as usize, 4]);
    }
}
