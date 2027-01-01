# Window
# Endonym for this locale; shown in the language picker.
LANGUAGE = 简体中文（中国）

window-title = Sango
# Tooltip on the top bar's close button (fullscreen only).
window-quit = 退出 Sango

# Crash handler dialogs (parent process)
crash = 糟糕，Sango 遇到错误并已崩溃！

    报告此崩溃时，请附上以下日志文件：

    { $path }
crash-no-log = 糟糕，Sango 遇到错误并已崩溃！

    { $error }

# Discord rich presence
discord-presence-looking = 正在寻找对战
discord-presence-in-single-player = 单人游戏中
discord-presence-in-lobby = 大厅中
discord-presence-in-progress = 对战进行中

# Top-bar tabs
tab-play = 对战
tab-replays = 录像
tab-patches = 模组和补丁
tab-settings = 设置

# Play selectors
play-no-game = 未选择游戏
play-no-save = 选择存档
play-no-version = 选择版本
save-actions = 存档操作

# Save management
save-open-folder = 打开文件夹
save-duplicate = 创建副本
save-rename = 重命名
save-delete = 删除
save-rename-confirm = 重命名
save-delete-confirm = 删除
save-action-cancel = 取消
save-delete-prompt = 删除 { $name }？
save-name-placeholder = 新名称
save-new = 新建存档
save-new-confirm = 创建
save-template-default = （默认）
save-template-pick = 选择模板…
empty-scanning-title = 正在扫描游戏库…
empty-scanning-body = 正在读取 ROM、存档和补丁。

# Empty-state hints
empty-no-roms-title = 未找到游戏 ROM
empty-no-roms-body = 将你的 Mega Man Star Force / 流星洛克人 .nds 文件复制到：
play-rom-unclean = 此游戏的 ROM（{ $file }）不是干净的转储。Sango 仍会使用它，但可能与对手的副本不一致。
empty-no-saves-title = 此游戏没有存档文件
empty-no-saves-body = 将此游戏的 .sav 文件放入：
play-patch-toggle = 使用补丁…
play-play = 开始游戏
play-version-placeholder = —

# Play bottom strip
play-link-code = 链接代码（留空以搜索对手）
play-link-code-random = 随机链接代码
play-training = 训练
training-pip = 对手画面
training-opponent-view = 对手画面显示
opponent-view-off = 关闭
opponent-view-picture-in-picture = 画中画（上屏幕）
opponent-view-stack-horizontally = 水平排列
opponent-view-stack-vertically = 垂直排列
training-swap = 交换位置
play-search = 搜索
play-cancel = 离开
play-status-idle = 输入链接代码开始联机对战，留空则进行单人游戏。
play-status-connecting = 正在连接匹配服务器…
play-status-direct-connecting = 正在连接对手…
play-status-waiting-opponent = 正在等待对手…
play-status-negotiating = 正在协商…
play-status-failed = 连接失败：{ $error }
play-status-peer-disconnected = 对方已离开。
play-status-signaling-version-too-old = 此版本的 Sango 过旧，无法进行联机对战。请更新 Sango。
play-status-signaling-version-too-new = 匹配服务器版本过旧，不支持此版本的 Sango。
play-status-signaling-rejected = 匹配服务器拒绝了连接：{ $reason }
play-status-signaling-unreachable = 无法连接到匹配服务器：{ $error }
play-status-signaling-failed = 匹配失败：{ $error }
play-status-peer-connection-failed = 无法连接到对方：{ $error }
play-status-negotiate-expected-hello = 对方未发送预期的握手信息。
play-status-negotiate-version-too-old = 对方运行的是较旧版本的 Sango。
play-status-negotiate-version-too-new = 对方运行的是较新版本的 Sango。
play-status-negotiate-failed = 协商过程中发生错误：{ $error }
lobby-waiting = 等待中…
lobby-no-game = （未选择游戏）
lobby-latency = 延迟：{ $ms } 毫秒
lobby-latency-direct = 延迟（直连）：{ $ms } 毫秒
lobby-latency-relayed = 延迟（中继）：{ $ms } 毫秒
lobby-link-code = 链接代码：{ $code }
lobby-direct-host = 正在 UDP 端口监听：{ $port }
lobby-direct-connect = 正在通过 UDP 连接：{ $target }
lobby-handshake = 正在交换设置…
lobby-match-type = 对战类型
lobby-frame-delay-suggest = 根据延迟推荐
lobby-no-match-types = （此游戏没有可用的对战类型）
lobby-pick-game-first = 请先选择游戏

lobby-compat-ok = 兼容 — 可以开始对战。
lobby-compat-missing-game = 有一方尚未选择游戏。
lobby-compat-missing-rom = 双方未都安装该游戏或补丁。
lobby-compat-fetching-patch = 正在下载本场对战的补丁…
lobby-compat-fetching-patch-progress = 正在下载本场对战的补丁… { $percent }%
lobby-compat-patch-failed = 无法下载本场对战的补丁
lobby-compat-version-mismatch = 游戏版本不一致（补丁 / ROM 不同）。
lobby-compat-sim-too-old = 本游戏的联机对战在对方的 Sango 版本之后有所变更 — 对方需要更新。
lobby-compat-sim-too-new = 本游戏的联机对战在你的 Sango 版本之后有所变更 — 你需要更新。
lobby-compat-setting-off-yours = 你这边的“{ $setting }”已关闭，而对手已开启。请在“{ tab-settings } > { settings-section-netplay }”中开启。
lobby-compat-setting-off-theirs = 对手那边的“{ $setting }”已关闭，而你已开启。对手需要在“{ tab-settings } > { settings-section-netplay }”中开启。
lobby-setting-direct-input = 无线直接输入
lobby-setting-sim14 = Sim 14
lobby-compat-match-mismatch = 对战类型不一致。
lobby-ready = 准备
lobby-unready = 取消准备
lobby-match-starting = 开始中…
lobby-reveal-mine = 公开配置
lobby-reveal-peer-on = 对手正在公开其配置。
lobby-reveal-self-on = 你正在公开自己的配置。
session-opponent = 对手配置
session-self = 我的配置
session-back-to-session = 返回对战
session-build-warning-title = 对手的配置无效
session-build-warning-dismiss = 关闭配置警告
session-build-warning-show-violations = 查看违规项
session-build-warning-hide-violations = 隐藏违规项
session-match-warning-dismiss = 关闭对战警告
session-console-split-title = 两台主机的对战分歧了
session-console-split-body = 从第 { $round } 回合起，玩家1的主机和玩家2的主机在进行两场不同的战斗。对战会继续，但结果不可信。详情见本场对战的联机日志，位于设置中数据路径下的 logs/netplay 文件夹。
session-desync-title = 你和对手的游戏失去同步
session-desync-body = 对战开始约 { $time } 时，两台电脑的模拟不再一致。对战会继续，但结果不可信。详情见本场对战的联机日志，位于设置中数据路径下的 logs/netplay 文件夹。
# PvP telemetry deck cell tooltips
session-stat-tps = 每秒帧数（当前/最大）
session-stat-skew = 时钟偏移
session-stat-lead = 领先
session-stat-depth = 预测错误深度
session-stat-ping = 网络延迟
session-results-victory = 胜利！
session-results-defeat = 败北
session-results-draw = 平局
session-results-no-contest = 对战结束
session-results-disconnected = 对手已断开连接
session-results-no-rounds = 对战在分出任何回合胜负前就已结束。
session-results-vs = vs { $nickname }
session-results-you = 你
session-results-round = 第 { $number } 回合
session-results-draws = { $count } 个回合以平局结束
session-results-watch-replay = 观看录像
session-results-done = 完成

# Folder pane
save-copy = 复制
copied = 已复制！

# Common
save-empty = 此存档没有该视图的数据。
play-no-selection = 选择一个游戏和存档以查看。

