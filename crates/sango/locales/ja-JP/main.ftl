# Window
# Endonym for this locale; shown in the language picker.
LANGUAGE = 日本語

window-title = Sango
# Tooltip on the top bar's close button (fullscreen only).
window-quit = Sango を終了

# Crash handler dialogs (parent process)
crash = Sango がエラーで終了しました。

    報告の際は次のログファイルを添付してください：

    { $path }
crash-no-log = Sango がエラーで終了しました。

    { $error }

# Discord rich presence
discord-presence-looking = 募集中
discord-presence-in-single-player = 一人用モード中
discord-presence-in-lobby = ロビー待機中
discord-presence-in-progress = 対戦中

# Top-bar tabs
tab-play = 対戦
tab-replays = リプレイ
tab-patches = Modとパッチ
tab-settings = 設定

# Play selectors
play-no-game = ゲーム未選択
play-no-save = セーブを選択
play-no-version = バージョンを選択
save-actions = セーブデータの操作

# Save management
save-open-folder = フォルダを開く
save-duplicate = 複製
save-rename = 名前変更
save-delete = 削除
save-rename-confirm = 名前変更
save-delete-confirm = 削除
save-action-cancel = キャンセル
save-delete-prompt = { $name } を削除しますか？
save-name-placeholder = 新しい名前
save-new = 新規セーブ
save-new-confirm = 作成
save-template-default = （デフォルト）
save-template-pick = テンプレートを選択…
empty-scanning-title = ライブラリをスキャンしています…
empty-scanning-body = ROM・セーブ・パッチを読み込んでいます。

# Empty-state hints
empty-no-roms-title = ROMが見つかりません
empty-no-roms-body = 流星のロックマン／Mega Man Star Force の .nds ファイルを次の場所にコピーしてください：
play-rom-unclean = このゲームの ROM（{ $file }）は正規のダンプではありません。Sango はこのまま使いますが、対戦相手のものと一致しない場合があります。
empty-no-saves-title = このゲームのセーブがありません
empty-no-saves-body = このゲームの .sav ファイルを次の場所に置いてください：
play-patch-toggle = パッチを使用…
play-play = プレイ
play-version-placeholder = —

# Play bottom strip
play-link-code = リンクコード（空欄で対戦相手を検索）
play-link-code-random = ランダムリンクコード
play-training = トレーニング
training-pip = 相手の画面
training-opponent-view = 相手画面の表示
opponent-view-off = OFF
opponent-view-picture-in-picture = ピクチャーインピクチャー（上画面）
opponent-view-stack-horizontally = 横に並べる
opponent-view-stack-vertically = 縦に並べる
training-swap = 左右を入れ替える
play-search = 検索
play-cancel = キャンセル
play-status-idle = ネットプレイするにはリンクコードを入力、空欄で一人用モードになります。
play-status-connecting = マッチメイキングサーバーに接続中…
play-status-direct-connecting = 対戦相手に接続中…
play-status-waiting-opponent = 対戦相手を待っています…
play-status-negotiating = ネゴシエーション中…
play-status-failed = 接続失敗: { $error }
play-status-peer-disconnected = 相手が退出しました。
play-status-signaling-version-too-old = このバージョンのSangoはオンライン対戦には古すぎます。Sangoを更新してください。
play-status-signaling-version-too-new = マッチメイキングサーバーがこのバージョンのSangoに対応していません。
play-status-signaling-rejected = マッチメイキングサーバーに接続を拒否されました: { $reason }
play-status-signaling-unreachable = マッチメイキングサーバーに接続できませんでした: { $error }
play-status-signaling-failed = マッチメイキングに失敗しました: { $error }
play-status-peer-connection-failed = 相手に接続できませんでした: { $error }
play-status-negotiate-expected-hello = 相手から想定したハンドシェイクが届きませんでした。
play-status-negotiate-version-too-old = 相手は古いバージョンのSangoを使用しています。
play-status-negotiate-version-too-new = 相手は新しいバージョンのSangoを使用しています。
play-status-negotiate-failed = ネゴシエーション中にエラーが発生しました: { $error }
lobby-waiting = 待機中…
lobby-no-game = （ゲーム未選択）
lobby-latency = Ping: { $ms } ms
lobby-latency-direct = Ping（直接）: { $ms } ms
lobby-latency-relayed = Ping（中継）: { $ms } ms
lobby-link-code = リンクコード: { $code }
lobby-direct-host = UDP ポート { $port } でホスト中
lobby-direct-connect = UDP で { $target } に接続中
lobby-handshake = 設定交換中…
lobby-match-type = 対戦タイプ
settings-netplay-frame-delay = フレーム遅延
settings-use-relay = リレーサーバーを使用
settings-use-relay-auto = 自動
settings-use-relay-always = 常に使用
settings-use-relay-never = 使用しない
settings-show-opponent-setup = 対戦開始時に相手の構築を表示
lobby-frame-delay-suggest = Pingから推奨
lobby-no-match-types = （このゲームには対戦モードがありません）
lobby-pick-game-first = まずゲームを選んでください
lobby-compat-ok = 互換あり — 対戦できます。
lobby-compat-missing-game = ゲームが選択されていない側があります。
lobby-compat-missing-rom = どちらかにゲームまたはパッチがインストールされていません。
lobby-compat-fetching-patch = この対戦のパッチをダウンロードしています…
lobby-compat-fetching-patch-progress = この対戦のパッチをダウンロードしています… { $percent }%
lobby-compat-patch-failed = この対戦のパッチをダウンロードできませんでした
lobby-compat-version-mismatch = ゲームのバージョンが一致しません（パッチ／ROM が異なる）。
lobby-compat-sim-too-old = このゲームのネットプレイは相手のSangoのバージョン以降に変更されました — 相手の更新が必要です。
lobby-compat-sim-too-new = このゲームのネットプレイはあなたのSangoのバージョン以降に変更されました — 更新が必要です。
lobby-compat-setting-off-yours = 「{ $setting }」が相手はONですが、こちらはOFFです。「{ tab-settings } > { settings-section-netplay }」でONにしてください。
lobby-compat-setting-off-theirs = 「{ $setting }」がこちらはONですが、相手はOFFです。相手が「{ tab-settings } > { settings-section-netplay }」でONにする必要があります。
lobby-setting-direct-input = ワイヤレス入力の直接反映
lobby-setting-sim14 = Sim 14
lobby-compat-match-mismatch = 対戦モードが一致しません。
lobby-ready = 準備完了
lobby-unready = 取消
lobby-match-starting = 開始中…
lobby-reveal-mine = 構築を公開
lobby-reveal-peer-on = 相手は構築を公開しています。
lobby-reveal-self-on = 自分の構築を公開しています。
session-opponent = 相手の構築
session-self = 自分の構築
session-back-to-session = 対戦に戻る
session-build-warning-title = 相手の構築が無効です
session-build-warning-dismiss = 構築の警告を閉じる
session-build-warning-show-violations = 違反内容を表示
session-build-warning-hide-violations = 違反内容を隠す
session-match-warning-dismiss = 対戦の警告を閉じる
session-console-split-title = 2台のゲーム機の対戦がずれました
session-console-split-body = ラウンド { $round } から、プレイヤー1のゲーム機とプレイヤー2のゲーム機で別々の対戦が進んでいます。対戦は続きますが、結果は信頼できません。詳細はこの対戦のネットプレイログにあります（設定のデータパス内の logs/netplay フォルダー）。
session-desync-title = あなたと相手のゲームの同期がずれました
session-desync-body = 対戦開始から約 { $time } の時点で、2台のPCのシミュレーションが一致しなくなりました。対戦は続きますが、結果は信頼できません。詳細はこの対戦のネットプレイログにあります（設定のデータパス内の logs/netplay フォルダー）。
# PvP telemetry deck cell tooltips
session-stat-tps = 毎秒ティック数（現在/上限）
session-stat-skew = ずれ
session-stat-depth = 予測ミス深度
session-stat-ping = ネットワーク遅延
session-results-victory = 勝利！
session-results-defeat = 敗北
session-results-draw = 引き分け
session-results-no-contest = 対戦終了
session-results-disconnected = 相手の接続が切断されました
session-results-no-rounds = ラウンドの決着がつく前に対戦が終了しました。
session-results-vs = vs { $nickname }
session-results-you = あなた
session-results-round = ラウンド{ $number }
session-results-draws = { $count }ラウンドが引き分けに終わりました
session-results-watch-replay = リプレイを再生
session-results-done = 完了

# Folder pane
save-copy = コピー
copied = コピーしました！

# Common
save-empty = このセーブにはこのビューのデータがありません。
play-no-selection = 検査するゲームとセーブを選択してください。

