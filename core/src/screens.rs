//! Which version of a wallpaper fits the connected screens, ported from
//! `wallpaper-screens.py`: the whole picture spanned over exactly two
//! screens, its right half (`zoom`) on one screen or on three and more.
//!
//! Only wallpapers with a `-right.xml` version next to them are touched. The
//! caller counts the screens (mirrored screens count once), reads and writes
//! the settings, and calls [`wanted`] when either changes.

use std::path::{Path, PathBuf};

const SUFFIX: &str = "-right.xml";

/// `picture-options` for this many screens: `spanned` for two, `zoom` otherwise.
pub fn placement(screens: usize) -> &'static str {
    if screens == 2 { "spanned" } else { "zoom" }
}

/// The URI this wallpaper should have with this many screens, or `None` to
/// leave it alone (not one of ours). `exists` checks a file, so tests can
/// stand in for the disk.
pub fn wanted(uri: &str, screens: usize, exists: impl Fn(&Path) -> bool) -> Option<String> {
    let path = path_from_uri(uri)?;
    let text = path.to_str()?;
    #[expect(
        clippy::case_sensitive_file_extension_comparisons,
        reason = "only our own slideshows are handled, and they end in .xml"
    )]
    if !text.ends_with(".xml") {
        return None;
    }
    if let Some(stem) = text.strip_suffix(SUFFIX) {
        let whole = PathBuf::from(format!("{stem}.xml"));
        if screens == 2 && exists(&whole) {
            return Some(crate::cycle::file_uri(&whole));
        }
        return Some(uri.to_string());
    }
    let right = PathBuf::from(format!("{}{SUFFIX}", text.strip_suffix(".xml")?));
    if !exists(&right) {
        return None;
    }
    Some(if screens == 2 {
        uri.to_string()
    } else {
        crate::cycle::file_uri(&right)
    })
}

/// The local path of a `file://` URI (percent-decoded), or `None`.
pub fn path_from_uri(uri: &str) -> Option<PathBuf> {
    let rest = uri.strip_prefix("file://")?;
    // file://host/path is not local unless the host is empty or localhost
    let rest = rest.strip_prefix("localhost").unwrap_or(rest);
    if !rest.starts_with('/') {
        return None;
    }
    let bytes = rest.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hex = std::str::from_utf8(bytes.get(i + 1..i + 3)?).ok()?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStringExt;
        Some(PathBuf::from(std::ffi::OsString::from_vec(out)))
    }
    #[cfg(not(unix))]
    {
        String::from_utf8(out).ok().map(PathBuf::from)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WHOLE: &str = "file:///w/city%207.xml";
    const RIGHT: &str = "file:///w/city%207-right.xml";

    fn both(_: &Path) -> bool {
        true
    }

    #[test]
    fn two_screens_get_the_whole_picture() {
        assert_eq!(wanted(WHOLE, 2, both).as_deref(), Some(WHOLE));
        assert_eq!(wanted(RIGHT, 2, both).as_deref(), Some(WHOLE));
        assert_eq!(placement(2), "spanned");
    }

    #[test]
    fn one_or_three_screens_get_the_right_half() {
        for n in [1, 3, 4] {
            assert_eq!(wanted(WHOLE, n, both).as_deref(), Some(RIGHT));
            assert_eq!(wanted(RIGHT, n, both).as_deref(), Some(RIGHT));
            assert_eq!(placement(n), "zoom");
        }
    }

    #[test]
    fn other_wallpapers_are_left_alone() {
        assert_eq!(wanted("file:///w/photo.jpg", 1, both), None);
        assert_eq!(
            wanted("file:///usr/share/backgrounds/gnome/x.xml", 1, |_| false),
            None
        );
        assert_eq!(wanted("https://example.com/a.xml", 1, both), None);
        // A right half whose whole picture is gone stays the right half
        assert_eq!(wanted(RIGHT, 2, |_| false).as_deref(), Some(RIGHT));
    }

    #[test]
    fn uris_decode() {
        assert_eq!(
            path_from_uri("file:///home/a%20b/%C3%BC.xml"),
            Some(PathBuf::from("/home/a b/ü.xml"))
        );
        assert_eq!(
            path_from_uri("file://localhost/x"),
            Some(PathBuf::from("/x"))
        );
        assert_eq!(path_from_uri("file://other/x"), None);
    }
}
