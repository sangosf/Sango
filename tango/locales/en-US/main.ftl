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
tab-spectate = Spectate
tab-replays = Replays
tab-patches = Mods and Patches
tab-settings = Settings

# Play selectors
play-no-game = No game selected
play-no-save = Select save
play-no-version = Select version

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
empty-no-roms-body = Copy your Mega Man Star Force / Ryuusei no Rockman .nds files to:
play-rom-unclean = This game's ROM ({ $file }) isn't a clean dump. Sango uses it anyway, but it may not match your opponent's copy.
empty-no-saves-title = No save files for this game
empty-no-saves-body = Drop a .sav for this game into:
play-patch-downloading = ↓ …
play-patch-downloading-progress = ↓ { $percent }%
play-patch-download-failed = ↓ failed
play-no-patch = No patch
play-patches-none-selected = No Patches selected
play-patches-one-selected = 1 Patch selected
play-patches-n-selected = { $count } Patches selected
play-patches-clear = No Patches
play-patches-selection = Patches Selection
patches-selection-order-hint = Highest patch takes priority in case of incompatibilities
patches-selection-done = Done
patches-selection-clear = Clear all
patches-selection-available = Available Patches
patches-selection-selected = Selected Patches
patches-selection-none-available = No Patches for this version yet.
patches-selection-none-selected = No Patches selected. Click one on the right to add it.
lobby-no-mod = No Mod
play-mods-no-mod = No Mod
play-patch-toggle = Use a patch…
play-version-placeholder = —

# Play bottom strip
play-link-code = Link code (leave blank to find a match)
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
play-search = Search
play-fight-blocked = This save can't be used until these are fixed:
play-search-pair-missing = Searching for matches needs both versions of this game. Add a clean { $game } ROM to:
    { $folder }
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
lobby-compat-mods-mismatch = Mods and Patches don't match: shared ones must be the same, and each of you needs everything the other uses installed.
lobby-ready = Ready
lobby-unready = Unready
lobby-match-starting = Starting…
lobby-reveal-mine = Reveal setup
lobby-reveal-peer-on = Opponent is revealing their setup.
lobby-reveal-self-on = You are revealing your setup.
session-spectate-title = Spectate link & password
session-spectate-link = Spectate link
session-spectate-copy-link = Copy the spectate link
session-copied = Copied!
session-spectate-password = Your spectator password
session-spectate-copy-password = Copy your password
session-spectate-password-tip = Anyone with the link can watch. Your password lets them see more of your screens, as you set in the Spectate tab.
session-spectate-listed = This match is in the public list of matches.
session-spectate-unlisted = This match is not in the public list: only people with the link can watch.
session-spectate-connecting = Connecting
session-spectate-connecting-tip = Opening the match to spectators.
session-spectate-streaming-tip = { $viewers ->
    [one] 1 spectator
   *[other] { $viewers } spectators
    } watching.
session-spectate-reconnecting = Reconnecting
session-spectate-reconnecting-tip = Spectators lost the connection to the match and it is coming back. The match itself is not affected.
session-spectate-ended = Ended
session-spectate-ended-tip = Spectators saw the match to the end.
session-spectate-stopped = Unavailable
session-spectate-stopped-tip = Spectators can't follow this match any more. The match itself is not affected.
session-spectate-stopped-tip-error = Spectators can't follow this match any more ({ $error }). The match itself is not affected.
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
session-results-spectated-winner = { $nickname } wins!
session-results-spectated-left = A player left the match
session-results-spectated-disconnected = { $nickname } disconnected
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

