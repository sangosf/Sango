//! [`Config`] itself: every field, in the order `config.json` lists
//! them, and what a fresh install has.

use super::fields::{de_frame_delay, de_language, de_nickname, de_opponent_view, default_language, ser_language};
use super::*;
use crate::platform::video::ds_layout;
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Config {
    #[serde(flatten)]
    pub library: sango_library::config::Config,

    #[serde(deserialize_with = "de_nickname")]
    pub nickname: Option<String>,
    /// Settings > General > Other "Show first launch screen": when on,
    /// the first-launch setup screen shows again on top of an existing
    /// config (for testing it). Passing that screen turns it back off.
    /// A config with no nickname shows the screen regardless.
    pub show_first_launch: bool,
    #[serde(serialize_with = "ser_language", deserialize_with = "de_language")]
    pub language: unic_langid::LanguageIdentifier,
    pub streamer_mode: bool,
    pub theme: ThemeMode,
    pub accent: AccentColor,
    pub firmware_color: Option<u8>,
    /// When `true`, a URL mod list is fetched again every 15 minutes
    /// (with the packages it names that aren't here yet). Defaults to
    /// true; off leaves the fetch at startup and on Reload / Rescan.
    /// The name is from Tango's patch autoupdater, kept so config
    /// files keep their setting.
    pub enable_patch_autoupdate: bool,
    /// GPU upscale effect applied to the emulator frame while it's
    /// drawn (the native frame is uploaded once and magnified in the
    /// fragment shader). Empty = nearest-neighbor pass-through
    /// (default). Other values: "hq2x", "hq3x", "hq4x", "mmpx".
    /// See `video::framebuffer::EFFECTS`.
    pub video_filter: String,
    /// When true, the emulator frame uses the full fractional
    /// scale that fits the window. Default (false) snaps to the
    /// largest whole-integer multiple of the source texture so
    /// every source pixel maps to the same host-pixel count —
    /// no bilinear shimmer at non-integer scales.
    pub fractional_scaling: bool,
    /// How a DS game's screens are laid out in the emulator pane.
    /// Applied at draw time, so changing it mid-session re-lays the pane
    /// out immediately. Ignored for single-screen consoles.
    pub ds_display: DsDisplay,
    /// The other configurations' screen settings (Replays, Replays with
    /// both consoles, Live spectating, Live spectating with both
    /// consoles; see [`DsLayoutKey::stored`]); `None` while one still
    /// follows Playing's (both consoles with Emphasize top).
    pub ds_display_for: [Option<DsDisplay>; 4],
    /// Live spectating's two with both bottom screens hidden (one
    /// console, both); `None` while one still follows the same without
    /// ([`DsLayoutKey::follows`]). Apart from [`Self::ds_display_for`],
    /// whose length older builds read exactly (an unknown key they
    /// skip). The second is only read from older builds now (see
    /// [`Self::ds_display_joint`]).
    pub ds_display_hidden: [Option<DsDisplay>; 2],
    /// Both consoles' top screens as one console's two
    /// ([`DsLayoutKey::joint`]): their own settings, `None` while they
    /// follow. Apart from `ds_display_hidden[1]`, where older builds
    /// kept a copy of the settings with both bottom screens shown, read
    /// only while this is unset (see [`older_joint`]).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ds_display_joint: Option<DsDisplay>,
    /// The Custom sizing's size multipliers as typed; each valid edit
    /// sets [`DsDisplay::custom_top`] / `custom_bottom`.
    pub ds_custom_top: String,
    pub ds_custom_bottom: String,
    /// Settings > Graphics: the screens set up with rows of settings or
    /// in the screens editor.
    pub ds_edit_mode: DsEditMode,
    /// How a DS's picture is rendered for display (melonDS's video
    /// settings). Applied live to the presented console.
    pub ds_rendering: DsRendering,
    /// The same choice for watching a replay, apart from the one above:
    /// set from the replay player's bar.
    pub replay_view_rendering: DsRendering,
    /// The same choice for rendering a replay to video (the Render
    /// popover and the player's clip export).
    pub replay_export_rendering: DsRendering,
    /// The exported video's size and screen arrangement.
    pub replay_export_layout: ReplayExportLayout,
    /// The export's output scale: 0 writes raw video (RGB24 + PCM),
    /// 1 to 10 an MP4 at that whole multiple of the screens' size. With
    /// a set video size, only the raw-or-MP4 half of it counts.
    pub replay_export_scale: u8,
    /// The MP4 encoder's quality, speed and colour choices (a raw render
    /// ignores them).
    pub replay_export_encoding: sango_replay_renderer::Encoding,
    /// Draw the input display into exported videos.
    pub replay_export_inputs: bool,
    /// Which players' pads exported videos show, by player number
    /// (player 1, player 2). The export's own pick, apart from the
    /// viewer's [`Self::replay_input_players`].
    pub replay_export_input_players: [bool; 2],
    /// Play open custom screens at 2x in exported videos.
    pub replay_export_custom_speedup: bool,
    /// Leave the battle music out of exported videos (Star Force 3).
    /// The video's own choice, whatever the app's "Mute battle music".
    pub replay_export_no_battle_music: bool,
    /// The Export page shows every setting ("Advanced mode"), not only
    /// the few most changed.
    pub replay_export_advanced: bool,
    /// Cut the Custom Screens out of exported videos.
    pub replay_export_skip_custom: SkipCustomScreen,
    /// Draw the POV indicator (who is on which screens) into exported
    /// videos, where the replay viewer has its card.
    pub replay_export_pov: bool,
    /// Where exported videos put the input display's pads (shown player
    /// first) and the POV indicator, as shares of the video, dragged in
    /// the Export page's preview. `None` follows the replay viewer's
    /// spot ([`Self::replay_input_pads`], [`Self::replay_pov_place`]).
    pub replay_export_pads: [Option<PadPlace>; 2],
    pub replay_export_pov_place: Option<PadPlace>,
    /// The sound of exported videos showing both players' consoles: the
    /// shown player's, both mixed, or a track each. A video of one
    /// console always has that console's sound.
    pub replay_export_audio: sango_replay_renderer::ExportAudio,
    /// Where the input display's pads are, shown player first; `None`
    /// is the default spot (bottom left / bottom right).
    pub replay_input_pads: [Option<PadPlace>; 2],
    /// Which players' pads the viewer's input display shows, by player
    /// number (player 1, player 2).
    pub replay_input_players: [bool; 2],
    /// Present in step with the display's refresh. Taken when the window
    /// is created, so a change applies after a restart.
    pub vsync: bool,
    /// With VSync on, present with one frame in flight instead of two:
    /// VSync's delay down to what it is without, at the cost of the
    /// window waiting on a busy GPU. Taken with `vsync`, at the start.
    pub fast_vsync: bool,
    /// When true, the PvP telemetry bar (the netgraph) takes its height
    /// off the bottom of the game region only, moving the game screen up.
    /// Default (false) keeps the same space free at the top so the screen
    /// stays centred.
    pub netgraph_moves_screen: bool,
    /// Hide the PvP telemetry bar during matches.
    pub hide_netgraph: bool,
    /// Hide the mouse cursor over the game once it has sat still for
    /// `hide_mouse_seconds`, along with the floating controls.
    pub hide_mouse: bool,
    /// More than 0, up to [`MAX_HIDE_MOUSE_SECONDS`].
    pub hide_mouse_seconds: f32,
    /// Show the frames per second the game screen gets, in a corner of
    /// every session.
    pub show_fps: bool,
    /// Where the game is drawn during a session.
    pub game_window: GameWindow,
    /// The game windows' places: one-window mode and the top screen's
    /// window use the first, the bottom screen's window the second.
    pub game_window_places: [GameWindowPlace; 2],
    /// The Debug tab shows in the top bar. Turned on and off by clicking
    /// the logo 7 times, then searching "debug" in the Play tab.
    pub show_debug_tab: bool,
    /// Debug tab: the netgraph's network conditions flyout, for testing
    /// bad connections on purpose.
    pub net_sim_tester: bool,
    /// Debug tab: a replay opened shows as the match its player played:
    /// the match screen and netgraph (made up from the network conditions
    /// tester), for trailer footage.
    pub replay_as_match: bool,
    /// Debug tab: the Spectate tab named "????????" in the top bar, and
    /// Live spectating "???? ??????????" in the screen settings, so
    /// trailer footage doesn't give the feature away.
    pub hide_spectate_name: bool,
    /// Settings > Netplay: Star Force 3 matches on sim 14 instead of
    /// sim 15 (longer CPU slices). Both players must agree. A config
    /// from when sim 14 was the default has the opposite `sf3_sim15`,
    /// which is ignored: everyone starts on sim 15.
    pub sf3_sim14: bool,
    /// Settings > Netplay: in a match, show the frame before instead of one that
    /// may show a guessed opponent input (late input only).
    pub hold_guessed_frames: bool,
    /// When true, replay playback shows the input display overlay:
    /// one pad chip per side with the recorded buttons lit at the
    /// playhead. Toggled from the replay transport bar.
    pub show_replay_inputs: bool,
    /// When true, replay playback (and a live match being watched)
    /// shows the card naming whose view is on each screen. Toggled from
    /// the transport bar.
    pub show_replay_pov: bool,
    /// Where that card was dragged; `None` is its default spot (top left).
    pub replay_pov_place: Option<PadPlace>,
    /// How replay playback and training present the opponent's screen.
    /// The renderer only runs while this is not [`OpponentView::Off`].
    /// `show_opponent_pip` is the pre-menu field name and remains a read
    /// alias so existing configs migrate in place.
    #[serde(alias = "show_opponent_pip", deserialize_with = "de_opponent_view")]
    pub opponent_view: OpponentView,
    /// The same, for watching a live match: its own, stacked vertically
    /// by default (both players at once).
    #[serde(deserialize_with = "de_opponent_view")]
    pub live_opponent_view: OpponentView,
    /// Width in logical pixels of each PvP setup drawer, `[self,
    /// opponent]`. Dragged from the drawer's inner edge during a match
    /// and persisted on release, so the next one opens the panes where
    /// the user left them.
    pub pvp_setup_pane_widths: [f32; 2],
    /// When true, the self-updater (`updater::Updater`) runs in
    /// the background and downloads any newer GitHub release.
    /// Toggle takes effect immediately via Settings; downloaded
    /// updates are applied on the next launch (or via the
    /// "Update Now" button in About).
    pub enable_updater: bool,
    /// When true, the updater treats prereleases (semver pre
    /// segment, or GitHub-marked) as upgrade candidates.
    /// Sampled once at start; toggling requires a restart.
    pub allow_prerelease_upgrades: bool,
    /// Last unmaximized window size (logical pixels). Used as the
    /// `iced::window::Settings::size` at startup so the window comes
    /// back at the size the user left it. Updated on every Resized
    /// event *only* when the window isn't currently maximized — so
    /// maximizing + closing doesn't overwrite the restore size with
    /// the screen dimensions.
    pub last_window_size: Option<(f32, f32)>,
    /// Whether the window was maximized at last shutdown. Used to set
    /// `iced::window::Settings::maximized` at startup.
    pub last_window_maximized: bool,
    /// Safe mode for the geometry above: written just before the window
    /// is built with it, cleared as soon as the window opens. Finding it
    /// still set at startup means the previous launch died on the way to
    /// its first frame — which a restored size can cause. The saved size
    /// is *logical*, so the surface it asks for is that size times the
    /// DPI scale of whatever monitor the window lands on: a window sized
    /// on a 4K screen at 100% asks for an 8700×6672 surface when it
    /// reopens on a 300%-scaled panel, past the 8192 px maximum texture
    /// dimension, and `Surface::configure` answers that with a panic
    /// rather than an error. Which monitor that will be is unknowable
    /// before the window exists, so instead we notice the crash after
    /// the fact and drop the geometry instead of looping on it.
    pub window_geometry_unverified: bool,
    /// Last *fullscreen* window position (logical pixels) — the
    /// monitor origin the window parks at while fullscreen. Updated on
    /// Moved events only while fullscreen, and restored as the startup
    /// position only for a fullscreen relaunch, so it puts a fullscreen
    /// Tango back on the right monitor. Windowed positions are not
    /// persisted: restoring an exact x/y is janky on multi-monitor
    /// setups (saved coords can land off-screen or on the wrong
    /// display).
    pub last_window_position: Option<(f32, f32)>,
    /// Whether the app should launch (and stay) in fullscreen. The
    /// graphics-settings toggle calls `iced::window::set_mode` live;
    /// this value persists the user's choice across restarts.
    pub fullscreen: bool,
    /// Global UI scale factor, fed to `iced::application().scale_factor`.
    /// `1.0` = native; higher values enlarge every widget uniformly.
    /// Independent of the OS DPI scale — multiplies on top of it.
    pub ui_scale: f32,

    /// Master output volume in `[0.0, 1.0]`. Multiplied into each
    /// audio sample by the frontend's audio binder; takes effect on
    /// the next buffer fill.
    pub volume: f32,
    /// Keep the music's pitch when playback runs at another speed
    /// (replay speeds, fast-forward, a sim that can't keep up): time
    /// stretched instead of pitched up or down.
    pub keep_audio_pitch: bool,
    /// Hold a smaller sound queue in single player and training: sound
    /// ~25 ms sooner, but a gap on any tick that runs ~15 ms late.
    pub low_latency_audio: bool,
    /// Star Force 3: leave the battle music out of what this PC plays, in
    /// matches, training and replays (the consoles still play it, so it
    /// changes nothing for the opponent). Live.
    pub sf3_no_battle_music: bool,
    /// Local frame delay in frames for PvP — how far behind the live
    /// netcode frontier the display core renders. Purely local (not negotiated
    /// with the peer); snapshotted into the match at start.
    #[serde(deserialize_with = "de_frame_delay")]
    pub frame_delay: u32,
    /// Relay (TURN) usage policy for matchmaking connections. See
    /// [`RelayMode`]. Sampled at connect time.
    pub relay_mode: RelayMode,
    /// Last "blind my setup from the opponent" choice made in the
    /// netplay lobby. Seeded into `LobbyState::blind_setup` at connect
    /// time so the checkbox comes back the way the user last left it;
    /// each lobby remains independently toggleable thereafter. Blind
    /// (Reveal setup off) until the user picks otherwise.
    pub last_blind_setup: bool,
    /// Spectate tab: "Don't allow spectators" (keeps this player's
    /// matches out of the public list; they can still be watched with
    /// their code), and what viewers may see of this player's screens
    /// without and with this player's password (see
    /// `sango_net_protocol::control::Spectators`). The password itself
    /// is made fresh for every match, so it isn't stored.
    pub spectate_dont_allow: bool,
    pub spectate_public_preset: sango_net_protocol::control::SpectatorPreset,
    pub spectate_password_preset: sango_net_protocol::control::SpectatorPreset,
    /// What spectators without the password see, item by item
    /// (`sango_match::spectator` bits): set by the preset, then each
    /// advanced toggle. `None`: the preset's.
    pub spectate_public_shown: Option<u32>,
    /// The same for spectators with the password. `None`: the password
    /// preset's.
    pub spectate_password_shown: Option<u32>,
    /// Watching: a player's hidden Noise number shows as its range
    /// ("<50%", "<200%", ">200%") rather than question marks. Replaced
    /// by `spectate_hidden_noise`, which starts from it.
    pub spectate_noise_ranges: bool,
    /// Watching: what stands where a hidden Noise number would.
    pub spectate_hidden_noise: Option<sango_match::spectator::HiddenNoise>,
    /// Slide the opponent's setup drawer open automatically at PvP
    /// match start (when they haven't blinded their setup). Off, the
    /// drawer starts closed and the edge handle is the invitation.
    /// Sampled once when the session is installed; the drawer stays
    /// freely toggleable afterwards.
    pub show_opponent_setup: bool,

    /// Star Force 3: feed both players' buttons straight into the
    /// battle, skipping the game's own two-frame wireless input delay.
    /// Both players must have the same setting. Applied at launch and
    /// on change, for matches started afterwards.
    pub sf3_direct_input: bool,

    /// Star Force 3 in single player: boot with the "Faster battle input"
    /// edit, so a local battle acts on this frame's buttons instead of
    /// last frame's. Sampled when a single-player session starts.
    pub sf3_solo_input: bool,

    /// User-editable input bindings (keyboard + gamepad). See
    /// [`crate::platform::input::Mapping::default`] for the
    /// out-of-the-box layout. Each GBA key can have multiple bindings.
    pub input_mapping: crate::platform::input::Mapping,

    /// Replay-viewer preference: temporarily run at least 2× while either
    /// player is in the custom screen.
    pub replay_custom_screen_speedup: bool,

    /// Replay-viewer preference: when a queued replay finishes, start the
    /// next one automatically. Off leaves the finished replay parked on its
    /// last frame; the skip button still advances by hand.
    pub replay_autoplay_queue: bool,
    /// Per package name: the newest version whose README or changes the
    /// player was shown on picking it, and whether they asked not to be
    /// shown them again ("Don't show again").
    pub package_notes: std::collections::BTreeMap<String, PackageNotes>,
}