# Replays
replays-filter-all-games = 所有游戏
replays-filter-any-time = 任意时间
replays-filter-past-day = 过去 24 小时
replays-filter-past-week = 过去一周
replays-filter-past-month = 过去一个月
replays-filter-past-year = 过去一年
replays-filter-search-placeholder = 搜索录像…
replays-analyzing = 正在分析录像…
replays-show-incomplete = 显示未完成
replays-direct-marker = （直连）
replays-watch = 观看
replays-watch-missing-rom = 观看（未扫描此游戏的 ROM）
replays-export = 导出
replays-export-progress = 正在渲染…
replays-export-cancel = 取消
replays-export-cancelling = 正在取消…
replays-export-success = 渲染完成。
replays-export-error = 渲染失败：{ $error }
replays-export-open = 打开渲染文件
replays-export-render-again = 重新渲染
replays-export-scale = 缩放
replays-export-scale-raw = 原始
replays-export-format = 格式
replays-export-twosided = 双方视角
replays-export-rounds = 回合：
replays-export-setup = 准备
replays-export-rounds-analyzing = 回合：正在分析对战…
replays-export-title = 导出：{ $first } vs { $second }
replays-export-back = 返回
replays-export-render = 渲染…
replays-export-preview = 布局预览：拖动屏幕可移动，拖动角落可调整大小
replays-export-pov = 视角指示器
replays-export-player-short = { $number }P
replays-export-section-video = 视频
replays-export-section-screens = 屏幕
replays-export-section-overlays = 叠加层
replays-export-section-audio = 音频
replays-export-section-rendering = 渲染
playback-close = 关闭
playback-play = 播放
playback-pause = 暂停
playback-options = 选项
playback-speed = 速度
playback-input-display = 输入显示 (I)
playback-pip = 对手画面
playback-opponent-view = 对手画面显示
playback-swap-perspective = 对手视角 (Tab)
playback-clip-tools = 剪辑
playback-clip-start = 标记剪辑起点
playback-clip-end = 标记剪辑终点
playback-clip-clear = 清除剪辑标记
playback-clip-export = 导出剪辑
playback-disconnect = 断开连接
playback-disconnect-prompt = 从此对战断开连接？
playback-disconnect-detail = 你将结束与对手的对战。
playback-cancel = 取消
playback-reconnecting = 连接已断开
playback-reconnecting-detail = 正在重新连接…
playback-exit-hold = 正在退出…
playback-exit-hold-detail = 按住 Esc 退出——松开取消。
playback-priming-match = 正在开始对战…
playback-priming-match-detail = 两边的游戏正在启动到战斗画面。
playback-priming-peer = 正在等待对手…
playback-priming-peer-detail = 对方的游戏仍在启动。
playback-priming-replay = 正在开始录像…
playback-priming-replay-detail = 游戏正在启动到战斗画面。
playback-priming-elapsed = { $secs } 秒
playback-priming-failed = 游戏未能进入战斗。
replays-select-prompt = 选择一个录像。
replays-streamer-hidden-cards = HP 与卡片记录在直播模式下隐藏。
replays-streamer-show = 显示
replays-queue-add = 加入队列
replays-queue-count = 队列中 { $n } 个
replays-queue-play = 播放队列
replays-queue-clear = 清空队列
replays-queue-remove = 从队列移除
replays-queue-missing = 找不到录像文件
replays-queue-up-next = 接下来 { $n } 个
playback-queue-autoplay = 自动播放队列中的下一个
replays-scanning = 正在扫描录像…
play-opponent = 对手
replays-match-type = 对战类型：
replays-duration = 时长：
replays-round-count = { $count } 个回合
replays-incomplete = 未完成
play-you = 自己
patches-refresh = 刷新
patches-refreshing = 正在刷新…
patches-refresh-failed = 刷新失败：{ $error }
patches-install = 安装
patches-uninstall = 卸载
patches-installed = 已安装
patches-cancel = 取消下载
replays-patch-downloading = 正在下载该录像的补丁…
replays-patch-downloading-progress = 正在下载该录像的补丁… { $percent }%
replays-patch-download-failed = 无法下载该录像的补丁
patches-downloading = 正在下载…
patches-downloading-progress = 正在下载… { $percent }%
patches-download-failed = 下载失败
patches-retry = 重试
patches-reveal-package = 显示补丁包

# Patches
patches-update = 更新
patches-updating = 正在更新…
patches-update-failed = 更新失败：{ $error }
patches-open-folder = 打开文件夹
patches-open-mods-folder = 打开模组文件夹
patches-favorite = 收藏
patches-unfavorite = 取消收藏
patches-search-placeholder = 搜索模组和补丁…
patches-filter-all = 全部
patches-filter-installed = 已安装
patches-filter-available = 可用
patches-select-prompt = 请选择一个模组或补丁。
patches-scanning = 正在扫描模组和补丁…
patches-readme-placeholder = 此软件包没有 README。
patches-readme-after-download = 下载此软件包以阅读其 README。
patches-download = 下载
patches-redacted-note = 此版本已撤回，无法再选择。使用它的对战和录像仍可正常运行。
patches-details-authors = 作者：
patches-details-license = 许可证：
patches-details-source = 来源：
patches-details-games = 支持的游戏：
patches-netplay-compatibility = 联机兼容性：
patches-netplay-isolated = 仅限此版本
patches-netplay-vanilla = 可与无补丁的游戏对战
patches-netplay-group = 可与以下对战：{ $group }

# Settings panel
settings-section-general = 常规
settings-section-graphics = 图形
settings-section-netplay = 联机
settings-section-audio = 音频
settings-volume = 音量
settings-nickname = 昵称
settings-language = 语言
settings-data-path = 数据路径
settings-streamer-mode = 直播模式
settings-section-experimental = 实验性功能
settings-enable-save-editor = 启用存档编辑器
settings-experimental-warning = 实验性功能可能损坏或破坏你的存档，可能随时被更改或移除，并且可能缺少使存档在联机对战中保持合法的检查。使用风险自负。
settings-section-about = 关于
settings-section-input = 输入
settings-input-press-key = 按下按键或按钮…
settings-input-add = 添加绑定
settings-input-reset = 恢复默认
settings-input-select-hint = 点击按键以编辑其绑定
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
input-key-mic = 对着麦克风吹气
input-key-speed-up = 快进
input-gamepad-south = A 键
input-gamepad-east = B 键
input-gamepad-west = X 键
input-gamepad-north = Y 键
input-gamepad-select = Select
input-gamepad-start = Start
input-gamepad-mode = 引导键
input-gamepad-left-thumb = 左摇杆
input-gamepad-right-thumb = 右摇杆
input-gamepad-left-shoulder = LB
input-gamepad-right-shoulder = RB
input-gamepad-dpad-up = 方向键 上
input-gamepad-dpad-down = 方向键 下
input-gamepad-dpad-left = 方向键 左
input-gamepad-dpad-right = 方向键 右
input-gamepad-misc1 = 其他 1
input-gamepad-misc2 = 其他 2
input-gamepad-misc3 = 其他 3
input-gamepad-misc4 = 其他 4
input-gamepad-misc5 = 其他 5
input-gamepad-misc6 = 其他 6
input-gamepad-right-paddle1 = 右背键 1
input-gamepad-left-paddle1 = 左背键 1
input-gamepad-right-paddle2 = 右背键 2
input-gamepad-left-paddle2 = 左背键 2
input-gamepad-touchpad = 触摸板
input-gamepad-axis-left-stick-x = 左摇杆 X
input-gamepad-axis-left-stick-y = 左摇杆 Y
input-gamepad-axis-right-stick-x = 右摇杆 X
input-gamepad-axis-right-stick-y = 右摇杆 Y
input-gamepad-axis-trigger-left = 左扳机
input-gamepad-axis-trigger-right = 右扳机
settings-theme = 主题
settings-theme-dark = 深色
settings-theme-light = 浅色
settings-accent = 强调色
settings-accent-tango-green = 探戈绿
settings-accent-megaman-blue = 洛克人蓝
settings-accent-protoman-red = 布鲁斯红
settings-accent-roll-pink = 罗尔粉
settings-accent-gutsman-yellow = 气力人黄
settings-accent-bass-purple = 佛鲁特紫
settings-group-profile = 个人资料
settings-group-interface = 界面
settings-group-storage = 存储
settings-group-patches = 补丁
settings-group-other = 其他
settings-show-first-launch = 显示首次启动界面
settings-group-updates = 更新
settings-group-window = 窗口
settings-group-emulator = 模拟器
settings-matchmaking-endpoint = 匹配服务器地址
settings-data-folder = 数据文件夹
settings-data-folder-open = 打开文件夹
settings-data-folder-change = 更改…
settings-patch-repo = 补丁仓库
settings-enable-patch-autoupdate = 在后台自动更新补丁
settings-disable-updater = 关闭自动更新
settings-netplay-frame-delay = 帧延迟
settings-use-relay = 使用中继服务器
settings-use-relay-auto = 自动
settings-use-relay-always = 总是
settings-use-relay-never = 从不
settings-show-opponent-setup = 对战开始时显示对手的配置
settings-window-size = 窗口大小
settings-fullscreen = 全屏
settings-ui-scale = UI 缩放
settings-video-filter-none = 无
settings-video-filter = 视频滤镜
settings-fractional-scaling = 分数缩放
settings-fractional-scaling-note = 开启后可不受限制地调整屏幕大小（像素可能会变得大小不一）。
settings-group-ds = 任天堂DS
settings-ds-screen-stacking = 屏幕排列
settings-ds-screen-stacking-horizontal = 水平
settings-ds-screen-stacking-vertical = 垂直
settings-ds-screen-stacking-primary-only = 仅主屏幕
settings-ds-primary-screen = 主屏幕
settings-ds-primary-screen-upper = 上屏
settings-ds-primary-screen-touch = 触摸屏
updater-current-version = 当前版本：{ $version }
updater-latest-version = 最新版本：{ $version }
updater-loading = 检查中…
updater-up-to-date = v{ $version }（最新）
updater-downloading = 正在下载：{ $pct }%
updater-ready-to-update = 更新已下载，准备安装。
updater-update-now = 立即更新

