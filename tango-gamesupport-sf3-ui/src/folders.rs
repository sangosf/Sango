//! The Folder tab's control, in the empty left side of the bar above
//! the tabs: a dropdown of the save's four folders, whose pick the shared
//! folder view shows and edits.

use iced::widget::{container, row};
use iced::{Alignment, Element, Length};
use sweeten::widget::pick_list;
use tango_gamesupport_common_ui::editor::view::Action;
use tango_gamesupport_common_ui::style::TEXT_BODY;
use tango_gamesupport_common_ui::t;
use tango_gamesupport_common_ui::widgets;
use tango_gamesupport_sf3_dataview::save::{Save, NUM_FOLDERS};
use unic_langid::LanguageIdentifier;

const PICKER_WIDTH: f32 = 210.0;
/// The bar's controls: as tall as its Edit and Save buttons, so the bar
/// keeps its height from tab to tab.
const CONTROL_PADDING: [f32; 2] = [4.0, 10.0];

/// One line of the dropdown: two folders can share a name.
#[derive(Clone, PartialEq, Eq)]
struct Choice {
    folder: usize,
    label: String,
}

impl std::fmt::Display for Choice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.label)
    }
}

/// A folder's name, or "Folder n" for one without; the equipped folder
/// says so.
fn label(lang: &LanguageIdentifier, save: &Save, folder: usize) -> String {
    let name = match save.folder_name(folder) {
        name if name.is_empty() => t!(lang, "sf3-folder-n", folder = folder as i64 + 1),
        name => name,
    };
    if folder == save.equipped_folder() {
        format!("{name} ({})", t!(lang, "sf3-folder-equipped"))
    } else {
        name
    }
}

/// The dropdown for the shown folder (`folder`, else the equipped one).
pub fn controls<'a>(
    lang: &LanguageIdentifier,
    save: &Save,
    folder: Option<usize>,
    _editing: bool,
) -> Element<'a, Action> {
    let equipped = save.equipped_folder();
    let folder = folder.filter(|&f| f < NUM_FOLDERS).unwrap_or(equipped);

    let choices: Vec<Choice> =
        (0..NUM_FOLDERS).map(|folder| Choice { folder, label: label(lang, save, folder) }).collect();
    let current = choices.get(folder).cloned();
    let picker = pick_list(choices, current, |c: Choice| Action::ShowFolder(c.folder))
        .padding(CONTROL_PADDING)
        .text_size(TEXT_BODY)
        .width(Length::Fixed(PICKER_WIDTH))
        .style(widgets::chunky_pick_list);

    let controls = row![picker].spacing(12).align_y(Alignment::Center);
    container(controls).padding([0.0, 6.0]).into()
}
