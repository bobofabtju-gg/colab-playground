//! The icon in the system tray (the menu bar on macOS).
//! On macOS, clicking the menu bar icon toggles a blurred Control Center style popover showing
//! live account, compute-unit, runtime, port-forward and plugin status. On Windows and Linux,
//! clicking opens a live-synced native tray menu with the same information.

use std::time::Duration;

use colab_playground_core::{
    backend::Runtime,
    tunnel::{TunnelInfo, TunnelState},
};
use ely_gpui_component::desktop::{TrayIcon, TrayItem, TrayLook};
use gpui::{
    App, AppContext, Bounds, Entity, Global, SharedString, WindowBackgroundAppearance,
    WindowBounds, WindowHandle, WindowKind, WindowOptions, point, px, size,
};

use crate::{
    app, format,
    i18n::{Language, keys, tr, tr_args},
    platform::{self, MenuBarAnchor, MenuBarPopoverButton},
    route::Route,
    state::{AppState, Load, Overlay, RunPhase, TrayStatus, runtime_label},
    ui::{
        metrics::{POPOVER_SCREEN_MARGIN, POPOVER_TOP_GAP, POPOVER_WIDTH},
        tray_popover::{TrayPopoverView, preferred_height},
    },
};

/// The menu bar's symbol on macOS: the bolt of the app's icon.
const SYMBOL: &str = "bolt.fill";
/// Seconds in one hour, used to turn a balance and burn rate into an ETA duration.
const SECONDS_PER_HOUR: f64 = 3600.0;
/// Maximum active runtimes listed individually before the native menu truncates.
const MAX_RUNTIMES_SHOWN: usize = 8;
/// Maximum active port forwards listed individually before the native menu truncates.
const MAX_FORWARDS_SHOWN: usize = 6;
/// Half divisor used to center the popover horizontally beneath the menu bar icon.
const HALF: f32 = 2.0;

#[derive(Clone, Debug, PartialEq, Eq)]
enum Action {
    Open(Option<Route>),
    Refresh,
    Quit,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Entry {
    Item {
        label: SharedString,
        action: Action,
    },
    Separator,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Snapshot {
    language: Language,
    entries: Vec<Entry>,
}

#[derive(Default)]
struct Tray {
    /// macOS status bar button that toggles the blurred glass popover.
    menubar_button: Option<MenuBarPopoverButton>,
    /// Currently open macOS blurred popover window, if any.
    popover: Option<WindowHandle<TrayPopoverView>>,
    /// Language the macOS status bar button tooltip was built with.
    menubar_language: Option<Language>,
    /// Non-macOS native tray icon + menu.
    icon: Option<TrayIcon>,
    /// The last rendered non-macOS menu snapshot.
    shown: Option<Snapshot>,
}

impl Global for Tray {}

/// Shows the icon while the setting asks for it, and keeps its status synced with state.
pub fn install(state: &Entity<AppState>, cx: &mut App) {
    cx.set_global(Tray::default());
    // Windows keeps showing an icon its program left behind until the pointer passes over it.
    cx.on_app_quit(|cx| {
        cx.remove_global::<Tray>();
        async {}
    })
    .detach();
    sync(state, cx);
    cx.observe(state, |state, cx| sync(&state, cx)).detach();
}

fn sync(state: &Entity<AppState>, cx: &mut App) {
    if platform::supports_menubar_popover() {
        sync_menubar_popover(state, cx);
    } else {
        sync_native_menu(state, cx);
    }
}

fn sync_menubar_popover(state: &Entity<AppState>, cx: &mut App) {
    let wanted = {
        let s = state.read(cx);
        s.close_to_tray_setting().then_some(s.language())
    };
    match cx.try_global::<Tray>() {
        Some(tray) if tray.menubar_language != wanted => {}
        _ => return,
    }
    close_popover(cx);
    cx.global_mut::<Tray>().menubar_button = None;
    let tooltip = tr(cx, keys::APP_NAME);
    let button = wanted.and_then(|_| {
        match MenuBarPopoverButton::new(SYMBOL, &tooltip, toggle_popover, cx) {
            Ok(button) => Some(button),
            Err(error) => {
                log::warn!("tray: no menu bar button, so closing the window quits: {error:#}");
                None
            }
        }
    });
    let status = match (&button, wanted) {
        (Some(_), _) => TrayStatus::Shown,
        (None, Some(_)) => TrayStatus::Unavailable,
        (None, None) => TrayStatus::Absent,
    };
    let tray = cx.global_mut::<Tray>();
    tray.menubar_button = button;
    tray.menubar_language = wanted;
    state.update(cx, |state, cx| state.set_tray_status(status, cx));
}

fn close_popover(cx: &mut App) {
    if !cx.has_global::<Tray>() {
        return;
    }
    let handle = cx.global_mut::<Tray>().popover.take();
    if let Some(handle) = handle {
        let _ = handle.update(cx, |_, window, _| window.remove_window());
    }
}

fn toggle_popover(anchor: MenuBarAnchor, cx: &mut App) {
    // If a popover is already open, clicking the menu bar icon again dismisses it.
    if cx.has_global::<Tray>()
        && let Some(handle) = cx.global_mut::<Tray>().popover.take()
        && handle
            .update(cx, |_, window, _| window.remove_window())
            .is_ok()
    {
        return;
    }

    let Some(state) = AppState::try_global(cx) else {
        return;
    };
    let height = preferred_height(state.read(cx));
    let width_f = f32::from(POPOVER_WIDTH);
    let height_f = f32::from(height);
    let margin_f = f32::from(POPOVER_SCREEN_MARGIN);
    let max_x = (anchor.screen_width - width_f - margin_f).max(margin_f);
    let x = (anchor.center_x - width_f / HALF).clamp(margin_f, max_x);
    // gpui_platform_macos places NSRect.origin.y (the window's bottom edge) at
    // `screen_height - bounds.origin.y`, so passing `top_y + height` anchors the top edge
    // cleanly right below the macOS menu bar icon.
    let y = anchor.bottom_y + f32::from(POPOVER_TOP_GAP) + height_f;

    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::new(
            point(px(x), px(y)),
            size(POPOVER_WIDTH, height),
        ))),
        titlebar: None,
        focus: true,
        show: true,
        kind: WindowKind::PopUp,
        is_movable: false,
        is_resizable: false,
        is_minimizable: false,
        window_background: WindowBackgroundAppearance::Blurred,
        ..Default::default()
    };

    let opening = cx.open_window(options, move |window, cx| {
        cx.new(|cx| TrayPopoverView::new(state, window, cx))
    });
    cx.spawn(async move |cx| {
        let opened = opening.await;
        cx.update(|cx| match opened {
            Ok(handle) => {
                if cx.has_global::<Tray>() {
                    cx.global_mut::<Tray>().popover = Some(handle);
                }
                cx.activate(true);
            }
            Err(error) => {
                log::warn!("tray: failed to open blurred popover: {error:#}");
                app::show_main_window(cx);
            }
        });
    })
    .detach();
}