# Welcome screen
welcome-title = 欢迎使用 Sango！
welcome-subtitle = 开始游玩前，你只需完成几个步骤。
welcome-step-intro = 这个项目是什么？
welcome-intro-description = Sango 是 Mega Man Star Force / 流星洛克人系列游戏的回滚网络代码方案和存档编辑器。
welcome-intro-display = Sango 的界面在 1920×1080 的屏幕、125% 的界面缩放下效果最佳。你可以在这里或稍后在设置中更改界面缩放。
welcome-next = 下一步
welcome-back = 返回
welcome-finish = 完成
welcome-step-roms = 导入你的 ROM
welcome-step-roms-description = 将你的 Mega Man Star Force / 流星洛克人 .nds 文件复制到：
welcome-step-roms-clean-only = 只允许使用干净、未打补丁的 ROM，不得预先应用汉化补丁等修改。
welcome-rom-sf1 = Star Force 1 / Ryuusei no Rockman（任意版本）
welcome-rom-sf2 = Star Force 2 / Ryuusei no Rockman 2（任意版本）
welcome-rom-required-art = 部分图像需要
welcome-rom-sf3-us = Mega Man Star Force 3（美版）
welcome-rom-sf3-jp = Ryuusei no Rockman 3（日版）
welcome-rom-black-ace = Black Ace
welcome-rom-red-joker = Red Joker
welcome-rom-clean = 已找到（必需）
welcome-rom-found-optional = 已找到（可选）
welcome-rom-missing-required = 缺失（必需）
welcome-rom-missing-optional = 缺失（可选）
welcome-rom-modified = 找到 { $count } 个修改过的副本（只能使用未修改的干净转储）
welcome-rom-modified-ignored = 另外找到 { $count } 个修改过的副本（不使用）
welcome-roms-pair-needed = 要继续，必须添加同一地区的 Black Ace 和 Red Joker 两个 ROM：Mega Man Star Force 3 Black Ace 和 Red Joker（美版），或 流星洛克人3 Black Ace 和 Red Joker（日版）（也可以美版和日版都添加）。
welcome-roms-ready = 就绪：已找到干净的 Black Ace 和 Red Joker。你可以继续。
welcome-roms-art-missing = 缺少这些游戏时，部分卡片图片将无法显示。你可以稍后再添加。
welcome-step-saves = 添加存档
welcome-step-saves-description = 将你的 Mega Man Star Force 3 / 流星洛克人3 存档文件放入：
welcome-open-saves-folder = 打开存档文件夹
welcome-saves-format = Sango 读取 256 KB 的原始存档转储，例如 melonDS 的 .sav 文件或烧录卡的存档。不支持 DeSmuME 的 .dsv 文件。
welcome-saves-found = 找到的存档：Black Ace { $black_ace } 个，Red Joker { $red_joker } 个
welcome-saves-none = 尚未找到存档。如果你没有存档，可以用存档编辑器新建；其他存档随时都可以稍后导入。
welcome-step-nickname = 设置你的昵称和颜色
welcome-step-nickname-description = 你可以随时在设置中更改它们。
welcome-open-folder = 打开 ROM 文件夹
welcome-sf3-retail-required = 请将同一地区的干净 Black Ace 和 Red Joker（Mega Man Star Force 3 或 Ryuusei no Rockman 3）放入 ROM 文件夹。

# Common actions
rescan = 重新扫描

# Sango localization
tab-spectate = 观战
save-convert = 转换为 { $version }…
save-convert-confirm = 转换
save-convert-prompt = 将 { $name } 转换为 { $version }？存档的备份将保存到存档备份文件夹。
save-delete-file = 删除 { $data }
save-copy-file = 将 { $data } 复制到…
save-copy-file-to = 将 { $data } 覆盖
save-copy-file-pick = 选择一个存档…
save-copy-confirm = 复制
save-copy-overwrites = 复制会覆盖存档中的现有 DATA 槽。
save-delete-file-prompt = 删除 { $data } 的 { $name }？存档的备份将保存到存档备份文件夹。
empty-data-slot-title = { $data } 是空的
empty-data-slot-body = 此 DATA 槽中没有存档数据。请选择另一个，或从存档操作菜单中复制一个进来。
play-patches-none-selected = 未选择补丁
play-patches-one-selected = 选择了 1 个补丁
play-patches-n-selected = { $count } 个补丁已选择
play-patches-selection = 补丁选择
patches-selection-order-hint = 最高补丁在出现不兼容时具有优先级
patches-selection-done = 完成
patches-selection-clear = 清除全部
patches-selection-available = 可用补丁
patches-selection-selected = 已选补丁
patches-selection-none-available = 此版本暂无补丁。
patches-selection-none-selected = 未选择补丁。点击右侧的补丁以添加。
lobby-no-mod = 无模组
play-mods-no-mod = 无模组
play-fight-blocked = 此存档在修复这些问题前无法使用：
play-search-pair-missing = 搜索对战需要这个游戏的两个版本。请将干净的 { $game } ROM 添加到：
    { $folder }
lobby-frame-delay-below-hardware = 帧延迟低于 3 的值小于原始硬件性能，不推荐使用，使用时危险自负。
lobby-compat-mods-mismatch = 模组和补丁不匹配：共享的模组必须相同，且双方都需要安装对方所使用的全部内容。
lobby-compat-mods-different-files = 你和对手的 { $package } 文件不同。双方需要使用相同的文件。
lobby-compat-mods-theirs-not-listed = 对手的 { $package } 与服务器上的文件不一致（哈希不同）。对手需要删除该文件并重新下载。
lobby-compat-mods-ours-not-listed = 你的 { $package } 与服务器上的文件不一致（哈希不同）。请删除该文件并重新下载。
session-spectate-title = 观战链接和密码
session-spectate-link = 观战链接
session-spectate-copy-link = 复制观战链接
session-copied = 已复制！
session-spectate-password = 你的观战密码
session-spectate-copy-password = 复制您的密码
session-spectate-password-tip = 有链接的人都能观战。知道你密码的观众还能看到你在“观战”标签页中设置的更多内容。
session-spectate-listed = 此比赛在公开的比赛列表中。
session-spectate-unlisted = 此比赛不在公共列表中：只有拥有链接的人可以观看。
session-spectate-connecting = 正在连接
session-spectate-connecting-tip = 正在向观众开放比赛。
session-spectate-streaming-tip =
    { $viewers ->
        [1] 1 人正在观战
       *[other] { $viewers } 人正在观战
    }
