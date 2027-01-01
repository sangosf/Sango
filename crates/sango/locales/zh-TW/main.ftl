# Window
# Endonym for this locale; shown in the language picker.
LANGUAGE = 繁體中文（台灣、香港、澳門）

window-title = Sango
# Tooltip on the top bar's close button (fullscreen only).
window-quit = 結束 Sango

# Crash handler dialogs (parent process)
crash = 糟糕，Sango 遇到錯誤並已當機！

    回報此當機時，請附上以下記錄檔：

    { $path }
crash-no-log = 糟糕，Sango 遇到錯誤並已當機！

    { $error }

# Discord rich presence
discord-presence-looking = 正在尋找對戰
discord-presence-in-single-player = 單人遊戲中
discord-presence-in-lobby = 大廳中
discord-presence-in-progress = 對戰進行中

# Top-bar tabs
tab-play = 對戰
tab-replays = 重播
tab-patches = 模組和補丁
tab-settings = 設定

# Play selectors
play-no-game = 未選擇遊戲
play-no-save = 選擇存檔
play-no-version = 選擇版本
save-actions = 存檔操作

# Save management
save-open-folder = 開啟資料夾
save-duplicate = 建立副本
save-rename = 重新命名
save-delete = 刪除
save-rename-confirm = 重新命名
save-delete-confirm = 刪除
save-action-cancel = 取消
save-delete-prompt = 刪除 { $name }？
save-name-placeholder = 新名稱
save-new = 新增存檔
save-new-confirm = 建立
save-template-default = （預設）
save-template-pick = 選擇範本…
empty-scanning-title = 正在掃描遊戲庫…
empty-scanning-body = 正在讀取 ROM、存檔與補丁。

# Empty-state hints
empty-no-roms-title = 找不到遊戲 ROM
empty-no-roms-body = 將你的 Mega Man Star Force / 流星洛克人 .nds 檔案複製到：
play-rom-unclean = 此遊戲的 ROM（{ $file }）不是乾淨的傾印。Sango 仍會使用它，但可能與對手的副本不一致。
empty-no-saves-title = 此遊戲沒有存檔檔案
empty-no-saves-body = 將此遊戲的 .sav 檔案放入：
play-patch-toggle = 使用補丁…
play-play = 開始遊戲
play-version-placeholder = —

# Play bottom strip
play-link-code = 連線代碼（留空以搜尋對手）
play-link-code-random = 隨機連線代碼
play-training = 訓練
training-pip = 對手畫面
training-opponent-view = 對手畫面顯示
opponent-view-off = 關閉
opponent-view-picture-in-picture = 子母畫面（上方螢幕）
opponent-view-stack-horizontally = 水平排列
opponent-view-stack-vertically = 垂直排列
training-swap = 交換位置
play-search = 搜尋
play-cancel = 離開
play-status-idle = 輸入連線代碼開始連線對戰，留空則進行單人遊戲。
play-status-connecting = 正在連線至配對伺服器…
play-status-direct-connecting = 正在連線至對手…
play-status-waiting-opponent = 正在等待對手…
play-status-negotiating = 正在協商…
play-status-failed = 連線失敗：{ $error }
play-status-peer-disconnected = 對方已離開。
play-status-signaling-version-too-old = 此版本的 Sango 過舊，無法進行連線對戰。請更新 Sango。
play-status-signaling-version-too-new = 配對伺服器版本過舊，不支援此版本的 Sango。
play-status-signaling-rejected = 配對伺服器拒絕了連線：{ $reason }
play-status-signaling-unreachable = 無法連線至配對伺服器：{ $error }
play-status-signaling-failed = 配對失敗：{ $error }
play-status-peer-connection-failed = 無法連線至對方：{ $error }
play-status-negotiate-expected-hello = 對方未傳送預期的交握訊息。
play-status-negotiate-version-too-old = 對方執行的是較舊版本的 Sango。
play-status-negotiate-version-too-new = 對方執行的是較新版本的 Sango。
play-status-negotiate-failed = 協商過程中發生錯誤：{ $error }
lobby-waiting = 等待中…
lobby-no-game = （未選擇遊戲）
lobby-latency = 延遲：{ $ms } 毫秒
lobby-latency-direct = 延遲（直連）：{ $ms } 毫秒
lobby-latency-relayed = 延遲（中繼）：{ $ms } 毫秒
lobby-link-code = 連線代碼：{ $code }
lobby-direct-host = 正在 UDP 連接埠監聽：{ $port }
lobby-direct-connect = 正在透過 UDP 連線：{ $target }
lobby-handshake = 正在交換設定…
lobby-match-type = 對戰類型
lobby-frame-delay-suggest = 根據延遲建議
lobby-no-match-types = （此遊戲沒有可用的對戰類型）
lobby-pick-game-first = 請先選擇遊戲

lobby-compat-ok = 相容 — 可以開始對戰。
lobby-compat-missing-game = 有一方尚未選擇遊戲。
lobby-compat-missing-rom = 雙方並未都安裝該遊戲或補丁。
lobby-compat-fetching-patch = 正在下載本場對戰的補丁…
lobby-compat-fetching-patch-progress = 正在下載本場對戰的補丁… { $percent }%
lobby-compat-patch-failed = 無法下載本場對戰的補丁
lobby-compat-version-mismatch = 遊戲版本不一致（補丁 / ROM 不同）。
lobby-compat-sim-too-old = 本遊戲的連線對戰在對方的 Sango 版本之後有所變更 — 對方需要更新。
lobby-compat-sim-too-new = 本遊戲的連線對戰在你的 Sango 版本之後有所變更 — 你需要更新。
lobby-compat-setting-off-yours = 你這邊的「{ $setting }」已關閉，而對手已開啟。請在「{ tab-settings } > { settings-section-netplay }」中開啟。
lobby-compat-setting-off-theirs = 對手那邊的「{ $setting }」已關閉，而你已開啟。對手需要在「{ tab-settings } > { settings-section-netplay }」中開啟。
lobby-setting-direct-input = 無線直接輸入
lobby-setting-sim14 = Sim 14
lobby-compat-match-mismatch = 對戰類型不一致。
lobby-ready = 準備
lobby-unready = 取消準備
lobby-match-starting = 開始中…
lobby-reveal-mine = 公開配置
lobby-reveal-peer-on = 對手正在公開其配置。
lobby-reveal-self-on = 你正在公開自己的配置。
session-opponent = 對手配置
session-self = 我的配置
session-back-to-session = 返回對戰
session-build-warning-title = 對手的配置無效
session-build-warning-dismiss = 關閉配置警告
session-build-warning-show-violations = 查看違規項目
session-build-warning-hide-violations = 隱藏違規項目
session-match-warning-dismiss = 關閉對戰警告
session-console-split-title = 兩台主機的對戰分歧了
session-console-split-body = 從第 { $round } 回合起，玩家1的主機和玩家2的主機在進行兩場不同的戰鬥。對戰會繼續，但結果不可信。詳情見本場對戰的連線日誌，位於設定中資料路徑下的 logs/netplay 資料夾。
session-desync-title = 你和對手的遊戲失去同步
session-desync-body = 對戰開始約 { $time } 時，兩台電腦的模擬不再一致。對戰會繼續，但結果不可信。詳情見本場對戰的連線日誌，位於設定中資料路徑下的 logs/netplay 資料夾。
# PvP telemetry deck cell tooltips
session-stat-tps = 每秒影格數（目前/最大）
session-stat-skew = 時鐘偏移
session-stat-lead = 領先
session-stat-depth = 預測錯誤深度
session-stat-ping = 網路延遲
session-results-victory = 勝利！
session-results-defeat = 敗北
session-results-draw = 平手
session-results-no-contest = 對戰結束
session-results-disconnected = 對手已中斷連線
session-results-no-rounds = 對戰在分出任何回合勝負前就已結束。
session-results-vs = vs { $nickname }
session-results-you = 你
session-results-round = 第 { $number } 回合
session-results-draws = { $count } 個回合以平手作收
session-results-watch-replay = 觀看重播
session-results-done = 完成

# Folder pane
save-copy = 複製
copied = 已複製！

# Common
save-empty = 此存檔沒有此檢視的資料。
play-no-selection = 選擇一個遊戲與存檔以檢視。

