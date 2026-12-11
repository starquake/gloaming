//! Writing pictures: PNG, or JPEG at quality 92 with full-resolution colour
//! (4:4:4), which keeps thin neon lines crisp (what the scripts pass to
//! Pillow: `quality=92, subsampling=0`).

use crate::pil::{self, Image};
use std::fs::File;
use std::io::{self, BufWriter, Write};
use std::path::Path;

/// JPEG quality the scripts use.
pub const JPEG_QUALITY: u8 = 92;

/// How a picture is stored.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileFormat {
    /// Lossless; large for a wide picture.
    Png,
    /// JPEG at [`JPEG_QUALITY`], several times smaller.
    Jpeg,
}

impl FileFormat {
    /// JPEG for `.jpg`/`.jpeg` (any case), PNG otherwise, as the scripts decide.
    pub fn from_path(path: &Path) -> FileFormat {
        match path
            .extension()
            .and_then(|e| e.to_str())
            .map(str::to_ascii_lowercase)
            .as_deref()
        {
            Some("jpg" | "jpeg") => FileFormat::Jpeg,
            _ => FileFormat::Png,
        }
    }

    /// The file name extension, without the dot.
    pub fn extension(self) -> &'static str {
        match self {
            FileFormat::Png => "png",
            FileFormat::Jpeg => "jpg",
        }
    }
}

/// Encode an RGB image.
///
/// # Errors
///
/// If the image is not RGB, is too large for JPEG (65535 pixels a side), or
/// writing to `out` fails.
pub fn encode(img: &Image, format: FileFormat, out: impl Write) -> io::Result<()> {
    if pil::mode(img) != "RGB" {
        return Err(io::Error::other("only RGB pictures are saved"));
    }
    let (w, h) = pil::size(img);
    let data = pil::bytes(img);
    match format {
        FileFormat::Png => {
            let mut enc = png::Encoder::new(out, w, h);
            enc.set_color(png::ColorType::Rgb);
            enc.set_depth(png::BitDepth::Eight);
            // Much the largest part of saving is compressing: the fast level
            // takes a fraction of the time for a somewhat larger file.
            enc.set_compression(png::Compression::Fast);
            let mut writer = enc.write_header().map_err(io::Error::other)?;
            writer.write_image_data(&data).map_err(io::Error::other)?;
            writer.finish().map_err(io::Error::other)
        }
        FileFormat::Jpeg => {
            let (w16, h16) = (
                u16::try_from(w).map_err(|_| io::Error::other("too wide for JPEG"))?,
                u16::try_from(h).map_err(|_| io::Error::other("too tall for JPEG"))?,
            );
            let mut buf = Vec::new();
            let mut enc = jpeg_encoder::Encoder::new(&mut buf, JPEG_QUALITY);
            enc.set_sampling_factor(jpeg_encoder::SamplingFactor::F_1_1);
            enc.set_optimized_huffman_tables(true);
            enc.encode(&data, w16, h16, jpeg_encoder::ColorType::Rgb)
                .map_err(io::Error::other)?;
            let mut out = out;
            out.write_all(&buf)
        }
    }
}

/// Save an RGB image; the format follows the file name. Writes to a
/// temporary file next to it first, so a reader (GNOME) never sees half a picture.
///
/// # Errors
///
/// As [`encode`], and if the file cannot be written or renamed into place
/// (the temporary file is then removed).
pub fn save(img: &Image, path: &Path) -> io::Result<()> {
    let format = FileFormat::from_path(path);
    let name = path
        .file_name()
        .ok_or_else(|| io::Error::other("no file name"))?;
    let tmp = path.with_file_name(format!(".{}.part", name.to_string_lossy()));
    let result = (|| {
        let mut w = BufWriter::new(File::create(&tmp)?);
        encode(img, format, &mut w)?;
        w.into_inner()
            .map_err(io::IntoInnerError::into_error)?
            .sync_all()
    })();
    match result {
        Ok(()) => std::fs::rename(&tmp, path),
        Err(e) => {
            let _ = std::fs::remove_file(&tmp);
            Err(e)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Image {
        let data: Vec<u8> = (0..32u32 * 16 * 3).map(|i| (i * 37 % 256) as u8).collect();
        pil::from_bytes("RGB", 32, 16, &data)
    }

    #[test]
    fn png_round_trips() {
        let img = sample();
        let mut buf = Vec::new();
        encode(&img, FileFormat::Png, &mut buf).unwrap();
        assert_eq!(pil::bytes(&pil::open_bytes(buf)), pil::bytes(&img));
    }

    #[test]
    fn jpeg_is_444() {
        let mut buf = Vec::new();
        encode(&sample(), FileFormat::Jpeg, &mut buf).unwrap();
        assert_eq!(&buf[..2], &[0xFF, 0xD8]);
        // In the frame header (SOF), every component samples 1x1: no chroma subsampling.
        let sof = buf
            .windows(2)
            .position(|w| w[0] == 0xFF && matches!(w[1], 0xC0 | 0xC2))
            .expect("SOF marker");
        let ncomp = buf[sof + 9] as usize;
        assert_eq!(ncomp, 3);
        for c in 0..ncomp {
            assert_eq!(buf[sof + 11 + 3 * c], 0x11, "component {c} sampling");
        }
    }

    #[test]
    fn format_from_name() {
        assert_eq!(FileFormat::from_path(Path::new("a.JPG")), FileFormat::Jpeg);
        assert_eq!(FileFormat::from_path(Path::new("a.jpeg")), FileFormat::Jpeg);
        assert_eq!(FileFormat::from_path(Path::new("a.png")), FileFormat::Png);
        assert_eq!(FileFormat::from_path(Path::new("a")), FileFormat::Png);
    }
}