session-spectate-reconnecting = 正在重新连接
session-spectate-reconnecting-tip = 观众失去了与比赛的连接，比赛正在恢复。比赛本身不受影响。
session-spectate-ended = 已结束
session-spectate-ended-tip = 观众观看了比赛的全过程。
session-spectate-stopped = 不可用
session-spectate-stopped-tip = 观众不能再追踪此比赛。比赛本身不受影响。
session-spectate-stopped-tip-error = 观众不能再追踪此比赛（{ $error }）。比赛本身不受影响。
session-results-spectated-winner = { $nickname }获胜！
session-results-spectated-left = 有玩家离开了比赛
session-results-spectated-disconnected = { $nickname }断开连接
replays-export-size-range = 每方必须在{ $min }到{ $max }之间
replays-hp-graph-hide = 隐藏卡片和HP图
replays-hp-graph-show = 显示卡片和HP图
replays-export-no-rounds = 未选择要导出的回合
replays-export-netplay = 联机期间不可用
replays-export-size = 输出分辨率
replays-export-quality = 画质
replays-export-quality-small = 小
replays-export-quality-standard = 标准
replays-export-quality-high = 高
replays-export-quality-lossless = 无损
replays-export-speed = 编码速度
replays-export-speed-faster = 更快
replays-export-speed-balanced = 均衡
replays-export-speed-smaller = 文件更小
replays-export-color = 色彩
replays-export-color-share = 适合分享
replays-export-color-editing = 适合剪辑
replays-export-color-share-hint = 用于分享：网站、手机和视频播放器默认的标准电视范围。
replays-export-color-editing-hint = 每种色阶都与 DS 画出的完全一致（全范围），适合视频剪辑。部分网站和视频播放器会显示得发白。
replays-export-color-full = 完整色彩细节
replays-export-color-full-hint = 在所选分辨率下让小号彩色文字的边缘保持干净，无需将视频加倍。适合在电脑上观看（VLC、mpv）：部分浏览器、手机和视频剪辑软件无法播放。
replays-export-sharp-colors = 清晰色彩
replays-export-sharp-colors-hint = 让伤害数字等小号彩色文字的边缘保持干净。每个像素都会加倍，因此视频为 { $size }：文件更大，导出时间更长。
replays-export-sharp-colors-too-large = 此输出分辨率下不使用：加倍后的视频对许多播放器来说太大。
replays-export-input-display = 输入显示
replays-export-input-players-both = 双方玩家
replays-export-input-display-off = 关闭
replays-export-perspective = 视角
replays-export-audio = 声音
replays-export-audio-shown = 显示的玩家
replays-export-audio-mixed = 双方混合
replays-export-audio-separate = 分开的音轨
replays-export-custom-screen-speedup = 自定义屏幕期间2×速度
replays-export-skip-custom = 跳过自定义屏幕
replays-export-skip-delay = 剪切前延迟
replays-export-skip-lead = 回合开始前保留时间
replays-export-skip-first-delay = 首次剪切前延迟
replays-export-skip-wait-ok = 等待“OK”音效
replays-export-skip-hint-ok = 每个自定义屏幕在打开后保留延迟时间（每回合第一个因白色过场可能仍在播放，使用首次延迟），剪到显示的玩家按下OK，保留OK音效，再剪到下一回合开始前的保留时间。使用回放的对战分析。
replays-export-advanced = 高级模式
replays-export-advanced-hint = 打开高级模式可显示所有设置。此处隐藏的设置保持原值。
replays-export-reset = 恢复默认
replays-export-seconds = 秒
replays-export-skip-range = 请输入 0 到 { $max } 秒
replays-export-skip-hint = 每个自定义屏幕在打开后保留延迟时间，然后剪到下一回合开始前的保留时间。使用回放的对战分析。
replays-export-skip-no-analysis = 跳过自定义屏幕需要此回放的对战分析，但分析尚未完成。请在回合显示后重试。
replays-export-no-battle-music = 去除战斗音乐
replays-export-size-fit = 适应屏幕
replays-export-size-doubled = 为保持色彩清晰，视频将为 { $size }。
replays-export-size-custom = 自定义
replays-export-match-viewer = 与回放查看器一致
replays-export-match-viewer-four-screens = 双主机的自定义位置无法用于视频：每位玩家的屏幕使用单主机的回放布局。
replays-export-match-viewer-effect = 视频滤镜只在窗口中显示，不会进入视频。
replays-export-uneven-pixels = 像素会不均匀：请选择内部分辨率整数倍的输出分辨率。
replays-export-uneven-pixels-sized = { $fractional ->
    [yes] 像素会不均匀：请关闭分数缩放，或选择其他视频尺寸或内部分辨率。
   *[no] 像素会不均匀：在此视频尺寸下，屏幕不是内部分辨率的整数倍。请选择其他视频尺寸或内部分辨率。
}
replays-export-finalizing = 正在收尾…
replays-export-rate = 实时的 { $speed }×
replays-export-time-left = 剩余 { $time }
replays-export-software-fallback = OpenGL 无法启动，因此此视频改用软件渲染器绘制。
replays-export-summary-one-console = 单台主机
replays-export-summary-both-consoles = 两台主机
replays-export-summary-inputs = 输入
playback-speed-custom-screen = 自定义屏幕期间2×速度
playback-input-display-show = 显示输入显示
playback-input-display-player = 玩家{ $number }
playback-input-display-recorder = 录像者
playback-priming-live = 正在初始化直播比赛…
playback-priming-live-loading-detail = 正在加载战斗状态。
playback-priming-live-catchup-detail = 正在运行初始回放。
playback-priming-live-catchup-hint = 加载太慢？尝试降低3D渲染设置（右下角按钮）。
settings-keep-audio-pitch = 保持音乐音调在其他速度下不变
settings-low-latency-audio = 单人游戏中更快的声音(较慢的电脑上可能出现爆音)
settings-sf3-no-battle-music = 静音战斗音乐(全局)
settings-ds-firmware-color = DS 固件颜色
settings-ds-color-greyish-blue = 灰蓝色
settings-ds-color-brown = 棕色
settings-ds-color-red = 红色
settings-ds-color-light-pink = 浅粉色
settings-ds-color-orange = 橙色
settings-ds-color-yellow = 黄色
settings-ds-color-lime = 青柠绿
settings-ds-color-light-green = 浅绿色
settings-ds-color-dark-green = 深绿色
settings-ds-color-turquoise = 绿松石色
settings-ds-color-light-blue = 浅蓝色
settings-ds-color-blue = 蓝色
settings-ds-color-dark-blue = 深蓝色
settings-ds-color-dark-purple = 深紫色
settings-ds-color-light-purple = 浅紫色
settings-ds-color-dark-pink = 深粉色
settings-spectate-endpoint = 观看服务器
settings-group-mods = 模组和补丁
settings-mod-list = 模组列表（文件、文件夹或网址）
settings-mod-list-reload = 重新加载
patches-filter-mods = 模组
patches-filter-patches = 补丁
patches-kind-mod = 模组
patches-kind-patch = 补丁
patches-details-kind = 类型：
patches-built-in = 随 Sango 附带
settings-sf3-direct-input = 无线直接输入（除非你清楚自己在做什么，否则不要禁用）
settings-sf3-sim14 = Sim 14（双方玩家都需要启用此选项）
settings-sf3-solo-input = 离线同一战斗步输入（除非你清楚自己在做什么，否则不要禁用）
settings-danger-area = 危险区域
settings-danger-area-warning = 如果你不知道这些设置的作用，请勿改动，除非开发者等可信的人让你更改这里的内容。
settings-hold-guessed = 暂缓显示可能含有预测输入的画面（除非你的电脑性能强得离谱，否则不要启用）
settings-hold-guessed-note = 如果对手的输入需要超过 2 帧的预测，就会显示上一帧，而不是可能有误的那一帧。关闭时只能完全隐藏 2 帧以内预测的回滚瑕疵，开启后预测恰好为 3 帧时也能完全隐藏，但画面会晚 1 帧显示。此设置可能大幅增加回滚所需的处理性能，并因此导致速度下降。如果你的电脑不是性能怪兽，它一定会毁掉你的体验。
settings-ds-layout = 屏幕布局
settings-ds-layout-natural = 自然
settings-ds-layout-vertical = 垂直
settings-ds-layout-horizontal = 水平
settings-ds-layout-hybrid = 混合
settings-ds-layout-custom = 自定义
settings-ds-swap = 交换屏幕
settings-ds-swap-emphasis = 切换屏幕重点
settings-ds-hybrid = 混合模式
settings-ds-rotation = 屏幕旋转
settings-ds-gap = 屏幕间距
settings-ds-sizing = 屏幕尺寸
settings-ds-sizing-even = 均分
settings-ds-sizing-emphasize-top = 强调顶部
settings-ds-sizing-emphasize-bottom = 强调底部
settings-ds-sizing-auto = 自动
settings-ds-sizing-top-only = 仅顶部
settings-ds-sizing-bottom-only = 仅底部
settings-ds-sizing-custom = 自定义
settings-ds-custom-top = 顶部屏幕尺寸倍率
settings-ds-custom-bottom = 底部屏幕尺寸倍率
settings-ds-layout-natural-stacking = 自然（跟随排列方式）
settings-ds-layout-centered = 居中
settings-ds-swap-consoles = 交换主机
settings-ds-swap-console-emphasis = 切换主机重点
settings-ds-sizing-emphasize-console-1 = 强调主机 1
settings-ds-sizing-emphasize-console-2 = 强调主机 2
settings-ds-custom-console-1 = 主机 1 尺寸倍率
settings-ds-custom-console-2 = 主机 2 尺寸倍率
settings-ds-edit-layout = 屏幕编辑器
settings-ds-edit-layout-button = 打开屏幕编辑器
settings-ds-edit-mode = 屏幕设置方式
settings-ds-edit-mode-manual = 手动
settings-ds-edit-mode-interactive = 交互
settings-ds-config = 配置
settings-ds-config-note = 每种模拟会话使用各自的屏幕设置。
settings-ds-place-for = 自定义布局的位置
settings-ds-place-note = 最后一次绘制时游戏区域内的像素（{ $width } × { $height }）。输入位置会切换到“自定义”布局。
settings-ds-place-note-window = 在游戏以此布局显示之前，为窗口内的像素（{ $width } × { $height }）。输入位置会切换到“自定义”布局。
settings-ds-place-size = 大小
layout-editor-title = 屏幕编辑器
layout-editor-both-consoles-of = { $context }（两台主机）
layout-editor-hidden = 下屏幕已隐藏
layout-editor-hidden-of = { $context }，下屏幕已隐藏
layout-editor-other-console = 另一台主机：
layout-editor-console-1 = 主机 1
layout-editor-console-2 = 主机 2
layout-editor-show-options = 显示选项
layout-editor-hide-options = 隐藏选项
layout-editor-hint-line = 拖动两屏之间的线来调整大小，或拖动屏幕来自由摆放（会切换到“自定义”布局）。
layout-editor-hint-custom = 拖动屏幕来移动，拖动其角落来调整大小。边缘会吸附到游戏区域的边缘和中央以及其他屏幕，并排时保留屏幕间距。
layout-editor-hint-hybrid = 拖动屏幕来自由摆放（会切换到“自定义”布局）。
layout-editor-matches = 游玩
layout-editor-replays = 回放
layout-editor-spectating = 实时观战
layout-editor-reset = 重置
layout-editor-done = 完成
layout-editor-top-screen = 上屏幕
layout-editor-bottom-screen = 下屏幕
layout-editor-large-screen = { $screen }（大）
settings-ds-custom-reduced = 空间不足，当前已缩减至 { $size }
settings-ds-custom-invalid = 不是有效尺寸
settings-ds-custom-invalid-whole = 仅支持整数（分数缩放已关闭）
settings-ds-aspect-top = 顶部屏幕宽高比
settings-ds-aspect-bottom = 底部屏幕宽高比
settings-ds-aspect-native = 4:3（原生）
settings-ds-aspect-3ds = 5:3（3DS）
settings-ds-aspect-window = 窗口
settings-ds-filter = 双线性过滤
settings-ds-filter-note = 本质上只是让画面变模糊，如果你讨厌看到像素，就开启它。
settings-group-ds-rendering = 3D 渲染
settings-ds-renderer = 3D 渲染器
settings-ds-renderer-graphics = 3D 渲染器
settings-ds-renderer-software = 软件
settings-ds-renderer-opengl = OpenGL（经典）
settings-ds-renderer-opengl-compute = OpenGL（计算着色器）
settings-ds-renderer-latency-warning = OpenGL 渲染器会带来显著延迟，并增加回滚所需的处理能力和时间，这两个因素叠加会使游戏体验变差（取决于您的电脑性能），这可能会让您和您的对手的体验都变差。了解这些后，您还要冒着在对战中造成卡顿的风险吗？您已收到警告，选择权在您...
settings-ds-internal-resolution = 内部分辨率
session-resolution = 内部分辨率：{ $scale }×
session-resolution-lowered = 内部分辨率：{ $scale }×（已降低至 { $lowered }×）
settings-ds-better-polygons = 改进多边形分割
settings-ds-hires-coordinates = 使用高分辨率坐标
settings-vsync = VSync（重启后生效）
settings-fast-vsync = 快速 VSync（重启后生效）
settings-fast-vsync-note = 在低端设备上会导致性能问题，仅用于达到与关闭 VSync 相同的延迟。
settings-run-ahead = 单人游戏预运行
settings-run-ahead-note = 通过提前模拟，让每次输入提早 1 或 2 帧显示。会额外占用 CPU。仅限单人游戏。每次启动时关闭。
settings-run-ahead-off = 关闭
settings-run-ahead-1 = 1 帧
settings-run-ahead-2 = 2 帧
settings-netgraph-moves-screen = 允许网络状态栏调整游戏画面的位置
settings-hide-netgraph = 隐藏网络状态栏
settings-hide-mouse = 鼠标静止后隐藏
settings-hide-mouse-after = 隐藏前等待（秒）
settings-show-fps = 显示 FPS
settings-game-window = 游戏窗口
settings-game-window-note = 在单独的窗口中，游戏上方没有任何东西（用于帧生成），并可按 F11 或 Alt+Enter 全屏。关闭它后，游戏会回到这里直到本次会话结束。
settings-game-window-main = 在主窗口中
settings-game-window-one = 在单独的窗口中
settings-game-window-two = 每个屏幕各一个窗口
game-window-elsewhere = 游戏在单独的窗口中。
game-window-title = Sango
game-window-title-top = Sango（上屏）
game-window-title-bottom = Sango（下屏）
spectate-tab-live = 直播中的对战
spectate-tab-settings = 观战设置
spectate-dont-allow = 不允许观战
spectate-dont-allow-tip = 你的对战不会出现在公开列表中。只要有观战链接就仍可观看，请只把链接分享给你愿意让其观战的人。对战时，右上角的按钮可以复制链接和查看观战密码。
spectate-public-preset = 观众可见内容
spectate-show-custom-screen = 显示自定义屏幕
spectate-show-custom-done = 完成自定义屏幕后显示
spectate-show-hand-when-done = 完成自定义屏幕后显示手牌
spectate-show-inputs-in-custom = 自定义屏幕期间显示输入
spectate-show-setup = 显示配置
spectate-setup-overridden = 如果对战中启用了“公开配置”，则会自动强制开启。
spectate-show-hand-cards = 显示手牌
spectate-show-hand-count = 显示手牌数量
spectate-hand-when-done-needs = 需要开启“显示手牌”或“显示手牌数量”
spectate-card-class-needs = 需要开启“显示手牌数量”
spectate-show-card-class = 显示卡片类型
spectate-show-lock-on = 显示锁定瞄准标记
spectate-show-lock-on-type = 显示锁定瞄准指示器和类型
spectate-show-noise-number = 显示噪音量百分比
spectate-group-presets = 预设
spectate-group-misc = 其他
spectate-group-custom-screen = 自定义屏幕
spectate-group-card-bar = 战斗卡条
spectate-group-other = 其他
spectate-group-when-spectating = 当观看时
spectate-hidden-noise = 隐藏噪音量类型
spectate-hidden-noise-questions = 隐藏噪音量类型
spectate-hidden-noise-ranges = 范围
spectate-hidden-noise-colour = 颜色仅
spectate-hidden-noise-tip = 当玩家隐藏噪音量百分比时，显示问号、通过颜色表示的范围（低于50%、50%到低于200%、或至少200%）或仅显示颜色。
spectate-presets-tip = 可在此设置观众能看到的内容。知道密码的观众除了能看到普通观战内容，还能看到“使用密码”中勾选的项目。每场对战都会随机生成密码。
spectate-column-normal = 普通观战
spectate-preset-custom = 自定义
spectate-column-password = 使用密码
spectate-show-everything = 显示全部
spectate-show-hand = 显示手牌
spectate-show-nothing = 不显示任何内容
spectate-watch-placeholder = 观战链接或代码
spectate-watch-tip = 粘贴玩家发来的观战链接（https://sango.f-00.xyz/spectate/...），或从公开直播对战列表中选择一场。
spectate-watch-ready = 观战链接或代码有效。请选择“观战”观看对战。
spectate-watch-button = 观战
spectate-watch-joining = 加入比赛中...
spectate-watch-failed = 无法观看这场比赛：{ $error }
spectate-watch-pair-missing = 观战需要这个游戏的两个版本。请将干净的 { $game } ROM 添加到 { $folder }
spectate-list = 公开直播比赛
spectate-list-refresh = 刷新列表
spectate-list-loading = 加载比赛列表中...
spectate-list-failed = 无法加载比赛列表：{ $error }
spectate-list-empty = 目前没有公开比赛。隐藏的比赛仍可通过链接观看。
spectate-list-patches =
    补丁：
    { $patches }
