# Window
# Endonym for this locale; shown in the language picker.
LANGUAGE = English

window-title = Sango
# Tooltip on the top bar's close button (fullscreen only).
window-quit = Exit Sango

# Crash handler dialogs (parent process)
crash = Oops, Sango has encountered an error and has crashed!

    When reporting this crash, please include the following log file:

    { $path }
crash-no-log = Oops, Sango has encountered an error and has crashed!

    { $error }

# Discord rich presence
discord-presence-looking = Looking for match
discord-presence-in-single-player = In single player
discord-presence-in-lobby = In lobby
discord-presence-in-progress = Match in progress

# Top-bar tabs
tab-play = Play
tab-replays = Replays
tab-patches = Patches
tab-settings = Settings

# Play selectors
play-no-game = No game selected
play-no-save = Select save

# Save management
save-actions = Save actions
save-open-folder = Open folder
save-duplicate = Duplicate
save-convert = Convert to { $version }…
save-convert-confirm = Convert
save-convert-prompt = Convert { $name } to { $version }? A backup of the save goes to the save-backups folder.
save-rename = Rename
save-delete = Delete
save-rename-confirm = Rename
save-delete-confirm = Delete
save-action-cancel = Cancel
save-delete-prompt = Delete { $name }?
save-delete-file = Delete { $data }
save-copy-file = Copy { $data } to…
save-copy-file-to = Copy { $data } over
save-copy-file-pick = Pick a save…
save-copy-confirm = Copy
save-copy-overwrites = Copying overwrites the existing DATA slot on the save.
save-delete-file-prompt = Delete { $data } of { $name }? A backup of the save goes to the save-backups folder.
save-name-placeholder = New name
save-new = New save
save-new-confirm = Create
save-template-default = (default)
save-template-pick = Pick a template…

# Empty-state hints
empty-scanning-title = Scanning your library…
empty-scanning-body = Reading ROMs, saves and patches.
empty-data-slot-title = { $data } is empty
empty-data-slot-body = This DATA slot has no save data. Pick the other one, or copy one into it from the save actions menu.
empty-no-roms-title = No game ROMs found
empty-no-roms-body = Drop your Mega Man Star Force / Ryuusei no Rockman .nds files into:
play-rom-unclean = This game's ROM ({ $file }) isn't a clean dump. Sango uses it anyway, but it may not match your opponent's copy.
empty-no-saves-title = No save files for this game
empty-no-saves-body = Drop a .sav for this game into:
play-patch-downloading = ↓ …
play-patch-downloading-progress = ↓ { $percent }%
play-patch-download-failed = ↓ failed
play-no-patch = No patch
play-patch-toggle = Use a patch…
play-version-placeholder = —

# Play bottom strip
play-link-code = Link code (leave empty for a random one)
play-link-code-random = Random link code
play-play = Play
play-training = Training
training-pip = Opponent screen
training-opponent-view = Opponent view
opponent-view-off = Off
opponent-view-picture-in-picture = Picture-in-picture
opponent-view-stack-horizontally = Stack horizontally
opponent-view-stack-vertically = Stack vertically
training-swap = Switch sides
play-fight = Fight
play-cancel = Leave
play-status-idle = Enter a link code to start netplay, or leave blank for single-player.
play-status-connecting = Connecting to matchmaking server…
play-status-direct-connecting = Connecting to opponent…
play-status-waiting-opponent = Waiting for opponent…
play-status-negotiating = Negotiating…
play-status-failed = Connection failed: { $error }
play-status-peer-disconnected = The other player left.
play-status-signaling-version-too-old = This version of Sango is too old to play online. Please update Sango.
play-status-signaling-version-too-new = The matchmaking server is out of date for this version of Sango.
play-status-signaling-rejected = The matchmaking server refused the connection: { $reason }
play-status-signaling-unreachable = Couldn't reach the matchmaking server: { $error }
play-status-signaling-failed = Matchmaking failed: { $error }
play-status-peer-connection-failed = Couldn't connect to the other player: { $error }
play-status-negotiate-expected-hello = The other player didn't send the expected handshake.
play-status-negotiate-version-too-old = The other player is running an older version of Sango.
play-status-negotiate-version-too-new = The other player is running a newer version of Sango.
play-status-negotiate-failed = An error occurred during negotiation: { $error }
lobby-waiting = Waiting…
lobby-no-game = (no game selected)
lobby-latency = Ping: { $ms } ms
lobby-latency-direct = Ping (direct): { $ms } ms
lobby-latency-relayed = Ping (relayed): { $ms } ms
lobby-link-code = Link code: { $code }
lobby-direct-host = Hosting on UDP port: { $port }
lobby-direct-connect = Connecting via UDP: { $target }
lobby-handshake = Exchanging settings…
lobby-match-type = Match type
lobby-frame-delay-suggest = Suggest based on ping
lobby-frame-delay-below-hardware = Frame Delay of less than 2 is less than original hardware, not recommended, use at your own risk.
lobby-no-match-types = (no match types for this game)
lobby-pick-game-first = Pick a game first