/// What a package's README / CHANGELOG popup remembers (see
/// [`Config::package_notes`]).
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct PackageNotes {
    pub seen: Option<semver::Version>,
    pub silenced: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            library: sango_library::config::Config::default(),
            nickname: None,
            show_first_launch: false,
            language: default_language(),
            streamer_mode: false,
            theme: ThemeMode::default(),
            accent: AccentColor::GutsManYellow,
            firmware_color: None,
            enable_patch_autoupdate: true,
            video_filter: String::new(),
            fractional_scaling: false,
            ds_display: DsDisplay {
                layout: ds_layout::LayoutType::Horizontal,
                gap: 8,
                sizing: ds_layout::Sizing::EmphasizeTop,
                ..DsDisplay::default()
            },
            ds_display_for: [None; 4],
            ds_display_hidden: [None; 2],
            ds_display_joint: None,
            ds_custom_top: "5".to_string(),
            ds_custom_bottom: "2".to_string(),
            ds_edit_mode: DsEditMode::Interactive,
            ds_rendering: DsRendering::default(),
            replay_view_rendering: DsRendering::default(),
            replay_export_rendering: DsRendering::default(),
            replay_export_layout: ReplayExportLayout::default(),
            replay_export_scale: default_replay_export_scale(),
            replay_export_encoding: Default::default(),
            replay_export_inputs: false,
            replay_export_input_players: [true; 2],
            replay_export_custom_speedup: false,
            replay_export_no_battle_music: false,
            replay_export_advanced: false,
            replay_export_skip_custom: SkipCustomScreen::default(),
            replay_export_pov: false,
            replay_export_pads: [None; 2],
            replay_export_pov_place: None,
            replay_export_audio: Default::default(),
            replay_input_pads: [None; 2],
            replay_input_players: [true; 2],
            vsync: false,
            netgraph_moves_screen: false,
            hide_netgraph: false,
            hide_mouse: true,
            hide_mouse_seconds: 2.0,
            show_debug_tab: false,
            net_sim_tester: false,
            hide_spectate_name: false,
            replay_as_match: false,
            sf3_sim14: false,
            hold_guessed_frames: false,
            show_fps: false,
            game_window: GameWindow::Main,
            game_window_places: Default::default(),
            fast_vsync: false,
            show_replay_inputs: false,
            show_replay_pov: true,
            replay_pov_place: None,
            opponent_view: OpponentView::Off,
            live_opponent_view: OpponentView::StackVertically,
            // 0: the window's default (see the session's drawers).
            pvp_setup_pane_widths: [0.0; 2],
            enable_updater: true,
            allow_prerelease_upgrades: false,
            last_window_size: None,
            last_window_maximized: false,
            window_geometry_unverified: false,
            last_window_position: None,
            fullscreen: true,
            ui_scale: 1.0,
            volume: 1.0,
            keep_audio_pitch: true,
            low_latency_audio: false,
            sf3_no_battle_music: false,
            frame_delay: crate::session::pvp::DEFAULT_FRAME_DELAY,
            relay_mode: RelayMode::default(),
            last_blind_setup: true,
            spectate_dont_allow: false,
            spectate_public_preset: sango_net_protocol::control::Spectators::default().public_preset,
            spectate_password_preset: sango_net_protocol::control::Spectators::default().password_preset,
            spectate_public_shown: None,
            spectate_password_shown: None,
            spectate_noise_ranges: false,
            spectate_hidden_noise: None,
            show_opponent_setup: true,
            sf3_direct_input: true,
            sf3_solo_input: true,
            input_mapping: crate::platform::input::Mapping::default(),
            replay_custom_screen_speedup: false,
            replay_autoplay_queue: true,
            package_notes: std::collections::BTreeMap::new(),
        }
    }
}

