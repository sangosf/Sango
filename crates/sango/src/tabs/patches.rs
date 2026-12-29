//! The Patches tab: Sango's Mods and Patches, from the built-ins, the
//! mod list and any loose `.sangomod` (see [`crate::library::mods`]).

use crate::i18n::t;
use crate::library::game;
use crate::library::mods::{self, Kind, Netplay, Package};
use crate::library::download::VersionKey;
use crate::ui::style::{self, STANDARD_PADDING, TEXT_BODY, TEXT_CAPTION, TEXT_TITLE};
use crate::ui::widgets;
use iced::widget::space::horizontal as horizontal_space;
use iced::widget::{button, container, scrollable, text};
use iced::{Alignment, Element, Fill, Length};
use lucide_icons::Icon;
use std::sync::Arc;
use sweeten::widget::{column, row, text_input};
use unic_langid::LanguageIdentifier;

/// Gold tone used for filled favorite stars. Hardcoded (not from
/// the theme palette) so it reads as "this is a favorite" on both
/// light and dark themes, regardless of the configured accent.
const FAVORITE_GOLD: iced::Color = iced::Color::from_rgb(1.0, 0.78, 0.0);

#[derive(Debug, Clone)]
pub enum Message {
    Selected(String),
    VersionSelected(semver::Version),
    RevealPackage(std::path::PathBuf),
    ReadmeLinkClicked(iced::widget::markdown::Uri),
    /// Read the mod list again (fetching it first when it's a URL).
    Refresh,
    /// Package downloads report here (the Play tab starts one for a
    /// lobby opponent, the Replays tab for a replay); the tab has
    /// nothing to show for them, but a finished one is rescanned in.
    InstallProgress(VersionKey, u64, u64),
    InstallFinished(VersionKey, Result<(), String>),
    InstallCancelled(VersionKey),
    /// Star / unstar a package. Favorites sort to the top of the list.
    ToggleFavorite(String),
    SearchChanged(String),
    FilterChanged(Filter),
    /// Open the Make a Patch screen in the tab's place.
    OpenMake,
    /// The mods folder, in the file manager.
    OpenModsFolder(std::path::PathBuf),
    Make(super::make_patch::Message),
}

/// Which kind the list shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Filter {
    #[default]
    All,
    Mods,
    Patches,
}

impl Filter {
    const ALL: [Filter; 3] = [Filter::All, Filter::Mods, Filter::Patches];

    fn label(&self, lang: &LanguageIdentifier) -> String {
        match self {
            Filter::All => t!(lang, "patches-filter-all"),
            Filter::Mods => t!(lang, "patches-filter-mods"),
            Filter::Patches => t!(lang, "patches-filter-patches"),
        }
    }

    fn accepts(&self, kind: Kind) -> bool {
        match self {
            Filter::All => true,
            Filter::Mods => kind == Kind::Mod,
            Filter::Patches => kind == Kind::Patch,
        }
    }
}

#[derive(Default)]
pub struct PatchesState {
    pub selected: Option<String>,
    pub version: Option<semver::Version>,
    pub readme_items: Vec<iced::widget::markdown::Item>,
    pub readme_cache_key: Option<VersionKey>,
    /// Case-insensitive filter on name and title.
    pub search: String,
    pub filter: Filter,
    /// Entrance restarted when a different package is selected — the
    /// detail panel slides in.
    pub detail_enter: crate::ui::anim::Enter,
    /// The Make a Patch screen, while it's open. Kept as it was when
    /// closed, so the next package starts from the last one's fields.
    pub make: Option<super::make_patch::State>,
    make_kept: Option<super::make_patch::State>,
}

#[derive(Debug)]
pub enum Effect {
    /// `open::that(_)` — folder or http URL.
    OpenPath(String),
    /// Show a package in the file manager.
    RevealPath(std::path::PathBuf),
    /// Rescan, which reads the mod list again.
    Reload,
    /// A Tango download failed — anything queued behind it gives up.
    InstallFailed,
    /// A Tango download landed — rescan.
    Rescan,
    ToggleFavorite(String),
    /// Ask for the edited ROMs (Make a Patch).
    PickRoms,
    /// Make the package (off the UI thread), answering with
    /// `Make(Saved(_))`.
    MakePackage(crate::library::mod_maker::Request),
    /// See [`super::make_patch::settle_scroll`].
    SettleMakeScroll,
}