# Replays
replays-filter-all-games = 所有遊戲
replays-filter-any-time = 任何時間
replays-filter-past-day = 過去 24 小時
replays-filter-past-week = 過去一週
replays-filter-past-month = 過去一個月
replays-filter-past-year = 過去一年
replays-filter-search-placeholder = 搜尋重播…
replays-analyzing = 正在分析重播…
replays-show-incomplete = 顯示未完成
replays-direct-marker = （直連）
replays-watch = 觀看
replays-watch-missing-rom = 觀看（尚未掃描此遊戲的 ROM）
replays-export = 匯出
replays-export-progress = 正在算繪…
replays-export-cancel = 取消
replays-export-cancelling = 正在取消…
replays-export-success = 算繪完成。
replays-export-error = 算繪失敗：{ $error }
replays-export-open = 開啟算繪檔案
replays-export-render-again = 重新算繪
replays-export-scale = 縮放
replays-export-scale-raw = 原始
replays-export-format = 格式
replays-export-twosided = 雙方視角
replays-export-rounds = 回合：
replays-export-setup = 準備
replays-export-rounds-analyzing = 回合：正在分析對戰…
replays-export-title = 匯出：{ $first } vs { $second }
replays-export-back = 返回
replays-export-render = 算繪…
replays-export-preview = 版面預覽：拖曳螢幕可移動，拖曳角落可調整大小
replays-export-pov = 視角指標
replays-export-player-short = { $number }P
replays-export-section-video = 影片
replays-export-section-screens = 螢幕
replays-export-section-overlays = 疊加層
replays-export-section-audio = 音訊
replays-export-section-rendering = 算繪
playback-close = 關閉
playback-play = 播放
playback-pause = 暫停
playback-options = 選項
playback-speed = 速度
playback-input-display = 輸入顯示 (I)
playback-pip = 對手畫面
playback-opponent-view = 對手畫面顯示
playback-swap-perspective = 對手視角 (Tab)
playback-clip-tools = 剪輯
playback-clip-start = 標記剪輯起點
playback-clip-end = 標記剪輯終點
playback-clip-clear = 清除剪輯標記
playback-clip-export = 匯出剪輯
playback-disconnect = 中斷連線
playback-disconnect-prompt = 要從此對戰中斷連線嗎？
playback-disconnect-detail = 你將結束與對手的對戰。
playback-cancel = 取消
playback-reconnecting = 連線已中斷
playback-reconnecting-detail = 正在重新連線…
playback-exit-hold = 正在結束…
playback-exit-hold-detail = 按住 Esc 結束——放開取消。
playback-priming-match = 正在開始對戰…
playback-priming-match-detail = 兩邊的遊戲正在啟動到戰鬥畫面。
playback-priming-peer = 正在等待對手…
playback-priming-peer-detail = 對方的遊戲仍在啟動。
playback-priming-replay = 正在開始重播…
playback-priming-replay-detail = 遊戲正在啟動到戰鬥畫面。
playback-priming-elapsed = { $secs } 秒
playback-priming-failed = 遊戲未能進入戰鬥。
replays-select-prompt = 選擇一個重播。
replays-streamer-hidden-cards = HP 與卡片記錄在實況模式下隱藏。
replays-streamer-show = 顯示
replays-queue-add = 加入佇列
replays-queue-count = 佇列中 { $n } 個
replays-queue-play = 播放佇列
replays-queue-clear = 清空佇列
replays-queue-remove = 從佇列移除
replays-queue-missing = 找不到重播檔案
replays-queue-up-next = 接下來 { $n } 個
playback-queue-autoplay = 自動播放佇列中的下一個
replays-scanning = 正在掃描重播…
play-opponent = 對手
replays-match-type = 對戰類型：
replays-duration = 時長：
replays-round-count = { $count } 個回合
replays-incomplete = 未完成
play-you = 自己
patches-refresh = 重新整理
patches-refreshing = 正在重新整理…
patches-refresh-failed = 重新整理失敗：{ $error }
patches-install = 安裝
patches-uninstall = 解除安裝
patches-installed = 已安裝
patches-cancel = 取消下載
replays-patch-downloading = 正在下載此重播的補丁…
replays-patch-downloading-progress = 正在下載此重播的補丁… { $percent }%
replays-patch-download-failed = 無法下載此重播的補丁
patches-downloading = 正在下載…
patches-downloading-progress = 正在下載… { $percent }%
patches-download-failed = 下載失敗
patches-retry = 重試
patches-reveal-package = 顯示補丁包

# Patches
patches-update = 更新
patches-updating = 正在更新…
patches-update-failed = 更新失敗：{ $error }
patches-open-folder = 開啟資料夾
patches-open-mods-folder = 開啟模組資料夾
patches-favorite = 收藏
patches-unfavorite = 取消收藏
patches-search-placeholder = 搜尋模組和補丁…
patches-filter-all = 全部
patches-filter-installed = 已安裝
patches-filter-available = 可用
patches-select-prompt = 請選擇模組或補丁。
patches-scanning = 正在掃描模組及補丁…
patches-readme-placeholder = 此套件沒有 README。
patches-readme-after-download = 下載此套件以閱讀其 README。
patches-download = 下載
patches-redacted-note = 此版本已撤回，無法再選擇。使用它的對戰和重播仍可正常運作。
patches-details-authors = 作者：
patches-details-license = 授權：
patches-details-source = 來源：
patches-details-games = 支援的遊戲：
patches-netplay-compatibility = 連線相容性：
patches-netplay-isolated = 僅限此版本
patches-netplay-vanilla = 可與無補丁的遊戲對戰
patches-netplay-group = 可與以下對戰：{ $group }

# Settings panel
settings-section-general = 一般
settings-section-graphics = 圖形
settings-section-netplay = 連線對戰
settings-section-audio = 音訊
settings-volume = 音量
settings-nickname = 暱稱
settings-language = 語言
settings-data-path = 資料路徑
settings-streamer-mode = 實況模式
settings-section-experimental = 實驗性功能
settings-enable-save-editor = 啟用存檔編輯器
settings-experimental-warning = 實驗性功能可能損壞或破壞你的存檔，可能隨時遭到變更或移除，並且可能缺少使存檔在連線對戰中保持合法的檢查。使用風險自負。
settings-section-about = 關於
settings-section-input = 輸入
settings-input-press-key = 按下按鍵或按鈕…
settings-input-add = 新增綁定
settings-input-reset = 還原預設
settings-input-select-hint = 點擊按鍵以編輯其綁定
input-key-up = 上
input-key-down = 下
input-key-left = 左
input-key-right = 右
input-key-a = A
input-key-b = B
input-key-x = X
input-key-y = Y
input-key-l = L
input-key-r = R
input-key-start = Start
input-key-select = Select
input-key-mic = 對著麥克風吹氣
input-key-speed-up = 快轉
input-gamepad-south = A 鍵
input-gamepad-east = B 鍵
input-gamepad-west = X 鍵
input-gamepad-north = Y 鍵
input-gamepad-select = Select
input-gamepad-start = Start
input-gamepad-mode = 導引鍵
input-gamepad-left-thumb = 左搖桿
input-gamepad-right-thumb = 右搖桿
input-gamepad-left-shoulder = LB
input-gamepad-right-shoulder = RB
input-gamepad-dpad-up = 方向鍵 上
input-gamepad-dpad-down = 方向鍵 下
input-gamepad-dpad-left = 方向鍵 左
input-gamepad-dpad-right = 方向鍵 右
input-gamepad-misc1 = 其他 1
input-gamepad-misc2 = 其他 2
input-gamepad-misc3 = 其他 3
input-gamepad-misc4 = 其他 4
input-gamepad-misc5 = 其他 5
input-gamepad-misc6 = 其他 6
input-gamepad-right-paddle1 = 右背鍵 1
input-gamepad-left-paddle1 = 左背鍵 1
input-gamepad-right-paddle2 = 右背鍵 2
input-gamepad-left-paddle2 = 左背鍵 2
input-gamepad-touchpad = 觸控板
input-gamepad-axis-left-stick-x = 左搖桿 X
input-gamepad-axis-left-stick-y = 左搖桿 Y
input-gamepad-axis-right-stick-x = 右搖桿 X
input-gamepad-axis-right-stick-y = 右搖桿 Y
input-gamepad-axis-trigger-left = 左扳機
input-gamepad-axis-trigger-right = 右扳機
settings-theme = 主題
settings-theme-dark = 深色
settings-theme-light = 淺色
settings-accent = 強調色
settings-accent-tango-green = 探戈綠
settings-accent-megaman-blue = 洛克人藍
settings-accent-protoman-red = 布魯斯紅
settings-accent-roll-pink = 羅爾粉紅
settings-accent-gutsman-yellow = 氣力人黃
settings-accent-bass-purple = 佛魯特紫
settings-group-profile = 個人資料
settings-group-interface = 介面
settings-group-storage = 儲存
settings-group-patches = 補丁
settings-group-other = 其他
settings-show-first-launch = 顯示首次啟動畫面
settings-group-updates = 更新
settings-group-window = 視窗
settings-group-emulator = 模擬器
settings-matchmaking-endpoint = 配對伺服器位址
settings-data-folder = 資料夾
settings-data-folder-open = 開啟資料夾
settings-data-folder-change = 變更…
settings-patch-repo = 補丁儲存庫
settings-enable-patch-autoupdate = 在背景自動更新補丁
settings-disable-updater = 關閉自動更新
settings-netplay-frame-delay = 影格延遲
settings-use-relay = 使用中繼伺服器
settings-use-relay-auto = 自動
settings-use-relay-always = 總是
settings-use-relay-never = 從不
settings-show-opponent-setup = 對戰開始時顯示對手的配置
settings-window-size = 視窗大小
settings-fullscreen = 全螢幕
settings-ui-scale = UI 縮放
settings-video-filter-none = 無
settings-video-filter = 影片濾鏡
settings-fractional-scaling = 分數縮放
settings-fractional-scaling-note = 開啟後可不受限制地調整螢幕大小（像素可能會變得大小不一）。
settings-group-ds = 任天堂DS
settings-ds-screen-stacking = 螢幕排列
settings-ds-screen-stacking-horizontal = 水平
settings-ds-screen-stacking-vertical = 垂直
settings-ds-screen-stacking-primary-only = 僅主螢幕
settings-ds-primary-screen = 主螢幕
settings-ds-primary-screen-upper = 上螢幕
settings-ds-primary-screen-touch = 觸控螢幕
updater-current-version = 目前版本：{ $version }
updater-latest-version = 最新版本：{ $version }
updater-loading = 檢查中…
updater-up-to-date = v{ $version }（最新版）
updater-downloading = 正在下載：{ $pct }%
updater-ready-to-update = 更新已下載，準備安裝。
updater-update-now = 立即更新