# Replays
replays-filter-all-games = すべて
replays-filter-any-time = すべての期間
replays-filter-past-day = 過去24時間
replays-filter-past-week = 過去1週間
replays-filter-past-month = 過去1か月
replays-filter-past-year = 過去1年
replays-filter-search-placeholder = リプレイを検索…
replays-analyzing = リプレイを解析中…
replays-show-incomplete = 未完了も表示
replays-direct-marker = （ダイレクト）
replays-watch = 再生
replays-watch-missing-rom = 再生（このゲームのROMが未スキャン）
replays-export = 書き出し
replays-export-progress = 録画中…
replays-export-cancel = キャンセル
replays-export-cancelling = キャンセル中…
replays-export-success = 録画が完了しました。
replays-export-error = 録画に失敗しました: { $error }
replays-export-open = 動画を開く
replays-export-render-again = もう一度録画
replays-export-scale = 拡大率
replays-export-scale-raw = RAW
replays-export-format = 形式
replays-export-twosided = 両面表示
replays-export-rounds = ラウンド:
replays-export-setup = 準備
replays-export-rounds-analyzing = ラウンド: 対戦を解析中…
replays-export-title = 書き出し: { $first } vs { $second }
replays-export-back = 戻る
replays-export-render = 録画…
replays-export-preview = レイアウトのプレビュー：画面をドラッグで移動、角をドラッグでサイズ変更
replays-export-pov = POVインジケーター
replays-export-player-short = { $number }P
replays-export-section-video = 映像
replays-export-section-screens = 画面
replays-export-section-overlays = オーバーレイ
replays-export-section-audio = オーディオ
replays-export-section-rendering = 描画
playback-close = 閉じる
playback-options = オプション
playback-speed = 速度
playback-input-display = 入力表示 (I)
playback-pip = 相手の画面
playback-opponent-view = 相手画面の表示
playback-swap-perspective = 相手の視点 (Tab)
playback-clip-tools = クリップ
playback-clip-start = クリップの開始位置を設定
playback-clip-end = クリップの終了位置を設定
playback-clip-clear = クリップ範囲をクリア
playback-clip-export = クリップを書き出す
playback-play = 再生
playback-pause = 一時停止
playback-disconnect = 切断
playback-disconnect-prompt = この試合から切断しますか？
playback-disconnect-detail = 相手との試合を終了します。
playback-cancel = キャンセル
replays-select-prompt = リプレイを選択してください。
replays-streamer-hidden-cards = HPとカードの履歴は配信モードでは非表示です。
replays-streamer-show = 表示
replays-queue-add = キューに追加
replays-queue-count = { $n }件キュー中
replays-queue-play = キューを再生
replays-queue-clear = キューを空にする
replays-queue-remove = キューから削除
replays-queue-missing = リプレイファイルがありません
replays-queue-up-next = 次に{ $n }件
playback-queue-autoplay = キューの次を自動再生
replays-scanning = リプレイをスキャンしています…
play-opponent = 相手
replays-match-type = 対戦タイプ:
replays-duration = 再生時間:
replays-round-count = { $count }ラウンド
replays-incomplete = 未完了
play-you = 自分
patches-refresh = 更新
patches-refreshing = 更新中…
patches-refresh-failed = 更新に失敗しました: { $error }
patches-install = インストール
patches-uninstall = 削除
patches-installed = インストール済み
patches-cancel = ダウンロードをキャンセル
replays-patch-downloading = このリプレイのパッチをダウンロードしています…
replays-patch-downloading-progress = このリプレイのパッチをダウンロードしています… { $percent }%
replays-patch-download-failed = このリプレイのパッチをダウンロードできませんでした
patches-downloading = ダウンロード中…
patches-downloading-progress = ダウンロード中… { $percent }%
patches-download-failed = ダウンロードに失敗しました
patches-retry = 再試行
patches-reveal-package = パッケージを表示

# Patches
patches-update = 更新
patches-updating = 更新中…
patches-update-failed = 更新に失敗しました: { $error }
patches-open-folder = フォルダを開く
patches-open-mods-folder = Modフォルダを開く
patches-favorite = お気に入り
patches-unfavorite = お気に入り解除
patches-search-placeholder = Modとパッチを検索…
patches-filter-all = すべて
patches-filter-installed = インストール済み
patches-filter-available = 利用可能
patches-select-prompt = Modまたはパッチを選択してください。
patches-scanning = Modとパッチを検索中…
patches-readme-placeholder = このパッケージにREADMEはありません。
patches-readme-after-download = READMEを読むには、このパッケージをダウンロードしてください。
patches-download = ダウンロード
patches-redacted-note = このバージョンは公開が取り消されたため、選択できません。使用中の対戦やリプレイは引き続き動作します。
patches-details-authors = 作者:
patches-details-license = ライセンス:
patches-details-source = ソース:
patches-details-games = 対応ゲーム:
patches-netplay-compatibility = ネットプレイ互換性:
patches-netplay-isolated = このバージョンのみ
patches-netplay-vanilla = 未パッチのゲームと対戦可能
patches-netplay-group = 対戦可能: { $group }

# Settings panel
settings-section-general = 一般
settings-section-graphics = グラフィック
settings-section-netplay = ネットプレイ
settings-section-audio = オーディオ
settings-volume = 音量
settings-nickname = ニックネーム
settings-language = 言語
settings-data-path = データパス
settings-streamer-mode = 配信モード
settings-section-experimental = 実験的機能
settings-enable-save-editor = セーブエディターを有効にする
settings-experimental-warning = 実験的機能はセーブデータを破損させたり使用できなくする可能性があり、予告なく変更・削除されることがあります。また、オンライン対戦でセーブを正規の状態に保つためのチェックが省かれている場合があります。自己責任でご利用ください。
settings-section-about = アプリ情報
settings-section-input = 入力
settings-input-press-key = キーまたはボタンを押してください…
settings-input-add = 割り当てを追加
settings-input-reset = 初期設定に戻す
settings-input-select-hint = ボタンをクリックして割り当てを編集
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
input-key-start = スタート
input-key-select = セレクト
input-key-mic = マイクに息をふきかける
input-key-speed-up = 早送り
input-gamepad-south = Aボタン
input-gamepad-east = Bボタン
input-gamepad-west = Xボタン
input-gamepad-north = Yボタン
input-gamepad-select = セレクト
input-gamepad-start = スタート
input-gamepad-mode = ガイド
input-gamepad-left-thumb = 左スティック
input-gamepad-right-thumb = 右スティック
input-gamepad-left-shoulder = LB
input-gamepad-right-shoulder = RB
input-gamepad-dpad-up = 十字キー 上
input-gamepad-dpad-down = 十字キー 下
input-gamepad-dpad-left = 十字キー 左
input-gamepad-dpad-right = 十字キー 右
input-gamepad-misc1 = その他 1
input-gamepad-misc2 = その他 2
input-gamepad-misc3 = その他 3
input-gamepad-misc4 = その他 4
input-gamepad-misc5 = その他 5
input-gamepad-misc6 = その他 6
input-gamepad-right-paddle1 = 右パドル 1
input-gamepad-left-paddle1 = 左パドル 1
input-gamepad-right-paddle2 = 右パドル 2
input-gamepad-left-paddle2 = 左パドル 2
input-gamepad-touchpad = タッチパッド
input-gamepad-axis-left-stick-x = 左スティック X
input-gamepad-axis-left-stick-y = 左スティック Y
input-gamepad-axis-right-stick-x = 右スティック X
input-gamepad-axis-right-stick-y = 右スティック Y
input-gamepad-axis-trigger-left = 左トリガー
input-gamepad-axis-trigger-right = 右トリガー
settings-theme = テーマ
settings-theme-dark = ダーク
settings-theme-light = ライト
settings-accent = アクセントカラー
settings-accent-tango-green = タンゴグリーン
settings-accent-megaman-blue = ロックマンブルー
settings-accent-protoman-red = ブルースレッド
settings-accent-roll-pink = ロールピンク
settings-accent-gutsman-yellow = ガッツマンイエロー
settings-accent-bass-purple = フォルテパープル
settings-group-profile = プロフィール
settings-group-interface = インターフェース
settings-group-storage = 保存先
settings-group-patches = パッチ
settings-group-other = その他
settings-show-first-launch = 初回起動画面を表示
settings-group-updates = アップデート
settings-group-window = ウィンドウ
settings-group-emulator = エミュレーター
settings-matchmaking-endpoint = マッチメイキングエンドポイント
settings-patch-repo = パッチリポジトリ
settings-enable-patch-autoupdate = パッチを自動更新する
settings-disable-updater = 自動更新をオフにする
settings-window-size = ウィンドウサイズ
settings-fullscreen = フルスクリーン
settings-ui-scale = UI拡大率
settings-fractional-scaling = フラクショナルスケーリング
settings-fractional-scaling-note = オンにすると、画面の大きさを自由に変えられます（ピクセルの大きさが不揃いになることがあります）。
settings-group-ds = ニンテンドーDS
settings-ds-screen-stacking = 画面の配置
settings-ds-screen-stacking-horizontal = 横並び
settings-ds-screen-stacking-vertical = 縦並び
settings-ds-screen-stacking-primary-only = メイン画面のみ
settings-ds-primary-screen = メイン画面
settings-ds-primary-screen-upper = 上画面
settings-ds-primary-screen-touch = タッチ画面
settings-video-filter-none = なし
settings-video-filter = ビデオフィルター
updater-current-version = 現在のバージョン: { $version }
updater-latest-version = 最新バージョン: { $version }
updater-loading = 確認中…
updater-up-to-date = v{ $version } (最新)
updater-downloading = ダウンロード中: { $pct }%
updater-ready-to-update = 更新の準備が完了しました。
updater-update-now = 今すぐ更新