fn sync_native_menu(state: &Entity<AppState>, cx: &mut App) {
    let wanted = {
        let s = state.read(cx);
        s.close_to_tray_setting().then(|| Snapshot {
            language: s.language(),
            entries: build_entries(s, cx),
        })
    };
    match cx.try_global::<Tray>() {
        Some(tray) if tray.shown != wanted => {}
        // Up to date, or quitting.
        _ => return,
    }
    cx.global_mut::<Tray>().icon = None;
    let icon = wanted.as_ref().and_then(|snapshot| {
        let menu_items = to_tray_items(&snapshot.entries);
        match TrayIcon::new(look(cx), menu_items, pick, cx) {
            Err(error) => {
                log::warn!("tray: no icon, so closing the window quits: {error:#}");
                None
            }
            Ok(_) if !platform::tray_shows_icons() => {
                log::warn!("tray: no tray shows the icon, so closing the window quits");
                None
            }
            Ok(icon) => Some(icon),
        }
    });
    let status = match (&icon, &wanted) {
        (Some(_), _) => TrayStatus::Shown,
        (None, Some(_)) => TrayStatus::Unavailable,
        (None, None) => TrayStatus::Absent,
    };
    let tray = cx.global_mut::<Tray>();
    tray.icon = icon;
    tray.shown = wanted;
    state.update(cx, |state, cx| state.set_tray_status(status, cx));
}

fn look(cx: &App) -> TrayLook {
    TrayLook {
        symbol: SYMBOL,
        png: platform::TRAY_PNG,
        name: tr(cx, keys::APP_NAME),
    }
}

fn to_tray_items(entries: &[Entry]) -> Vec<TrayItem> {
    entries
        .iter()
        .map(|entry| match entry {
            Entry::Item { label, .. } => TrayItem::Action(label.clone()),
            Entry::Separator => TrayItem::Separator,
        })
        .collect()
}

