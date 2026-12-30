//! The Settings tab's state and how it handles its messages.

use super::*;

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsTab {
    #[default]
    General,
    Graphics,
    Audio,
    Input,
    Netplay,
    About,
}

/// Settings tab UI state. Just the active sub-tab today — anything
/// configurable lives in `config::Config`, not here, since it has to
/// survive a restart.
#[derive(Default)]
pub struct State {
    pub active_tab: SettingsTab,
    /// When `Some(k)`, the next keyboard/gamepad event captured by
    /// the settings subscription is appended to the bindings list
    /// for `k`. UI displays a "press a key…" hint on the console
    /// screen.
    pub capture_target: Option<input::MappedKey>,
    /// The console key whose bindings the Input pane's screen is
    /// showing — set by clicking a key on the drawn GBA. `None`
    /// (fresh state) shows a "click a button" hint instead.
    pub selected_key: Option<input::MappedKey>,
    /// Cached parsed markdown for the About tab. Lives here
    /// (rather than as a `static`) because `markdown::Content`
    /// is `!Sync`.
    pub about: AboutMarkdown,
    /// Entrance restarted on each section switch — the section
    /// pane slides in vertically, mirroring the sidebar's order
    /// (moving down the list enters from below, moving up from
    /// above) the same way the top tabs mirror their horizontal
    /// order. Owned here (not by the App's screen-enter
    /// machinery) so it also plays inside the in-session settings
    /// modal.
    pub pane_enter: crate::ui::anim::Enter,
    /// Starting vertical offset for `pane_enter` — sign picked
    /// from the direction of travel along the sidebar. The
    /// `Default` of 0.0 is never seen: a direction is always set
    /// before the first entrance starts.
    pub pane_enter_dy: f32,
    /// Live held keys/buttons while the Input pane is on screen out
    /// of a session, fed by the pane's own `InputCapture` wrapper via
    /// [`Message::LiveInput`] — pressing a bound key/button lights up
    /// its chip. Inside the in-session settings modal the highlight
    /// reads the session's `input_held` instead (see [`view`]'s
    /// `session_held`), so this stays untouched there. Reset whenever
    /// the pane leaves the screen (its wrapper unmounts mid-hold and
    /// the releases would never arrive).
    pub held: input::HeldState,
    /// Graphics, Manual mode: the configuration whose screen settings
    /// are shown (its index in `config::DsLayoutKey::ALL`).
    pub place_key: usize,
    /// Graphics, Manual mode: screen place boxes as typed, while what is
    /// typed isn't (yet) a number the place takes.
    pub place_drafts: std::collections::HashMap<PlaceBox, String>,
    /// Graphics: the seconds before the mouse hides, as typed ("2." on
    /// the way to "2.5").
    pub hide_mouse_draft: Option<String>,
}

/// One screen place box in Graphics' Manual mode: the Custom layout's
/// index, the console, the screen (or Hybrid mode's large copy), and
/// which number.
pub type PlaceBox = (
    usize,
    usize,
    crate::platform::video::ds_layout::Spot,
    crate::ui::layout_editor::PlaceField,
);

impl State {
    /// The configuration Manual mode shows.
    pub fn ds_key(&self) -> crate::config::DsLayoutKey {
        crate::config::DsLayoutKey::ALL[self.place_key.min(crate::config::DsLayoutKey::ALL.len() - 1)]
    }

    /// Settings opens anew: at its first section, not the one it was
    /// left on (owner, 2026-12-29). A binding left waiting for its key
    /// stops waiting, or the next key pressed on any section would be
    /// bound to it.
    pub fn reopen(&mut self) {
        self.active_tab = SettingsTab::default();
        self.pane_enter = Default::default();
        self.capture_target = None;
        self.held = Default::default();
    }

    /// Apply a settings message to local UI state. Returns the
    /// [`Effect`] the caller performs; `None` for purely-local navigation
    /// like TabSelected.
    pub fn update(&mut self, msg: Message) -> Option<Effect> {
        match msg {
            Message::OpenUrl(url) => Some(Effect::OpenUrl(url)),
            Message::OpenDataFolderPicker => Some(Effect::PickDataFolder),
            Message::OpenDataFolder => Some(Effect::OpenDataFolder),
            Message::UpdateNow => Some(Effect::InstallUpdate),
            Message::ReloadModList => Some(Effect::ReloadModList),
            Message::EditScreenLayout => Some(Effect::EditScreenLayout),
            msg => self.change(msg).map(Effect::Change),
        }
    }