# Welcome screen
welcome-title = Sango へようこそ！
welcome-subtitle = 対戦できる前にいくつかの初期設定をしてください。
welcome-step-intro = このプロジェクトについて
welcome-intro-description = Sango は、流星のロックマン / Mega Man Star Force シリーズ向けのロールバック通信対戦とセーブデータエディターです。
welcome-intro-display = Sango の画面は 1920×1080 の画面、UI の拡大率 125% での使用をおすすめします。拡大率はここか、あとから設定で変更できます。
welcome-next = 次へ
welcome-back = 戻る
welcome-finish = 完了
welcome-step-roms = ROM をインポート
welcome-step-roms-description = 流星のロックマン／Mega Man Star Force の .nds ファイルを次の場所にコピーしてください：
welcome-step-roms-clean-only = 改変されていない正規のROMのみ使用できます。翻訳パッチなどの改変をあらかじめ当てないでください。
welcome-rom-sf1 = 流星のロックマン（どのバージョンでも可）
welcome-rom-sf2 = 流星のロックマン2（どのバージョンでも可）
welcome-rom-required-art = 一部の画像に必要
welcome-rom-sf3-us = Mega Man Star Force 3（北米版）
welcome-rom-sf3-jp = 流星のロックマン3（日本版）
welcome-rom-black-ace = ブラックエース
welcome-rom-red-joker = レッドジョーカー
welcome-rom-clean = 見つかりました（必須）
welcome-rom-found-optional = 見つかりました（任意）
welcome-rom-missing-required = 見つかりません（必須）
welcome-rom-missing-optional = 見つかりません（任意）
welcome-rom-modified = 改変されたコピーが{ $count }個見つかりました（改変されていない正規のダンプのみ使用できます）
welcome-rom-modified-ignored = 改変されたコピーも{ $count }個見つかりました（使用されません）
welcome-roms-pair-needed = 続行するには、同じ地域のブラックエースとレッドジョーカーのROMを両方追加してください：Mega Man Star Force 3 Black Ace と Red Joker（US）、または 流星のロックマン3 ブラックエースとレッドジョーカー（日本）（US版と日本版の両方でも可）。
welcome-roms-ready = 準備完了：正規のブラックエースとレッドジョーカーが見つかりました。続行できます。
welcome-roms-art-missing = 足りないゲームがあると、一部のカードの画像が表示されません。あとから追加することもできます。
welcome-step-saves = セーブデータを追加
welcome-step-saves-description = 流星のロックマン3 / Mega Man Star Force 3 のセーブデータを次の場所に置いてください：
welcome-open-saves-folder = セーブフォルダを開く
welcome-saves-format = Sango が読み込めるのは 256 KB の生のセーブデータです（melonDS の .sav やフラッシュカートのセーブなど）。DeSmuME の .dsv ファイルには対応していません。
welcome-saves-found = 見つかったセーブデータ：ブラックエース { $black_ace } 個、レッドジョーカー { $red_joker } 個
welcome-saves-none = セーブデータがまだ見つかりません。持っていない場合はセーブデータエディターで新しく作成できます。ほかのセーブデータはいつでもあとから取り込めます。
welcome-step-nickname = ニックネームと色を設定
welcome-step-nickname-description = どちらも設定からいつでも変更できます。
welcome-open-folder = ROM フォルダを開く
welcome-sf3-retail-required = 同じ地域のブラックエースとレッドジョーカー（Mega Man Star Force 3 または 流星のロックマン3）の正規の ROM を ROM フォルダに追加してください。

# Common actions
rescan = 再スキャン

# Reconnect / data folder / save-view tabs
session-stat-lead = リード
playback-reconnecting = 接続が切れました
playback-reconnecting-detail = 再接続中…
playback-exit-hold = 終了中…
playback-exit-hold-detail = Escを押し続けると終了します。離すとキャンセルされます。
playback-priming-match = 試合を開始中…
playback-priming-match-detail = 両方のゲームをバトルまで起動しています。
playback-priming-peer = 相手を待っています…
playback-priming-peer-detail = 相手のゲームはまだ起動中です。
playback-priming-replay = リプレイを開始中…
playback-priming-replay-detail = ゲームをバトルまで起動しています。
playback-priming-elapsed = { $secs }秒
playback-priming-failed = ゲームがバトルまで到達しませんでした。
settings-data-folder = データフォルダ
settings-data-folder-open = フォルダを開く
settings-data-folder-change = 変更…

# Sango localization
tab-spectate = 観戦
save-convert = バージョン { $version } に変換…
save-convert-confirm = 変換
save-convert-prompt = { $name } を { $version } に変換しますか？セーブのバックアップは save-backups フォルダに保存されます。
save-delete-file = { $data } を削除
save-copy-file = { $data } を…にコピー
save-copy-file-to = { $data } を上書きしてコピー
save-copy-file-pick = セーブを選択…
save-copy-confirm = コピー
save-copy-overwrites = コピーすると、セーブの既存 DATA スロットが上書きされます。
save-delete-file-prompt = { $data } を { $name } から削除しますか？セーブのバックアップは save-backups フォルダに保存されます。
empty-data-slot-title = { $data } は空です
empty-data-slot-body = この DATA スロットにはセーブデータがありません。もう一方を選択するか、セーブデータの操作メニューからコピーしてください。
play-patches-none-selected = パッチが選択されていません
play-patches-one-selected = 1 つのパッチが選択されています
play-patches-n-selected = { $count } 個のパッチが選択されています
play-patches-selection = パッチ選択
patches-selection-order-hint = 互換性の問題が発生した場合、最も新しいパッチが優先されます
patches-selection-done = 完了
patches-selection-clear = ぜんクリア
patches-selection-available = 利用可能なパッチ
patches-selection-selected = 選択されたパッチ
patches-selection-none-available = このバージョンにはパッチがまだありません
patches-selection-none-selected = パッチが選択されていません。右側のパッチをクリックして追加してください。
lobby-no-mod = Mod がありません
play-mods-no-mod = Mod がありません
play-fight-blocked = このセーブは以下の問題を修正するまで使用できません:
play-search-pair-missing = 対戦相手を探すには、このゲームの両方のバージョンが必要です。正規の { $game } のROMを次の場所に追加してください：
    { $folder }
lobby-frame-delay-below-hardware = フレーム遅延が 3 未満は元のハードウェアより低く、推奨されません。危険を承知の上でご使用ください。
lobby-compat-mods-mismatch = Mod とパッチが一致していません: 共有するものは同じでなければなりませんし、お互いに相手が使用しているものをすべてインストールする必要があります。
lobby-compat-mods-different-files = { $package }のファイルが対戦相手のものと異なります。同じファイルを使ってください。
lobby-compat-mods-theirs-not-listed = 対戦相手の{ $package }がサーバーのものと一致しません（ハッシュが異なります）。相手がファイルを削除して、もう一度ダウンロードする必要があります。
lobby-compat-mods-ours-not-listed = あなたの{ $package }がサーバーのものと一致しません（ハッシュが異なります）。ファイルを削除して、もう一度ダウンロードしてください。
session-spectate-title = 観戦リンクとパスワード
session-spectate-link = 観戦リンク
session-spectate-copy-link = 観戦リンクをコピー
session-copied = コピーしました！
session-spectate-password = 観戦パスワード
session-spectate-copy-password = パスワードをコピー
session-spectate-password-tip = リンクを知っていれば誰でも観戦できます。パスワードを知っている観戦者には、観戦タブで設定した追加の情報が表示されます。
session-spectate-listed = この対戦は公開対戦リストに表示されています。
session-spectate-unlisted = この対戦は公開リストにありません: リンクを持つ人だけが観戦できます。
session-spectate-connecting = 接続中
session-spectate-connecting-tip = 観戦者を招待しています。
session-spectate-streaming-tip =
    { $viewers ->
        [1] 1人が観戦中
       *[other] { $viewers }人が観戦中
    }