impl std::ops::Deref for Config {
    type Target = sango_library::config::Config;
    fn deref(&self) -> &Self::Target {
        &self.library
    }
}

impl std::ops::DerefMut for Config {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.library
    }
}

impl Config {
    pub(crate) fn pick_default_firmware_color(&mut self) -> bool {
        use rand::Rng as _;
        use sango_net_protocol::control::DS_FIRMWARE_COLOR_COUNT;
        if self.firmware_color.is_some_and(|color| color < DS_FIRMWARE_COLOR_COUNT) {
            return false;
        }
        self.firmware_color = Some(rand::thread_rng().gen_range(0..DS_FIRMWARE_COLOR_COUNT));
        true
    }

    /// Whether the first-launch setup screen covers the app: always
    /// before a nickname is set, and again while the Settings tick
    /// asks for it.
    pub fn shows_first_launch(&self) -> bool {
        self.nickname.is_none() || self.show_first_launch
    }
}

/// The longest wait before the mouse hides, melonDS's own.
pub const MAX_HIDE_MOUSE_SECONDS: f32 = 99.0;

impl Config {
    /// How long the mouse sits still before it hides.
    pub fn mouse_hide_delay(&self) -> std::time::Duration {
        std::time::Duration::from_secs_f32(self.hide_mouse_seconds.clamp(0.0, MAX_HIDE_MOUSE_SECONDS))
    }
}