# Welcome screen
welcome-title = 歡迎使用 Sango！
welcome-subtitle = 開始遊玩前，你只需完成幾個步驟。
welcome-step-intro = 這個專案是什麼？
welcome-intro-description = Sango 是 Mega Man Star Force / 流星洛克人系列遊戲的回滾網路程式碼方案與存檔編輯器。
welcome-intro-display = Sango 的介面在 1920×1080 的螢幕、125% 的介面縮放下效果最佳。你可以在這裡或稍後在設定中變更介面縮放。
welcome-next = 下一步
welcome-back = 返回
welcome-finish = 完成
welcome-step-roms = 匯入你的 ROM
welcome-step-roms-description = 將你的 Mega Man Star Force / 流星洛克人 .nds 檔案複製到：
welcome-step-roms-clean-only = 只允許使用乾淨、未打補丁的 ROM，不得預先套用翻譯補丁等修改。
welcome-rom-sf1 = Star Force 1 / Ryuusei no Rockman（任意版本）
welcome-rom-sf2 = Star Force 2 / Ryuusei no Rockman 2（任意版本）
welcome-rom-required-art = 部分圖像需要
welcome-rom-sf3-us = Mega Man Star Force 3（美版）
welcome-rom-sf3-jp = Ryuusei no Rockman 3（日版）
welcome-rom-black-ace = Black Ace
welcome-rom-red-joker = Red Joker
welcome-rom-clean = 已找到（必需）
welcome-rom-found-optional = 已找到（選用）
welcome-rom-missing-required = 缺少（必需）
welcome-rom-missing-optional = 缺少（選用）
welcome-rom-modified = 找到 { $count } 個修改過的副本（只能使用未修改的乾淨轉儲）
welcome-rom-modified-ignored = 另外找到 { $count } 個修改過的副本（不使用）
welcome-roms-pair-needed = 要繼續，必須加入同一地區的 Black Ace 和 Red Joker 兩個 ROM：Mega Man Star Force 3 Black Ace 和 Red Joker（美版），或 流星洛克人3 Black Ace 和 Red Joker（日版）（也可以美版和日版都加入）。
welcome-roms-ready = 就緒：已找到乾淨的 Black Ace 和 Red Joker。你可以繼續。
welcome-roms-art-missing = 缺少這些遊戲時，部分卡片圖片將無法顯示。你可以稍後再新增。
welcome-step-saves = 新增存檔
welcome-step-saves-description = 將你的 Mega Man Star Force 3 / 流星洛克人3 存檔檔案放入：
welcome-open-saves-folder = 開啟存檔資料夾
welcome-saves-format = Sango 讀取 256 KB 的原始存檔傾印，例如 melonDS 的 .sav 檔案或燒錄卡的存檔。不支援 DeSmuME 的 .dsv 檔案。
welcome-saves-found = 找到的存檔：Black Ace { $black_ace } 個，Red Joker { $red_joker } 個
welcome-saves-none = 尚未找到存檔。如果你沒有存檔，可以用存檔編輯器新增；其他存檔隨時都可以稍後匯入。
welcome-step-nickname = 設定你的暱稱和顏色
welcome-step-nickname-description = 你可以隨時在設定中變更它們。
welcome-open-folder = 開啟 ROM 資料夾
welcome-sf3-retail-required = 請將同一地區的乾淨 Black Ace 和 Red Joker（Mega Man Star Force 3 或 Ryuusei no Rockman 3）放入 ROM 資料夾。

# Common actions
rescan = 重新掃描

# Sango localization
tab-spectate = 觀戰
save-convert = 轉換為 { $version }…
save-convert-confirm = 轉換
save-convert-prompt = 將 { $name } 轉換為 { $version }？此存檔的備份會存放到存檔備份資料夾。
save-delete-file = 刪除 { $data }
save-copy-file = 將 { $data } 複製至…
save-copy-file-to = 將 { $data } 覆蓋
save-copy-file-pick = 選擇一個存檔…
save-copy-confirm = 複製
save-copy-overwrites = 複製會覆蓋存檔中的現有 DATA 卡槽。
save-delete-file-prompt = 刪除 { $data } 的 { $name }？此存檔的備份會存放到存檔備份資料夾。
empty-data-slot-title = { $data } 空白
empty-data-slot-body = 此 DATA 卡槽沒有存檔資料。請選擇另一個，或從存檔動作選單中複製一個進來。
play-patches-none-selected = 未選擇任何補丁
play-patches-one-selected = 已選擇 1 個補丁
play-patches-n-selected = { $count } 個補丁已選擇
play-patches-selection = 補丁選擇
patches-selection-order-hint = 最高補丁在發生不相容時會有優先權
patches-selection-done = 完成
patches-selection-clear = 清除全部
patches-selection-available = 可用補丁
patches-selection-selected = 已選擇補丁
patches-selection-none-available = 此版本尚未有可用補丁。
patches-selection-none-selected = 未選擇任何補丁。點選右邊的補丁以加入。
lobby-no-mod = 無模組
play-mods-no-mod = 無模組
play-fight-blocked = 此存檔在修復這些問題前無法使用：
play-search-pair-missing = 搜尋對戰需要這個遊戲的兩個版本。請將乾淨的 { $game } ROM 加入到：
    { $folder }
lobby-frame-delay-below-hardware = 影格延遲小於 3 的值低於原裝硬體，不建議使用，使用時危險自負。
lobby-compat-mods-mismatch = 模組和補丁不匹配：共用的必須相同，且雙方都必須安裝對方使用的全部內容。
lobby-compat-mods-different-files = 你和對手的 { $package } 檔案不同。雙方需要使用相同的檔案。
lobby-compat-mods-theirs-not-listed = 對手的 { $package } 與伺服器上的檔案不一致（雜湊不同）。對手需要刪除該檔案並重新下載。
lobby-compat-mods-ours-not-listed = 你的 { $package } 與伺服器上的檔案不一致（雜湊不同）。請刪除該檔案並重新下載。
session-spectate-title = 觀戰連結與密碼
session-spectate-link = 觀戰連結
session-spectate-copy-link = 複製觀戰連結
session-copied = 已複製！
session-spectate-password = 你的觀戰密碼
session-spectate-copy-password = 複製您的密碼
session-spectate-password-tip = 有連結的人都能觀戰。知道你密碼的觀眾還能看到你在「觀戰」分頁中設定的更多內容。
session-spectate-listed = 此對戰已加入公開對戰清單。
session-spectate-unlisted = 此場對戰未列入公開名單：只有持有連結的人才能觀看。
session-spectate-connecting = 正在連線
session-spectate-connecting-tip = 正在開放觀看者加入對戰。
session-spectate-streaming-tip =
    { $viewers ->
        [1] 1 人正在觀戰
       *[other] { $viewers } 人正在觀戰
    }