spectate-list-running =
    { $time } - { $viewers ->
        [1] 1 名观众
       *[other] { $viewers } 名观众
    }
spectate-list-ended = { $time } - { $ago }
spectate-list-ago-now = 刚刚
spectate-list-ago-minutes =
    { $n ->
        [1] 1 分钟前
       *[other] { $n } 分钟前
    }
spectate-list-ago-hours =
    { $n ->
        [1] 1 小时前
       *[other] { $n } 小时前
    }
spectate-list-ago-days =
    { $n ->
        [1] 1 天前
       *[other] { $n } 天前
    }
spectate-list-ended-at = 结束于 { $when }
spectate-list-disconnect-timeout = 连接超时
spectate-list-disconnect-quit = 手动断开连接
spectate-list-disconnect-unknown = 断开原因不可用
spectate-list-copy-link = 复制观看链接
lobby-copy-invite-link = 复制邀请链接
session-spectate-unlock-title = 解锁详情
playback-pov-versus = { $a } vs { $b }
playback-pov-current = 当前视角: { $name }
playback-pov-left-right = 左: { $left } - 右: { $right }
playback-pov-up-down = 上: { $up } - 下: { $down }
playback-pov-card = 视角指示器 (P)
playback-pov-opponent = 对手: { $name }
playback-pov-left = 左: { $name }
playback-pov-right = 右: { $name }
playback-pov-up = 上: { $name }
playback-pov-down = 下: { $name }
session-spectate-setup-of = P{ $seat }：{ $name }的配置
session-spectate-unlock-tip = 输入玩家密码以解锁他们设置中的额外信息。
session-spectate-unlock-field = 密码
session-spectate-unlock-ok = 解锁
session-spectate-unlock-done = 已解锁
session-spectate-lock = 锁定
session-spectate-locked = 已锁定
session-spectate-unlock-checking = 正在检查…
session-spectate-unlock-success = { $name } 视角已解锁！
session-spectate-unlock-wrong = { $name } 密码错误。
session-spectate-unlock-too-soon = 请稍后再试。
spectate-list-hp-bug = HP Bug 等级 { $level }: 每 { $seconds } 秒损失 1 HP
spectate-list-missing = 你暂时无法观看此比赛。缺少: { $missing }
spectate-missing-game = { $game } (不在本 Sango 中)
spectate-missing-sim = 需要 { $game } 的 Sango 版本
spectate-missing-rom = { $game } 的 ROM
spectate-missing-pair = { $game } ROM（需要游戏的两个版本：请添加到 { $folder }）
spectate-missing-mod = { $name } { $version }
spectate-live-waiting = 等待比赛继续...
spectate-live-host-reconnecting = 发送此比赛的玩家失去连接。等待他们回来...
spectate-live-reconnecting = 失去连接。正在重新连接...
spectate-live-ended = 比赛已结束。
spectate-live-badge = 直播
spectate-live-catching-up = 正在同步
spectate-live-catching-up-speed = 正在同步... ({ $speed }x)
spectate-live-watching = 正在观看直播
spectate-live-behind = { $seconds } 秒落后观看，正在追上
spectate-live-behind-badge = 落后
spectate-live-behind-waiting = 落后直播 { $seconds } 秒，将在下一个自定义画面时追上
spectate-live-failed = 观看已停止: { $error }
spectate-watch-not-a-code = 请输入有效的观战链接或代码。
spectate-viewers-you = { $name }（你）
spectate-viewers-more = 另外 { $count } 人
debug-tab = 调试
debug-backdrop = 背景星群
debug-active-constellations = 当前背景星群: { $constellations }
debug-reroll = 重新生成
debug-show-all = 显示全部 13 个
debug-backdrop-only = 查看背景
debug-backdrop-only-tip = 隐藏顶部栏以下的所有内容。点击任意位置或按 Esc 即可恢复。
debug-panel-glow = 面板光晕
debug-panel-glow-size = 光晕大小
debug-panel-border = 边框不透明度
debug-panel-border-width = 边框宽度
debug-panel-reset = 重置面板边框
debug-panel-glow-tip = 此类面板边框的外观（深色主题）。括号内为默认值。每次启动恢复默认值。
debug-tab-glow = 标签页光晕
debug-tab-glow-size = 标签页光晕大小
debug-tab-glow-reset = 重置标签页光晕
debug-tab-glow-tip = 标签页的光晕（顶部栏、存档编辑器、设置）。数值为所选标签页的；悬停时的光晕按比例变化。括号内为默认值。每次启动恢复默认值。
debug-save-editor = 存档编辑器
debug-ignore-editor-limits = 忽略编辑器限制
debug-ignore-editor-limits-tip = 存档在标签有错误时仍保持可点击状态（错误仍以红色显示），且能力列表不再强制链接力量、单次使用能力和 9 张复制限制。文件夹和兄弟文件夹编辑器在有空位时也接受任何卡（重复的卡、另一版本的Giga、超出Mega和Giga上限），Noise Cards也可在空位放入任何卡（第二张Joker、相同花色和点数、同一张卡）。每次启动时关闭。
debug-netplay = 联机对战
debug-hide-spectate-name = 隐藏观战标签页的名称
debug-hide-spectate-name-tip = 在顶栏中将观战标签页显示为 ????????，并在画面设置和画面编辑器中将“实时观战”显示为 ???? ??????????，以免预告片画面提前透露这项功能。
debug-replay-as-match = 将回放显示为进行中的对战
debug-replay-as-match-tip = 打开的回放会显示为其玩家所打的那场对战：只有该玩家的主机、带配置抽屉的对战画面，以及网络图。如果这场对战的联机日志还在这台电脑上，网络图就是那场对战本身的：它的延迟和领先，以及对方每次改变输入时的回滚，深度与那一秒相同。没有日志时为局域网的。网络状况测试器的设置会叠加在上面。用于预告片拍摄。从下一次打开的回放开始生效。
debug-input-playback = 在对战中把回放的输入当作我的输入播放
debug-input-playback-pick = 选择回放…
debug-input-playback-none = 未选择回放
debug-input-playback-load-failed = 无法读取该回放：{ $error }
debug-input-playback-whose = 谁的输入
debug-input-playback-from = 从
debug-input-playback-to = 到
debug-input-playback-delay = 开始前等待（秒）
debug-input-playback-plan = 播放 { $player } 的 { $seconds } 秒输入（回放中的 { $from } 到 { $to }），每场对战开始 { $delay } 秒后开始。
debug-input-playback-bad-time = 时间写成 m:ss 或秒数，在回放的 { $length } 之内，结束要晚于开始。
debug-input-playback-on = 在我接下来的对战中播放
debug-input-playback-tip = 用于拍摄预告片。请在代替该玩家的 Sango 上使用：回放的按键和触控笔会作为这一方的输入，每个 tick 一个，这样另一方的网络图会以真实的 Ping 显示该玩家真实的回滚。输入用完后，这一方的操作会恢复。每次启动时关闭。
debug-shown-depth = 网络图中显示的预测错误深度
debug-shown-depth-real = 实际深度
debug-shown-depth-tip = 在对战和以对战形式显示的回放中，网络图把每次回滚都显示为这么多帧的深度。没有回滚的帧仍显示 0。只改变图表，不影响对战。用于拍摄预告片。每次启动时关闭。
debug-net-sim = 网络图中的网络状况测试器
debug-net-sim-tip = 在对战网络图中添加一个烧瓶按钮。它的面板会延迟、丢弃或重复本方收发的对战数据，用于有意测试糟糕的连接。对手看到的是你的连接变差。关闭此项也会关闭这些状况。
debug-sound-gaps = 声音中断（本机跟不上时）
debug-sound-gaps-cut = 直接切断（以前的做法：会爆音）
debug-sound-gaps-fade = 淡出再淡入（短暂变小）
debug-sound-gaps-extend = 延长最后的音符
debug-sound-gaps-tip = 本机来不及生成声音时（回滚超过一帧）播放什么。“延长最后的音符”让DS的音源芯片自己继续演奏，正在发声的每个音符都以各自的乐器继续，就像在作曲软件里把音符拉长。不保存：每次启动恢复为延长。
debug-record-sound = 将声音录制到文件
debug-record-sound-tip = 原样保存输出到扬声器的声音（每次最多5分钟）。每场对战结束时和取消勾选时，保存为WAV文件并附每次中断的列表，位于logs/sound文件夹。
debug-mods = Mod 和补丁
debug-reset-package-notes = 重置 README 弹窗
debug-reset-package-notes-tip = 忘记哪些 Mod 和补丁已显示过 README，以及所有“不再显示”。下次选择时会再次显示 README。
debug-package-note-update = 显示更新说明
debug-package-note-readme = 显示 README
debug-package-note-tip = 立即显示 { $title } 的弹窗：如同选择了更新版本时（其 CHANGELOG，没有则为 README），或如同首次选择时。不会标记为已读。
debug-package-note-none = 在“游玩”标签页选择一个 Mod 即可预览其弹窗。
net-sim-title = 模拟网络状况
net-sim-linked = 收发相同
net-sim-reset = 重置
net-sim-both = 发送和接收
net-sim-outgoing = 发送
net-sim-incoming = 接收
net-sim-delay = 延迟
net-sim-jitter = 抖动
net-sim-loss = 丢包
net-sim-burst = 连续丢包
net-sim-dup = 重复
net-sim-spikes = 延迟尖峰
net-sim-off = 关
net-sim-spikes-tip = 多久一次，然后多长时间什么都过不去（之后一次性全部到达）。
net-sim-cut = 断开
net-sim-freeze = 冻结
net-sim-counts = 共 { $seen }：丢失 { $lost }，延迟 { $late }，重复 { $twice }
net-sim-cutting = 已断开：剩余 { $s } 秒
net-sim-freezing = 已冻结：剩余 { $s } 秒
net-sim-slow-rollbacks = 慢回滚
net-sim-late-frame = 延迟一帧
net-sim-slow-tip = 模拟慢电脑而非网络：本机每次回滚多花这么久，或下一帧延迟一次。
net-sim-tip = 断开会丢弃一切；超过 3 秒对战会开始重新连接。冻结会扣住一切，结束时一并送达。关闭 Sango 时这些状况会重置。
net-sim-active-tip = 模拟网络状况已开启
settings-ds-native-resolution = 原生分辨率的 { $scale } 倍（{ $width }×{ $height }）
mod-error-unavailable = { $name } { $version } 不可用。
mod-error-unsupported-version = { $name } 不支持此游戏版本。
mod-error-missing-rom = 此版本缺少 ROM 文件。
mod-error-check = 无法使用所选的模组和补丁: { $details }
save-copy-suffix = 副本
mod-error-rom-image = 无效的 DS 镜像：{ $details }
mod-error-missing-region = 游戏没有 { $region }。
mod-error-not-for-game = { $package } 不支持 { $target }。
mod-error-two-mods = 只能选择一个模组。{ $first } 和 { $second } 都是模组。
mod-error-duplicate = { $package } 被选择了两次。
mod-error-incompatible = { $package } 不能与 { $other } 一起使用。
mod-error-missing-source = { $package } 需要以下 ROM 之一：{ $games }
mod-error-missing-file = { $package } 缺少文件 { $file }。
mod-error-out-of-range = { $package } 在 { $offset } 处有超出 { $region } 的编辑。
mod-error-original-mismatch = { $package } 在 { $region } 处 { $offset } 发现了意外数据。该模组可能是另一个版本的。
mod-error-conflict = { $first } 和 { $second } 冲突：{ $reason }
mod-error-conflict-region = 两者都修改了 { $region }
mod-error-conflict-layout = 一个调整了 { $resized }，移动了另一个修改的代码在 { $other }
mod-error-conflict-files = 两者都添加或删除了文件
mod-error-bps = 模组 { $package } 的 BPS 补丁失败：{ $details }
mod-error-bps-plain = { $package } 补丁整个 ROM。将其放在补丁列表最后并取消选择模组。
patch-builtin-jp-sounds = 日语声音
patch-builtin-jp-sounds-description = 在美版游戏中播放日版的音乐、音效和语音。需要导入日版 ROM（红 Joker 或黑 Ace）
patch-builtin-us-sounds = 美版声音
patch-builtin-us-sounds-description = 在日版（Rev 1）游戏中播放美版的音乐、音效和语音。需要导入美版 ROM（红 Joker 或黑 Ace）。
patch-builtin-unobtainable-cards = 无法获得的卡片
patch-builtin-unobtainable-cards-description = 让存档编辑器可以把 PegasusMagic GX、LeoKingdom GX 和 DragonSky GX 放进文件夹。游戏中有这些卡片，但从不发放。不改变游戏本身。
make-patch-open = 打包 Mod 或补丁
make-patch-heading = 打包 Mod 或补丁
make-patch-back = 返回
make-patch-roms = 修改过的 ROM
make-patch-roms-hint = 选择你修改过的 ROM，每个版本一个。Sango 会把每个与你导入的原版 ROM 比较。仅含编辑器规则的包不需要。
make-patch-add-rom = 添加修改过的 ROM…
make-patch-keeps-changes = 未选择修改过的 ROM：起始包对游戏的修改保持不变，只更新下面的内容。
make-patch-remove-rom = 移除
make-patch-unknown-rom = Sango 不支持此版本
make-patch-details = 详细信息
make-patch-details-hint = 用相同的名称和版本再次保存会替换该包，方便你反复修改、保存和测试。
make-patch-kind = 类型
make-patch-field-title = 标题
make-patch-name = 名称
make-patch-name-hint = 小写字母、数字和 _。仅日版的包用 rnr3_，其他用 sf3_。
make-patch-version = 版本
make-patch-description = 描述
make-patch-authors = 作者
make-patch-authors-placeholder = 用逗号分隔名字
make-patch-netplay = 联机
make-patch-netplay-hint = 隔离：双方玩家都需要。原版：仅限不影响对战的改动，例如声音。
make-patch-reveal-version = 显示游戏版本
make-patch-reveal-version-hint = 在大厅中显示每位玩家选择的版本（Red Joker 或 Black Ace），而不只是游戏。
make-patch-save = 打包并添加到我的 Mod
make-patch-working = 正在比较 ROM 并制作包…
make-patch-done = { $name } { $version } 已在你的 Mod 中。字节修改：{ $edits } - 替换的文件：{ $files } - 添加的文件：{ $added }
make-patch-done-replaced = 已替换之前保存的版本。
make-patch-done-loose = 它在你的 Mod 文件夹中（你的 Mod 列表设置在别处，所以没有加入列表）。
make-patch-not-carried = 未保留：{ $what }
make-patch-show = 在列表中显示
make-patch-reveal = 显示文件
make-patch-error-not-a-rom = { $file } 不是 DS ROM。
make-patch-error-unsupported = { $file } 不是 Sango 支持的版本。
make-patch-error-no-clean-rom = 未导入 { $game } 的原版 ROM。
make-patch-error-twice = 选择了两个 { $game } 的 ROM。
make-patch-error-no-differences = { $file } 与原版 ROM 相同。
make-patch-error-no-roms = 请至少选择一个修改过的 ROM，或在高级中勾选版本以制作仅含规则的包。
make-patch-error-version = { $version } 不是类似 1.0.0 的版本号。
make-patch-error-rebuild = 该包无法重建以下内容：{ $what }
make-patch-start-from = 基于
make-patch-start-from-hint = 用已有的包填写表单，以制作它的下一个版本。
make-patch-start-new = 新的包
make-patch-netplay-group = 组
make-patch-group = 组名
make-patch-group-hint = 同组的包彼此兼容，例如组“Apple”中的包可以与组“Apple”中的任何其他 Mod 或补丁对战。
make-patch-advanced = 高级
make-patch-advanced-settings = 高级设置
make-patch-versions = 版本
make-patch-versions-hint = 没有修改过的 ROM 时，包只包含下面的规则，适用于这些版本。
make-patch-source = 来源
make-patch-source-placeholder = 指向出处的链接
make-patch-incompatible = 不能一起使用
make-patch-incompatible-hint = 不能与之一起选择的包（按名称）。
make-patch-only-with = 仅限
make-patch-only-with-hint = 设置后，只能与这些包一起选择。
make-patch-startup = 游戏开始前画面的按键
make-patch-startup-hint = 如果包在游戏开始前显示自己的画面并等待按键，请选择该按键。对战和录像会自动按下它，不设置则无法开始。可在训练中测试。
make-patch-startup-none = 无
make-patch-startup-up = 上
make-patch-startup-down = 下
make-patch-startup-left = 左
make-patch-startup-right = 右
make-patch-names-placeholder = 包名，用逗号分隔
make-patch-editor-rules = 编辑器与显示规则
make-patch-editor-rules-hint = 只改变存档编辑器允许和显示的内容，不改变游戏。
make-patch-any-version-cards = 任一版本的 Giga 卡可放入任何文件夹
make-patch-unobtainable-cards = 无法获得的 GX 卡可放入文件夹
make-patch-card-types = 卡片类型
make-patch-card-types-hint = 存档编辑器根据卡片数据中的一个字节区分的卡片类型，各有自己的颜色、卡组上限以及 DEF/REG 和 TAG 规则。
make-patch-card-type-n = 卡片类型 { $n }
make-patch-card-type-name = 名称
make-patch-card-type-color = 颜色
make-patch-card-type-color-placeholder = #rrggbb
make-patch-card-type-strip = 卡组行显示色条
make-patch-card-type-limit = 卡组上限
make-patch-card-type-limit-placeholder = 无上限
make-patch-card-type-copies = 同一张卡可放多张
make-patch-card-type-def-reg = 可作为 DEF/REG
make-patch-card-type-tag = 可作为 TAG
make-patch-card-type-color-order = 按颜色排序时的位置
make-patch-card-type-color-order-hint = 文件夹编辑器按颜色排序时，这些卡片所在的位置。
make-patch-color-order-default = 紧接在自身颜色之后
make-patch-color-order-before-white = 白色之前
make-patch-color-order-after-white = 白色之后
make-patch-color-order-before-standard = 标准之前
make-patch-color-order-after-standard = 标准之后
make-patch-color-order-before-mega = Mega之前
make-patch-color-order-after-mega = Mega之后
make-patch-color-order-before-giga = Giga之前
make-patch-color-order-after-giga = Giga之后
make-patch-card-type-byte = 起始数值字节
make-patch-card-type-byte-hint = 数值判定从哪里开始：读取卡片16个数值字节中的第几个，从0数起（0-15）。“值”为空时不使用。
make-patch-card-type-mask = 掩码
make-patch-card-type-mask-hint = 比较该字节的哪些位：保留掩码中为1的位，忽略其余位（0x03只保留最低2位）。为空：0xFF，整个字节。
make-patch-card-type-mask-placeholder = 0xFF（整个字节）
make-patch-card-type-values = 取值
make-patch-card-type-values-hint = 该字节经掩码后等于其中任一数字时，卡片属于此类型。带0x的十六进制或十进制，用逗号分隔。为空：不做数值判定，只按卡片十六进制ID。
make-patch-card-type-values-placeholder = 例如 0x02, 0x06
make-patch-card-type-add = 添加卡片类型
make-patch-card-type-remove = 删除此卡片类型
make-patch-card-type-bad-number = { $name }：{ $field }“{ $value }”不是数字。
make-patch-card-type-separate-class = 独立类别
make-patch-card-type-separate-class-hint = 开启：这些卡是独立的类别，使用下面的规则。关闭：它们保留原本的类别（Mega、Giga……）及其规则，只采用此类型的颜色和属性。
make-patch-card-type-copy-limit = 单张卡的数量
make-patch-card-type-ids = 卡片十六进制ID
make-patch-card-type-ids-hint = 除了按数值匹配的卡，再按十六进制值指定这些卡。带0x的十六进制或十进制，用逗号分隔。
make-patch-card-type-ids-placeholder = 例如 0x1A2, 0x1A3
make-patch-brother-roulette = 会出现在兄弟轮盘中
make-patch-standard-letters = 将全角字符显示为半角
make-patch-standard-letters-hint = 用于日文翻译：编辑器中 Ａｂ１ 按 Ab1 显示和搜索。
make-patch-reload-editor = 选择时重新加载编辑器
make-patch-reload-default = 默认（Mod 是，补丁否）
make-patch-yes = 是
make-patch-no = 否
make-patch-hidden-label = 实时观战中的“隐藏”
make-patch-hidden-default = 版本自带
make-patch-readme = README
make-patch-readme-hint = 显示在 Mod 和补丁标签页的包页面上。Markdown 格式。
make-patch-changelog = 此版本的更改
make-patch-changelog-hint = 此版本更改了什么。玩家在旧版本之后选择它时显示一次。Markdown。
package-note-changes = { $title } { $version } 更新日志
package-note-dont-show = 不再显示
package-note-ok = 确定
update-note-title = Sango { $version } 已推出
update-note-later = 稍后
debug-updates = 更新
debug-fake-update = 在“关于”中显示测试更新
debug-update-note = 显示更新弹窗
debug-update-tip = 一个领先一版的虚构更新：不会下载或安装任何内容。每次启动时关闭。
about-sango-credits =
    { "[Sango](https://sango.f-00.xyz/) 没有众多人士（直接或间接）的贡献，这一切都不可能实现。" }

    { "## 开发" }

    { "- 模拟：[Arisotura](https://github.com/Arisotura)（melonDS），[Claude](https://claude.ai)" }
    { "- 逆向工程：[Claude](https://claude.ai)，[F-00](https://f-00.xyz)（SF3/RnR3），[National Security Agency](https://www.nsa.gov)（[Ghidra](http://ghidra.net/)）" }
    { "- 100%存档：[Leokirb](https://gamefaqs.gamespot.com/community/Leokirb)，[F-00](https://f-00.xyz)，[Claude](https://claude.ai)（SF3/RnR3）" }
    { "- 构建预设：[F-00](https://f-00.xyz)" }
    { "- 游戏支持：[F-00](https://f-00.xyz)，[Claude](https://claude.ai)（SF3/RnR3）" }
    { "- 实时观战：[F-00](https://f-00.xyz)，[Claude](https://claude.ai)" }
    { "- 模组/补丁系统：[F-00](https://f-00.xyz)，[Claude](https://claude.ai)" }
    { "- 润色：[F-00](https://f-00.xyz)，[Claude](https://claude.ai)" }
    { "- [其他各种开源项目](https://sango.f-00.xyz/licenses)" }

    { "## 翻译" }

    { "- 日语：[ChatGPT](https://chatgpt.com/)，[Claude](https://claude.ai)" }
    { "- 普通话（中国大陆）：[ChatGPT](https://chatgpt.com/)，[Claude](https://claude.ai)" }
    { "- 西班牙语（拉丁美洲）：[ChatGPT](https://chatgpt.com/)，[Claude](https://claude.ai)" }
    { "- 葡萄牙语（巴西）：[ChatGPT](https://chatgpt.com/)，[Claude](https://claude.ai)" }
    { "- 法语（法国）：[ChatGPT](https://chatgpt.com/)，[Claude](https://claude.ai)" }
    { "- 德语（德国）：[ChatGPT](https://chatgpt.com/)，[Claude](https://claude.ai)" }
    { "- 越南语：[ChatGPT](https://chatgpt.com/)，[Claude](https://claude.ai)" }
    { "- 俄语（俄罗斯）：[ChatGPT](https://chatgpt.com/)，[Claude](https://claude.ai)" }
    { "- 荷兰语（荷兰）：[ChatGPT](https://chatgpt.com/)，[Claude](https://claude.ai)" }

    { "## 美术" }

    { "- 标志：[F-00](https://f-00.xyz)，Magicjohn，[Claude](https://claude.ai)" }

    { "## 特别感谢" }

    { "- 测试：[F-00](https://f-00.xyz)，Darkcross" }
    { "- 公布后测试：[F-00](https://f-00.xyz)，Darkcross，VAVA" }
    { "- 一般信息：[The Rockman EXE Zone](https://www.therockmanexezone.com/wiki/)" }
    { "- The [SSR3 Netplay](https://discord.gg/tW7dxYbgEP) 社区Discord服务器" }
    { "- 日本社区" }
    { "- 本项目基于：[Tango](https://github.com/tangobattle)" }
    { "- [CAPCOM](https://www.capcom.com)为创作《Mega Man Star Force》" }

    { "感谢大家多年来让这个系列得以延续，并使本项目成为可能。" }

    { "最后但同样重要的是，所有帮助实现本项目基础的人，此处有多项适用于[Sango](https://sango.f-00.xyz/)，程度不一：" }