    /// The preference a message changes, if any, after applying its
    /// local UI state.
    fn change(&mut self, msg: Message) -> Option<ConfigChange> {
        match msg {
            Message::TabSelected(t) => {
                if self.active_tab != t {
                    // The sidebar lists sections in declaration
                    // order, so the discriminants double as
                    // positions: moving down brings the pane in
                    // from below, moving up from above.
                    self.pane_enter_dy = if (t as u8) > (self.active_tab as u8) {
                        32.0
                    } else {
                        -32.0
                    };
                    self.active_tab = t;
                    self.pane_enter.start(iced::time::Instant::now());
                    // Leaving the Input pane unmounts its capture
                    // wrapper mid-hold; drop the held set so nothing
                    // shows stale-lit on the way back.
                    self.held = Default::default();
                }
                None
            }
            Message::LanguageSelected(l) => Some(ConfigChange::Language(l)),
            Message::NicknameChanged(s) => Some(ConfigChange::Nickname(s)),
            Message::ToggleStreamerMode(b) => Some(ConfigChange::StreamerMode(b)),
            Message::ToggleShowFirstLaunch(b) => Some(ConfigChange::ShowFirstLaunch(b)),
            Message::MatchmakingEndpointChanged(s) => Some(ConfigChange::MatchmakingEndpoint(s)),
            Message::SpectateEndpointChanged(s) => Some(ConfigChange::SpectateEndpoint(s)),
            Message::RelayModeChanged(m) => Some(ConfigChange::RelayMode(m)),
            Message::ToggleShowOpponentSetup(b) => Some(ConfigChange::ShowOpponentSetup(b)),
            Message::ToggleSf3DirectInput(b) => Some(ConfigChange::Sf3DirectInput(b)),
            Message::ToggleSf3Sim14(b) => Some(ConfigChange::Sf3Sim14(b)),
            Message::ToggleSf3SoloInput(b) => Some(ConfigChange::Sf3SoloInput(b)),
            Message::ToggleHoldGuessed(b) => Some(ConfigChange::HoldGuessed(b)),
            Message::ModListChanged(s) => Some(ConfigChange::ModList(s)),
            // Effects, taken by `update` before this.
            Message::OpenDataFolderPicker
            | Message::OpenDataFolder
            | Message::UpdateNow
            | Message::OpenUrl(_)
            | Message::ReloadModList
            | Message::EditScreenLayout => None,
            Message::DataFolderPicked(Some(path)) => Some(ConfigChange::DataPath(path)),
            // Dialog dismissed — nothing to change.
            Message::DataFolderPicked(None) => None,
            Message::VideoFilterChanged(s) => Some(ConfigChange::VideoFilter(s)),
            Message::ToggleFractionalScaling(b) => Some(ConfigChange::FractionalScaling(b)),
            Message::DsDisplayChanged(d) => Some(ConfigChange::DsDisplay(d)),
            Message::DsCustomSizeChanged(top, s) => Some(ConfigChange::DsCustomSize(top, s)),
            Message::ToggleDsSwap(b) => Some(ConfigChange::DsSwap(b)),
            Message::ToggleDsSwapEmphasis(b) => Some(ConfigChange::DsSwapEmphasis(b)),
            Message::ToggleDsHybrid(b) => Some(ConfigChange::DsHybrid(b)),
            Message::DsEditModeChanged(m) => Some(ConfigChange::DsEditMode(m)),
            Message::DsPlaceKeyPicked(k) => {
                self.place_key = k;
                self.place_drafts.clear();
                Some(ConfigChange::DsShownConfig)
            }
            Message::DsPlaceTyped(place, s) => {
                use crate::ui::layout_editor::PlaceField;
                // Digits, and one point (sizes with Fractional scaling
                // are checked when applied).
                let mut point = place.3 != PlaceField::Size;
                let s: String = s
                    .chars()
                    .filter(|c| c.is_ascii_digit() || (*c == '.' && !std::mem::replace(&mut point, true)))
                    .collect();
                let value = s.trim().parse::<f32>().ok().filter(|v| v.is_finite());
                self.place_drafts.insert(place, s);
                value.map(|v| ConfigChange::DsPlace(place, v))
            }
            Message::ToggleDsFilter(b) => Some(ConfigChange::DsFilter(b)),
            Message::DsRenderingChanged(r) => Some(ConfigChange::DsRendering(r)),
            Message::ToggleDsHiresCoordinates(b) => Some(ConfigChange::DsHiresCoordinates(b)),
            Message::ToggleDsBetterPolygons(b) => Some(ConfigChange::DsBetterPolygons(b)),
            Message::ToggleVsync(b) => Some(ConfigChange::Vsync(b)),
            Message::ToggleFastVsync(b) => Some(ConfigChange::FastVsync(b)),
            Message::ToggleNetgraphMovesScreen(b) => Some(ConfigChange::NetgraphMovesScreen(b)),
            Message::ToggleHideNetgraph(b) => Some(ConfigChange::HideNetgraph(b)),
            Message::ToggleHideMouse(b) => {
                self.hide_mouse_draft = None;
                Some(ConfigChange::HideMouse(b))
            }
            Message::HideMouseTyped(s) => {
                // Digits and one point (a comma counts as one).
                let mut point = false;
                let s: String = s
                    .chars()
                    .map(|c| if c == ',' { '.' } else { c })
                    .filter(|c| c.is_ascii_digit() || (*c == '.' && !std::mem::replace(&mut point, true)))
                    .take(5)
                    .collect();
                // What isn't a time leaves the last one in place.
                let seconds = s
                    .parse()
                    .ok()
                    .filter(|n| *n > 0.0 && *n <= crate::config::MAX_HIDE_MOUSE_SECONDS);
                self.hide_mouse_draft = Some(s);
                seconds.map(ConfigChange::HideMouseSeconds)
            }
            Message::ToggleShowFps(b) => Some(ConfigChange::ShowFps(b)),
            Message::GameWindowChanged(g) => Some(ConfigChange::GameWindow(g)),
            Message::ToggleFullscreen(b) => Some(ConfigChange::Fullscreen(b)),
            Message::ResolutionChanged((w, h)) => Some(ConfigChange::Resolution(w, h)),
            Message::UiScaleChanged(s) => Some(ConfigChange::UiScale(s)),
            Message::ToggleDisableUpdater(b) => Some(ConfigChange::EnableUpdater(!b)),
            Message::ToggleAllowPrereleaseUpgrades(b) => Some(ConfigChange::AllowPrereleaseUpgrades(b)),
            Message::VolumeChanged(v) => Some(ConfigChange::Volume(v)),
            Message::ToggleKeepAudioPitch(b) => Some(ConfigChange::KeepAudioPitch(b)),
            Message::ToggleLowLatencyAudio(b) => Some(ConfigChange::LowLatencyAudio(b)),
            Message::ToggleSf3NoBattleMusic(b) => Some(ConfigChange::Sf3NoBattleMusic(b)),
            Message::ThemeChanged(t) => Some(ConfigChange::Theme(t)),
            Message::AccentChanged(a) => Some(ConfigChange::Accent(a)),
            Message::FirmwareColorChanged(color) => Some(ConfigChange::FirmwareColor(color)),
            Message::BindingSlotSelected(k) => {
                // Clicking a console key retargets the screen; any
                // in-flight capture is dropped rather than silently
                // rebound to the newly-selected key.
                self.selected_key = Some(k);
                self.capture_target = None;
                None
            }
            Message::BindingCaptureStart(k) => {
                self.capture_target = Some(k);
                None
            }
            Message::BindingCaptureCancel => {
                self.capture_target = None;
                None
            }
            Message::BindingCaptured(p) => {
                let target = self.capture_target.take()?;
                Some(ConfigChange::AddInputBinding(target, p))
            }
            Message::BindingRemove(k, idx) => Some(ConfigChange::RemoveInputBinding(k, idx)),
            Message::BindingsReset => Some(ConfigChange::ResetInputBindings),
            Message::LiveInput(ev) => {
                self.held.apply(&ev);
                None
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_reopens_at_its_first_section() {
        let mut state = State::default();
        state.change(Message::TabSelected(SettingsTab::Input));
        state.capture_target = Some(input::MappedKey::A);
        state.reopen();
        assert_eq!(state.active_tab, SettingsTab::General);
        assert!(state.capture_target.is_none());
    }

    /// The seconds before the mouse hides are typed a character at a
    /// time: the box keeps what is typed, and only a time is applied.
    #[test]
    fn mouse_seconds_take_decimals() {
        let mut state = State::default();
        for (typed, shown, applied) in [
            ("2.", "2.", Some(2.0)),
            ("2.5", "2.5", Some(2.5)),
            ("0,5", "0.5", Some(0.5)),
            ("", "", None),
            ("0", "0", None),
            ("1.2.5s", "1.25", Some(1.25)),
            ("500", "500", None),
        ] {
            let got = match state.change(Message::HideMouseTyped(typed.into())) {
                Some(ConfigChange::HideMouseSeconds(n)) => Some(n),
                None => None,
                other => panic!("{other:?}"),
            };
            assert_eq!(got, applied, "{typed}");
            assert_eq!(state.hide_mouse_draft.as_deref(), Some(shown));
        }
    }
}
