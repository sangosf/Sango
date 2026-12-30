//! The app's own widgets, over the shared toolkit in
//! [`sango_ui::widgets`] — re-exported here, so `crate::ui::widgets::*`
//! covers both without call sites caring which side of the gamesupport
//! boundary a widget lives on. The HUD chrome (`hud_bar`,
//! `hud_scanline_top`, `cyber_backdrop`, `panel`), the nav tabs, the
//! ⋮ [`MenuButton`], and the match-analysis chart are all app-only.

pub use sango_ui::widgets::*;

use crate::ui::style::{PANE_GAP, TEXT_BODY, TEXT_CAPTION};
use iced::widget::{button, container, text, tooltip};
use iced::{Alignment, Element, Length, Theme};
use lucide_icons::Icon;
use sweeten::widget::row;

mod chrome;
pub use chrome::*;

pub mod constellations;

mod favorite_star;
pub use favorite_star::favorite_star;

mod match_graph;
pub use match_graph::*;

mod measure;
pub use measure::text_width;

mod styles;
pub use styles::*;

mod icon_pick_list;
pub use icon_pick_list::{icon_pick_list, Line as IconLine};

mod menu_button;
pub use menu_button::{MenuButton, MenuItem};

mod frame_meter;
pub use frame_meter::{frame_meter, switch_trace, FRAME_METER};

// The rest of the app's widgets, split by topic.
mod buttons;
pub use buttons::*;

mod controls;
pub use controls::*;

mod export_scale;
pub use export_scale::*;

mod option_rows;
pub use option_rows::*;

mod panes;
pub use panes::*;