lobby-compat-ok = Compatible — ready to play.
lobby-compat-missing-game = One side hasn't picked a game.
lobby-compat-missing-rom = The other player's game isn't installed here.
lobby-compat-fetching-patch = Downloading the patch for this match…
lobby-compat-fetching-patch-progress = Downloading the patch for this match… { $percent }%
lobby-compat-patch-failed = Couldn't download the patch for this match
lobby-compat-version-mismatch = Game versions don't match (different patch / ROM).
lobby-compat-sim-too-old = This game's netplay changed since your opponent's version of Sango — they need to update.
lobby-compat-sim-too-new = This game's netplay changed since your version of Sango — you need to update.
lobby-compat-match-mismatch = Match type doesn't match.
lobby-ready = Ready
lobby-unready = Unready
lobby-match-starting = Starting…
lobby-reveal-mine = Reveal setup
lobby-reveal-peer-on = Opponent is revealing their setup.
lobby-reveal-self-on = You are revealing your setup.
session-opponent = Opponent setup
session-self = My setup
session-back-to-session = Back to session
session-build-warning-title = Opponent has an invalid setup
session-build-warning-dismiss = Dismiss setup warning
session-build-warning-show-violations = View violations
session-build-warning-hide-violations = Hide violations
# PvP telemetry deck cell tooltips
session-stat-tps = Tick/s (current/max)
session-stat-skew = Skew
session-stat-lead = Lead
session-stat-depth = Misprediction depth
session-stat-ping = Network latency
# Post-match results screen
session-results-victory = Victory!
session-results-defeat = Defeat
session-results-draw = Draw
session-results-no-contest = Match ended
session-results-disconnected = Opponent disconnected
session-results-no-rounds = The match ended before a round was decided.
session-results-vs = vs { $nickname }
session-results-you = You
session-results-round = Round { $number }
session-results-draws = { $count ->
    [one] 1 round ended in a draw
   *[other] { $count } rounds ended in a draw
}
session-results-watch-replay = Watch replay
session-results-done = Done

# Save view sub-tabs

# Navi pane
navi-style = Style

# Folder pane
save-copy = Copy
copied = Copied!

# Navi pane
navi-id = Navi ID
navi-link-navi = Link Navi
navi-buster = Buster
navi-power-attack = Power Attack
navi-style-unset = (no style)
navicust-parts = Installed parts
navicust-empty = (none installed)

# Navicust editor

# Patch card editor

# Auto Battle Data pane

# Auto Battle Data editor

# Common
save-empty = This save has no data for this view.
play-no-selection = Select a game and a save to inspect.