session-spectate-reconnecting = 正在重新連線
session-spectate-reconnecting-tip = 觀看者失去與對戰的連線，對戰正在恢復連線。對戰本身不受影響。
session-spectate-ended = 已結束
session-spectate-ended-tip = 觀看者觀看了對戰的完整過程。
session-spectate-stopped = 無法觀看
session-spectate-stopped-tip = 觀看者無法繼續追蹤此場對戰。對戰本身不受影響。
session-spectate-stopped-tip-error = 觀看者無法繼續追蹤此場對戰 ({ $error })。對戰本身不受影響。
session-results-spectated-winner = { $nickname } 獨勝！
session-results-spectated-left = 有玩家離開了對戰
session-results-spectated-disconnected = { $nickname } 已斷線
replays-export-size-range = 每方必須在 { $min } 到 { $max } 之間
replays-hp-graph-hide = 隱藏卡片與 HP 圖表
replays-hp-graph-show = 顯示卡片與 HP 圖表
replays-export-no-rounds = 未選擇任何回合進行匯出
replays-export-netplay = 連線對戰期間無法使用
replays-export-size = 輸出解析度
replays-export-quality = 畫質
replays-export-quality-small = 小
replays-export-quality-standard = 標準
replays-export-quality-high = 高
replays-export-quality-lossless = 無損
replays-export-speed = 編碼速度
replays-export-speed-faster = 更快
replays-export-speed-balanced = 平衡
replays-export-speed-smaller = 檔案更小
replays-export-color = 色彩
replays-export-color-share = 適合分享
replays-export-color-editing = 適合剪輯
replays-export-color-share-hint = 用於分享：網站、手機與影片播放器預期的標準電視範圍。
replays-export-color-editing-hint = 每種色階都與 DS 畫出的完全一致（全範圍），適合影片剪輯。部分網站與影片播放器會顯示得偏白。
replays-export-color-full = 完整色彩細節
replays-export-color-full-hint = 在所選解析度下讓小型彩色文字的邊緣保持乾淨，無需將影片加倍。適合在電腦上觀看（VLC、mpv）：部分瀏覽器、手機與影片剪輯軟體無法播放。
replays-export-sharp-colors = 清晰色彩
replays-export-sharp-colors-hint = 讓傷害數字等小型彩色文字的邊緣保持乾淨。每個像素都會加倍，因此影片為 { $size }：檔案更大，匯出時間更長。
replays-export-sharp-colors-too-large = 此輸出解析度下不使用：加倍後的影片對許多播放器來說太大。
replays-export-input-display = 輸入顯示
replays-export-input-players-both = 雙方玩家
replays-export-input-display-off = 關閉
replays-export-perspective = 視角
replays-export-audio = 聲音
replays-export-audio-shown = 顯示的玩家
replays-export-audio-mixed = 雙方混合
replays-export-audio-separate = 分開的音軌
replays-export-custom-screen-speedup = 自訂畫面時 2× 速度
replays-export-skip-custom = 跳過自訂畫面
replays-export-skip-delay = 剪切前延遲
replays-export-skip-lead = 回合開始前保留時間
replays-export-skip-first-delay = 首次剪切前延遲
replays-export-skip-wait-ok = 等待「OK」音效
replays-export-skip-hint-ok = 每個自訂畫面在開啟後保留延遲時間（每回合第一個因白色轉場可能仍在播放，使用首次延遲），剪到顯示的玩家按下OK，保留OK音效，再剪到下一回合開始前的保留時間。使用重播的對戰分析。
replays-export-advanced = 進階模式
replays-export-advanced-hint = 開啟進階模式可顯示所有設定。此處隱藏的設定保持原值。
replays-export-reset = 恢復預設
replays-export-seconds = 秒
replays-export-skip-range = 請輸入 0 到 { $max } 秒
replays-export-skip-hint = 每個自訂畫面在開啟後保留延遲時間，然後剪到下一回合開始前的保留時間。使用重播的對戰分析。
replays-export-skip-no-analysis = 跳過自訂畫面需要此重播的對戰分析，但分析尚未完成。請在回合顯示後再試一次。
replays-export-no-battle-music = 去除戰鬥音樂
replays-export-size-fit = 適配螢幕
replays-export-size-doubled = 為保持色彩清晰，影片將為 { $size }。
replays-export-size-custom = 自訂尺寸
replays-export-match-viewer = 與重播檢視器一致
replays-export-match-viewer-four-screens = 雙主機的自訂位置無法用於影片：每位玩家的螢幕使用單主機的重播佈局。
replays-export-match-viewer-effect = 影片濾鏡只在視窗中顯示，不會進入影片。
replays-export-uneven-pixels = 像素會不均勻：請選擇內建解析度整數倍的輸出解析度。
replays-export-uneven-pixels-sized = { $fractional ->
    [yes] 像素會不均勻：請關閉分數縮放，或選擇其他影片尺寸或內建解析度。
   *[no] 像素會不均勻：在此影片尺寸下，畫面不是內建解析度的整數倍。請選擇其他影片尺寸或內建解析度。
}
replays-export-finalizing = 正在收尾…
replays-export-rate = 即時的 { $speed }×
replays-export-time-left = 剩餘 { $time }
replays-export-software-fallback = OpenGL 無法啟動，因此此影片改用軟體算繪器繪製。
replays-export-summary-one-console = 單台主機
replays-export-summary-both-consoles = 兩台主機
replays-export-summary-inputs = 輸入
playback-speed-custom-screen = 自訂畫面時 2× 速度
playback-input-display-show = 顯示輸入顯示
playback-input-display-player = 玩家 { $number }
playback-input-display-recorder = 錄製者
playback-priming-live = 正在初始化實時對戰…
playback-priming-live-loading-detail = 正在載入戰鬥狀態。
playback-priming-live-catchup-detail = 正在執行初始追趕。
playback-priming-live-catchup-hint = 載入時間過長？試著降低 3D 渲染器設定（右下角按鈕）。
settings-keep-audio-pitch = 保持音樂音調在其他速度下不變
settings-low-latency-audio = 單人遊戲中更快的聲音(較慢的電腦上可能出現爆音)
settings-sf3-no-battle-music = 靜音戰鬥音樂(全域)
settings-ds-firmware-color = DS 韌體顏色
settings-ds-color-greyish-blue = 灰藍色
settings-ds-color-brown = 棕色
settings-ds-color-red = 紅色
settings-ds-color-light-pink = 淡粉色
settings-ds-color-orange = 橙色
settings-ds-color-yellow = 黃色
settings-ds-color-lime = 萊姆綠
settings-ds-color-light-green = 淡綠色
settings-ds-color-dark-green = 深綠色
settings-ds-color-turquoise = 綠松石色
settings-ds-color-light-blue = 淡藍色
settings-ds-color-blue = 藍色
settings-ds-color-dark-blue = 深藍色
settings-ds-color-dark-purple = 深紫色
settings-ds-color-light-purple = 淡紫色
settings-ds-color-dark-pink = 深粉色
settings-spectate-endpoint = 觀看伺服器
settings-group-mods = 模組和補丁
settings-mod-list = 模組清單（檔案、資料夾或 URL）
settings-mod-list-reload = 重新載入
patches-filter-mods = 過濾模組
patches-filter-patches = 補丁
patches-kind-mod = 模組
patches-kind-patch = 補丁
patches-details-kind = 類別：
patches-built-in = 內建於 Sango
settings-sf3-direct-input = 無線直接輸入（除非你清楚自己在做什麼，否則不要禁用）
settings-sf3-sim14 = Sim 14（雙方玩家都需要啟用此選項）
settings-sf3-solo-input = 離線同一戰鬥步輸入（除非你清楚自己在做什麼，否則不要禁用）
settings-danger-area = 危險區域
settings-danger-area-warning = 如果你不知道這些設定的作用，請勿更動，除非開發者等可信任的人要你更改這裡的內容。
settings-hold-guessed = 暫緩顯示可能含有預測輸入的畫面（除非你的電腦效能強得離譜，否則不要啟用）
settings-hold-guessed-note = 如果對手的輸入需要超過 2 幀的預測，就會顯示上一幀，而不是可能有誤的那一幀。關閉時只能完全隱藏 2 幀以內預測的回滾瑕疵，開啟後預測恰好為 3 幀時也能完全隱藏，但畫面會晚 1 幀顯示。此設定可能大幅增加回滾所需的處理效能，並因此導致速度下降。如果你的電腦不是效能怪獸，它一定會毀掉你的體驗。
settings-ds-layout = 螢幕佈局
settings-ds-layout-natural = 自然
settings-ds-layout-vertical = 垂直
settings-ds-layout-horizontal = 水平
settings-ds-layout-hybrid = 混合
settings-ds-layout-custom = 自訂
settings-ds-swap = 交換螢幕
settings-ds-swap-emphasis = 切換螢幕強調
settings-ds-hybrid = 混合模式
settings-ds-rotation = 螢幕旋轉
settings-ds-gap = 螢幕間距
settings-ds-sizing = 螢幕尺寸
settings-ds-sizing-even = 均分
settings-ds-sizing-emphasize-top = 強調上方
settings-ds-sizing-emphasize-bottom = 強調下方
settings-ds-sizing-auto = 自動
settings-ds-sizing-top-only = 僅上方
settings-ds-sizing-bottom-only = 僅下方
settings-ds-sizing-custom = 自訂
settings-ds-custom-top = 上方螢幕尺寸倍率
settings-ds-custom-bottom = 下方螢幕尺寸倍率
settings-ds-layout-natural-stacking = 自然（跟隨排列方式）
settings-ds-layout-centered = 置中
settings-ds-swap-consoles = 交換主機
settings-ds-swap-console-emphasis = 切換主機強調
settings-ds-sizing-emphasize-console-1 = 強調主機 1
settings-ds-sizing-emphasize-console-2 = 強調主機 2
settings-ds-custom-console-1 = 主機 1 尺寸倍率
settings-ds-custom-console-2 = 主機 2 尺寸倍率
settings-ds-edit-layout = 螢幕編輯器
settings-ds-edit-layout-button = 開啟螢幕編輯器
settings-ds-edit-mode = 螢幕設定方式
settings-ds-edit-mode-manual = 手動
settings-ds-edit-mode-interactive = 互動
settings-ds-config = 配置
settings-ds-config-note = 每種模擬工作階段使用各自的螢幕設定。
settings-ds-place-for = 自訂配置的位置
settings-ds-place-note = 最後一次繪製時遊戲區域內的像素（{ $width } × { $height }）。輸入位置會切換到「自訂」配置。
settings-ds-place-note-window = 在遊戲以此配置顯示之前，為視窗內的像素（{ $width } × { $height }）。輸入位置會切換到「自訂」配置。
settings-ds-place-size = 大小
layout-editor-title = 螢幕編輯器
layout-editor-both-consoles-of = { $context }（兩台主機）
layout-editor-hidden = 下螢幕已隱藏
layout-editor-hidden-of = { $context }，下螢幕已隱藏
layout-editor-other-console = 另一台主機：
layout-editor-console-1 = 主機 1
layout-editor-console-2 = 主機 2
layout-editor-show-options = 顯示選項
layout-editor-hide-options = 隱藏選項
layout-editor-hint-line = 拖曳兩個螢幕之間的線來調整大小，或拖曳螢幕來自由擺放（會切換到「自訂」配置）。
layout-editor-hint-custom = 拖曳螢幕來移動，拖曳其角落來調整大小。邊緣會吸附到遊戲區域的邊緣和中央以及其他螢幕，並排時保留螢幕間距。
layout-editor-hint-hybrid = 拖曳螢幕來自由擺放（會切換到「自訂」配置）。
layout-editor-matches = 遊玩
layout-editor-replays = 重播
layout-editor-spectating = 即時觀戰
layout-editor-reset = 重設
layout-editor-done = 完成
layout-editor-top-screen = 上方螢幕
layout-editor-bottom-screen = 下方螢幕
layout-editor-large-screen = { $screen }（大）
settings-ds-custom-reduced = 空間不足，目前縮小至 { $size }
settings-ds-custom-invalid = 非有效尺寸
settings-ds-custom-invalid-whole = 僅接受整數（小數縮放已關閉）
settings-ds-aspect-top = 上方螢幕畫面比例
settings-ds-aspect-bottom = 下方螢幕畫面比例
settings-ds-aspect-native = 4:3（原生）
settings-ds-aspect-3ds = 5:3（3DS）
settings-ds-aspect-window = 視窗
settings-ds-filter = 雙線性過濾
settings-ds-filter-note = 本質上只是讓畫面變模糊，如果你討厭看到像素，就開啟它。
settings-group-ds-rendering = 3D 渲染
settings-ds-renderer = 3D 渲染器
settings-ds-renderer-graphics = 3D 繪圖器
settings-ds-renderer-software = 軟體
settings-ds-renderer-opengl = OpenGL（經典）
settings-ds-renderer-opengl-compute = OpenGL（計算著色器）
settings-ds-renderer-latency-warning = OpenGL 渲染器會增加大量延遲，並提高回溯所需的運算能力與時間，這兩個因素加在一起會讓遊戲體驗變差（取決於您的電腦效能），可能讓您和您的對手的體驗都變差。明白這些之後，您還要冒著在對戰中造成延遲的風險嗎？您已收到警告，選擇權在您手中...
settings-ds-internal-resolution = 內建解析度
session-resolution = 內建解析度：{ $scale }×
session-resolution-lowered = 內建解析度：{ $scale }×（已降低至 { $lowered }×）
settings-ds-better-polygons = 改善多邊形分割
settings-ds-hires-coordinates = 使用高解析度座標
settings-vsync = VSync（需重啟後生效）
settings-fast-vsync = 快速 VSync（需重啟後生效）
settings-fast-vsync-note = 在低階裝置上會造成效能問題，僅用於達到與關閉 VSync 相同的延遲。
settings-run-ahead = 單人遊戲預先執行
settings-run-ahead-note = 透過提前模擬，讓每次輸入提早 1 或 2 格顯示。會額外占用 CPU。僅限單人遊戲。每次啟動時關閉。
settings-run-ahead-off = 關閉
settings-run-ahead-1 = 1 格
settings-run-ahead-2 = 2 格
settings-netgraph-moves-screen = 允許網路狀態列調整遊戲畫面的位置
settings-hide-netgraph = 隱藏網路狀態列
settings-hide-mouse = 滑鼠靜止後隱藏
settings-hide-mouse-after = 隱藏前等待（秒）
settings-show-fps = 顯示 FPS
settings-game-window = 遊戲視窗
settings-game-window-note = 在獨立視窗中，遊戲上方沒有任何東西（用於影格生成），並可按 F11 或 Alt+Enter 全螢幕。關閉後，遊戲會回到這裡直到本次工作階段結束。
settings-game-window-main = 在主視窗中
settings-game-window-one = 在獨立視窗中
settings-game-window-two = 每個螢幕各一個視窗
game-window-elsewhere = 遊戲在獨立視窗中。
game-window-title = Sango
game-window-title-top = Sango（上螢幕）
game-window-title-bottom = Sango（下螢幕）
spectate-tab-live = 即時對戰
spectate-tab-settings = 觀戰設定
spectate-dont-allow = 不允許觀戰
spectate-dont-allow-tip = 你的對戰不會出現在公開清單中。只要有觀戰連結就仍可觀看，請只把連結分享給你願意讓其觀戰的人。對戰時，右上角的按鈕可以複製連結及查看觀戰密碼。
spectate-public-preset = 觀眾可見內容
spectate-show-custom-screen = 顯示自訂螢幕
spectate-show-custom-done = 完成自訂螢幕後顯示
spectate-show-hand-when-done = 完成自訂螢幕後顯示手牌
spectate-show-inputs-in-custom = 自訂螢幕時顯示操作
spectate-show-setup = 顯示配置
spectate-setup-overridden = 如果對戰中啟用了「公開配置」，則會自動強制開啟。
spectate-show-hand-cards = 顯示手牌
spectate-show-hand-count = 顯示手牌數量
spectate-hand-when-done-needs = 需要開啟「顯示手牌」或「顯示手牌數量」
spectate-card-class-needs = 需要開啟「顯示手牌數量」
spectate-show-card-class = 顯示卡片類別
spectate-show-lock-on = 顯示鎖定目標十字準星
spectate-show-lock-on-type = 顯示鎖定目標指標與類別
spectate-show-noise-number = 顯示噪音計數百分比
spectate-group-presets = 預設組態
spectate-group-misc = 其他
spectate-group-custom-screen = 自訂螢幕
spectate-group-card-bar = 戰鬥卡片列
spectate-group-other = 其他
spectate-group-when-spectating = 觀戰時
spectate-hidden-noise = 隱藏噪音計數型別
spectate-hidden-noise-questions = 問號
spectate-hidden-noise-ranges = 範圍
spectate-hidden-noise-colour = 僅顯示顏色
spectate-hidden-noise-tip = 當玩家隱藏噪音計數百分比時，顯示問號、根據顏色顯示的範圍（低於50%、50%至低於200%、或至少200%），或僅顯示顏色。
spectate-presets-tip = 可在此設定觀眾能看到的內容。知道密碼的觀眾除了能看到一般觀戰內容，還能看到「使用密碼」中勾選的項目。每場對戰都會隨機產生密碼。
spectate-column-normal = 一般觀戰
spectate-preset-custom = 自訂
spectate-column-password = 使用密碼
spectate-show-everything = 顯示全部
spectate-show-hand = 顯示手牌
spectate-show-nothing = 不顯示任何內容
spectate-watch-placeholder = 觀戰連結或代碼
spectate-watch-tip = 貼上玩家分享的觀戰連結（https://sango.f-00.xyz/spectate/...），或從公開即時對戰清單中選擇一場。
spectate-watch-ready = 觀戰連結或代碼有效。請選擇「觀戰」觀看對戰。
spectate-watch-button = 觀戰
spectate-watch-joining = 正在加入對戰...
spectate-watch-failed = 無法觀看這場對戰：{ $error }
spectate-watch-pair-missing = 觀戰需要這個遊戲的兩個版本。請將乾淨的 { $game } ROM 加入到 { $folder }
spectate-list = 公開直播對戰
spectate-list-refresh = 重新整理清單
spectate-list-loading = 正在載入對戰清單...
spectate-list-failed = 無法載入對戰清單：{ $error }
spectate-list-empty = 目前沒有公開對戰。隱藏對戰仍可透過連結觀看。
spectate-list-patches =
    補丁：
    { $patches }
