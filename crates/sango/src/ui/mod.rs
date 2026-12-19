//! The look-and-feel toolkit every screen draws from: reusable
//! [`widgets`], the [`style`] metrics and [`theme`] palettes they
//! render with, and the bits of transient visual state that don't
//! belong to any one view ([`anim`] timelines, [`copy_feedback`]'s
//! "Copied!" flash).
//!
//! What the save-editor layer draws with too lives one crate down, in
//! `sango-ui`; the modules here own the app's own half and re-export
//! the shared one, so app code reads `crate::ui::*` for both and never
//! has to know which side a given widget comes from. [`copy_feedback`]
//! is shared whole, so it passes straight through.

pub use sango_ui::copy_feedback;

pub mod anim;
pub mod layout_editor;
pub mod screen_layout;
pub mod style;
pub mod theme;
pub mod widgets;

pub mod matchup;

/// A package's README or CHANGELOG ready for [`iced::widget::markdown::parse`]:
/// each line break kept as written (Markdown would join the lines of a
/// paragraph into one), outside code blocks.
pub fn markdown_with_line_breaks(md: &str) -> String {
    let lines: Vec<&str> = md.lines().collect();
    let mut out = String::with_capacity(md.len() + lines.len() * 2);
    let mut in_code = false;
    for (i, line) in lines.iter().enumerate() {
        let fence = line.trim_start().starts_with("```") || line.trim_start().starts_with("~~~");
        if fence {
            in_code = !in_code;
        }
        out.push_str(line);
        let next_filled = lines.get(i + 1).is_some_and(|l| !l.trim().is_empty());
        if !in_code && !fence && !line.trim().is_empty() && next_filled && !line.ends_with("  ") {
            out.push_str("  ");
        }
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod markdown_tests {
    #[test]
    fn line_breaks_are_kept_outside_code() {
        let md = "-One\n-Two\n\n```\na\nb\n```\n";
        assert_eq!(super::markdown_with_line_breaks(md), "-One  \n-Two\n\n```\na\nb\n```\n");
    }
}
