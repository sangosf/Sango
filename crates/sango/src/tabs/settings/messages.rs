//! The Settings tab's [`Message`]s, the [`ConfigChange`]s the App
//! applies and persists, and the other [`Effect`]s it hands the App.

use super::*;

#[derive(Debug, Clone)]
pub enum Message {
    TabSelected(SettingsTab),
    LanguageSelected(LanguageIdentifier),
    NicknameChanged(String),
    ToggleStreamerMode(bool),
    ToggleShowFirstLaunch(bool),
    MatchmakingEndpointChanged(String),
    SpectateEndpointChanged(String),
    /// Relay (TURN) usage policy picked: auto / always / never.
    /// Sampled at the next Connect; doesn't affect an in-flight
    /// connection.
    RelayModeChanged(config::RelayMode),
    /// "Show opponent's setup at match start" checkbox toggled.
    /// Persisted to `config.show_opponent_setup`; sampled when the
    /// next PvP session is installed.
    ToggleShowOpponentSetup(bool),
    /// "Star Force 3: direct input" toggled. Persisted to
    /// `config.sf3_direct_input`; applies to matches started afterwards.
    ToggleSf3DirectInput(bool),
    /// "Sim 14" toggled. Persisted to `config.sf3_sim14`; applies to
    /// matches started afterwards.
    ToggleSf3Sim14(bool),
    /// "Remove Game default Input Delay in single player" toggled.
    /// Persisted to `config.sf3_solo_input`; applies to single-player
    /// sessions started afterwards.
    ToggleSf3SoloInput(bool),
    /// "Hold back frames that may show a guessed input" toggled.
    /// Persisted to `config.hold_guessed_frames`; takes effect in a
    /// running match too.
    ToggleHoldGuessed(bool),
    /// The Sango mod list setting (a path or a URL; blank = local).
    ModListChanged(String),
    /// Read the mod list again (fetching it first when it's a URL).
    ReloadModList,
    /// "Change…" clicked next to the data folder. The App intercepts this
    /// (before `State::update`) to open an async folder picker, which comes
    /// back as `DataFolderPicked`.
    OpenDataFolderPicker,
    /// "Open folder" clicked next to the data folder: show it in the
    /// system's file manager.
    OpenDataFolder,
    /// Folder picker resolved: `Some(path)` if the user chose one, `None` if
    /// they dismissed it.
    DataFolderPicked(Option<std::path::PathBuf>),
    VideoFilterChanged(String),
    ToggleFractionalScaling(bool),
    /// A DS screen layout setting changed (the whole set, with it).
    /// Applied at draw time, so an active session re-lays out
    /// immediately.
    DsDisplayChanged(config::DsDisplay),
    /// A Custom sizing multiplier as typed: the top screen's or not.
    DsCustomSizeChanged(bool, String),
    /// "Open screens editor": the screens editor, over the whole window.
    EditScreenLayout,
    /// Screens set up with rows of settings or in the screens editor.
    DsEditModeChanged(config::DsEditMode),
    /// Manual mode: the Custom layout whose places are typed.
    DsPlaceKeyPicked(usize),
    /// Manual mode: a screen place box as typed.
    DsPlaceTyped(PlaceBox, String),
    /// The DS layout's swap toggle.
    ToggleDsSwap(bool),
    /// The DS layout's "Swap screen emphasis" toggle.
    ToggleDsSwapEmphasis(bool),
    /// "Hybrid mode".
    ToggleDsHybrid(bool),
    /// "Screen filtering".
    ToggleDsFilter(bool),
    /// A DS rendering setting changed (the whole set, with it).
    DsRenderingChanged(config::DsRendering),
    ToggleDsHiresCoordinates(bool),
    ToggleDsBetterPolygons(bool),
    /// VSync, applied at the next start.
    ToggleVsync(bool),
    /// Fast VSync, applied at the next start.
    ToggleFastVsync(bool),
    ToggleNetgraphMovesScreen(bool),
    ToggleHideNetgraph(bool),
    ToggleHideMouse(bool),
    /// The seconds before the mouse hides, as typed.
    HideMouseTyped(String),
    ToggleShowFps(bool),
    GameWindowChanged(crate::config::GameWindow),
    ToggleFullscreen(bool),
    /// New windowed size picked, as `(width, height)`.
    ResolutionChanged((f32, f32)),
    UiScaleChanged(f32),
    /// Ticked = no automatic updates (`enable_updater` off).
    ToggleDisableUpdater(bool),
    ToggleAllowPrereleaseUpgrades(bool),
    VolumeChanged(f32),
    ToggleKeepAudioPitch(bool),
    ToggleLowLatencyAudio(bool),
    ToggleSf3NoBattleMusic(bool),
    /// User clicked "Update Now" on the About panel. App's
    /// settings handler calls `updater.finish_update()` which
    /// hands off to the installer + exits the process.
    UpdateNow,
    ThemeChanged(config::ThemeMode),
    AccentChanged(config::AccentColor),
    FirmwareColorChanged(u8),
    /// User clicked key `k` on the drawn console — the screen
    /// switches to showing its bindings.
    BindingSlotSelected(input::MappedKey),
    /// User clicked "Add binding" for `k`. The next key/button
    /// event captured by the settings subscription is appended.
    BindingCaptureStart(input::MappedKey),
    /// User clicked × to abort the current capture.
    BindingCaptureCancel,
    /// Settings subscription saw an input event while
    /// `capture_target.is_some()`. Append + clear the target.
    BindingCaptured(input::PhysicalInput),
    /// User clicked Remove on the Nth binding for `k`.
    BindingRemove(input::MappedKey, usize),
    /// User clicked Reset to defaults.
    BindingsReset,
    /// Raw key/button/axis event seen by the Input pane's capture
    /// wrapper while NOT rebinding — folded into [`State::held`] for
    /// the live binding-chip highlight.
    LiveInput(input::Event),
    /// User clicked an external link in the About panel — an
    /// [`Effect::OpenUrl`]. `String` (not `&'static str`) so the
    /// iced markdown widget can pass its parsed `Uri` straight
    /// in via `.map(Message::OpenUrl)`.
    OpenUrl(String),
}