session-spectate-reconnecting = 再接続中
session-spectate-reconnecting-tip = 観戦者が対戦との接続を失いましたが、再接続中です。対戦自体は影響を受けません。
session-spectate-ended = 終了
session-spectate-ended-tip = 観戦者が対戦を最後まで観戦しました。
session-spectate-stopped = 利用不可
session-spectate-stopped-tip = 観戦者がこの対戦をもう観戦できません。対戦自体は影響を受けません。
session-spectate-stopped-tip-error = 観戦者がこの対戦をもう観戦できません ({ $error })。対戦自体は影響を受けません。
session-results-spectated-winner = { $nickname }が勝ちました！
session-results-spectated-left = プレイヤーが対戦を離脱しました
session-results-spectated-disconnected = { $nickname }が切断されました
replays-export-size-range = 各プレイヤーは { $min } から { $max } まででなければなりません
replays-hp-graph-hide = カードとHPグラフを非表示
replays-hp-graph-show = カードとHPグラフを表示
replays-export-no-rounds = エクスポートするラウンドが選択されていません
replays-export-netplay = ネットプレイ中は使用できません
replays-export-size = 出力解像度
replays-export-quality = 画質
replays-export-quality-small = 小さめ
replays-export-quality-standard = 標準
replays-export-quality-high = 高画質
replays-export-quality-lossless = ロスレス
replays-export-speed = エンコード速度
replays-export-speed-faster = 速さ優先
replays-export-speed-balanced = バランス
replays-export-speed-smaller = ファイルサイズ優先
replays-export-color = 色
replays-export-color-share = 共有向け
replays-export-color-editing = 編集向け
replays-export-color-share-hint = 共有向け：サイトやスマホ、動画プレーヤーが想定する標準のテレビ範囲です。
replays-export-color-editing-hint = DSが描いたとおりの色の明るさをそのまま保存（フルレンジ）。動画編集向けです。サイトや動画プレーヤーによっては色が薄く見えます。
replays-export-color-full = 色を画素ごとに保存
replays-export-color-full-hint = 動画を2倍にせず、選んだ解像度のまま小さな色付きの文字の輪郭をきれいにします。PCでの視聴向けです（VLC、mpv）。一部のブラウザーやスマホ、動画編集ソフトでは再生できません。
replays-export-sharp-colors = くっきりした色
replays-export-sharp-colors-hint = ダメージの数字など、小さな色付きの文字の輪郭をきれいに保ちます。画素を2倍にするため動画は{ $size }になり、ファイルが大きく、書き出しも長くなります。
replays-export-sharp-colors-too-large = この出力解像度では使われません。2倍にすると、多くのプレーヤーには大きすぎる動画になります。
replays-export-input-display = 入力表示
replays-export-input-players-both = 両プレイヤー
replays-export-input-display-off = OFF
replays-export-perspective = 視点
replays-export-audio = 音声
replays-export-audio-shown = 表示中のプレイヤー
replays-export-audio-mixed = 両方をミックス
replays-export-audio-separate = 別々のトラック
replays-export-custom-screen-speedup = カスタム画面中は2×速度
replays-export-skip-custom = カスタム画面をスキップ
replays-export-skip-delay = カットまでの遅延
replays-export-skip-lead = ラウンド開始前の残り時間
replays-export-skip-first-delay = 最初のカットまでの遅延
replays-export-skip-wait-ok = 「OK」音を待つ
replays-export-skip-hint-ok = カスタム画面は開いてから遅延の分だけ残し（各ラウンド最初の画面は白いトランジションが続くことがあるため最初の遅延）、表示中のプレイヤーがOKを押すまでカットし、OKの音を残してから、次のターン開始のその時間前までカットします。リプレイの試合分析を使います。
replays-export-advanced = 詳細モード
replays-export-advanced-hint = 詳細モードをONにするとすべての設定が表示されます。ここに表示されない設定は今の値のままです。
replays-export-reset = 初期設定に戻す
replays-export-seconds = 秒
replays-export-skip-range = 0〜{ $max }秒で入力してください
replays-export-skip-hint = カスタム画面は開いてから遅延の分だけ残し、次のターン開始のその時間前までカットします。リプレイの試合分析を使います。
replays-export-skip-no-analysis = カスタム画面のスキップには、このリプレイの試合分析が必要ですが、まだ終わっていません。ラウンドが表示されてからもう一度お試しください。
replays-export-no-battle-music = バトルBGMを除く
replays-export-size-fit = 画面に合わせる
replays-export-size-doubled = くっきりした色のため、動画は{ $size }になります。
replays-export-size-custom = カスタム
replays-export-match-viewer = リプレイ再生画面に合わせる
replays-export-match-viewer-four-screens = 両方の本体用のカスタム配置は動画では使えません：各プレイヤーの画面は本体1台分のリプレイ用レイアウトになります。
replays-export-match-viewer-effect = ビデオフィルターはウィンドウにだけ表示され、動画には入りません。
replays-export-uneven-pixels = ピクセルが不揃いになります：内部解像度のちょうど整数倍になる出力解像度を選んでください。
replays-export-uneven-pixels-sized = { $fractional ->
    [yes] ピクセルが不揃いになります：フラクショナルスケーリングをOFFにするか、別の動画サイズか内部解像度を選んでください。
   *[no] ピクセルが不揃いになります：この動画サイズでは画面が内部解像度の整数倍になりません。別の動画サイズか内部解像度を選んでください。
}
replays-export-finalizing = 仕上げ中…
replays-export-rate = 実時間の{ $speed }×
replays-export-time-left = 残り{ $time }
replays-export-software-fallback = OpenGLを開始できなかったため、この動画はソフトウェアレンダラーで描画されました。
replays-export-summary-one-console = 本体1台
replays-export-summary-both-consoles = 本体2台
replays-export-summary-inputs = 入力表示
playback-speed-custom-screen = カスタム画面中は2×速度
playback-input-display-show = 入力表示を表示
playback-input-display-player = プレイヤー { $number }
playback-input-display-recorder = 録画者
playback-priming-live = 観戦を準備しています…
playback-priming-live-loading-detail = バトルの状態を読み込んでいます。
playback-priming-live-catchup-detail = 現在のバトルに追いついています。
playback-priming-live-catchup-hint = 時間がかかりすぎていますか？3Dレンダラーの設定を下げるのを試してください（右下のボタン）
settings-keep-audio-pitch = 音楽のピッチを他の速度で維持
settings-low-latency-audio = シングルプレイの音を速くする(遅いPCでは音が途切れることがあります)
settings-sf3-no-battle-music = バトルBGMをミュート(全体)
settings-ds-firmware-color = DS ファームウェアの色
settings-ds-color-greyish-blue = 青みがかった灰色
settings-ds-color-brown = ブラウン
settings-ds-color-red = レッド
settings-ds-color-light-pink = ライトピンク
settings-ds-color-orange = オレンジ
settings-ds-color-yellow = イエロー
settings-ds-color-lime = 黄緑色
settings-ds-color-light-green = ライトグリーン
settings-ds-color-dark-green = ダークグリーン
settings-ds-color-turquoise = ターコイズ
settings-ds-color-light-blue = ライトブルー
settings-ds-color-blue = ブルー
settings-ds-color-dark-blue = ダークブルー
settings-ds-color-dark-purple = ダークパープル
settings-ds-color-light-purple = ライトパープル
settings-ds-color-dark-pink = ダークピンク
settings-spectate-endpoint = 観戦サーバー
settings-group-mods = Modとパッチ
settings-mod-list = Mod リスト（ファイル、フォルダまたは URL）
settings-mod-list-reload = 再読み込み
patches-filter-mods = Mod
patches-filter-patches = パッチ
patches-kind-mod = Mod
patches-kind-patch = Patch
patches-details-kind = 種類:
patches-built-in = Sango に同梱
settings-sf3-direct-input = ワイヤレス入力の直接反映（知識がある場合以外は無効にしないでください）
settings-sf3-sim14 = Sim 14（両方のプレイヤーがこのオプションを有効にする必要があります）
settings-sf3-solo-input = オフライン時の同一バトルステップ入力（知識がある場合以外は無効にしないでください）
settings-danger-area = 危険エリア
settings-danger-area-warning = 何の設定か分からない場合は、開発者など信頼できる人から変更するように言われたとき以外、ここの設定を絶対に変更しないでください。
settings-hold-guessed = 予測した入力が映るかもしれないフレームを保留する（PCの性能が桁外れに高い場合以外は有効にしないでください）
settings-hold-guessed-note = 相手の入力に2フレームを超える予測が必要な場合、間違っているかもしれないフレームの代わりに1つ前のフレームを表示します。OFFのときは2フレームまでの予測ですが、ONにすると、ちょうど3フレームの予測でもロールバックによる画面の乱れを完全に隠せます。ただし、画面の表示は1フレーム遅れます。ロールバックに必要な処理能力が大きく増え、その結果、速度が低下することがあります。モンスター級のPCでなければ、プレイ体験は確実に台無しになります。
settings-ds-layout = 画面レイアウト
settings-ds-layout-natural = 自然
settings-ds-layout-vertical = 縦
settings-ds-layout-horizontal = 横
settings-ds-layout-hybrid = ハイブリッド
settings-ds-layout-custom = カスタム
settings-ds-swap = 画面を交換
settings-ds-swap-emphasis = 画面強調を切り替える
settings-ds-hybrid = ハイブリッドモード
settings-ds-rotation = 画面回転
settings-ds-gap = 画面間のギャップ
settings-ds-sizing = 画面サイズ
settings-ds-sizing-even = 均等
settings-ds-sizing-emphasize-top = 上部を強調
settings-ds-sizing-emphasize-bottom = 下部を強調
settings-ds-sizing-auto = 自動
settings-ds-sizing-top-only = 上部のみ
settings-ds-sizing-bottom-only = 下部のみ
settings-ds-sizing-custom = カスタム
settings-ds-custom-top = 上部画面のサイズ倍率
settings-ds-custom-bottom = 下部画面のサイズ倍率
settings-ds-layout-natural-stacking = 自然（並べ方に合わせる）
settings-ds-layout-centered = 中央
settings-ds-swap-consoles = コンソールを交換
settings-ds-swap-console-emphasis = コンソール強調を切り替える
settings-ds-sizing-emphasize-console-1 = コンソール 1 を強調
settings-ds-sizing-emphasize-console-2 = コンソール 2 を強調
settings-ds-custom-console-1 = コンソール 1 のサイズ倍率
settings-ds-custom-console-2 = コンソール 2 のサイズ倍率
settings-ds-edit-layout = 画面エディター
settings-ds-edit-layout-button = 画面エディターを開く
settings-ds-edit-mode = 画面の設定方法
settings-ds-edit-mode-manual = 手動
settings-ds-edit-mode-interactive = インタラクティブ
settings-ds-config = 構成
settings-ds-config-note = エミュレーションのセッションの種類ごとに、それぞれの画面設定を使います。
settings-ds-place-for = カスタムレイアウトの配置
settings-ds-place-note = 最後に描画されたゲーム領域内のピクセル（{ $width } × { $height }）。位置を入力するとカスタムレイアウトに切り替わります。
settings-ds-place-note-window = このレイアウトでゲームが表示されるまでは、ウィンドウ内のピクセル（{ $width } × { $height }）。位置を入力するとカスタムレイアウトに切り替わります。
settings-ds-place-size = サイズ
layout-editor-title = 画面エディター
layout-editor-both-consoles-of = { $context }（両方のコンソール）
layout-editor-hidden = 下画面が非公開
layout-editor-hidden-of = { $context }、下画面が非公開
layout-editor-other-console = もう一方のコンソール：
layout-editor-console-1 = コンソール 1
layout-editor-console-2 = コンソール 2
layout-editor-show-options = オプションを表示
layout-editor-hide-options = オプションを隠す
layout-editor-hint-line = 画面の間の線をドラッグしてサイズを変更するか、画面をドラッグして自由に配置します（カスタムレイアウトに切り替わります）。
layout-editor-hint-custom = 画面をドラッグして移動、角をドラッグしてサイズを変更します。端はゲーム領域の端と中央、他の画面に吸着し、横に並べると画面の間隔を保ちます。
layout-editor-hint-hybrid = 画面をドラッグして自由に配置します（カスタムレイアウトに切り替わります）。
layout-editor-matches = プレイ中
layout-editor-replays = リプレイ
layout-editor-spectating = ライブ観戦
layout-editor-reset = リセット
layout-editor-done = 完了
layout-editor-top-screen = 上画面
layout-editor-bottom-screen = 下画面
layout-editor-large-screen = { $screen }（大）
settings-ds-custom-reduced = スペースが足りないため、現在 { $size } に縮小されています
settings-ds-custom-invalid = サイズではありません
settings-ds-custom-invalid-whole = 整数のみ（分数スケーリングはOFFになっています）
settings-ds-aspect-top = 上部画面のアスペクト比
settings-ds-aspect-bottom = 下部画面のアスペクト比
settings-ds-aspect-native = 4:3（ネイティブ）
settings-ds-aspect-3ds = 5:3（3DS）
settings-ds-aspect-window = ウィンドウ
settings-ds-filter = 双線性フィルタ
settings-ds-filter-note = 要するに画像をぼかすだけです。ピクセルが見えるのが嫌いな人はオンにしてください。
settings-group-ds-rendering = 3D レンダリング
settings-ds-renderer = 3D レンダラー
settings-ds-renderer-graphics = 3Dレンダラー
settings-ds-renderer-software = ソフトウェア
settings-ds-renderer-opengl = OpenGL（クラシック）
settings-ds-renderer-opengl-compute = OpenGL（コンピュートシェーダ）
settings-ds-renderer-latency-warning = OpenGL レンダラーは大きな遅延を追加し、ロールバックに必要な処理能力と時間を増やします。この 2 つが合わさることで、ゲームの体感が悪くなります（お使いのマシンの性能によります）。これはあなただけでなく対戦相手にとっても体験を悪化させる可能性があります。それを踏まえて、対戦中にラグを起こすリスクを取りますか？警告はしました。選択はあなた次第です…
settings-ds-internal-resolution = 内部解像度
session-resolution = 内部解像度: { $scale }×
session-resolution-lowered = 内部解像度: { $scale }×（下げて { $lowered }× に）
settings-ds-better-polygons = ポリゴン分割の改善
settings-ds-hires-coordinates = 高解像度座標を使用
settings-vsync = VSync（再起動後に適用）
settings-fast-vsync = 高速VSync（再起動後に適用）
settings-fast-vsync-note = 低スペックの端末ではパフォーマンスの問題が起きます。VSyncなしと同じ遅延にしたい場合のみ有効です。
settings-run-ahead = シングルプレイのランアヘッド
settings-run-ahead-note = 先行してエミュレートし、入力を1〜2フレーム早く表示します。CPU負荷が増えます。シングルプレイのみ。起動するたびにOFFになります。
settings-run-ahead-off = OFF
settings-run-ahead-1 = 1フレーム
settings-run-ahead-2 = 2フレーム
settings-netgraph-moves-screen = ネットグラフに合わせてゲーム画面の位置を調整する
settings-hide-netgraph = ネットグラフを非表示にする
settings-hide-mouse = 操作がないときマウスカーソルを隠す
settings-hide-mouse-after = 隠すまでの時間（秒）
settings-show-fps = FPSを表示する
settings-game-window = ゲームウィンドウ
settings-game-window-note = 専用ウィンドウではゲームの上に何も表示されず（フレーム生成向け）、F11 または Alt+Enter で全画面にできます。閉じるとセッション終了までゲームはここに戻ります。
settings-game-window-main = メインウィンドウ
settings-game-window-one = 専用ウィンドウ
settings-game-window-two = 画面ごとに専用ウィンドウ
game-window-elsewhere = ゲームは専用ウィンドウに表示されています。
game-window-title = Sango
game-window-title-top = Sango（上画面）
game-window-title-bottom = Sango（下画面）
spectate-tab-live = ライブ対戦
spectate-tab-settings = 観戦設定
spectate-dont-allow = 観戦を許可しない
spectate-dont-allow-tip = 対戦は公開一覧に表示されません。観戦リンクを知っていれば引き続き観戦できるので、観戦を許可する相手にだけリンクを共有してください。対戦中は右上のボタンでリンクのコピーと観戦パスワードの確認ができます。
spectate-public-preset = 観戦者に表示する内容
spectate-show-custom-screen = カスタム画面を表示
spectate-show-custom-done = カスタム画面でOKを押したことを表示
spectate-show-hand-when-done = カスタム画面でOKを押したら手札を表示
spectate-show-inputs-in-custom = カスタム画面中のボタン入力を表示
spectate-show-setup = 構築を表示
spectate-setup-overridden = 対戦で「構築を公開」がONの場合は、必ず表示されます。
spectate-show-hand-cards = 手札の現在のカードを表示
spectate-show-hand-count = 手札にあるカードの数を表示
spectate-hand-when-done-needs = 「手札の現在のカードを表示」または「手札にあるカードの数を表示」が有効になっている必要があります
spectate-card-class-needs = 「手札にあるカードの数を表示」が有効になっている必要があります
spectate-show-card-class = カードのクラスを表示
spectate-show-lock-on = ロックオンサイトを表示
spectate-show-lock-on-type = ロックオンのマークと種類を表示
spectate-show-noise-number = ノイズ率を表示
spectate-group-presets = プリセット
spectate-group-misc = その他
spectate-group-custom-screen = カスタム画面
spectate-group-card-bar = バトルカードバー
spectate-group-other = その他
spectate-group-when-spectating = 観戦中
spectate-hidden-noise = 隠したノイズ率の表示方法
spectate-hidden-noise-questions = ？で表示
spectate-hidden-noise-ranges = 範囲
spectate-hidden-noise-colour = 色だけ
spectate-hidden-noise-tip = プレイヤーがノイズ率を隠しているとき、？、範囲（50%未満、50%以上200%未満、200%以上）、ゲージの色だけのどれで表示するかを選べます。
spectate-presets-tip = 観戦者に表示する内容を設定できます。パスワードを知っている観戦者には、通常の表示に加え、「パスワードあり」で選んだ項目が表示されます。パスワードは対戦ごとにランダムに生成されます。
spectate-column-normal = 通常
spectate-preset-custom = カスタム
spectate-column-password = パスワードあり
spectate-show-everything = すべて表示
spectate-show-hand = 手札を表示
spectate-show-nothing = 何も表示しない
spectate-watch-placeholder = 観戦リンクまたはコード
spectate-watch-tip = プレイヤーから受け取った観戦リンク（https://sango.f-00.xyz/spectate/...）を貼り付けるか、公開ライブ対戦一覧から対戦を選んでください。
spectate-watch-ready = 有効な観戦リンクまたはコードです。「観戦する」を押すと観戦できます。
spectate-watch-button = 観戦する
spectate-watch-joining = 対戦に参加しています...
spectate-watch-failed = この対戦を観戦できません: { $error }
spectate-watch-pair-missing = 観戦するには、このゲームの両方のバージョンが必要です。正規の { $game } のROMを { $folder } に追加してください
spectate-list = 公開中の対戦
spectate-list-refresh = リストを再読み込み
spectate-list-loading = 対戦リストを読み込み中...
spectate-list-failed = 対戦リストを読み込めませんでした: { $error }
spectate-list-empty = 現在公開中の対戦はありません。隠された対戦はリンクを使って観戦可能です。
spectate-list-patches =
    パッチ：
    { $patches }
