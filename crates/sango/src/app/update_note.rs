//! The pop-up an update ready to install shows: its release notes, Later
//! and Update now. It comes up once a launch per version, the same way
//! a Mod's README does, over whichever tab is open, never over a game or
//! an open lobby.

use super::{App, Message};
use crate::i18n::t;
use crate::ui::style::{self, STANDARD_PADDING, TEXT_BODY, TEXT_HEADING};
use crate::ui::{anim, widgets};
use iced::widget::{container, markdown, scrollable, text};
use iced::{Alignment, Element, Fill, Length};
use lucide_icons::Icon;
use sweeten::widget::{column, row};
use unic_langid::LanguageIdentifier;

pub struct UpdateNote {
    version: semver::Version,
    items: Vec<markdown::Item>,
    shown: anim::Overlay,
}

#[derive(Debug, Clone)]
pub enum UpdateNoteMessage {
    Later,
    Install,
    Link(markdown::Uri),
}

impl App {
    /// Once a second: an update the updater has downloaded brings up the
    /// pop-up, once for each version, when no game, results screen or
    /// lobby is up.
    pub(super) fn offer_update(&mut self) {
        if !crate::updater::AVAILABLE || !self.config.enable_updater {
            return;
        }
        if self.session.is_active() || self.session.results.is_some() || self.lobby_on_screen() {
            return;
        }
        let crate::updater::Status::ReadyToUpdate { release } = self.updater.status_blocking() else {
            return;
        };
        if self.update_offered.as_ref() == Some(&release.version) {
            return;
        }
        self.update_offered = Some(release.version.clone());
        self.show_update_note(release);
    }

    pub(super) fn show_update_note(&mut self, release: crate::updater::Release) {
        let mut shown = anim::Overlay::linear(false);
        shown.open();
        shown.sync(iced::time::Instant::now());
        self.update_note = Some(UpdateNote {
            version: release.version,
            items: markdown::parse(&crate::ui::markdown_with_line_breaks(&release.info)).collect(),
            shown,
        });
    }

    pub(super) fn update_update_note(&mut self, msg: UpdateNoteMessage) -> iced::Task<Message> {
        match msg {
            UpdateNoteMessage::Later => {
                if let Some(note) = &mut self.update_note {
                    note.shown.close();
                    note.shown.sync(iced::time::Instant::now());
                }
                iced::Task::none()
            }
            UpdateNoteMessage::Install => {
                // The made-up one from the Debug tab installs nothing.
                if crate::updater::AVAILABLE && self.config.enable_updater && !crate::updater::fake_update_on() {
                    // Exits Sango and runs the installer when one is there.
                    self.updater.finish_update();
                }
                self.update_update_note(UpdateNoteMessage::Later)
            }
            UpdateNoteMessage::Link(uri) => super::desktop::open_path(uri.to_string()),
        }
    }

    /// The pop-up, while it's up (or fading out).
    pub(super) fn update_note_layer<'a>(&'a self, lang: &'a LanguageIdentifier) -> Option<Element<'a, Message>> {
        let note = self.update_note.as_ref()?;
        let now = iced::time::Instant::now();
        if !note.shown.visible(now) {
            return None;
        }
        // The Mod README pop-up's timeline: eases out on the way in,
        // drops at an even speed on the way out.
        let linear = note.shown.progress(now);
        let progress = if note.shown.shown() {
            1.0 - (1.0 - linear).powi(3)
        } else {
            1.0 - (1.0 - linear) * 1.6
        };
        if !note.shown.shown() && progress <= 0.0 {
            return None;
        }
        let msg = |m: UpdateNoteMessage| Message::UpdateNote(m);
        let header = row![
            Icon::Download.widget().size(TEXT_HEADING),
            text(t!(lang, "update-note-title", version = note.version.to_string()))
                .size(TEXT_HEADING)
                .width(Fill),
            widgets::icon_button_styled(
                Icon::X,
                t!(lang, "playback-close"),
                Some(msg(UpdateNoteMessage::Later)),
                [4.0, 8.0],
                widgets::window_close,
            ),
        ]
        .spacing(8)
        .align_y(Alignment::Center)
        .padding(iced::Padding { top: 8.0, right: 8.0, bottom: 0.0, left: 14.0 });
        let theme = crate::ui::theme::theme_for(&self.config);
        let style = crate::ui::theme::markdown_style(&theme);
        let body = markdown::view(&note.items, markdown::Settings::with_text_size(TEXT_BODY, style))
            .map(move |uri| msg(UpdateNoteMessage::Link(uri)));
        let pane = container(
            scrollable(sango_ui::widgets::scroll_snap(container(body).padding(style::PANE_PADDING).width(Fill)))
                .style(widgets::chunky_scrollable)
                .width(Fill)
                .height(Fill),
        )
        .width(Fill)
        .height(Fill)
        .clip(true)
        .style(widgets::pane);
        let footer = row![
            iced::widget::space::horizontal(),
            widgets::labeled_icon_button(
                Icon::Clock,
                t!(lang, "update-note-later"),
                msg(UpdateNoteMessage::Later),
                STANDARD_PADDING,
                widgets::neutral,
            ),
            widgets::labeled_icon_button(
                Icon::Download,
                t!(lang, "updater-update-now"),
                msg(UpdateNoteMessage::Install),
                STANDARD_PADDING,
                widgets::primary_button,
            ),
        ]
        .spacing(8)
        .align_y(Alignment::Center);
        let panel = container(
            column![
                header,
                container(column![pane, footer].spacing(style::PANE_GAP))
                    .padding(style::PANE_GAP)
                    .width(Fill)
                    .height(Fill),
            ]
            .width(Fill)
            .height(Fill),
        )
        .width(Length::Fixed(560.0))
        .height(Length::Fixed(360.0))
        .style(widgets::panel);
        Some(widgets::modal_layer(
            anim::slide_in(panel, progress, iced::Vector::new(0.0, 20.0)),
            0.45 * progress,
            Message::NoOp,
            note.shown.shown().then_some(msg(UpdateNoteMessage::Later)),
        ))
    }
}