spectate-list-running =
    { $time } - { $viewers ->
        [1] 1 名觀眾
       *[other] { $viewers } 名觀眾
    }
spectate-list-ended = { $time } - { $ago }
spectate-list-ago-now = 剛剛
spectate-list-ago-minutes =
    { $n ->
        [1] 1 分鐘前
       *[other] { $n } 分鐘前
    }
spectate-list-ago-hours =
    { $n ->
        [1] 1 小時前
       *[other] { $n } 小時前
    }
spectate-list-ago-days =
    { $n ->
        [1] 1 天前
       *[other] { $n } 天前
    }
spectate-list-ended-at = 結束於 { $when }
spectate-list-disconnect-timeout = 連線逾時
spectate-list-disconnect-quit = 手動斷線
spectate-list-disconnect-unknown = 斷線原因不可用
spectate-list-copy-link = 複製觀看連結
lobby-copy-invite-link = 複製邀請連結
session-spectate-unlock-title = 解鎖詳細資訊
playback-pov-versus = { $a } vs { $b }
playback-pov-current = 當前視角: { $name }
playback-pov-left-right = 左: { $left } - 右: { $right }
playback-pov-up-down = 上: { $up } - 下: { $down }
playback-pov-card = 視角指標 (P)
playback-pov-opponent = 對手: { $name }
playback-pov-left = 左: { $name }
playback-pov-right = 右: { $name }
playback-pov-up = 上: { $name }
playback-pov-down = 下: { $name }
session-spectate-setup-of = P{ $seat }：{ $name } 的配置
session-spectate-unlock-tip = 輸入玩家的密碼以解鎖他們在設定中設定的額外細節。
session-spectate-unlock-field = 密碼
session-spectate-unlock-ok = 解鎖
session-spectate-unlock-done = 已解鎖
session-spectate-lock = 鎖定
session-spectate-locked = 已鎖定
session-spectate-unlock-checking = 正在檢查…
session-spectate-unlock-success = { $name } 的視角已解鎖！
session-spectate-unlock-wrong = { $name } 密碼錯誤。
session-spectate-unlock-too-soon = 請稍後再試一次。
spectate-list-hp-bug = HP 過度損失等級 { $level }：每 { $seconds } 秒失去 1 點 HP
spectate-list-missing = 你還不能觀看這場對戰。缺少：{ $missing }
spectate-missing-game = { $game }（不在本 Sango 中）
spectate-missing-sim = 需要 { $game } 的 Sango 版本
spectate-missing-rom = { $game } 的 ROM
spectate-missing-pair = { $game } ROM（需要遊戲的兩個版本：請加入到 { $folder }）
spectate-missing-mod = { $name } { $version }
spectate-live-waiting = 等待對戰繼續...
spectate-live-host-reconnecting = 傳送這場對戰的玩家失去連線。等待他們回來...
spectate-live-reconnecting = 失去連線。正在重新連線...
spectate-live-ended = 對戰已結束。
spectate-live-badge = 直播
spectate-live-catching-up = 正在追蹤
spectate-live-catching-up-speed = 正在追蹤...（{ $speed }x）
spectate-live-watching = 正在觀看即時對戰
spectate-live-behind = { $seconds } 秒落後直播，正在追上
spectate-live-behind-badge = 落後
spectate-live-behind-waiting = 落後直播 { $seconds } 秒，將在下一個自訂畫面時追上
spectate-live-failed = 觀看已停止: { $error }
spectate-watch-not-a-code = 請輸入有效的觀戰連結或代碼。
spectate-viewers-you = { $name }（你）
spectate-viewers-more = 另外 { $count } 人
debug-tab = 除錯
debug-backdrop = 背景星座
debug-active-constellations = 目前背景上：{ $constellations }
debug-reroll = 重新抽取
debug-show-all = 顯示全部 13
debug-backdrop-only = 檢視背景
debug-backdrop-only-tip = 隱藏頂部列以下的所有內容。點擊任意位置或按 Esc 即可恢復。
debug-panel-glow = 面板光暈
debug-panel-glow-size = 光暈大小
debug-panel-border = 邊框不透明度
debug-panel-border-width = 邊框寬度
debug-panel-reset = 重設面板邊框
debug-panel-glow-tip = 此類面板邊框的外觀（深色主題）。括號內為預設值。每次啟動恢復預設值。
debug-tab-glow = 分頁光暈
debug-tab-glow-size = 分頁光暈大小
debug-tab-glow-reset = 重設分頁光暈
debug-tab-glow-tip = 分頁的光暈（頂部列、存檔編輯器、設定）。數值為所選分頁的；懸停時的光暈按比例變化。括號內為預設值。每次啟動恢復預設值。
debug-save-editor = 存檔編輯器
debug-ignore-editor-limits = 忽略編輯器限制
debug-ignore-editor-limits-tip = 存檔在標籤有錯誤時仍可點選（錯誤仍會以紅色顯示），且能力清單停止強制執行連結力量、單一能力與 9 張複製限制。資料夾和兄弟資料夾編輯器在有空位時也接受任何卡（重複的卡、另一版本的 Giga、超出 Mega 和 Giga 上限），Noise Cards 也可在空位放入任何卡（第二張 Joker、相同花色和點數、同一張卡）。每次啟動時為關閉狀態。
debug-netplay = 連線對戰
debug-hide-spectate-name = 隱藏觀戰分頁的名稱
debug-hide-spectate-name-tip = 在頂端列中將觀戰分頁顯示為 ????????，並在畫面設定和畫面編輯器中將「即時觀戰」顯示為 ???? ??????????，以免預告片畫面提前透露這項功能。
debug-replay-as-match = 將重播顯示為進行中的對戰
debug-replay-as-match-tip = 開啟的重播會顯示為其玩家所打的那場對戰：只有該玩家的主機、帶設定抽屜的對戰畫面，以及網路圖。如果這場對戰的連線日誌還在這台電腦上，網路圖就是那場對戰本身的：它的延遲和領先，以及對方每次改變輸入時的回溯，深度與那一秒相同。沒有日誌時為區域網路的。網路狀況測試器的設定會疊加在上面。用於預告片拍攝。從下一次開啟的重播開始生效。
debug-input-playback = 在對戰中把重播的輸入當作我的輸入播放
debug-input-playback-pick = 選擇重播…
debug-input-playback-none = 未選擇重播
debug-input-playback-load-failed = 無法讀取該重播：{ $error }
debug-input-playback-whose = 誰的輸入
debug-input-playback-from = 從
debug-input-playback-to = 到
debug-input-playback-delay = 開始前等待（秒）
debug-input-playback-plan = 播放 { $player } 的 { $seconds } 秒輸入（重播中的 { $from } 到 { $to }），每場對戰開始 { $delay } 秒後開始。
debug-input-playback-bad-time = 時間寫成 m:ss 或秒數，在重播的 { $length } 之內，結束要晚於開始。
debug-input-playback-on = 在我接下來的對戰中播放
debug-input-playback-tip = 用於拍攝預告片。請在代替該玩家的 Sango 上使用：重播的按鍵和觸控筆會作為這一方的輸入，每個 tick 一個，這樣另一方的網路圖會以真實的 Ping 顯示該玩家真實的回滾。輸入用完後，這一方的操作會恢復。每次啟動時關閉。
debug-shown-depth = 網路圖中顯示的預測錯誤深度
debug-shown-depth-real = 實際深度
debug-shown-depth-tip = 在對戰和以對戰形式顯示的重播中，網路圖把每次回滾都顯示為這麼多幀的深度。沒有回滾的幀仍顯示 0。只改變圖表，不影響對戰。用於拍攝預告片。每次啟動時關閉。
debug-net-sim = 網路圖中的網路狀況測試器
debug-net-sim-tip = 在對戰網路圖中加入一個燒瓶按鈕。它的面板會延遲、遺失或重複本方收發的對戰資料，用來刻意測試糟糕的連線。對手看到的是你的連線變差。關閉此項也會關閉這些狀況。
debug-sound-gaps = 聲音中斷（本機跟不上時）
debug-sound-gaps-cut = 直接切斷（以前的做法：會爆音）
debug-sound-gaps-fade = 淡出再淡入（短暫變小）
debug-sound-gaps-extend = 延長最後的音符
debug-sound-gaps-tip = 本機來不及產生聲音時（回滾超過一幀）播放什麼。「延長最後的音符」讓DS的音源晶片自己繼續演奏，正在發聲的每個音符都以各自的樂器繼續，就像在作曲軟體裡把音符拉長。不儲存：每次啟動恢復為延長。
debug-record-sound = 將聲音錄製到檔案
debug-record-sound-tip = 原樣保存輸出到喇叭的聲音（每次最多5分鐘）。每場對戰結束時和取消勾選時，儲存為WAV檔並附每次中斷的清單，位於logs/sound資料夾。
debug-mods = Mod 與修補
debug-reset-package-notes = 重設 README 彈窗
debug-reset-package-notes-tip = 忘記哪些 Mod 與修補已顯示過 README，以及所有「不再顯示」。下次選擇時會再次顯示 README。
debug-package-note-update = 顯示更新說明
debug-package-note-readme = 顯示 README
debug-package-note-tip = 立即顯示 { $title } 的彈出視窗：如同選擇了較新版本時（其 CHANGELOG，沒有則為 README），或如同首次選擇時。不會標記為已讀。
debug-package-note-none = 在「遊玩」分頁選擇一個 Mod 即可預覽其彈出視窗。
net-sim-title = 模擬網路狀況
net-sim-linked = 收發相同
net-sim-reset = 重設
net-sim-both = 傳送和接收
net-sim-outgoing = 傳送
net-sim-incoming = 接收
net-sim-delay = 延遲
net-sim-jitter = 抖動
net-sim-loss = 遺失
net-sim-burst = 連續遺失
net-sim-dup = 重複
net-sim-spikes = 延遲尖峰
net-sim-off = 關
net-sim-spikes-tip = 多久一次，然後多長時間什麼都過不去（之後一次全部到達）。
net-sim-cut = 斷線
net-sim-freeze = 凍結
net-sim-counts = 共 { $seen }：遺失 { $lost }，延遲 { $late }，重複 { $twice }
net-sim-cutting = 已斷線：剩餘 { $s } 秒
net-sim-freezing = 已凍結：剩餘 { $s } 秒
net-sim-slow-rollbacks = 慢回滾
net-sim-late-frame = 延遲一幀
net-sim-slow-tip = 模擬慢電腦而非網路：本機每次回滾多花這麼久，或下一幀延遲一次。
net-sim-tip = 斷線會遺失一切；超過 3 秒對戰會開始重新連線。凍結會扣住一切，結束時一併送達。關閉 Sango 時這些狀況會重設。
net-sim-active-tip = 模擬網路狀況已開啟
settings-ds-native-resolution = 原生解析度的 { $scale } 倍（{ $width }×{ $height }）
mod-error-unavailable = { $name } { $version } 無法使用。
mod-error-unsupported-version = { $name } 不支援此遊戲版本。
mod-error-missing-rom = 此版本的 ROM 遺失。
mod-error-check = 無法使用所選的模組和補丁：{ $details }
save-copy-suffix = 副本
mod-error-rom-image = 無效的 DS 影象：{ $details }
mod-error-missing-region = 遊戲缺少 { $region }。
mod-error-not-for-game = { $package } 不支援 { $target }。
mod-error-two-mods = 僅可選擇一個 Mod。{ $first } 和 { $second } 都是 Mod。
mod-error-duplicate = { $package } 被選擇了兩次。
mod-error-incompatible = { $package } 不能與 { $other } 一起使用。
mod-error-missing-source = { $package } 需要以下 ROM 之一：{ $games }
mod-error-missing-file = { $package } 缺少檔案 { $file }。
mod-error-out-of-range = { $package } 在 { $region } 的 { $offset } 處有超出範圍的編輯。
mod-error-original-mismatch = { $package } 在 { $region } 的 { $offset } 處發現了意外的資料。這個套件可能是為其他版本準備的。
mod-error-conflict = { $first } 和 { $second } 有衝突：{ $reason }
mod-error-conflict-region = 兩者都修改 { $region }
mod-error-conflict-layout = 一個調整 { $resized }，移動了另一個修改的程式碼在 { $other }
mod-error-conflict-files = 兩者都新增或移除檔案
mod-error-bps = 套件 { $package } 的 BPS 補丁失敗：{ $details }
mod-error-bps-plain = { $package } 補丁整個 ROM。請將它放在 Patch 清單的最後，並取消選擇 Mod。
patch-builtin-jp-sounds = 日語音效
patch-builtin-jp-sounds-description = 在美版遊戲中播放日版的音樂、音效和語音。需要匯入日版 ROM（紅傑克或黑王牌）。
patch-builtin-us-sounds = 美版音效
patch-builtin-us-sounds-description = 在日版（Rev 1）遊戲中播放美版的音樂、音效和語音。需要匯入美版 ROM（紅傑克或黑王牌）。
patch-builtin-unobtainable-cards = 無法取得的卡片
patch-builtin-unobtainable-cards-description = 讓存檔編輯器可以把 PegasusMagic GX、LeoKingdom GX 和 DragonSky GX 放進資料夾。遊戲中有這些卡片，但從不發放。不改變遊戲本身。
make-patch-open = 打包 Mod 或補丁
make-patch-heading = 打包 Mod 或補丁
make-patch-back = 返回
make-patch-roms = 修改過的 ROM
make-patch-roms-hint = 選擇你修改過的 ROM，每個版本一個。Sango 會把每個與你匯入的原版 ROM 比較。僅含編輯器規則的包不需要。
make-patch-add-rom = 加入修改過的 ROM…
make-patch-keeps-changes = 未選擇修改過的 ROM：起始套件對遊戲的修改保持不變，只更新下面的內容。
make-patch-remove-rom = 移除
make-patch-unknown-rom = Sango 不支援此版本
make-patch-details = 詳細資訊
make-patch-details-hint = 用相同的名稱和版本再次儲存會取代該包，方便你反覆修改、儲存和測試。
make-patch-kind = 類型
make-patch-field-title = 標題
make-patch-name = 名稱
make-patch-name-hint = 小寫字母、數字和 _。僅日版的包用 rnr3_，其他用 sf3_。
make-patch-version = 版本
make-patch-description = 描述
make-patch-authors = 作者
make-patch-authors-placeholder = 用逗號分隔名字
make-patch-netplay = 連線
make-patch-netplay-hint = 隔離：雙方玩家都需要。原版：僅限不影響對戰的改動，例如聲音。
make-patch-reveal-version = 顯示遊戲版本
make-patch-reveal-version-hint = 在大廳中顯示每位玩家選擇的版本（Red Joker 或 Black Ace），而不只是遊戲。
make-patch-save = 打包並加入我的 Mod
make-patch-working = 正在比較 ROM 並製作包…
make-patch-done = { $name } { $version } 已在你的 Mod 中。位元組修改：{ $edits } - 取代的檔案：{ $files } - 加入的檔案：{ $added }
make-patch-done-replaced = 已取代之前儲存的版本。
make-patch-done-loose = 它在你的 Mod 資料夾中（你的 Mod 列表設定在別處，所以沒有加入列表）。
make-patch-not-carried = 未保留：{ $what }
make-patch-show = 在列表中顯示
make-patch-reveal = 顯示檔案
make-patch-error-not-a-rom = { $file } 不是 DS ROM。
make-patch-error-unsupported = { $file } 不是 Sango 支援的版本。
make-patch-error-no-clean-rom = 未匯入 { $game } 的原版 ROM。
make-patch-error-twice = 選擇了兩個 { $game } 的 ROM。
make-patch-error-no-differences = { $file } 與原版 ROM 相同。
make-patch-error-no-roms = 請至少選擇一個修改過的 ROM，或在進階中勾選版本以製作僅含規則的包。
make-patch-error-version = { $version } 不是類似 1.0.0 的版本號。
make-patch-error-rebuild = 該包無法重建以下內容：{ $what }
make-patch-start-from = 基於
make-patch-start-from-hint = 用已有的包填寫表單，以製作它的下一個版本。
make-patch-start-new = 新的包
make-patch-netplay-group = 群組
make-patch-group = 群組名稱
make-patch-group-hint = 同群組的包彼此相容，例如群組「Apple」中的包可以與群組「Apple」中的任何其他 Mod 或補丁對戰。
make-patch-advanced = 進階
make-patch-advanced-settings = 進階設定
make-patch-versions = 版本
make-patch-versions-hint = 沒有修改過的 ROM 時，包只包含下面的規則，適用於這些版本。
make-patch-source = 來源
make-patch-source-placeholder = 指向出處的連結
make-patch-incompatible = 不能一起使用
make-patch-incompatible-hint = 不能與之一起選擇的包（按名稱）。
make-patch-only-with = 僅限
make-patch-only-with-hint = 設定後，只能與這些包一起選擇。
make-patch-startup = 遊戲開始前畫面的按鍵
make-patch-startup-hint = 如果包在遊戲開始前顯示自己的畫面並等待按鍵，請選擇該按鍵。對戰和重播會自動按下它，不設定則無法開始。可在訓練中測試。
make-patch-startup-none = 無
make-patch-startup-up = 上
make-patch-startup-down = 下
make-patch-startup-left = 左
make-patch-startup-right = 右
make-patch-names-placeholder = 包名，用逗號分隔
make-patch-editor-rules = 編輯器與顯示規則
make-patch-editor-rules-hint = 只改變存檔編輯器允許和顯示的內容，不改變遊戲。
make-patch-any-version-cards = 任一版本的 Giga 卡可放入任何資料夾
make-patch-unobtainable-cards = 無法取得的 GX 卡可放入資料夾
make-patch-card-types = 卡片類型
make-patch-card-types-hint = 存檔編輯器依卡片資料中的一個位元組區分的卡片類型，各有自己的顏色、卡組上限以及 DEF/REG 和 TAG 規則。
make-patch-card-type-n = 卡片類型 { $n }
make-patch-card-type-name = 名稱
make-patch-card-type-color = 顏色
make-patch-card-type-color-placeholder = #rrggbb
make-patch-card-type-strip = 卡組列顯示色條
make-patch-card-type-limit = 卡組上限
make-patch-card-type-limit-placeholder = 無上限
make-patch-card-type-copies = 同一張卡可放多張
make-patch-card-type-def-reg = 可作為 DEF/REG
make-patch-card-type-tag = 可作為 TAG
make-patch-card-type-color-order = 依顏色排序時的位置
make-patch-card-type-color-order-hint = 資料夾編輯器依顏色排序時，這些卡片所在的位置。
make-patch-color-order-default = 緊接在自身顏色之後
make-patch-color-order-before-white = 白色之前
make-patch-color-order-after-white = 白色之後
make-patch-color-order-before-standard = 標準之前
make-patch-color-order-after-standard = 標準之後
make-patch-color-order-before-mega = Mega之前
make-patch-color-order-after-mega = Mega之後
make-patch-color-order-before-giga = Giga之前
make-patch-color-order-after-giga = Giga之後
make-patch-card-type-byte = 起始數值位元組
make-patch-card-type-byte-hint = 數值判定從哪裡開始：讀取卡片16個數值位元組中的第幾個，從0數起（0-15）。「值」為空時不使用。
make-patch-card-type-mask = 遮罩
make-patch-card-type-mask-hint = 比較該位元組的哪些位元：保留遮罩中為1的位元，忽略其餘位元（0x03只保留最低2位元）。為空：0xFF，整個位元組。
make-patch-card-type-mask-placeholder = 0xFF（整個位元組）
make-patch-card-type-values = 取值
make-patch-card-type-values-hint = 該位元組經遮罩後等於其中任一數字時，卡片屬於此類型。帶0x的十六進位或十進位，以逗號分隔。為空：不做數值判定，只依卡片十六進位ID。
make-patch-card-type-values-placeholder = 例如 0x02, 0x06
make-patch-card-type-add = 新增卡片類型
make-patch-card-type-remove = 刪除此卡片類型
make-patch-card-type-bad-number = { $name }：{ $field }「{ $value }」不是數字。
make-patch-card-type-separate-class = 獨立類別
make-patch-card-type-separate-class-hint = 開啟：這些卡是獨立的類別，使用下面的規則。關閉：它們保留原本的類別（Mega、Giga……）及其規則，只採用此類型的顏色和屬性。
make-patch-card-type-copy-limit = 單張卡的數量
make-patch-card-type-ids = 卡片十六進位ID
make-patch-card-type-ids-hint = 除了依數值比對的卡，再依十六進位值指定這些卡。帶0x的十六進位或十進位，以逗號分隔。
make-patch-card-type-ids-placeholder = 例如 0x1A2, 0x1A3
make-patch-brother-roulette = 會出現在兄弟輪盤中
make-patch-standard-letters = 將全形字元顯示為半形
make-patch-standard-letters-hint = 用於日文翻譯：編輯器中 Ａｂ１ 按 Ab1 顯示和搜尋。
make-patch-reload-editor = 選擇時重新載入編輯器
make-patch-reload-default = 預設（Mod 是，補丁否）
make-patch-yes = 是
make-patch-no = 否
make-patch-hidden-label = 即時觀戰中的「隱藏」
make-patch-hidden-default = 版本自帶
make-patch-readme = README
make-patch-readme-hint = 顯示在 Mod 和補丁分頁的包頁面上。Markdown 格式。
make-patch-changelog = 此版本的變更
make-patch-changelog-hint = 此版本變更了什麼。玩家在舊版本之後選擇它時顯示一次。Markdown。
package-note-changes = { $title } { $version } 更新日誌
package-note-dont-show = 不再顯示
package-note-ok = 確定
update-note-title = Sango { $version } 已推出
update-note-later = 稍後
debug-updates = 更新
debug-fake-update = 在「關於」中顯示測試更新
debug-update-note = 顯示更新彈出視窗
debug-update-tip = 一個領先一版的虛構更新：不會下載或安裝任何內容。每次啟動時關閉。
about-sango-credits =
    { "[Sango](https://sango.f-00.xyz/) 無論是誰的貢獻，都讓這個項目成為可能。" }

    { "## 開發" }

    { "- 模擬：[Arisotura](https://github.com/Arisotura) (melonDS), [Claude](https://claude.ai)" }
    { "- 逆向工程：[Claude](https://claude.ai), [F-00](https://f-00.xyz) (SF3/RnR3), [National Security Agency](https://www.nsa.gov) ([Ghidra](http://ghidra.net/))" }
    { "- 100% 存檔：[Leokirb](https://gamefaqs.gamespot.com/community/Leokirb), [F-00](https://f-00.xyz), [Claude](https://claude.ai) (SF3/RnR3)" }
    { "- 建置預設：[F-00](https://f-00.xyz)" }
    { "- 遊戲支援：[F-00](https://f-00.xyz), [Claude](https://claude.ai) (SF3/RnR3)" }
    { "- 實時觀看：[F-00](https://f-00.xyz), [Claude](https://claude.ai)" }
    { "- 模組/補丁系統：[F-00](https://f-00.xyz), [Claude](https://claude.ai)" }
    { "- 細節打磨：[F-00](https://f-00.xyz), [Claude](https://claude.ai)" }
    { "- [其他各種開源專案](https://sango.f-00.xyz/licenses)" }

    { "## 翻譯" }

    { "- 日文：[ChatGPT](https://chatgpt.com/), [Claude](https://claude.ai)" }
    { "- 簡體中文：[ChatGPT](https://chatgpt.com/), [Claude](https://claude.ai)" }
    { "- 西班牙語（拉丁美洲）：[ChatGPT](https://chatgpt.com/), [Claude](https://claude.ai)" }
    { "- 葡萄牙語（巴西）：[ChatGPT](https://chatgpt.com/), [Claude](https://claude.ai)" }
    { "- 法語（法國）：[ChatGPT](https://chatgpt.com/), [Claude](https://claude.ai)" }
    { "- 德語（德國）：[ChatGPT](https://chatgpt.com/), [Claude](https://claude.ai)" }
    { "- 越南語：[ChatGPT](https://chatgpt.com/), [Claude](https://claude.ai)" }
    { "- 俄語（俄羅斯）：[ChatGPT](https://chatgpt.com/), [Claude](https://claude.ai)" }
    { "- 荷蘭語（荷蘭）：[ChatGPT](https://chatgpt.com/), [Claude](https://claude.ai)" }

    { "## 美術" }

    { "- 標誌：[F-00](https://f-00.xyz), Magicjohn, [Claude](https://claude.ai)" }

    { "## 特別感謝" }

    { "- 測試：[F-00](https://f-00.xyz), Darkcross" }
    { "- 公布後測試：[F-00](https://f-00.xyz), Darkcross, VAVA" }
    { "- 一般資訊：[The Rockman EXE Zone](https://www.therockmanexezone.com/wiki/)" }
    { "- The [SSR3 Netplay](https://discord.gg/tW7dxYbgEP) Discord 伺服器" }
    { "- 日本社群" }
    { "- 這個專案的基礎：[Tango](https://github.com/tangobattle)" }
    { "- [CAPCOM](https://www.capcom.com)為《Mega Man Star Force》所創作。" }

    { "感謝大家多年來維持這個系列的活躍，並讓這個專案成為可能。" }

    { "最後但同樣重要的是，所有幫助這個專案基礎得以實現的人，有多個名單適用於 [Sango](https://sango.f-00.xyz/)，程度各有不同：" }