/// Messages the settings panel emits that affect persisted
/// config — used by App's update handler to apply to its
/// `config::Config` and call `persist_config()`. The TabSelected
/// variant is handled internally and never appears here.
#[derive(Debug, Clone)]
pub enum ConfigChange {
    Language(LanguageIdentifier),
    Nickname(String),
    StreamerMode(bool),
    ShowFirstLaunch(bool),
    MatchmakingEndpoint(String),
    SpectateEndpoint(String),
    RelayMode(config::RelayMode),
    ShowOpponentSetup(bool),
    Sf3DirectInput(bool),
    Sf3Sim14(bool),
    Sf3SoloInput(bool),
    HoldGuessed(bool),
    ModList(String),
    /// New root data folder picked. The App points `config.data_path` at it,
    /// creates the standard subfolders and re-scans.
    DataPath(std::path::PathBuf),
    VideoFilter(String),
    FractionalScaling(bool),
    DsDisplay(config::DsDisplay),
    /// A Custom sizing multiplier as typed (the top screen's or not);
    /// applied when it parses.
    DsCustomSize(bool, String),
    DsSwap(bool),
    DsSwapEmphasis(bool),
    DsHybrid(bool),
    DsEditMode(config::DsEditMode),
    /// A screen's place in a Custom layout, typed: its box and number.
    DsPlace(PlaceBox, f32),
    /// Another configuration picked in Manual mode.
    DsShownConfig,
    DsFilter(bool),
    DsRendering(config::DsRendering),
    DsHiresCoordinates(bool),
    DsBetterPolygons(bool),
    Vsync(bool),
    FastVsync(bool),
    NetgraphMovesScreen(bool),
    HideNetgraph(bool),
    HideMouse(bool),
    HideMouseSeconds(f32),
    ShowFps(bool),
    GameWindow(crate::config::GameWindow),
    Fullscreen(bool),
    Resolution(f32, f32),
    UiScale(f32),
    EnableUpdater(bool),
    AllowPrereleaseUpgrades(bool),
    Volume(f32),
    KeepAudioPitch(bool),
    LowLatencyAudio(bool),
    Sf3NoBattleMusic(bool),
    Theme(config::ThemeMode),
    Accent(config::AccentColor),
    FirmwareColor(u8),
    AddInputBinding(input::MappedKey, input::PhysicalInput),
    RemoveInputBinding(input::MappedKey, usize),
    ResetInputBindings,
}

/// What a settings message asks of the application.
#[derive(Debug)]
pub enum Effect {
    /// A preference to apply and persist.
    Change(ConfigChange),
    /// Open an external link from the About panel.
    OpenUrl(String),
    /// Ask for a new data folder with the native folder picker; the
    /// answer comes back as [`Message::DataFolderPicked`].
    PickDataFolder,
    /// Show the data folder in the system's file manager.
    OpenDataFolder,
    /// Install the downloaded update, which exits the process on success.
    InstallUpdate,
    /// Read the mod list again.
    ReloadModList,
    /// Open the screen layout editor.
    EditScreenLayout,
}