fn build_entries(state: &AppState, cx: &App) -> Vec<Entry> {
    let mut entries = Vec::new();
    entries.push(Entry::Item {
        label: tr(cx, keys::TRAY_OPEN),
        action: Action::Open(None),
    });
    entries.push(Entry::Separator);

    let account_label = match state.active_email() {
        Some(email) => tr_args(cx, keys::TRAY_ACCOUNT, &[("email", &email)]),
        None => tr(cx, keys::TRAY_ACCOUNT_NONE),
    };
    entries.push(Entry::Item {
        label: account_label,
        action: Action::Open(Some(Route::Accounts)),
    });
    entries.push(Entry::Item {
        label: format_usage_line(state, cx),
        action: Action::Open(Some(Route::Overview)),
    });

    let unmanaged_count: u32 = state.usage().iter().map(|v| v.unmanaged_runtimes).sum();
    if unmanaged_count > 0 {
        entries.push(Entry::Item {
            label: tr_args(
                cx,
                keys::TRAY_UNMANAGED_WARNING,
                &[("n", &unmanaged_count.to_string())],
            ),
            action: Action::Open(Some(Route::Sessions)),
        });
    }

    entries.push(Entry::Separator);
    push_runtime_entries(&mut entries, state, cx);
    entries.push(Entry::Separator);
    push_forwards_and_plugin_entries(&mut entries, state, cx);
    entries.push(Entry::Separator);
    entries.push(Entry::Item {
        label: tr(cx, keys::TRAY_REFRESH),
        action: Action::Refresh,
    });
    entries.push(Entry::Item {
        label: tr(cx, keys::MENU_QUIT),
        action: Action::Quit,
    });

    entries
}

fn format_usage_line(state: &AppState, cx: &App) -> SharedString {
    let summary = state.usage_summary();
    if summary.known == 0 {
        return tr(cx, keys::TRAY_USAGE_UNKNOWN);
    }

    let balance = format::cu(cx, summary.balance_cu);
    let mut parts = Vec::new();
    if summary.rate_cu_per_hour > 0.0 {
        let rate = format::cu_rate(cx, summary.rate_cu_per_hour);
        parts.push(
            tr_args(
                cx,
                keys::TRAY_USAGE_BURNING,
                &[("balance", &balance), ("rate", &rate)],
            )
            .to_string(),
        );
        let eta_secs = (summary.balance_cu / summary.rate_cu_per_hour * SECONDS_PER_HOUR).max(0.0);
        if eta_secs.is_finite() {
            let eta_text =
                format::approx(cx, &format::duration(cx, Duration::from_secs_f64(eta_secs)));
            parts.push(tr_args(cx, keys::TRAY_USAGE_ETA, &[("eta", &eta_text)]).to_string());
        }
    } else {
        parts.push(tr_args(cx, keys::TRAY_USAGE_IDLE, &[("balance", &balance)]).to_string());
    }

    if summary.stale {
        parts.push(tr(cx, keys::TRAY_USAGE_STALE).to_string());
    }
    if summary.unknown > 0 {
        parts.push(
            tr_args(
                cx,
                keys::TRAY_USAGE_UNCOUNTED,
                &[("n", &summary.unknown.to_string())],
            )
            .to_string(),
        );
    }

    parts.join(" · ").into()
}

fn push_runtime_entries(entries: &mut Vec<Entry>, state: &AppState, cx: &App) {
    match state.runtimes() {
        Load::Idle | Load::Loading => {
            entries.push(Entry::Item {
                label: tr(cx, keys::TRAY_RUNTIMES_LOADING),
                action: Action::Open(Some(Route::Sessions)),
            });
        }
        Load::Failed(_) => {
            entries.push(Entry::Item {
                label: tr(cx, keys::TRAY_RUNTIMES_ERROR),
                action: Action::Open(Some(Route::Sessions)),
            });
        }
        Load::Ready(view) if view.runtimes.is_empty() => {
            entries.push(Entry::Item {
                label: tr(cx, keys::TRAY_RUNTIMES_NONE),
                action: Action::Open(Some(Route::Sessions)),
            });
        }
        Load::Ready(view) => {
            let total = view.runtimes.len();
            entries.push(Entry::Item {
                label: tr_args(cx, keys::TRAY_RUNTIMES_HEADER, &[("n", &total.to_string())]),
                action: Action::Open(Some(Route::Sessions)),
            });
            let now = state.sessions_now();
            for runtime in view.runtimes.iter().take(MAX_RUNTIMES_SHOWN) {
                entries.push(Entry::Item {
                    label: format_runtime_line(runtime, now, cx),
                    action: Action::Open(Some(Route::Sessions)),
                });
            }
        }
    }
}

