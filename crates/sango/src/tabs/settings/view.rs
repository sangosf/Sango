//! The Settings tab's view: the sub-tab strip over the active pane.

use super::*;
use sweeten::widget::column;

/// `session_held`: inside the in-session settings modal, the session's
/// live held-state — its own `InputCapture` wrapper + vblank-paced pump
/// already see every key/button, so the Input pane's binding highlight
/// reads from it and this view adds no wrapper of its own (a second
/// pump would steal the session's gamepad events). `None` outside a
/// session; the pane then wraps itself and feeds [`State::held`].
pub fn view<'a>(
    lang: &'a LanguageIdentifier,
    config: &'a config::Config,
    state: &'a State,
    updater_status: crate::updater::Status,
    session_held: Option<&'a input::HeldState>,
) -> Element<'a, Message> {
    let active = state.active_tab;
    // Vertical tab strip on the left; selected pane on the right.
    // Pill style matches the global top nav + save_editor sub-nav
    // so every tab affordance in the app reads as the same
    // widget family.
    let side_btn = |icon: Icon, label: String, tab: SettingsTab| {
        button(row![icon.widget(), text(label)].spacing(8).align_y(Alignment::Center))
            .padding(STANDARD_PADDING)
            .width(Fill)
            .style(widgets::pill_tab_style(tab == active))
            .on_press(Message::TabSelected(tab))
    };
    let sidebar = container(
        column![
            side_btn(
                Icon::SlidersHorizontal,
                t!(lang, "settings-section-general"),
                SettingsTab::General
            ),
            side_btn(
                Icon::Monitor,
                t!(lang, "settings-section-graphics"),
                SettingsTab::Graphics
            ),
            side_btn(Icon::Volume2, t!(lang, "settings-section-audio"), SettingsTab::Audio),
            side_btn(Icon::Gamepad2, t!(lang, "settings-section-input"), SettingsTab::Input),
            side_btn(Icon::Globe, t!(lang, "settings-section-netplay"), SettingsTab::Netplay),
            side_btn(Icon::Info, t!(lang, "settings-section-about"), SettingsTab::About),
        ]
        .spacing(4)
        .padding(8),
    )
    .width(Length::Fixed(160.0))
    .height(Fill)
    .style(widgets::pane);

    let body: Element<'a, Message> = match active {
        SettingsTab::General => settings_general(lang, config),
        SettingsTab::Graphics => settings_graphics(lang, config, state),
        SettingsTab::Audio => settings_audio(lang, config),
        SettingsTab::Input => settings_input(lang, config, state, session_held.unwrap_or(&state.held)),
        SettingsTab::Netplay => settings_netplay(lang, config),
        SettingsTab::About => settings_about(lang, config, &state.about, updater_status),
        // The status arg is consumed by About's call here; iced
        // discards the unused-on-other-tabs branches at runtime
        // so no double-clone is needed.
    };

    // Scrollable wraps the body once at the dispatch layer —
    // each settings_* pane returns a plain column with its own
    // inner padding so the scrollbar hugs the right edge.
    let body_wrap = container(
        sango_ui::scroll_memory::remember_scroll(
            ("settings", active as u8),
            scrollable(sango_ui::widgets::scroll_snap(body))
                .style(widgets::chunky_scrollable)
                .width(Fill)
                .height(Fill),
        ),
    )
    .width(Fill)
    .height(Fill)
    .style(widgets::pane)
    .round_clip();
    // Section-switch entrance: just this pane glides in,
    // vertically along the direction of travel in the sidebar.
    let body_wrap: Element<'a, Message> = crate::ui::anim::slide_in_opt(
        body_wrap,
        state.pane_enter.progress(iced::time::Instant::now()),
        iced::Vector::new(0.0, state.pane_enter_dy),
    );

    let root = row![sidebar, body_wrap]
        .spacing(style::PANE_GAP)
        .padding(style::PANE_GAP)
        .width(Fill)
        .height(Fill);

    // Input pane: wrap the settings UI in `InputCapture` so both
    // keyboard and gamepad events flow through one synchronous path.
    // Without the wrapper we'd be idle and SDL3's pump (main-thread
    // only) wouldn't get drained. While the user is rebinding a key
    // the callback publishes a `BindingCaptured` for the first key
    // press, button press, or axis-past-threshold event; everything
    // else (releases included) folds into `State::held` as `LiveInput`
    // so the binding chips light up while their key is down. In a
    // session the outer session wrapper already tracks held state, so
    // no wrapper here (see `session_held` on [`view`]).
    let capturing = state.capture_target.is_some();
    if capturing || (state.active_tab == SettingsTab::Input && session_held.is_none()) {
        crate::platform::input_capture::InputCapture::new(root, move |input| {
            if capturing {
                let captured = match input {
                    crate::platform::input_capture::Input::Keyboard(iced::keyboard::Event::KeyPressed {
                        physical_key,
                        ..
                    }) => Some(input::PhysicalInput::Key(input::KeyPhysical(*physical_key))),
                    crate::platform::input_capture::Input::Keyboard(_) => None,
                    // Binding capture coalesces every pad: the first
                    // button/axis from any controller wins, so the source
                    // `id` is ignored here.
                    crate::platform::input_capture::Input::Gamepad(ev) => match ev.kind {
                        gamepad_facade::EventKind::ButtonDown(b) => {
                            Some(input::PhysicalInput::Button(input::GamepadButton::from_gamepad(b)))
                        }
                        gamepad_facade::EventKind::AxisMotion { axis, value } => (value.abs() > input::AXIS_THRESHOLD)
                            .then_some(input::PhysicalInput::Axis {
                                axis: input::GamepadAxis::from_gamepad(axis),
                                dir: if value > 0.0 {
                                    input::AxisDir::Positive
                                } else {
                                    input::AxisDir::Negative
                                },
                            }),
                        _ => None,
                    },
                };
                if let Some(captured) = captured {
                    return Some(Message::BindingCaptured(captured));
                }
            }
            input.to_event().map(Message::LiveInput)
        })
        .into()
    } else {
        root.into()
    }
}
