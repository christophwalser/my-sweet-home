//! Fonts for the texts in PNG and PDF files.
//!
//! The exports ask for "Segoe UI, Arial, sans-serif". The font library takes "Arial" for
//! `sans-serif` whether it is installed or not, and leaves out texts it has no font for. So
//! `sans-serif` is set to a family that is there.

use resvg::usvg::{Options, fontdb::Database};

/// Families for `sans-serif`, the best one first. Liberation Sans has the widths of Arial, so
/// exports look the same as on Windows.
const SANS_SERIF: [&str; 4] = ["Arial", "Liberation Sans", "DejaVu Sans", "Noto Sans"];

/// Options to read the pages `svgs` with the fonts of the system.
pub(crate) fn svg_options(svgs: &[&str]) -> Result<Options<'static>, String> {
    let mut fonts = Database::new();
    fonts.load_system_fonts();
    options_with(fonts, svgs)
}

fn options_with(mut fonts: Database, svgs: &[&str]) -> Result<Options<'static>, String> {
    let installed: Vec<&str> = fonts
        .faces()
        .filter_map(|f| f.families.first())
        .map(|(name, _)| name.as_str())
        .collect();
    match sans_serif(&installed).map(str::to_owned) {
        Some(family) => fonts.set_sans_serif_family(family),
        None if svgs.iter().any(|s| s.contains("<text")) => {
            return Err(
                "no font is installed, so texts cannot be drawn (on Debian: apt install \
                 fonts-liberation)"
                    .into(),
            );
        }
        None => {}
    }
    Ok(Options {
        fontdb: std::sync::Arc::new(fonts),
        ..Options::default()
    })
}

/// The family to use for `sans-serif` among the installed ones.
fn sans_serif<'a>(installed: &[&'a str]) -> Option<&'a str> {
    SANS_SERIF
        .iter()
        .find_map(|wanted| installed.iter().find(|name| *name == wanted))
        .or_else(|| installed.first())
        .copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_installed_family_is_used() {
        assert_eq!(
            sans_serif(&["DejaVu Sans", "Liberation Sans"]),
            Some("Liberation Sans")
        );
        assert_eq!(sans_serif(&["Arial", "Liberation Sans"]), Some("Arial"));
        assert_eq!(sans_serif(&["Some Font"]), Some("Some Font"));
        assert_eq!(sans_serif(&[]), None);
    }

    #[test]
    fn texts_without_any_font_are_an_error() {
        let e = options_with(Database::new(), &["<svg/>", "<svg><text>a</text></svg>"])
            .err()
            .unwrap();
        assert_eq!(
            e,
            "no font is installed, so texts cannot be drawn (on Debian: apt install fonts-liberation)"
        );
        assert!(options_with(Database::new(), &["<svg/>"]).is_ok());
    }
}