fn format_runtime_line(
    runtime: &Runtime,
    now: Option<std::time::SystemTime>,
    cx: &App,
) -> SharedString {
    let mut parts = Vec::new();
    let label = runtime_label(runtime);
    if label == runtime.hardware {
        parts.push(label);
    } else {
        parts.push(format!("{label} ({})", runtime.hardware));
    }

    if let Some(region) = runtime.region.as_deref() {
        parts.push(region.to_owned());
    }

    if let Some(rate) = runtime.estimated_rate_cu_per_hour
        && rate > 0.0
    {
        parts.push(format::approx(cx, &format::cu_rate(cx, rate)).to_string());
    }

    if let (Some(stop_at), Some(now)) = (runtime.auto_stop_at, now) {
        let remaining = stop_at.duration_since(now).unwrap_or_default();
        let dur = format::duration(cx, remaining);
        parts.push(tr_args(cx, keys::TRAY_RUNTIME_AUTO_STOP, &[("duration", &dur)]).to_string());
    } else if !runtime.managed {
        parts.push(tr(cx, keys::TRAY_RUNTIME_EXTERNAL).to_string());
    }

    format!("● {}", parts.join(" · ")).into()
}

fn push_forwards_and_plugin_entries(entries: &mut Vec<Entry>, state: &AppState, cx: &App) {
    let active_tunnels: Vec<&TunnelInfo> = state
        .tunnels()
        .filter(|tunnel| !tunnel.state.is_terminal())
        .collect();
    let plugin_run = state.plugin_run();

    if active_tunnels.is_empty() && plugin_run.is_none() {
        entries.push(Entry::Item {
            label: tr(cx, keys::TRAY_FORWARDS_PLUGINS_IDLE),
            action: Action::Open(Some(Route::Sessions)),
        });
        return;
    }

    for tunnel in active_tunnels.into_iter().take(MAX_FORWARDS_SHOWN) {
        let key = match tunnel.state {
            TunnelState::Up => keys::TRAY_FORWARD_UP,
            TunnelState::Starting => keys::TRAY_FORWARD_STARTING,
            TunnelState::Reconnecting { .. } => keys::TRAY_FORWARD_RECONNECTING,
            TunnelState::Failed { .. } | TunnelState::Stopped => continue,
        };
        entries.push(Entry::Item {
            label: tr_args(
                cx,
                key,
                &[
                    ("local", &tunnel.spec.local_port.to_string()),
                    ("remote", &tunnel.spec.remote_port.to_string()),
                ],
            ),
            action: Action::Open(Some(Route::Sessions)),
        });
    }

    if let Some(run) = plugin_run {
        let key = match &run.phase {
            RunPhase::Running => keys::TRAY_PLUGIN_RUNNING,
            RunPhase::Ready(_) => keys::TRAY_PLUGIN_READY,
            RunPhase::Failed(_) => keys::TRAY_PLUGIN_FAILED,
            RunPhase::Cancelled => keys::TRAY_PLUGIN_CANCELLED,
        };
        entries.push(Entry::Item {
            label: tr_args(cx, key, &[("name", &run.plugin)]),
            action: Action::Open(Some(Route::Plugins)),
        });
    }
}

fn pick(index: usize, cx: &mut App) {
    let action = cx
        .try_global::<Tray>()
        .and_then(|tray| tray.shown.as_ref())
        .and_then(|snapshot| snapshot.entries.get(index))
        .and_then(|entry| match entry {
            Entry::Item { action, .. } => Some(action.clone()),
            Entry::Separator => None,
        });

    let Some(action) = action else {
        return;
    };

    match action {
        Action::Open(route) => {
            if let (Some(route), Some(state)) = (route, AppState::try_global(cx)) {
                state.update(cx, |state, cx| state.navigate(route, cx));
            }
            app::show_main_window(cx);
        }
        Action::Refresh => {
            if let Some(state) = AppState::try_global(cx) {
                state.update(cx, |state, cx| {
                    state.refresh_usage(true, cx);
                    state.load_runtimes(cx);
                });
            }
        }
        Action::Quit => {
            let Some(state) = AppState::try_global(cx) else {
                return;
            };
            state.update(cx, |state, cx| state.request_quit(cx));
            if matches!(state.read(cx).overlay(), Some(Overlay::Quit(_))) {
                app::show_main_window(cx);
            }
        }
    }
}