fn is_builtin_japanese_sounds(package: &Package) -> bool {
    package.file.is_none() && package.manifest.name == "sf3_jp_sound"
}

fn is_builtin_us_sounds(package: &Package) -> bool {
    package.file.is_none() && package.manifest.name == "rnr3_us_sound"
}

fn is_builtin_unobtainable_cards(package: &Package) -> bool {
    package.file.is_none() && package.manifest.name == "sf3_unobtainable_cards"
}

pub(crate) fn package_title(lang: &LanguageIdentifier, package: &Package) -> String {
    if is_builtin_japanese_sounds(package) {
        t!(lang, "patch-builtin-jp-sounds")
    } else if is_builtin_us_sounds(package) {
        t!(lang, "patch-builtin-us-sounds")
    } else if is_builtin_unobtainable_cards(package) {
        t!(lang, "patch-builtin-unobtainable-cards")
    } else {
        package.manifest.title.clone()
    }
}

pub(crate) fn package_description(lang: &LanguageIdentifier, package: &Package) -> String {
    if is_builtin_japanese_sounds(package) {
        t!(lang, "patch-builtin-jp-sounds-description")
    } else if is_builtin_us_sounds(package) {
        t!(lang, "patch-builtin-us-sounds-description")
    } else if is_builtin_unobtainable_cards(package) {
        t!(lang, "patch-builtin-unobtainable-cards-description")
    } else {
        package.manifest.description.clone()
    }
}

/// Every version of `name`, newest first.
fn versions_of(name: &str) -> Vec<Arc<Package>> {
    let mut out: Vec<_> = mods::all().iter().filter(|p| p.manifest.name == name).cloned().collect();
    out.sort_by(|a, b| b.manifest.version.cmp(&a.manifest.version));
    out
}

impl PatchesState {
    pub fn update(&mut self, msg: Message) -> Option<Effect> {
        match msg {
            Message::Selected(name) => {
                let newest = versions_of(&name).first().map(|p| p.manifest.version.clone());
                if self.selected.as_deref() != Some(name.as_str()) {
                    self.detail_enter.start(iced::time::Instant::now());
                }
                self.selected = Some(name);
                self.version = newest;
                self.refresh_readme();
                None
            }
            Message::VersionSelected(v) => {
                self.version = Some(v);
                self.refresh_readme();
                None
            }
            Message::RevealPackage(p) => Some(Effect::RevealPath(p)),
            Message::ReadmeLinkClicked(url) => Some(Effect::OpenPath(url.to_string())),
            Message::Refresh => Some(Effect::Reload),
            Message::InstallProgress(..) | Message::InstallCancelled(_) => None,
            Message::InstallFinished(key, res) => match res {
                Ok(()) => Some(Effect::Rescan),
                Err(e) => {
                    log::warn!("installing {} {}: {e}", key.0, key.1);
                    Some(Effect::InstallFailed)
                }
            },
            Message::ToggleFavorite(name) => Some(Effect::ToggleFavorite(name)),
            Message::SearchChanged(s) => {
                self.search = s;
                None
            }
            Message::FilterChanged(f) => {
                self.filter = f;
                None
            }
            Message::OpenModsFolder(dir) => Some(Effect::OpenPath(dir.to_string_lossy().into_owned())),
            Message::OpenMake => {
                self.make = Some(self.make_kept.take().unwrap_or_default());
                None
            }
            Message::Make(m) => {
                use super::make_patch::Effect as M;
                let effect = self.make.as_mut()?.update(m)?;
                match effect {
                    M::Close => {
                        self.make_kept = self.make.take();
                        None
                    }
                    M::PickRoms => Some(Effect::PickRoms),
                    M::Make(request) => Some(Effect::MakePackage(request)),
                    M::Rescan => Some(Effect::Rescan),
                    M::Reveal(path) => Some(Effect::RevealPath(path)),
                    M::SettleScroll => Some(Effect::SettleMakeScroll),
                    M::ShowInList(name) => {
                        self.make_kept = self.make.take();
                        self.search.clear();
                        self.filter = Filter::All;
                        self.update(Message::Selected(name))
                    }
                }
            }
        }
    }