spectate-list-running =
    { $time } - { $viewers ->
        [1] 1人の観戦者
       *[other] { $viewers }人の観戦者
    }
spectate-list-ended = { $time } - { $ago }
spectate-list-ago-now = 今すぐ
spectate-list-ago-minutes =
    { $n ->
        [1] 1分前
       *[other] { $n }分前
    }
spectate-list-ago-hours =
    { $n ->
        [1] 1時間前
       *[other] { $n }時間前
    }
spectate-list-ago-days =
    { $n ->
        [1] 1日前
       *[other] { $n }日前
    }
spectate-list-ended-at = 終了: { $when }
spectate-list-disconnect-timeout = 接続タイムアウト
spectate-list-disconnect-quit = 手動で切断
spectate-list-disconnect-unknown = 切断理由不明
spectate-list-copy-link = 観戦リンクをコピー
lobby-copy-invite-link = 招待リンクをコピー
session-spectate-unlock-title = 詳細を解除
playback-pov-versus = { $a } vs { $b }
playback-pov-current = 現在のPOV: { $name }
playback-pov-left-right = 左: { $left } - 右: { $right }
playback-pov-up-down = 上: { $up } - 下: { $down }
playback-pov-card = POVインジケーター (P)
playback-pov-opponent = 相手: { $name }
playback-pov-left = 左: { $name }
playback-pov-right = 右: { $name }
playback-pov-up = 上: { $name }
playback-pov-down = 下: { $name }
session-spectate-setup-of = P{ $seat }：{ $name }の構築
session-spectate-unlock-tip = プレイヤーのパスワードを入力して、設定で設定した追加詳細を解除します。
session-spectate-unlock-field = パスワード
session-spectate-unlock-ok = 解除
session-spectate-unlock-done = 解除済み
session-spectate-lock = ロック
session-spectate-locked = ロック中
session-spectate-unlock-checking = 確認中…
session-spectate-unlock-success = { $name }のビューを解除しました！
session-spectate-unlock-wrong = { $name }のパスワードが違います。
session-spectate-unlock-too-soon = 少々お待ちください。
spectate-list-hp-bug = HPバグレベル { $level }: { $seconds }秒ごとに1HP減少
spectate-list-missing = この対戦を観戦できません。不足: { $missing }
spectate-missing-game = { $game } (このSangoにはありません)
spectate-missing-sim = { $game }用のSangoの対応バージョン
spectate-missing-rom = { $game } ROM
spectate-missing-pair = { $game } のROM（両方のバージョンが必要です：{ $folder } に追加してください）
spectate-missing-mod = { $name } { $version }
spectate-live-waiting = 対戦が再開するのを待っています…
spectate-live-host-reconnecting = この対戦を送信したプレイヤーが接続を失いました。戻ってくるのを待っています…
spectate-live-reconnecting = 接続を失いました。再接続中…
spectate-live-ended = 対戦が終了しました。
spectate-live-badge = ライブ
spectate-live-catching-up = 追いついています
spectate-live-catching-up-speed = 追いついています… ({ $speed }x)
spectate-live-watching = リアルタイムで観戦中
spectate-live-behind = { $seconds }秒遅れで配信を観戦中、追いついています
spectate-live-behind-badge = 遅れ
spectate-live-behind-waiting = ライブから{ $seconds }秒遅れ、次のカスタム画面で追いつきます
spectate-live-failed = 観戦停止: { $error }
spectate-watch-not-a-code = 有効な観戦リンクまたはコードを入力してください。
spectate-viewers-you = { $name }（あなた）
spectate-viewers-more = ほか { $count } 人
debug-tab = デバッグ
debug-backdrop = バックドロップの星座
debug-active-constellations = バックドロップに表示中: { $constellations }
debug-reroll = 再ロール
debug-show-all = すべて13個表示
debug-backdrop-only = 背景を見る
debug-backdrop-only-tip = 上部バーより下をすべて隠します。どこかをクリックするか Esc キーで元に戻ります。
debug-panel-glow = パネルの光
debug-panel-glow-size = 光の大きさ
debug-panel-border = 枠の不透明度
debug-panel-border-width = 枠の太さ
debug-panel-reset = パネル枠をリセット
debug-panel-glow-tip = このようなパネルの枠の見た目（ダークテーマ）。括弧内は既定値です。起動するたびに既定値に戻ります。
debug-tab-glow = タブの光
debug-tab-glow-size = タブの光の大きさ
debug-tab-glow-reset = タブの光をリセット
debug-tab-glow-tip = タブの光り方（上部バー、セーブエディター、設定）。数値は選択中のタブのもので、カーソルを合わせたときの光も同じ比率で変わります。括弧内は既定値です。起動するたびに既定値に戻ります。
debug-save-editor = セーブエディタ
debug-ignore-editor-limits = エディタの制限を無視
debug-ignore-editor-limits-tip = セーブはタブにエラーがある間クリック可能です（赤で表示されます）。アビリティリストでは、キズナリョク、1つまでのアビリティ、同じアビリティ9個までの制限がなくなります。フォルダとブラザーフォルダのエディタは、空きスロットがある限りどのカードでも入れられます（同じカード、もう一方のバージョンのギガ、メガ・ギガの上限超え）。ノイズドカードも空きスロットにどのカードでも入れられます（2枚目のジョーカー、マークと数字が同じカード、同じカード）。起動時にOFFです。
debug-netplay = 通信対戦
debug-hide-spectate-name = 観戦タブの名前を隠す
debug-hide-spectate-name-tip = 上のバーで観戦タブを ???????? と、画面設定と画面エディターで「ライブ観戦」を ???? ?????????? と表示します。トレーラー映像で機能がばれないようにするためです。
debug-replay-as-match = リプレイを対戦中の試合として表示
debug-replay-as-match-tip = 開いたリプレイを、そのプレイヤーが遊んだ試合として表示します。そのプレイヤーの本体だけ、セットアップの引き出しがある対戦画面、そしてネットグラフ。その試合のネットプレイログがこのPCに残っていれば、ネットグラフはその試合そのものになります。Pingとリード、そして相手の入力が変わるたびに、その秒の深さのロールバック。ログがなければLANのもの。ネットワーク状態テスターはその上に加わります。トレーラー映像用です。次に開くリプレイから反映されます。
debug-input-playback = リプレイの入力を自分の入力として対戦で流す
debug-input-playback-pick = リプレイを選ぶ…
debug-input-playback-none = リプレイが選ばれていません
debug-input-playback-load-failed = そのリプレイを読めませんでした: { $error }
debug-input-playback-whose = 誰の入力か
debug-input-playback-from = 開始
debug-input-playback-to = 終了
debug-input-playback-delay = 開始まで (秒)
debug-input-playback-plan = { $player } の入力を { $seconds } 秒流します (リプレイの { $from } から { $to })。各対戦の開始から { $delay } 秒後に始まります。
debug-input-playback-bad-time = 時間は m:ss か秒数で、リプレイの { $length } の中、終了は開始より後にしてください。
debug-input-playback-on = 次の対戦から流す
debug-input-playback-tip = トレーラー映像用です。そのプレイヤーの代わりになる Sango で使ってください。リプレイのボタンとタッチが、1ティックに1つずつ、こちら側の入力として入ります。相手側のネットグラフに、そのプレイヤーの本当のロールバックが本当のPingで出ます。入力がなくなると、こちら側の操作に戻ります。起動するたびにOFFです。
debug-shown-depth = ネットグラフに表示する予測ミス深度
debug-shown-depth-real = 実際の深度
debug-shown-depth-tip = 対戦中と、対戦として表示したリプレイで、すべてのロールバックをこのフレーム数の深さでネットグラフに表示します。ロールバックのないフレームは0のままです。変わるのはグラフだけで、対戦には影響しません。トレーラー撮影用です。起動のたびにOFFに戻ります。
debug-net-sim = ネットグラフの通信状況テスター
debug-net-sim-tip = 対戦中のネットグラフにフラスコのボタンを追加します。そのメニューで、こちらが送受信する対戦データを遅らせたり、失わせたり、重複させたりして、悪い回線をわざと再現できます。相手からは、こちらの回線が悪くなったように見えます。OFFにすると条件もOFFになります。
debug-sound-gaps = 音の途切れ（このPCが遅れたとき）
debug-sound-gaps-cut = カット（従来どおり：プツッと鳴る）
debug-sound-gaps-fade = フェードアウト・イン（短く小さくなる）
debug-sound-gaps-extend = 最後の音を伸ばす
debug-sound-gaps-tip = このPCが音を間に合わせられないとき（1フレームより長いロールバック）に何を鳴らすか。「最後の音を伸ばす」はDSの音源チップをそのまま鳴らし続け、鳴っていた音がそれぞれの楽器のまま続きます（作曲ソフトで音符を伸ばすのと同じ）。保存されません：起動するたびに「伸ばす」に戻ります。
debug-record-sound = 音をファイルに録音
debug-record-sound-tip = スピーカーに出る音をそのまま記録します（一度に最大5分）。対戦が終わるたびとチェックを外したときに、途切れの一覧と一緒にWAVファイルとしてlogs/soundフォルダーに保存します。
debug-mods = Mod とパッチ
debug-reset-package-notes = READMEの表示をリセット
debug-reset-package-notes-tip = どのModとパッチがREADMEを表示したか、および「今後表示しない」をすべて忘れます。次に選んだときにREADMEがまた表示されます。
debug-package-note-update = 更新内容を表示
debug-package-note-readme = READMEを表示
debug-package-note-tip = { $title } のポップアップを今すぐ表示します。新しいバージョンを選んだとき（CHANGELOG、なければREADME）か、初めて選んだときの表示です。既読にはなりません。
debug-package-note-none = プレイタブでModを選ぶと、そのポップアップを確認できます。
net-sim-title = 通信状況のシミュレーション
net-sim-linked = 送受信を同じにする
net-sim-reset = リセット
net-sim-both = 送信と受信
net-sim-outgoing = 送信
net-sim-incoming = 受信
net-sim-delay = 遅延
net-sim-jitter = ゆらぎ
net-sim-loss = ロス
net-sim-burst = 連続ロス
net-sim-dup = 重複
net-sim-spikes = ラグスパイク
net-sim-off = OFF
net-sim-spikes-tip = 間隔と、何も届かない時間(その後まとめて届きます)。
net-sim-cut = 切断する時間
net-sim-freeze = 止める時間
net-sim-counts = { $seen } 件中 ロス { $lost }、遅延 { $late }、重複 { $twice }
net-sim-cutting = 切断中: 残り { $s } 秒
net-sim-freezing = 停止中: 残り { $s } 秒
net-sim-slow-rollbacks = 遅いロールバック
net-sim-late-frame = フレーム遅延
net-sim-slow-tip = ネットワークではなく遅いPCの再現：このPCでロールバックのたびにこの分だけ長くかかる、または次のフレームが一度だけ遅れます。
net-sim-tip = 切断はすべてを失わせます。3 秒を超えると再接続が始まります。停止はすべてを止め、終わったときにまとめて届けます。条件は Sango を閉じるとリセットされます。
net-sim-active-tip = 通信状況のシミュレーションがONです
settings-ds-native-resolution = ネイティブの{ $scale }倍（{ $width }×{ $height }）
mod-error-unavailable = { $name } { $version } は利用不可です
mod-error-unsupported-version = { $name } はこのゲームバージョンをサポートしていません
mod-error-missing-rom = このバージョンのROMが見つかりません
mod-error-check = 選択したModとパッチを使用できませんでした: { $details }
save-copy-suffix = コピー
mod-error-rom-image = 無効なDSイメージ: { $details }
mod-error-missing-region = ゲームには{ $region }がありません。
mod-error-not-for-game = { $package }は{ $target }をサポートしていません。
mod-error-two-mods = Modを1つだけ選択してください。{ $first }と{ $second }はどちらもModです。
mod-error-duplicate = { $package }は2回選択されています。
mod-error-incompatible = { $package }は{ $other }と一緒に使えません。
mod-error-missing-source = { $package }には次のROMが必要です: { $games }
mod-error-missing-file = { $package }はファイル{ $file }が不足しています。
mod-error-out-of-range = { $package }は{ $region }外の編集を含んでいます({ $offset })。
mod-error-original-mismatch = { $package }は{ $region }({ $offset })で予期せぬデータを見つけました。このパッケージは別のバージョンのものかもしれません。
mod-error-conflict = { $first }と{ $second }は衝突しています: { $reason }
mod-error-conflict-region = どちらも{ $region }を変更しています
mod-error-conflict-layout = 一方は{ $resized }をリサイズし、もう一方が変更するコードを動かしています({ $other })
mod-error-conflict-files = どちらもファイルを追加または削除しています
mod-error-bps = { $package }のBPSパッチに失敗しました: { $details }
mod-error-bps-plain = { $package }はROM全体をパッチします。パッチリストの最後に配置し、Modを解除してください。
patch-builtin-jp-sounds = 日本語の音声
patch-builtin-jp-sounds-description = US版ゲームで日本語版の音楽、サウンドエフェクト、ボイスを再生します。日本語ROM（レッドジョーカーまたはブラックエース）をインポートする必要があります。
patch-builtin-us-sounds = US版の音声
patch-builtin-us-sounds-description = 日本語版（Rev 1）のゲームでUS版の音楽、サウンドエフェクト、ボイスを再生します。US版ROM（レッドジョーカーまたはブラックエース）をインポートする必要があります。
patch-builtin-unobtainable-cards = 入手不可能なカード
patch-builtin-unobtainable-cards-description = セーブエディタでペガサスマジックGX、レオキングダムGX、ドラゴンスカイGXをフォルダに入れられるようにします。ゲームにはこれらのカードがありますが、入手する方法はありません。ゲーム自体は何も変わりません。
make-patch-open = MODまたはパッチをパッケージ化
make-patch-heading = MODまたはパッチをパッケージ化
make-patch-back = 戻る
make-patch-roms = 編集したROM
make-patch-roms-hint = 編集したROMをバージョンごとに1つ選んでください。Sangoはそれぞれをインポート済みのクリーンROMと比較します。エディタのルールだけのパッケージなら不要です。
make-patch-add-rom = 編集したROMを追加…
make-patch-keeps-changes = 編集したROMが選ばれていません。元にしたパッケージのゲームの変更はそのまま残り、下の内容だけが更新されます。
make-patch-remove-rom = 削除
make-patch-unknown-rom = Sangoが対応していないバージョンです
make-patch-details = 詳細
make-patch-details-hint = 同じ名前とバージョンで保存し直すとパッケージが置き換わるので、編集・保存・テストを繰り返せます。
make-patch-kind = 種類
make-patch-field-title = タイトル
make-patch-name = 名前
make-patch-name-hint = 小文字・数字・_のみ。日本版専用はrnr3_、それ以外はsf3_。
make-patch-version = バージョン
make-patch-description = 説明
make-patch-authors = 作者
make-patch-authors-placeholder = 名前はカンマで区切ってください
make-patch-netplay = ネット対戦
make-patch-netplay-hint = 隔離：両方のプレイヤーに必要。バニラ：音声など、対戦に影響しない変更のみ。
make-patch-reveal-version = ゲームのバージョンを表示
make-patch-reveal-version-hint = ロビーで、ゲーム名だけでなく各プレイヤーが選んだバージョン（レッドジョーカーかブラックエース）を表示します。
make-patch-save = パッケージ化してMODに追加
make-patch-working = ROMを比較してパッケージを作成中…
make-patch-done = { $name } { $version }をMODに追加しました。バイト編集：{ $edits } - 置き換えたファイル：{ $files } - 追加したファイル：{ $added }
make-patch-done-replaced = 以前に保存したものを置き換えました。
make-patch-done-loose = MODフォルダに保存しました（MODリストが別の場所に設定されているため、リストには追加していません）。
make-patch-not-carried = 引き継がれない変更：{ $what }
make-patch-show = リストで表示
make-patch-reveal = ファイルを表示
make-patch-error-not-a-rom = { $file }はDSのROMではありません。
make-patch-error-unsupported = { $file }はSangoが対応していないバージョンです。
make-patch-error-no-clean-rom = { $game }のクリーンROMがインポートされていません。
make-patch-error-twice = { $game }のROMが2つ選ばれています。
make-patch-error-no-differences = { $file }はクリーンROMと同じです。
make-patch-error-no-roms = 編集したROMを1つ以上選ぶか、ルールだけのパッケージなら詳細設定でバージョンにチェックを入れてください。
make-patch-error-version = { $version }は1.0.0のようなバージョン番号ではありません。
make-patch-error-rebuild = パッケージで再現できない部分があります：{ $what }
make-patch-start-from = 元にするパッケージ
make-patch-start-from-hint = 持っているパッケージの内容をフォームに読み込み、次のバージョンを作ります。
make-patch-start-new = 新しいパッケージ
make-patch-netplay-group = グループ
make-patch-group = グループ名
make-patch-group-hint = 同じグループのパッケージは互いに互換性があります。例：グループ「Apple」のパッケージは、グループ「Apple」の他のどのMODやパッチとも対戦できます。
make-patch-advanced = 詳細設定
make-patch-advanced-settings = 詳細設定を表示
make-patch-versions = バージョン
make-patch-versions-hint = 編集したROMがない場合、パッケージは以下のルールだけを、これらのバージョン向けに持ちます。
make-patch-source = 出典
make-patch-source-placeholder = 入手元へのリンク
make-patch-incompatible = 一緒に使えないもの
make-patch-incompatible-hint = 一緒に選べないパッケージ（名前）。
make-patch-only-with = これとだけ
make-patch-only-with-hint = 設定すると、一緒に選べるのはこのパッケージだけになります。
make-patch-startup = ゲーム開始前の画面で押すボタン
make-patch-startup-hint = パッケージがゲームの前に独自の画面を出してボタンを待つ場合、そのボタンを選びます。対戦とリプレイでは自動で押され、設定しないと始まりません。トレーニングで確認できます。
make-patch-startup-none = なし
make-patch-startup-up = 上
make-patch-startup-down = 下
make-patch-startup-left = 左
make-patch-startup-right = 右
make-patch-names-placeholder = パッケージ名をカンマで区切って
make-patch-editor-rules = エディタと表示のルール
make-patch-editor-rules-hint = セーブエディタで許可・表示する内容だけを変え、ゲームは変えません。
make-patch-any-version-cards = どちらのバージョンのギガカードもフォルダに入れられる
make-patch-unobtainable-cards = 入手不可能なGXカードをフォルダに入れられる
make-patch-card-types = カードの種類
make-patch-card-types-hint = カードのステータスの1バイトでセーブエディタが見分けるカードの種類。それぞれ独自の色、フォルダ上限、DEF/REG・TAGのルールを持ちます。
make-patch-card-type-n = カードの種類 { $n }
make-patch-card-type-name = 名前
make-patch-card-type-color = 色
make-patch-card-type-color-placeholder = #rrggbb
make-patch-card-type-strip = フォルダの行にストライプ
make-patch-card-type-limit = フォルダ上限
make-patch-card-type-limit-placeholder = 上限なし
make-patch-card-type-copies = 同じカードを複数枚
make-patch-card-type-def-reg = DEF/REGにできる
make-patch-card-type-tag = TAGにできる
make-patch-card-type-color-order = カラー順での位置
make-patch-card-type-color-order-hint = フォルダエディターをカラー順で並べたときの、このカードの位置。
make-patch-color-order-default = 自分の色のすぐ後
make-patch-color-order-before-white = ホワイトの前
make-patch-color-order-after-white = ホワイトの後
make-patch-color-order-before-standard = スタンダードの前
make-patch-color-order-after-standard = スタンダードの後
make-patch-color-order-before-mega = メガの前
make-patch-color-order-after-mega = メガの後
make-patch-color-order-before-giga = ギガの前
make-patch-color-order-after-giga = ギガの後
make-patch-card-type-byte = 開始ステータスバイト
make-patch-card-type-byte-hint = ステータス判定を始める位置：カードの16バイトのステータスのうち、0から数えて何番目を読むか（0〜15）。値が空のときは使われません。
make-patch-card-type-mask = マスク
make-patch-card-type-mask-hint = そのバイトのどのビットを比べるか：マスクで1のビットだけが残り、ほかは無視されます（0x03なら下位2ビットだけ）。空：0xFF（バイト全体）。
make-patch-card-type-mask-placeholder = 0xFF（バイト全体）
make-patch-card-type-values = 値
make-patch-card-type-values-hint = マスク後のバイトがこれらの数のどれかと等しいカードがこのタイプになります。0x付きの16進数か10進数をカンマで区切って入力。空：ステータス判定なし、カードの16進数IDだけが対象。
make-patch-card-type-values-placeholder = 例: 0x02, 0x06
make-patch-card-type-add = カードの種類を追加
make-patch-card-type-remove = このカードの種類を削除
make-patch-card-type-bad-number = { $name }: { $field }の「{ $value }」は数値ではありません。
make-patch-card-type-separate-class = 独自のクラス
make-patch-card-type-separate-class-hint = ON：これらのカードは下のルールを持つ独自のクラスになります。OFF：元のクラス（メガ、ギガなど）とそのルールのままで、このタイプの色と属性だけが付きます。
make-patch-card-type-copy-limit = 1枚あたりの枚数
make-patch-card-type-ids = カードの16進数ID
make-patch-card-type-ids-hint = ステータスで一致するカードに加えて、16進数の値で指定するカード。0x付きの16進数か10進数をカンマで区切って入力。
make-patch-card-type-ids-placeholder = 例：0x1A2, 0x1A3
make-patch-brother-roulette = ブラザールーレットに出る
make-patch-standard-letters = 全角文字を半角で表示
make-patch-standard-letters-hint = 日本語の翻訳向け：エディタでＡｂ１をAb1として表示・検索します。
make-patch-reload-editor = 選んだときにエディタを再読み込み
make-patch-reload-default = 既定（MODは再読み込み、パッチはしない）
make-patch-yes = はい
make-patch-no = いいえ
make-patch-hidden-label = ライブ観戦の「かくれた」表示
make-patch-hidden-default = バージョンの既定
make-patch-readme = README
make-patch-readme-hint = MODとパッチタブのパッケージページに表示されます。Markdown形式。
make-patch-changelog = このバージョンの変更点
make-patch-changelog-hint = このバージョンで変わったこと。古いバージョンの後にこれを選んだときに一度だけ表示されます。Markdown。
package-note-changes = { $title } { $version } 更新履歴
package-note-dont-show = 今後表示しない
package-note-ok = OK
update-note-title = Sango { $version } が利用できます
update-note-later = あとで
debug-updates = 更新
debug-fake-update = 「アプリ情報」にテスト用の更新を表示
debug-update-note = 更新のポップアップを表示
debug-update-tip = 1つ先のバージョンの架空の更新です。何もダウンロード・インストールしません。起動するたびにOFFに戻ります。
about-sango-credits =
    { "[Sango](https://sango.f-00.xyz/)は、多くの人々の協力によって実現されたものです。" }

    { "## 開発" }

    { "- エミュレーション: [Arisotura](https://github.com/Arisotura) (melonDS), [Claude](https://claude.ai)" }
    { "- リバースエンジニアリング: [Claude](https://claude.ai), [F-00](https://f-00.xyz) (SF3/RnR3), [National Security Agency](https://www.nsa.gov) ([Ghidra](http://ghidra.net/))" }
    { "- 100%セーブ: [Leokirb](https://gamefaqs.gamespot.com/community/Leokirb), [F-00](https://f-00.xyz), [Claude](https://claude.ai) (SF3/RnR3)" }
    { "- ビルドプリセット: [F-00](https://f-00.xyz)" }
    { "- ゲームサポート: [F-00](https://f-00.xyz), [Claude](https://claude.ai) (SF3/RnR3)" }
    { "- ライブ観戦: [F-00](https://f-00.xyz), [Claude](https://claude.ai)" }
    { "- Mod/パッチシステム: [F-00](https://f-00.xyz), [Claude](https://claude.ai)" }
    { "- 仕上げ: [F-00](https://f-00.xyz), [Claude](https://claude.ai)" }
    { "- [その他さまざまなオープンソースプロジェクト](https://sango.f-00.xyz/licenses)" }

    { "## 翻訳" }

    { "- 日本語: [ChatGPT](https://chatgpt.com/), [Claude](https://claude.ai)" }
    { "- 中国語（簡体字）: [ChatGPT](https://chatgpt.com/), [Claude](https://claude.ai), [Hikari Calyx](https://github.com/HikariCalyx)" }
    { "- 中国語（繁体字）: [ChatGPT](https://chatgpt.com/), [Claude](https://claude.ai), [Hikari Calyx](https://github.com/HikariCalyx)" }
    { "- スペイン語: [ChatGPT](https://chatgpt.com/), [Claude](https://claude.ai)" }
    { "- ポルトガル語: [ChatGPT](https://chatgpt.com/), [Claude](https://claude.ai)" }
    { "- フランス語: [ChatGPT](https://chatgpt.com/), [Claude](https://claude.ai)" }
    { "- ドイツ語: [ChatGPT](https://chatgpt.com/), [Claude](https://claude.ai)" }
    { "- ベトナム語: [ChatGPT](https://chatgpt.com/), [Claude](https://claude.ai)" }
    { "- ロシア語: [ChatGPT](https://chatgpt.com/), [Claude](https://claude.ai)" }
    { "- オランダ語: [ChatGPT](https://chatgpt.com/), [Claude](https://claude.ai)" }

    { "## アート" }

    { "- ロゴ: [F-00](https://f-00.xyz), Magicjohn, [Claude](https://claude.ai)" }

    { "## 謝辞" }

    { "- プレイテスト: [F-00](https://f-00.xyz), Darkcross" }
    { "- 公開後のテスト: [F-00](https://f-00.xyz), Darkcross, VAVA" }
    { "- 一般情報: [The Rockman EXE Zone](https://www.therockmanexezone.com/wiki/)" }
    { "- The [SSR3 Netplay](https://discord.gg/tW7dxYbgEP) Discordサーバー" }
    { "- 日本コミュニティ" }
    { "- このプロジェクトの基盤: [Tango](https://github.com/tangobattle)" }
    { "- [CAPCOM](https://www.capcom.com)が流星のロックマンを作ってくれたこと" }

    { "数年間このシリーズを維持し、このプロジェクトを可能にしてくれた皆様に感謝します。" }

    { "そして最後に、このプロジェクトの基盤を可能にしてくれた人々、複数のエントリが[Sango](https://sango.f-00.xyz/)に様々な程度で適用可能" }