about-tango-credits =
    { "[Tango](https://tango.n1gp.net) 無論是誰的貢獻，都讓這個項目成為可能。" }

    { "## 開發" }

    { "- 模擬：[endrift](https://twitter.com/endrift) (mGBA), [Arisotura](https://github.com/Arisotura) (melonDS)" }
    { "- 逆向工程：[pnw_ssbmars](https://twitter.com/pnw_ssbmars) (BN3), [XKirby](https://github.com/XKirby) (BN3), [luckytyphlosion](https://github.com/luckytyphlosion) (BN6), [LanHikari22](https://github.com/LanHikari22) (BN6), [GreigaMaster](https://twitter.com/GreigaMaster) (BN), [Prof. 9](https://twitter.com/Prof9) (BN), [National Security Agency](https://www.nsa.gov) (Ghidra), [aldelaro5](https://twitter.com/aldelaro5) (Ghidra)" }
    { "- 100% 存檔：[ore4545](https://github.com/ore4545)" }
    { "- 移植：[ubergeek77](https://github.com/ubergeek77) (Linux), [Akatsuki](https://github.com/Akatsuki) (macOS)" }
    { "- 遊戲支援：[weenie](https://github.com/bigfarts) (BN1-6), [GreigaMaster](https://twitter.com/GreigaMaster) (EXE4.5)" }
    { "- 其他雜項：[zachristmas](https://github.com/zachristmas), [Akatsuki](https://github.com/Akatsuki), [sailormoon](https://github.com/sailormoon), [Shiz](https://twitter.com/dev_console), [Karate_Bugman](https://twitter.com/Karate_Bugman)" }
    { "- [無數開源專案](https://tango.n1gp.net/licenses)" }

    { "## 翻譯" }

    { "- 日文：[weenie](https://github.com/bigfarts), [Nonstopmop](https://twitter.com/seventhfonist42), [dhenva](https://twitch.tv/dhenva)" }
    { "- 簡體中文：[weenie](https://github.com/bigfarts)" }
    { "- 繁體中文：[weenie](https://github.com/bigfarts)" }
    { "- 西班牙語（拉丁美洲）：[Karate_Bugman](https://twitter.com/Karate_Bugman)" }
    { "- 葡萄牙語（巴西）：[Darkgaia](https://ayo.so/darkgaiagames), [mushiguchi](https://twitter.com/mushiguchi)" }
    { "- 法語（法國）：[Sheriel Phoenix](https://twitter.com/Sheriel_Phoenix), [Justplay](https://twitter.com/justplayfly)" }
    { "- 德語（德國）：[KenDeep](https://twitch.tv/kendeep_fgc), [ChinaTV](https://twitter.com/ChinaTV9)" }
    { "- 越南語：[ExeDesmond](https://twitter.com/exedesmond), [ShironaNep](https://www.youtube.com/user/minhduc1411vip)" }
    { "- 俄語（俄羅斯）：Passbyword, [Sest0E1emento5](https://www.youtube.com/channel/UCwpjuY9bYqNzsUG1QP50PLQ)" }
    { "- 荷蘭語（荷蘭）：[Virillion](https://twitter.com/Virillion)" }

    { "## 美術" }

    { "- 標語：[saladdammit](https://twitter.com/saladdammit)" }

    { "## 特別感謝" }

    { "- 試玩：[N1GP](https://n1gp.net)" }
    { "- #1 粉絲：[playerzero](https://twitter.com/Playerzero_exe)" }

    { "當然，還要感謝 [CAPCOM](https://www.capcom.com) 爭取製作《Mega Man Battle Network》！" }