    /// Rebuild the parsed README for the selected version. No-op when the
    /// cache already matches.
    pub fn refresh_readme(&mut self) {
        let key = match (&self.selected, &self.version) {
            (Some(n), Some(v)) => (n.clone(), v.clone()),
            _ => {
                self.readme_cache_key = None;
                self.readme_items.clear();
                return;
            }
        };
        if self.readme_cache_key.as_ref() == Some(&key) {
            return;
        }
        let readme = mods::find(&key.0, &key.1).and_then(|p| p.readme.clone());
        self.readme_cache_key = Some(key);
        self.readme_items = readme
            .map(|md| iced::widget::markdown::parse(&crate::ui::markdown_with_line_breaks(&md)).collect())
            .unwrap_or_default();
    }

    pub fn view<'a>(
        &'a self,
        lang: &'a LanguageIdentifier,
        config: &'a crate::config::Config,
        // The startup scan hasn't landed yet; until it does, the list
        // holds only the built-ins.
        scanning: bool,
    ) -> Element<'a, Message> {
        if let Some(make) = &self.make {
            return make.view(lang).map(Message::Make);
        }
        let top = self.top_strip(lang, config);
        let left = self.package_list(lang, config, scanning);
        let right: Element<'_, Message> = match self.selected.as_ref().filter(|n| !versions_of(n).is_empty()) {
            Some(name) => crate::ui::anim::slide_in_opt(
                self.package_detail(lang, config, name),
                self.detail_enter.progress(iced::time::Instant::now()),
                iced::Vector::new(0.0, 28.0),
            ),
            None => widgets::pane_prompt(t!(lang, "patches-select-prompt")),
        };
        widgets::top_split_pane(top, left, right)
    }

    /// Search, kind filter, and Reload.
    fn top_strip<'a>(&'a self, lang: &'a LanguageIdentifier, config: &crate::config::Config) -> Element<'a, Message> {
        let search_input = text_input(&t!(lang, "patches-search-placeholder"), &self.search)
            .on_input(Message::SearchChanged)
            .padding(STANDARD_PADDING)
            .width(Length::Fixed(260.0))
            .style(widgets::chunky_text_input);
        let filter = widgets::picker(
            Filter::ALL
                .iter()
                .map(|f| widgets::Choice::new(*f, f.label(lang)))
                .collect::<Vec<_>>(),
            Some(widgets::Choice::new(self.filter, self.filter.label(lang))),
            |c: widgets::Choice<Filter>| Message::FilterChanged(c.value),
        )
        .width(Length::Fixed(130.0));
        let top_row = row![search_input, filter]
            .spacing(8)
            .align_y(Alignment::Center)
            .push(horizontal_space())
            .push(widgets::labeled_icon_button(
                Icon::FolderOpen,
                t!(lang, "patches-open-mods-folder"),
                Message::OpenModsFolder(config.mods_path()),
                STANDARD_PADDING,
                widgets::neutral,
            ))
            .push(widgets::labeled_icon_button(
                Icon::Package,
                t!(lang, "make-patch-open"),
                Message::OpenMake,
                STANDARD_PADDING,
                widgets::neutral,
            ))
            .push(widgets::icon_button(
                Icon::RefreshCw,
                t!(lang, "settings-mod-list-reload"),
                Message::Refresh,
                STANDARD_PADDING,
            ));
        container(top_row)
            .padding(style::PANE_PADDING)
            .width(Fill)
            .style(widgets::pane)
            .into()
    }

    /// One row per package name (its newest version describes it).
    fn package_list<'a>(
        &'a self,
        lang: &'a LanguageIdentifier,
        config: &crate::config::Config,
        scanning: bool,
    ) -> Element<'a, Message> {
        let query = self.search.trim().to_lowercase();
        let mut newest: std::collections::BTreeMap<String, Arc<Package>> = Default::default();
        for p in mods::all().iter() {
            let keep = newest
                .get(&p.manifest.name)
                .is_none_or(|q| q.manifest.version < p.manifest.version);
            if keep {
                newest.insert(p.manifest.name.clone(), p.clone());
            }
        }
        let mut rows: Vec<Arc<Package>> = newest
            .into_values()
            .filter(|p| self.filter.accepts(p.manifest.kind))
            .filter(|p| {
                query.is_empty()
                    || p.manifest.name.to_lowercase().contains(&query)
                    || p.manifest.title.to_lowercase().contains(&query)
                    || package_title(lang, p).to_lowercase().contains(&query)
            })
            .collect();
        rows.sort_by(|a, b| {
            let fa = config.favorite_patches.contains(&a.manifest.name);
            let fb = config.favorite_patches.contains(&b.manifest.name);
            fb.cmp(&fa)
                .then_with(|| a.manifest.kind.cmp(&b.manifest.kind))
                .then_with(|| a.manifest.title.cmp(&b.manifest.title))
        });

        let mut list = column![].spacing(2).padding([8, 0]);
        for (idx, p) in rows.into_iter().enumerate() {
            let name = p.manifest.name.clone();
            let selected = self.selected.as_deref() == Some(name.as_str());
            let mut title_row = row![].spacing(6).align_y(Alignment::Center);
            if config.favorite_patches.contains(&name) {
                title_row = title_row.push(text("\u{2605}").size(TEXT_BODY).style(|_: &iced::Theme| {
                    iced::widget::text::Style {
                        color: Some(FAVORITE_GOLD),
                    }
                }));
            }
            title_row = title_row.push(text(package_title(lang, &p)).size(TEXT_BODY));
            let caption = format!("{} - {}", kind_label(lang, p.manifest.kind), name);
            list = list.push(
                button(
                    column![
                        title_row,
                        text(caption)
                            .size(TEXT_CAPTION)
                            .style(widgets::list_caption_style(selected)),
                    ]
                    .spacing(2),
                )
                .padding(style::ROW_PADDING)
                .width(Fill)
                .style(widgets::list_item(selected, idx))
                .on_press(Message::Selected(name)),
            );
        }
        let body: Element<'_, Message> = if scanning {
            container(
                text(t!(lang, "patches-scanning"))
                    .size(TEXT_BODY)
                    .style(widgets::muted_text_style),
            )
            .center(Fill)
            .into()
        } else {
            sango_ui::scroll_memory::remember_scroll(
                "patches-list",
                scrollable(sango_ui::widgets::scroll_snap(list)).style(widgets::chunky_scrollable).height(Fill),
            )
        };
        container(body)
            .width(Length::Fixed(280.0))
            .height(Fill)
            .style(widgets::pane)
            .round_clip()
            .into()
    }

    /// Header (favorite, title, version), details, README.
    fn package_detail<'a>(
        &'a self,
        lang: &'a LanguageIdentifier,
        config: &crate::config::Config,
        name: &str,
    ) -> Element<'a, Message> {
        let versions = versions_of(name);
        let package = self
            .version
            .as_ref()
            .and_then(|v| versions.iter().find(|p| &p.manifest.version == v))
            .or(versions.first())
            .cloned()
            .expect("the caller checked there is a version");
        let m = &package.manifest;

        let is_fav = config.favorite_patches.contains(name);
        let favorite_toggle = {
            let label = if is_fav {
                t!(lang, "patches-unfavorite")
            } else {
                t!(lang, "patches-favorite")
            };
            let glyph = if is_fav { "\u{2605}" } else { "\u{2606}" };
            let star = text(glyph)
                .size(TEXT_TITLE)
                .style(move |theme: &iced::Theme| iced::widget::text::Style {
                    color: Some(if is_fav {
                        FAVORITE_GOLD
                    } else {
                        theme.extended_palette().background.weak.text
                    }),
                });
            let btn = button(star)
                .padding([4, 6])
                .style(widgets::flat)
                .on_press(Message::ToggleFavorite(name.to_string()));
            iced::widget::tooltip(
                btn,
                widgets::tooltip_bubble(label),
                iced::widget::tooltip::Position::Bottom,
            )
            .gap(4)
        };
        let version_choices: Vec<semver::Version> = versions.iter().map(|p| p.manifest.version.clone()).collect();
        let header = row![
            favorite_toggle,
            container(text(package_title(lang, &package)).size(TEXT_TITLE)).padding([4, 0]).width(Fill),
            widgets::picker(version_choices, Some(m.version.clone()), Message::VersionSelected),
        ]
        .spacing(8)
        .align_y(Alignment::Start);

        let detail_row = |label: String, value: String| -> Element<'_, Message> {
            row![
                text(label).size(TEXT_CAPTION).style(widgets::muted_text_style),
                text(value).size(TEXT_CAPTION),
            ]
            .spacing(6)
            .align_y(Alignment::Center)
            .into()
        };
        let mut games: Vec<String> = m
            .games
            .iter()
            .map(|t| match crate::library::game::find_by_rom_info(&t.code, t.revision) {
                Some(g) => game::display_name(lang, &g),
                None => t.to_string(),
            })
            .collect();
        games.sort();
        let netplay = match &m.netplay {
            Netplay::Isolated => t!(lang, "patches-netplay-isolated"),
            Netplay::Vanilla => t!(lang, "patches-netplay-vanilla"),
            Netplay::Group(group) => t!(lang, "patches-netplay-group", group = group.clone()),
        };

        let mut details = column![].spacing(3);
        let description = package_description(lang, &package);
        if !description.is_empty() {
            details = details.push(text(description).size(TEXT_BODY));
        }
        details = details.push(detail_row(t!(lang, "patches-details-kind"), kind_label(lang, m.kind)));
        if !m.authors.is_empty() {
            let authors = crate::library::mods::display_authors(&m.authors);
            details = details.push(detail_row(t!(lang, "patches-details-authors"), authors.join(", ")));
        }
        if let Some(source) = &m.source {
            details = details.push(detail_row(t!(lang, "patches-details-source"), source.clone()));
        }
        details = details.push(detail_row(t!(lang, "patches-details-games"), games.join(", ")));
        details = details.push(detail_row(t!(lang, "patches-netplay-compatibility"), netplay));

        let mut actions = row![].spacing(8).align_y(Alignment::Center);
        match &package.file {
            Some(path) => {
                actions = actions.push(widgets::icon_button(
                    Icon::FolderOpen,
                    t!(lang, "patches-reveal-package"),
                    Message::RevealPackage(path.clone()),
                    STANDARD_PADDING,
                ));
            }
            None => {
                actions = actions.push(
                    text(t!(lang, "patches-built-in"))
                        .size(TEXT_CAPTION)
                        .style(widgets::muted_text_style),
                );
            }
        }

        let readme_body: Element<'_, Message> = if self.readme_items.is_empty() {
            text(t!(lang, "patches-readme-placeholder")).size(TEXT_CAPTION).into()
        } else {
            let theme = crate::ui::theme::theme_for(config);
            let style = crate::ui::theme::markdown_style(&theme);
            iced::widget::markdown::view(
                &self.readme_items,
                iced::widget::markdown::Settings::with_text_size(TEXT_BODY, style),
            )
            .map(Message::ReadmeLinkClicked)
        };

        let meta_pane = container(
            column![header, details, container(actions).height(Length::Fixed(32.0)).align_y(Alignment::Center)]
                .spacing(6),
        )
        .width(Fill)
        .padding(style::PANE_PADDING)
        .style(widgets::pane);
        let readme_pane = container(
            sango_ui::scroll_memory::remember_scroll(
                ("patches-readme", name, m.version.to_string()),
                scrollable(sango_ui::widgets::scroll_snap(container(readme_body).padding(style::PANE_PADDING).width(Fill)))
                    .style(widgets::chunky_scrollable),
            ),
        )
        .width(Fill)
        .style(widgets::pane);
        column![meta_pane, readme_pane]
            .spacing(style::PANE_GAP)
            .width(Fill)
            .height(Fill)
            .into()
    }
}

fn kind_label(lang: &LanguageIdentifier, kind: Kind) -> String {
    match kind {
        Kind::Mod => t!(lang, "patches-kind-mod"),
        Kind::Patch => t!(lang, "patches-kind-patch"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_filters_split_by_kind() {
        assert!(Filter::All.accepts(Kind::Mod) && Filter::All.accepts(Kind::Patch));
        assert!(Filter::Mods.accepts(Kind::Mod) && !Filter::Mods.accepts(Kind::Patch));
        assert!(Filter::Patches.accepts(Kind::Patch) && !Filter::Patches.accepts(Kind::Mod));
        assert_eq!(Filter::default(), Filter::All);
    }

    #[test]
    fn selecting_a_package_lands_on_its_newest_version() {
        let mut state = PatchesState::default();
        state.update(Message::Selected("sf3_jp_sound".into()));
        assert_eq!(state.version, Some(semver::Version::new(1, 0, 0)));
    }
}