# Folder pane
save-copy = Copy
copied = Copied!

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
replays-hp-graph-hide = Hide Cards and HP graph
replays-hp-graph-show = Show Cards HP graph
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
playback-priming-live = Initializing the live match…
playback-priming-replay-detail = Booting the games into their battle.
playback-priming-live-loading-detail = Loading the state of the battle.
playback-priming-live-catchup-detail = Running initial catch up.
playback-priming-live-catchup-hint = Taking too long? Try lowering the 3D renderer settings (button on the bottom-right).
playback-priming-elapsed = { $secs }s
playback-priming-failed = The games didn't reach their battle.
replays-select-prompt = Select a replay.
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
patches-search-placeholder = Search Mods and Patches…
patches-filter-all = All
patches-filter-installed = Installed
patches-filter-available = Available
patches-select-prompt = Select a Mod or Patch.
patches-scanning = Scanning Mods and Patches…
patches-readme-placeholder = This package has no README.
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
settings-ds-firmware-color = DS Firmware color
settings-ds-color-greyish-blue = Greyish blue
settings-ds-color-brown = Brown
settings-ds-color-red = Red
settings-ds-color-light-pink = Light pink
settings-ds-color-orange = Orange
settings-ds-color-yellow = Yellow
settings-ds-color-lime = Lime
settings-ds-color-light-green = Light green
settings-ds-color-dark-green = Dark green
settings-ds-color-turquoise = Turquoise
settings-ds-color-light-blue = Light blue
settings-ds-color-blue = Blue
settings-ds-color-dark-blue = Dark blue
settings-ds-color-dark-purple = Dark purple
settings-ds-color-light-purple = Light purple
settings-ds-color-dark-pink = Dark pink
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
settings-spectate-endpoint = Spectating server
settings-data-folder = Data folder
settings-data-folder-change = Change…
settings-patch-repo = Patches repository
settings-group-mods = Mods and Patches
settings-mod-list = Mod list (file, folder or URL)
settings-mod-list-reload = Reload
patches-filter-mods = Mods
patches-filter-patches = Patches
patches-kind-mod = Mod
patches-kind-patch = Patch
patches-details-kind = Kind:
patches-built-in = Comes with Sango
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
settings-sf3-solo-input = Remove Game default Input Delay in single player (DO NOT DISABLE UNLESS YOU KNOW WHAT YOU ARE DOING)
settings-window-size = Window size
settings-fullscreen = Fullscreen
settings-ui-scale = UI scale
settings-video-filter = Upscale algorithm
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
settings-ds-sizing-custom = Custom
settings-ds-custom-top = Top screen size multiplier
settings-ds-custom-bottom = Bottom screen size multiplier
settings-ds-custom-reduced = Not enough space, currently reduced to { $size }
settings-ds-custom-invalid = Not a size
settings-ds-custom-invalid-whole = Whole numbers only (Fractional scaling is off)
settings-ds-aspect-top = Top screen aspect ratio
settings-ds-aspect-bottom = Bottom screen aspect ratio
settings-ds-aspect-native = 4:3 (native)
settings-ds-aspect-3ds = 5:3 (3DS)
settings-ds-aspect-window = Window
settings-ds-filter = Bilinear filtering
settings-group-ds-rendering = 3D rendering
settings-ds-renderer = 3D renderer
settings-ds-renderer-graphics = 3D Renderer
settings-ds-renderer-software = Software
settings-ds-renderer-opengl = OpenGL (Classic)
settings-ds-renderer-opengl-compute = OpenGL (Compute shader)
settings-ds-renderer-latency-warning = OpenGL Renderers add considerable latency and make the game feel worse as a result (which goes against the purpose of this program), you've been warned, the decision is yours to make...
settings-ds-internal-resolution = Internal resolution
session-resolution = Internal Resolution: { $scale }×
session-resolution-lowered = Internal Resolution: { $scale }× (lowered to { $lowered }×)
settings-ds-better-polygons = Improved polygon splitting
settings-ds-hires-coordinates = Use high resolution coordinates
settings-vsync = VSync (applies after a restart)
settings-fast-vsync = Fast VSync (applies after a restart)
settings-fast-vsync-note = Causes performance problems on lower end devices, only useful to match no VSync latency.
settings-netgraph-moves-screen = Allow the game screen to be moved by the netgraph
settings-hide-netgraph = Hide netgraph
settings-show-fps = Show FPS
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
welcome-step-roms = Import your ROMs
welcome-step-roms-description = Copy your Mega Man Star Force / Ryuusei no Rockman .nds files to:
welcome-step-roms-clean-only = Only clean unpatched ROMs are allowed, modifications such as translation patches must not be pre-applied.
welcome-rom-sf1 = Star Force 1 / Ryuusei no Rockman (any version)
welcome-rom-sf2 = Star Force 2 / Ryuusei no Rockman 2 (any version)
welcome-rom-required-art = Required for some art assets
welcome-rom-sf3-us = Mega Man Star Force 3 (US)
welcome-rom-sf3-jp = Ryuusei no Rockman 3 (Japan)
welcome-rom-black-ace = Black Ace
welcome-rom-red-joker = Red Joker
welcome-rom-clean = Found (required)
welcome-rom-found-optional = Found (optional)
welcome-rom-missing-required = Missing (required)
welcome-rom-missing-optional = Missing (optional)
welcome-rom-modified = { $count ->
    [one] Modified copy found
   *[other] { $count } modified copies found
} (only unmodified clean dumps can be used)
welcome-rom-modified-ignored = { $count ->
    [one] Also found a modified copy
   *[other] Also found { $count } modified copies
} (not used)
welcome-roms-pair-needed = To continue, both Black Ace and Red Joker ROMs from the same region must be added: either Mega Man Star Force 3 Black Ace and Red Joker (US), or Ryuusei no Rockman 3 Black Ace and Red Joker (Japan) (or both US and Japan versions).
welcome-roms-ready = Ready: a clean Black Ace and Red Joker were found. You can continue.
welcome-roms-art-missing = Without the missing games, some card pictures won't show. You can add them later.
welcome-step-saves = Add your saves
welcome-step-saves-description = Drop your Mega Man Star Force 3 / Ryuusei no Rockman 3 save files into:
welcome-open-saves-folder = Open saves folder
welcome-saves-format = If you've previously played on Emulators, chances are that you already have some save files ready to use, Sango reads raw 256 KB save dumps, such as melonDS .sav files or saves from a flash cart. DeSmuME .dsv files aren't supported.
welcome-saves-found = Saves found: { $black_ace } Black Ace, { $red_joker } Red Joker
welcome-saves-none = No saves found yet. If you don't have any, you can create new ones with the save editor, additional save files can always be imported later.
welcome-step-nickname = Set your nickname
welcome-step-nickname-description = You can change this at any time in Settings.
welcome-open-folder = Open ROMs folder
welcome-sf3-retail-required = Add a clean Black Ace and Red Joker of the same region (Mega Man Star Force 3 or Ryuusei no Rockman 3) to the ROMs folder.

