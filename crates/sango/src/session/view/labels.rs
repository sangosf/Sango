//! Names, tips and icons the session screens share: the spectators'
//! tooltip, and the opponent view's labels, shortcuts and icons.

use super::*;

/// Most names a "who is watching" tooltip lists; the rest are counted.
const VIEWER_NAMES_SHOWN: usize = 20;

/// The tooltip of a spectator count: "N spectators watching.", then who
/// (nicknames; anonymous ones aren't named), the first
/// [`VIEWER_NAMES_SHOWN`] and "and N more". `own`: this viewer's own
/// nickname, marked "(you)" once (empty: not watching, or anonymous).
pub(crate) fn viewers_tip(lang: &LanguageIdentifier, count: u32, names: &[String], own: &str) -> String {
    let mut tip = t!(lang, "session-spectate-streaming-tip", viewers = count);
    let mut you = !own.is_empty();
    for name in names.iter().take(VIEWER_NAMES_SHOWN) {
        tip.push('\n');
        if you && name == own {
            you = false;
            tip.push_str(&t!(lang, "spectate-viewers-you", name = name.as_str()));
        } else {
            tip.push_str(name);
        }
    }
    if names.len() > VIEWER_NAMES_SHOWN {
        tip.push('\n');
        tip.push_str(&t!(lang, "spectate-viewers-more", count = (names.len() - VIEWER_NAMES_SHOWN) as i64));
    }
    tip
}

/// Localized label for one opponent-surface presentation. Shared by the
/// replay and training menus so the same setting reads identically in both.
pub(crate) fn opponent_view_label(lang: &LanguageIdentifier, view: crate::config::OpponentView) -> String {
    match view {
        crate::config::OpponentView::Off => t!(lang, "opponent-view-off"),
        crate::config::OpponentView::PictureInPicture => t!(lang, "opponent-view-picture-in-picture"),
        crate::config::OpponentView::StackVertically => t!(lang, "opponent-view-stack-vertically"),
        crate::config::OpponentView::StackHorizontally => t!(lang, "opponent-view-stack-horizontally"),
    }
}

/// Platform-native chord for one replay opponent-view preset. The digit
/// is the view's place in `OpponentView::ORDER`, the same one the
/// replay key handler reads.
pub(super) fn opponent_view_shortcut(view: crate::config::OpponentView) -> String {
    let digit = char::from(view.shortcut_digit());
    if cfg!(target_os = "macos") {
        format!("⌥{digit}")
    } else {
        format!("Alt+{digit}")
    }
}

/// The four checked rows used by each opponent-view dropdown. Replay
/// menus show their direct preset shortcuts; training shares the choices
/// but not the replay-only keyboard handler, so its rows omit them.
pub(super) fn opponent_view_items<M>(
    lang: &LanguageIdentifier,
    selected: crate::config::OpponentView,
    message: impl Fn(crate::config::OpponentView) -> M,
    show_shortcuts: bool,
) -> Vec<widgets::MenuItem<M>> {
    crate::config::OpponentView::ORDER
        .into_iter()
        .map(|view| {
            let item = widgets::MenuItem::toggle(opponent_view_label(lang, view), message(view), view == selected);
            if show_shortcuts {
                item.shortcut(opponent_view_shortcut(view))
            } else {
                item
            }
        })
        .collect()
}

/// Glyph for the menu's current presentation. Off uses a neutral multi-view
/// affordance; the three active choices name their actual geometry.
pub(super) fn opponent_view_icon(view: crate::config::OpponentView) -> Icon {
    match view {
        crate::config::OpponentView::Off => Icon::GalleryHorizontal,
        crate::config::OpponentView::PictureInPicture => Icon::PictureInPicture2,
        crate::config::OpponentView::StackHorizontally => Icon::Columns,
        crate::config::OpponentView::StackVertically => Icon::Rows,
    }
}

/// Where the main perspective sits inside its half of a stacked layout.
/// Docking both frames against their shared seam prevents integer scaling
/// from leaving an empty band between them.
pub(super) fn main_frame_alignment(view: crate::config::OpponentView) -> (iced::alignment::Horizontal, iced::alignment::Vertical) {
    match view {
        crate::config::OpponentView::StackHorizontally => {
            (iced::alignment::Horizontal::Right, iced::alignment::Vertical::Center)
        }
        crate::config::OpponentView::StackVertically => {
            (iced::alignment::Horizontal::Center, iced::alignment::Vertical::Bottom)
        }
        _ => (iced::alignment::Horizontal::Center, iced::alignment::Vertical::Center),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::OpponentView;
    use crate::session::update::replay::{keyboard_shortcut, Message};
    use iced::keyboard::key::{Code, Physical};
    use iced::keyboard::{Event, Key, Location, Modifiers};

    fn alt_digit(code: Code) -> Event {
        Event::KeyPressed {
            key: Key::Unidentified,
            modified_key: Key::Unidentified,
            physical_key: Physical::Code(code),
            location: Location::Standard,
            modifiers: Modifiers::ALT,
            text: None,
            repeat: false,
        }
    }

    #[test]
    fn opponent_view_menus_list_stack_vertically_before_stack_horizontally() {
        assert_eq!(
            OpponentView::ORDER,
            [
                OpponentView::Off,
                OpponentView::PictureInPicture,
                OpponentView::StackVertically,
                OpponentView::StackHorizontally,
            ]
        );
        let lang: LanguageIdentifier = "en-US".parse().unwrap();
        assert_eq!(opponent_view_label(&lang, OpponentView::ORDER[2]), "Stack vertically");
        assert_eq!(opponent_view_label(&lang, OpponentView::ORDER[3]), "Stack horizontally");
        assert_eq!(opponent_view_items(&lang, OpponentView::Off, |v| v, true).len(), OpponentView::ORDER.len());
    }

    #[test]
    fn the_shown_opponent_view_chord_is_the_one_the_handler_reads() {
        let codes = [Code::Digit1, Code::Digit2, Code::Digit3, Code::Digit4];
        for (i, view) in OpponentView::ORDER.into_iter().enumerate() {
            let digit = (i + 1).to_string();
            assert!(opponent_view_shortcut(view).ends_with(&digit), "{view:?}");
            assert!(
                matches!(keyboard_shortcut(&alt_digit(codes[i]), 1.0), Some(Message::SetOpponentView(v)) if v == view),
                "{view:?}"
            );
        }
        assert!(opponent_view_shortcut(OpponentView::StackVertically).ends_with('3'));
        assert!(opponent_view_shortcut(OpponentView::StackHorizontally).ends_with('4'));
        assert_eq!(OpponentView::from_shortcut_digit(b'0'), None);
        assert_eq!(OpponentView::from_shortcut_digit(b'5'), None);
    }
}