# Replays
replays-filter-all-games = All games
replays-filter-any-time = Any time
replays-filter-past-day = Past 24 hours
replays-filter-past-week = Past week
replays-filter-past-month = Past month
replays-filter-past-year = Past year
replays-filter-search-placeholder = Search replays…
replays-analyzing = Analyzing replay…
replays-show-incomplete = Show incomplete
replays-direct-marker = (direct)
replays-watch = Watch
replays-watch-missing-rom = Watch (ROM for this game isn't scanned)
replays-export = Render
replays-export-size-range = Each side must be from { $min } to { $max }
replays-hp-graph-hide = Hide HP graph
replays-hp-graph-show = Show HP graph
replays-export-progress = Rendering…
replays-export-cancel = Cancel
replays-export-cancelling = Cancelling…
replays-export-success = Render finished.
replays-export-error = Render failed: { $error }
replays-export-no-rounds = no rounds selected for export
replays-export-open = Open render
replays-export-reset = Reset
replays-export-scale = Output resolution
replays-export-scale-raw = raw
replays-export-size = Video size
replays-export-input-display = Input display
replays-export-input-players-both = Both players
replays-export-input-display-off = Off
replays-export-custom-screen-speedup = 2× speed during custom screen
replays-export-size-fit = Fit the screens
replays-export-size-custom = Custom
replays-export-copy-graphics = Import from Graphics settings
replays-export-twosided = Two-sided
replays-export-rounds = Rounds:
replays-export-setup = Setup
replays-export-rounds-analyzing = Rounds: analyzing the match…
replays-export-save-as = Render and Save as…
playback-close = Close
playback-play = Play
playback-pause = Pause
playback-options = Options
playback-speed = Speed
playback-speed-custom-screen = 2× during either custom screen
playback-input-display = Input display (I)
playback-input-display-show = Show input display
playback-input-display-player = Player { $number }
playback-input-display-recorder = recorder
playback-pip = Opponent screen
playback-opponent-view = Opponent view
playback-swap-perspective = Opponent's perspective (Tab)
playback-clip-tools = Clip
playback-clip-start = Mark clip start
playback-clip-end = Mark clip end
playback-clip-clear = Clear clip marks
playback-clip-export = Export clip
playback-disconnect = Disconnect
playback-disconnect-prompt = Disconnect from this match?
playback-disconnect-detail = You will end the match with your opponent.
playback-cancel = Cancel
playback-reconnecting = Connection lost
playback-reconnecting-detail = Reconnecting…
playback-exit-hold = Quitting…
playback-exit-hold-detail = Keep holding Esc to quit — release to cancel.
playback-priming-match = Starting the match…
playback-priming-match-detail = Booting both games into their battle.
playback-priming-peer = Waiting for your opponent…
playback-priming-peer-detail = Their game is still starting up.
playback-priming-replay = Starting the replay…
playback-priming-replay-detail = Booting the games into their battle.
playback-priming-elapsed = { $secs }s
playback-priming-failed = The games didn't reach their battle.
replays-select-prompt = Select a replay.
replays-streamer-hidden = HP and chip history hidden in streamer mode.
replays-streamer-hidden-cards = HP and card history hidden in streamer mode.
replays-streamer-show = Show
replays-queue-add = Add to queue
replays-queue-count = { $n } queued
replays-queue-play = Play queue
replays-queue-clear = Clear queue
replays-queue-remove = Remove from queue
replays-queue-missing = Replay file is gone
replays-queue-up-next = { $n } up next
playback-queue-autoplay = Autoplay next in queue
replays-scanning = Scanning replays…
play-opponent = Opponent
replays-match-type = Match type:
replays-duration = Duration:
replays-round-count = { $count ->
    [one] 1 round
   *[other] { $count } rounds
}
replays-incomplete = incomplete
play-you = You

# Patches
patches-refresh = Refresh
patches-refreshing = Refreshing…
patches-refresh-failed = Refresh failed: { $error }
patches-install = Install
patches-uninstall = Remove
patches-installed = Installed
patches-cancel = Cancel download
replays-patch-downloading = Downloading this replay's patch…
replays-patch-downloading-progress = Downloading this replay's patch… { $percent }%
replays-patch-download-failed = Couldn't download this replay's patch
patches-downloading = Downloading…
patches-downloading-progress = Downloading… { $percent }%
patches-download-failed = Download failed
patches-retry = Retry
patches-reveal-package = Show package
patches-open-folder = Open folder
patches-favorite = Favorite
patches-unfavorite = Unfavorite
patches-search-placeholder = Search patches…
patches-filter-all = All
patches-filter-installed = Installed
patches-filter-available = Available
patches-select-prompt = Select a patch.
patches-scanning = Scanning patches…
patches-readme-placeholder = This patch has no README.
patches-details-authors = Authors:
patches-details-license = License:
patches-details-source = Source:
patches-details-games = Supported games:
patches-netplay-compatibility = Netplay:
patches-netplay-isolated = This version only
patches-netplay-vanilla = Plays with the unpatched game
patches-netplay-group = Plays with: { $group }

# Settings panel
settings-section-general = General
settings-section-graphics = Graphics
settings-section-netplay = Netplay
settings-section-audio = Audio
settings-volume = Volume
settings-keep-audio-pitch = Keep music pitch at other speeds
settings-nickname = Nickname
settings-language = Language
settings-data-path = Data path
settings-streamer-mode = Streamer mode
settings-section-experimental = Experimental
settings-enable-save-editor = Enable save editor
settings-experimental-warning = Experimental features can break or corrupt your saves, may be changed or removed at any time, and may be missing checks that keep your saves legal for online play. Use them at your own risk.
settings-section-about = About
settings-section-input = Input
settings-input-press-key = Press a key or button…
settings-input-add = Add binding
settings-input-reset = Reset to defaults
settings-input-select-hint = Click a button to edit its bindings
input-key-up = Up
input-key-down = Down
input-key-left = Left
input-key-right = Right
input-key-a = A
input-key-b = B
input-key-x = X
input-key-y = Y
input-key-l = L
input-key-r = R
input-key-start = Start
input-key-select = Select
input-key-mic = Blow into mic
input-key-speed-up = Fast-forward
input-gamepad-south = Button A
input-gamepad-east = Button B
input-gamepad-west = Button X
input-gamepad-north = Button Y
input-gamepad-select = Select
input-gamepad-start = Start
input-gamepad-mode = Guide
input-gamepad-left-thumb = Left Stick
input-gamepad-right-thumb = Right Stick
input-gamepad-left-shoulder = LB
input-gamepad-right-shoulder = RB
input-gamepad-dpad-up = D-Pad Up
input-gamepad-dpad-down = D-Pad Down
input-gamepad-dpad-left = D-Pad Left
input-gamepad-dpad-right = D-Pad Right
input-gamepad-misc1 = Misc 1
input-gamepad-misc2 = Misc 2
input-gamepad-misc3 = Misc 3
input-gamepad-misc4 = Misc 4
input-gamepad-misc5 = Misc 5
input-gamepad-misc6 = Misc 6
input-gamepad-right-paddle1 = Right Paddle 1
input-gamepad-left-paddle1 = Left Paddle 1
input-gamepad-right-paddle2 = Right Paddle 2
input-gamepad-left-paddle2 = Left Paddle 2
input-gamepad-touchpad = Touchpad
input-gamepad-axis-left-stick-x = Left Stick X
input-gamepad-axis-left-stick-y = Left Stick Y
input-gamepad-axis-right-stick-x = Right Stick X
input-gamepad-axis-right-stick-y = Right Stick Y
input-gamepad-axis-trigger-left = Left Trigger
input-gamepad-axis-trigger-right = Right Trigger
settings-theme = Theme
settings-theme-dark = Dark
settings-theme-light = Light
settings-accent = Accent color
settings-accent-tango-green = Tango Green
settings-accent-megaman-blue = MegaMan Blue
settings-accent-protoman-red = ProtoMan Red
settings-accent-roll-pink = Roll Pink
settings-accent-gutsman-yellow = GutsMan Yellow
settings-accent-bass-purple = Bass Purple
settings-group-profile = Profile
settings-group-interface = Interface
settings-group-storage = Storage
settings-group-patches = Patches
settings-group-other = Other
settings-show-first-launch = Show first launch screen
settings-group-updates = Updates
settings-group-window = Window
settings-group-emulator = Emulator
settings-matchmaking-endpoint = Matchmaking endpoint
settings-data-folder = Data folder
settings-data-folder-change = Change…
settings-patch-repo = Patches repository
settings-enable-patch-autoupdate = Check for new patches in the background
settings-enable-updater = Automatically check for app updates
settings-allow-prerelease-upgrades = Include prereleases when checking for app updates
settings-netplay-frame-delay = Frame delay
settings-use-relay = Use relay server
settings-use-relay-auto = Auto
settings-use-relay-always = Always
settings-use-relay-never = Never
settings-show-opponent-setup = Show opponent's setup at match start
settings-sf3-direct-input = Remove Game default Input Delay (DO NOT DISABLE UNLESS YOU KNOW WHAT YOU ARE DOING)
settings-window-size = Window size
settings-fullscreen = Fullscreen
settings-ui-scale = UI scale
settings-video-filter = Video filter
settings-fractional-scaling = Fractional scaling
settings-group-ds = Nintendo DS
settings-ds-layout = Screen layout
settings-ds-layout-natural = Natural
settings-ds-layout-vertical = Vertical
settings-ds-layout-horizontal = Horizontal
settings-ds-layout-hybrid = Hybrid
settings-ds-swap = Swap screens
settings-ds-swap-emphasis = Swap screen emphasis
settings-ds-rotation = Screen rotation
settings-ds-gap = Screen gap
settings-ds-sizing = Screen sizing
settings-ds-sizing-even = Even
settings-ds-sizing-emphasize-top = Emphasize top
settings-ds-sizing-emphasize-bottom = Emphasize bottom
settings-ds-sizing-auto = Auto
settings-ds-sizing-top-only = Top only
settings-ds-sizing-bottom-only = Bottom only
settings-ds-aspect-top = Top screen aspect ratio
settings-ds-aspect-bottom = Bottom screen aspect ratio
settings-ds-aspect-native = 4:3 (native)
settings-ds-aspect-3ds = 5:3 (3DS)
settings-ds-aspect-window = Window
settings-ds-filter = Screen filtering
settings-group-ds-rendering = DS rendering
settings-ds-renderer = 3D renderer
settings-ds-renderer-software = Software
settings-ds-renderer-opengl = OpenGL (Classic)
settings-ds-renderer-opengl-compute = OpenGL (Compute shader)
settings-ds-renderer-experimental = renderers other than Software are experimental, expect subpar performance, use at your own risk.
settings-ds-internal-resolution = Internal resolution
settings-ds-better-polygons = Improved polygon splitting
settings-ds-hires-coordinates = Use high resolution coordinates
settings-vsync = VSync (applies after a restart)
settings-hide-emulator-border = Hide emulator border
settings-netgraph-moves-screen = Allow the game screen to be moved by the netgraph
updater-current-version = Current version: { $version }
updater-latest-version = Latest version: { $version }
updater-loading = checking…
updater-up-to-date = v{ $version } (up to date)
updater-downloading = Downloading: { $pct }%
updater-ready-to-update = Update downloaded and ready to install.
updater-update-now = Update now

# Welcome screen
welcome-title = Welcome to Sango!
welcome-subtitle = There's just a few steps you'll need to complete before you can start playing.
welcome-step-intro = What is this project?
welcome-intro-description = Sango is a rollback netcode solution and save editor for the Mega Man Star Force / Ryuusei no Rockman series of games.
welcome-intro-display = The Sango UI is best experienced on a 1920×1080 screen at 125% UI scale. You can change the UI scale here or later in the Settings.
welcome-next = Next
welcome-back = Back
welcome-finish = Finish
welcome-step-roms = Add your ROMs
welcome-step-roms-description = Drop your Mega Man Star Force / Ryuusei no Rockman .nds files into:
welcome-rom-sf3-black-ace = Star Force 3 / Ryuusei no Rockman 3: Black Ace
welcome-rom-sf3-red-joker = Star Force 3 / Ryuusei no Rockman 3: Red Joker
welcome-rom-sf1 = Star Force 1 / Ryuusei no Rockman (any version)
welcome-rom-sf2 = Star Force 2 / Ryuusei no Rockman 2 (any version)
welcome-rom-required = Required
welcome-rom-required-art = Required for some art assets
welcome-roms-art-missing = Without the missing games, some card pictures won't show. You can add them later.
welcome-rom-unclean = { $file }: not a clean dump. Sango uses it anyway, but it may not match other players' copies.
welcome-step-saves = Add your saves
welcome-step-saves-description = Drop your Mega Man Star Force 3 / Ryuusei no Rockman 3 save files into:
welcome-open-saves-folder = Open saves folder
welcome-saves-format = If you've previously played on Emulators, chances are that you already have some save files ready to use, Sango reads raw 256 KB save dumps, such as melonDS .sav files or saves from a flash cart. DeSmuME .dsv files aren't supported.
welcome-saves-found = Saves found: { $black_ace } Black Ace, { $red_joker } Red Joker
welcome-saves-none = No saves found yet. If you don't have any, you can create new ones with the save editor, additional save files can always be imported later.
welcome-step-nickname = Set your nickname
welcome-step-nickname-description = You can change this at any time in Settings.
welcome-open-folder = Open ROMs folder
welcome-roms-needed = Add at least one ROM before continuing.

# Common actions
rescan = Rescan

# Game names live in games.ftl — same Fluent attribute scheme the
# legacy app uses (game-<family> = base name; .variant-N for each
# regional/colour variant; .match-type-X-Y for per-mode labels).