about-tango-credits =
    { "[Tango](https://tango.n1gp.net) 没有众多人士（直接或间接）的贡献，这一切都不可能实现。" }

    { "## 开发" }

    { "- 模拟：[endrift](https://twitter.com/endrift)（mGBA），[Arisotura](https://github.com/Arisotura)（melonDS）" }
    { "- 逆向工程：[pnw_ssbmars](https://twitter.com/pnw_ssbmars)（BN3），[XKirby](https://github.com/XKirby)（BN3），[luckytyphlosion](https://github.com/luckytyphlosion)（BN6），[LanHikari22](https://github.com/LanHikari22)（BN6），[GreigaMaster](https://twitter.com/GreigaMaster)（BN），[Prof. 9](https://twitter.com/Prof9)（BN），[National Security Agency](https://www.nsa.gov)（Ghidra），[aldelaro5](https://twitter.com/aldelaro5)（Ghidra）" }
    { "- 100%存档：[ore4545](https://github.com/ore4545)" }
    { "- 移植：[ubergeek77](https://github.com/ubergeek77)（Linux），[Akatsuki](https://github.com/Akatsuki)（macOS）" }
    { "- 游戏支持：[weenie](https://github.com/bigfarts)（BN1-6），[GreigaMaster](https://twitter.com/GreigaMaster)（EXE4.5）" }
    { "- 杂项：[zachristmas](https://github.com/zachristmas)，[Akatsuki](https://github.com/Akatsuki)，[sailormoon](https://github.com/sailormoon)，[Shiz](https://twitter.com/dev_console)，[Karate_Bugman](https://twitter.com/Karate_Bugman)" }
    { "- [无数开源项目](https://tango.n1gp.net/licenses)" }

    { "## 翻译" }

    { "- 日语：[weenie](https://github.com/bigfarts)，[Nonstopmop](https://twitter.com/seventhfonist42)，[dhenva](https://twitch.tv/dhenva)" }
    { "- 普通话（中国大陆）：[weenie](https://github.com/bigfarts)" }
    { "- 普通话（台湾）：[weenie](https://github.com/bigfarts)" }
    { "- 西班牙语（拉丁美洲）：[Karate_Bugman](https://twitter.com/Karate_Bugman)" }
    { "- 葡萄牙语（巴西）：[Darkgaia](https://ayo.so/darkgaiagames), [mushiguchi](https://twitter.com/mushiguchi)" }
    { "- 法语（法国）：[Sheriel Phoenix](https://twitter.com/Sheriel_Phoenix), [Justplay](https://twitter.com/justplayfly)" }
    { "- 德语（德国）：[KenDeep](https://twitch.tv/kendeep_fgc), [ChinaTV](https://twitter.com/ChinaTV9)" }
    { "- 越南语：[ExeDesmond](https://twitter.com/exedesmond), [ShironaNep](https://www.youtube.com/user/minhduc1411vip)" }
    { "- 俄语（俄罗斯）：Passbyword, [Sest0E1emento5](https://www.youtube.com/channel/UCwpjuY9bYqNzsUG1QP50PLQ)" }
    { "- 荷兰语（荷兰）：[Virillion](https://twitter.com/Virillion)" }

    { "## 美术" }

    { "- 标志：[saladdammit](https://twitter.com/saladdammit)" }

    { "## 特别感谢" }

    { "- 试玩：[N1GP](https://n1gp.net)" }
    { "- #1 粉丝：[playerzero](https://twitter.com/Playerzero_exe)" }

    { "当然，还要感谢 [CAPCOM](https://www.capcom.com) 制作《Mega Man Battle Network》！" }