about-tango-credits =
    { "[Tango](https://tango.n1gp.net)は、多くの人々の協力によって実現されたものです。" }

    { "## 開発" }

    { "- エミュレーション: [endrift](https://twitter.com/endrift) (mGBA), [Arisotura](https://github.com/Arisotura) (melonDS)" }
    { "- リバースエンジニアリング: [pnw_ssbmars](https://twitter.com/pnw_ssbmars) (BN3), [XKirby](https://github.com/XKirby) (BN3), [luckytyphlosion](https://github.com/luckytyphlosion) (BN6), [LanHikari22](https://github.com/LanHikari22) (BN6), [GreigaMaster](https://twitter.com/GreigaMaster) (BN), [Prof. 9](https://twitter.com/Prof9) (BN), [National Security Agency](https://www.nsa.gov) (Ghidra), [aldelaro5](https://twitter.com/aldelaro5) (Ghidra)" }
    { "- 100%セーブ: [ore4545](https://github.com/ore4545)" }
    { "- 移植: [ubergeek77](https://github.com/ubergeek77) (Linux), [Akatsuki](https://github.com/Akatsuki) (macOS)" }
    { "- ゲームサポート: [weenie](https://github.com/bigfarts) (BN1-6), [GreigaMaster](https://twitter.com/GreigaMaster) (EXE4.5)" }
    { "- その他: [zachristmas](https://github.com/zachristmas), [Akatsuki](https://github.com/Akatsuki), [sailormoon](https://github.com/sailormoon), [Shiz](https://twitter.com/dev_console), [Karate_Bugman](https://twitter.com/Karate_Bugman)" }
    { "- [オープンソースプロジェクト](https://tango.n1gp.net/licenses)" }

    { "## 翻訳" }

    { "- 日本語: [weenie](https://github.com/bigfarts), [Nonstopmop](https://twitter.com/seventhfonist42), [dhenva](https://twitch.tv/dhenva)" }
    { "- 中国語（簡体字）: [weenie](https://github.com/bigfarts)" }
    { "- 中国語（繁体字）: [weenie](https://github.com/bigfarts)" }
    { "- スペイン語: [Karate_Bugman](https://twitter.com/Karate_Bugman)" }
    { "- ポルトガル語: [Darkgaia](https://ayo.so/darkgaiagames), [mushiguchi](https://twitter.com/mushiguchi)" }
    { "- フランス語: [Sheriel Phoenix](https://twitter.com/Sheriel_Phoenix), [Justplay](https://twitter.com/justplayfly)" }
    { "- ドイツ語: [KenDeep](https://twitch.tv/kendeep_fgc), [ChinaTV](https://twitter.com/ChinaTV9)" }
    { "- ベトナム語: [ExeDesmond](https://twitter.com/exedesmond), [ShironaNep](https://www.youtube.com/user/minhduc1411vip)" }
    { "- ロシア語: パスバイワード, [Sest0E1emento5](https://www.youtube.com/channel/UCwpjuY9bYqNzsUG1QP50PLQ)" }
    { "- オランダ語: [Virillion](https://twitter.com/Virillion)" }

    { "## アート" }

    { "- ロゴ: [saladdammit](https://twitter.com/saladdammit)" }

    { "## 謝辞" }

    { "- プレイテスト: [N1GP](https://n1gp.net)" }
    { "- #1 ファン: [playerzero](https://twitter.com/Playerzero_exe)" }

    { "そして、もちろん、ロックマンエグゼを作った[CAPCOM](https://www.capcom.com)さんに大変な感謝を申し上げます！" }