# Common actions
rescan = Rescan

spectate-settings = Your spectator settings
spectate-tab-live = Live matches
spectate-tab-settings = Spectator Settings
spectate-dont-allow = Don't allow spectators
spectate-dont-allow-tip = Keeps your matches out of the public list of matches. Anyone with a match's spectate link can still watch it, so only share the link with people you want watching. During a match, the buttons at the top right copy the link and show your spectator password.
spectate-public-preset = What spectators can see
spectate-password-preset = With your password
spectate-advanced = Or choose item by item:
spectate-show-custom-screen = Show Custom Screen
spectate-show-custom-done = Show when done with Custom Screen
spectate-show-hand-when-done = Show Cards when done with Custom Screen
spectate-show-inputs-in-custom = Show inputs during Custom Screen
spectate-show-setup = Show setup
spectate-setup-overridden = Automatically forced on by "Reveal Setup" if enabled in the match.
spectate-show-hand-cards = Show current Card in hand
spectate-show-hand-count = Show amount of Cards in hand
spectate-hand-when-done-needs = Requires "Show current Card in hand" or "Show amount of Cards" turned on
spectate-card-class-needs = Requires "Show amount of Cards" turned on
spectate-show-card-class = Show Cards Class
spectate-show-lock-on = Show Lock-On reticule
spectate-show-lock-on-type = Show Lock-On indicator and type
spectate-show-noise-number = Show Noise Gauge percentage
spectate-group-presets = Presets
spectate-group-misc = Miscellaneous
spectate-group-custom-screen = Custom Screen
spectate-group-card-bar = Battlecard Bar
spectate-group-other = Other
spectate-group-when-spectating = When spectating
spectate-hidden-noise = Hidden Noise Gauge type
spectate-hidden-noise-questions = Question marks
spectate-hidden-noise-ranges = Ranges
spectate-hidden-noise-colour = Color only
spectate-hidden-noise-tip = When a player hides their Noise Gauge percentage, show question marks, the range indicated by its color (under 50%, 50% to under 200%, or at least 200%), or only its color.
spectate-camera = Lock-On Camera Override
spectate-camera-dont-override = Don't override
spectate-camera-normal = Normal
spectate-camera-side = Side
spectate-camera-off = Off
spectate-camera-tip = When you watch a match: the battle camera when Mega Man locks-on to use a card, for both players. "Don't override" keeps each player's own setting.
spectate-presets-tip = In this section, what's shown to spectators can be configured. Spectators with the password see what you tick under "With Password", alongside what's already normally shown. The password is random and regenerates for every match.
spectate-column-normal = Normal
spectate-preset-custom = Custom
spectate-column-password = With Password
spectate-show-everything = Show everything
spectate-show-hand = Show hand
spectate-show-nothing = Show nothing
spectate-watch = Watch a match
spectate-watch-placeholder = Spectate link or code
spectate-watch-tip = Paste a spectate link (https://sango.f-00.xyz/spectate/...) from a player, or pick a match from the list of Public live matches.
spectate-watch-ready = Valid spectate link or code. Select Watch to spectate the match.
spectate-watch-button = Watch
spectate-watch-joining = Joining the match...
spectate-watch-failed = Can't spectate this match: { $error }
spectate-watch-pair-missing = spectating needs both versions of this game. Add a clean { $game } ROM to { $folder }
spectate-list = Public live matches
spectate-list-refresh = Refresh the list
spectate-list-loading = Loading the list of matches...
spectate-list-failed = Couldn't load the list of matches: { $error }
spectate-list-empty = No public matches right now. Hidden matches can still be watched with their link.
spectate-list-details = { $game } · { $minutes } min · { $viewers ->
    [one] 1 spectator
   *[other] { $viewers } spectators
    }
spectate-list-mods = Mods and Patches: { $mods }
spectate-list-patches = Patches:
    { $patches }
spectate-list-running = { $time } · { $viewers ->
    [one] 1 spectator
   *[other] { $viewers } spectators
    }
spectate-list-ended = { $time } · { $ago }
spectate-list-ago-now = just now
spectate-list-ago-minutes = { $n ->
    [one] 1 minute ago
   *[other] { $n } minutes ago
    }
spectate-list-ago-hours = { $n ->
    [one] 1 hour ago
   *[other] { $n } hours ago
    }
spectate-list-ago-days = { $n ->
    [one] 1 day ago
   *[other] { $n } days ago
    }
spectate-list-ended-at = Ended { $when }
spectate-list-disconnect-timeout = Connection timed out
spectate-list-disconnect-quit = Manual disconnection
spectate-list-disconnect-unknown = Disconnect reason unavailable
spectate-list-copy-link = Copy the spectate link
session-spectate-unlock-title = Unlock details
playback-pov-versus = { $a } vs { $b }
playback-pov-current = Current POV: { $name }
playback-pov-left-right = Left: { $left } - Right: { $right }
playback-pov-up-down = Up: { $up } - Down: { $down }
playback-pov-card = POV indicator (P)
playback-pov-opponent = Opponent: { $name }
playback-pov-left = Left: { $name }
playback-pov-right = Right: { $name }
playback-pov-up = Up: { $name }
playback-pov-down = Down: { $name }
session-spectate-setup-of = P{ $seat }: { $name }'s setup
session-spectate-unlock-tip = Enter a player's password to unlock additional details as they've set in their settings.
session-spectate-unlock-field = Password
session-spectate-unlock-ok = Unlock
session-spectate-unlock-done = Unlocked
session-spectate-lock = Lock
session-spectate-locked = Locked
session-spectate-unlock-checking = Checking…
session-spectate-unlock-success = { $name } view unlocked!
session-spectate-unlock-wrong = { $name } wrong password.
session-spectate-unlock-too-soon = Wait a moment and try again.
spectate-list-hp-bug = HP Bug level { $level }: loses 1 HP every { $seconds } s
spectate-list-missing = You can't watch this match yet. Missing: { $missing }
spectate-missing-game = { $game } (not in this Sango)
spectate-missing-sim = a matching version of Sango for { $game }
spectate-missing-rom = the { $game } ROM
spectate-missing-pair = the { $game } ROM (both versions of a game are needed: add it to { $folder })
spectate-missing-mod = { $name } { $version }
spectate-live-waiting = Waiting for the match to continue...
spectate-live-host-reconnecting = The player who sends this match lost their connection. Waiting for them to come back...
spectate-live-reconnecting = Lost the connection. Reconnecting...
spectate-live-ended = The match is over.
spectate-live-badge = LIVE
spectate-live-catching-up = Catching up
spectate-live-catching-up-speed = Catching up... ({ $speed }x)
spectate-live-watching = Watching live
spectate-live-behind = { $seconds } s behind live, catching up
spectate-live-behind-badge = Behind
spectate-live-behind-waiting = { $seconds } s behind live, catching up at the next Custom Screen
spectate-live-failed = Spectating stopped: { $error }
spectate-watch-not-a-code = Enter a valid spectate link or code.

debug-tab = Debug
debug-backdrop = Backdrop constellations
debug-active-constellations = On the backdrop now: { $constellations }
debug-reroll = Reroll
debug-show-all = Show all 13
debug-save-editor = Save editor
debug-ignore-editor-limits = Ignore editor limits
debug-ignore-editor-limits-tip = Save stays clickable while a tab has errors (they still show in red), and the Abilities list stops enforcing Link Power, one-only abilities and the 9-copy limit. Off at every launch.
settings-ds-native-resolution = { $scale }× native ({ $width }×{ $height })
mod-error-unavailable = { $name } { $version } is unavailable.
mod-error-unsupported-version = { $name } does not support this game version.
mod-error-missing-rom = The ROM for this version is missing.
mod-error-check = Could not use the selected Mods and Patches: { $details }
save-copy-suffix = copy
mod-error-rom-image = Invalid DS image: { $details }
mod-error-missing-region = The game has no { $region }.
mod-error-not-for-game = { $package } does not support { $target }.
mod-error-two-mods = Select only one Mod. { $first } and { $second } are both Mods.
mod-error-duplicate = { $package } is selected twice.
mod-error-incompatible = { $package } can't be used with { $other }.
mod-error-missing-source = { $package } needs one of these ROMs: { $games }
mod-error-missing-file = { $package } is missing the file { $file }.
mod-error-out-of-range = { $package } has an edit outside { $region } at { $offset }.
mod-error-original-mismatch = { $package } found unexpected data in { $region } at { $offset }. The package may be for another version.
mod-error-conflict = { $first } and { $second } conflict: { $reason }
mod-error-conflict-region = both change { $region }
mod-error-conflict-layout = one resizes { $resized }, moving code the other changes in { $other }
mod-error-conflict-files = both add or remove files
mod-error-bps = The BPS patch in { $package } failed: { $details }
mod-error-bps-plain = { $package } patches the whole ROM. Put it last in the Patch list and deselect the Mod.
patch-builtin-jp-sounds = Japanese sounds
patch-builtin-jp-sounds-description = Plays the Japanese release's music, sound effects and voices in the US games. Needs either Japanese ROM (Red Joker or Black Ace) imported.
patch-builtin-unobtainable-cards = Unobtainable Cards
patch-builtin-unobtainable-cards-description = Lets the save editor put PegasusMagic GX, LeoKingdom GX and DragonSky GX in folders. The game has these cards but never gives them out. Changes nothing in the game itself.
