//! The desktop interface font for the title bar Dosa draws on Linux and BSD.

use std::process::Command;

use ab_glyph::{Font, FontVec, PxScale, ScaleFont, point};

const DEFAULT_POINTS: f32 = 11.0;

pub(crate) struct TitleFont {
    font: FontVec,
    /// Size in logical pixels.
    size: f32,
}

impl TitleFont {
    /// GNOME's interface font, or fontconfig's `sans-serif`, resolved with `fc-match`.
    pub(crate) fn system() -> Option<Self> {
        let setting = output(
            "gsettings",
            &["get", "org.gnome.desktop.interface", "font-name"],
        );
        let (family, points) = setting
            .as_deref()
            .map(|name| parse(name.trim().trim_matches('\'')))
            .unwrap_or(("sans-serif", DEFAULT_POINTS));
        let path = output("fc-match", &["-f", "%{file}", family])?;
        let font = FontVec::try_from_vec(std::fs::read(path.trim()).ok()?).ok()?;
        Some(Self {
            font,
            size: points * 96.0 / 72.0,
        })
    }

    /// Draw `text` from `x` with its line box centered on `center_y`, both in device pixels.
    /// Glyphs end before `right`. `plot` receives each covered pixel and its coverage.
    pub(crate) fn draw(
        &self,
        text: &str,
        x: f32,
        center_y: f32,
        right: f32,
        scale: f32,
        mut plot: impl FnMut(i32, i32, f32),
    ) {
        let font = self.font.as_scaled(PxScale::from(self.size * scale));
        let baseline = (center_y + (font.ascent() + font.descent()) / 2.0).round();
        let mut caret = x;
        let mut previous = None;
        for ch in text.chars() {
            let id = font.glyph_id(ch);
            if let Some(previous) = previous {
                caret += font.kern(previous, id);
            }
            previous = Some(id);
            let advance = font.h_advance(id);
            if caret + advance > right {
                break;
            }
            let glyph = id.with_scale_and_position(font.scale(), point(caret, baseline));
            caret += advance;
            if let Some(outline) = font.outline_glyph(glyph) {
                let bounds = outline.px_bounds();
                outline.draw(|gx, gy, coverage| {
                    plot(
                        bounds.min.x as i32 + gx as i32,
                        bounds.min.y as i32 + gy as i32,
                        coverage,
                    );
                });
            }
        }
    }
}

/// Split a GSettings font such as `Ubuntu Sans 11` into its family and point size.
fn parse(setting: &str) -> (&str, f32) {
    match setting.rsplit_once(' ') {
        Some((family, size)) if !family.is_empty() => match size.parse() {
            Ok(points) => (family, points),
            Err(_) => (setting, DEFAULT_POINTS),
        },
        _ => (setting, DEFAULT_POINTS),
    }
}

fn output(program: &str, args: &[&str]) -> Option<String> {
    let output = Command::new(program).args(args).output().ok()?;
    let text = String::from_utf8(output.stdout).ok()?;
    (output.status.success() && !text.trim().is_empty()).then_some(text)
}

#[cfg(test)]
#[test]
fn gsettings_font_names_split_family_and_size() {
    assert_eq!(parse("Ubuntu Sans 11"), ("Ubuntu Sans", 11.0));
    assert_eq!(parse("Cantarell"), ("Cantarell", DEFAULT_POINTS));
    assert_eq!(parse("Noto Sans CJK 10.5"), ("Noto Sans CJK", 10.5));
}
