//! Apple macOS Control Center / Battery style translucent dropdown card anchored directly
//! beneath the menu bar icon.
//!
//! Visual structure strictly mirrors macOS's native Battery dropdown:
//! 1. Header: bold title (left) + live CU balance (right), followed by 2 tight metadata lines
//!    (Account + Status / Burn & ETA, without duplicating the balance)
//! 2. Divider → Compact 25px pill button ("Refresh status now") → Divider
//! 3. Section 1 ("Sessions / Active Runtimes"): bold 12px heading + 22px circular icon rows
//! 4. Divider → Section 2 ("Forwards & Plugins"): muted 12px heading + 20px rounded-icon rows
//! 5. Divider → Footer: "Open Colab Playground" (left) + compact "Quit" (right)

use std::time::Duration;

use colab_playground_core::{
    backend::Runtime,
    tunnel::{TunnelInfo, TunnelState},
};
use ely_gpui_component::{
    primitives::{Icon, IconName},
    theme::{ActiveTheme, IconSize, Mode},
};
use gpui::{
    App, Context, Entity, FontWeight, InteractiveElement, IntoElement, ParentElement, Render,
    SharedString, StatefulInteractiveElement, Styled, Window, black, div,
    prelude::FluentBuilder as _, rgb, white,
};

use crate::{
    app, format,
    i18n::{keys, tr, tr_args},
    platform::{self, MenuBarAnchor},
    route::Route,
    state::{AppState, Load, Overlay, RunPhase, runtime_label},
    ui::metrics::{
        APPLE_BLUE_HEX, APPLE_GREEN_HEX, APPLE_ORANGE_HEX, APPLE_RED_HEX, POPOVER_ACTION_RADIUS,
        POPOVER_BADGE_IDLE_ALPHA, POPOVER_BASE_NO_SUBLINE_HEIGHT, POPOVER_BODY_SIZE,
        POPOVER_BOTTOM_SAFETY, POPOVER_CAPTION_SIZE, POPOVER_DIVIDER_DARK_ALPHA,
        POPOVER_DIVIDER_HEIGHT, POPOVER_DIVIDER_LIGHT_ALPHA, POPOVER_EXTRA_ROW_HEIGHT,
        POPOVER_FOOTER_HEIGHT, POPOVER_HEADER_LINE_GAP, POPOVER_ICON_CIRCLE, POPOVER_MAX_HEIGHT,
        POPOVER_MIN_HEIGHT, POPOVER_PADDING_X, POPOVER_PADDING_Y, POPOVER_PILL_HEIGHT,
        POPOVER_PILL_HOVER_ALPHA, POPOVER_PILL_RADIUS, POPOVER_RADIUS, POPOVER_ROW_GAP,
        POPOVER_ROW_HOVER_ALPHA, POPOVER_RUNTIME_ROW_HEIGHT, POPOVER_SECTION_GAP,
        POPOVER_SMALL_ICON_CIRCLE, POPOVER_SUBCAPTION_SIZE, POPOVER_SUBLINE_TWO_HEIGHT,
        POPOVER_SUBTITLE_EXTRA_HEIGHT, POPOVER_TITLE_SIZE, POPOVER_TOP_GAP, POPOVER_WARNING_HEIGHT,
        POPOVER_WIDTH,
    },
};

const SECONDS_PER_HOUR: f64 = 3600.0;

/// Computes an exact content-fitted popover height (clamped to `POPOVER_MAX_HEIGHT`; beyond that
/// the middle runtime/forward section scrolls while header and footer stay pinned).
pub fn preferred_height(state: &AppState) -> gpui::Pixels {
    let (runtime_rows, subtitle_rows) = match state.runtimes() {
        Load::Ready(view) if !view.runtimes.is_empty() => {
            let shown = view.runtimes.len();
            let with_sub = view
                .runtimes
                .iter()
                .filter(|rt| {
                    rt.region.is_some()
                        || rt.estimated_rate_cu_per_hour.is_some_and(|r| r > 0.0)
                        || rt.auto_stop_at.is_some()
                        || !rt.managed
                })
                .count();
            (shown, with_sub)
        }
        _ => (1, 0),
    };
    let active_tunnels = state.tunnels().filter(|t| !t.state.is_terminal()).count();
    let plugin_rows = usize::from(state.plugin_run().is_some());
    let extra_rows = (active_tunnels + plugin_rows).max(1);
    let summary = state.usage_summary();
    let has_subline_two = summary.known > 0;
    let unmanaged = state
        .usage()
        .iter()
        .map(|v| v.unmanaged_runtimes)
        .sum::<u32>();

    let mut height = POPOVER_BASE_NO_SUBLINE_HEIGHT
        + POPOVER_RUNTIME_ROW_HEIGHT * (runtime_rows as f32)
        + POPOVER_SUBTITLE_EXTRA_HEIGHT * (subtitle_rows as f32)
        + POPOVER_EXTRA_ROW_HEIGHT * (extra_rows as f32)
        + POPOVER_BOTTOM_SAFETY;
    if has_subline_two {
        height += POPOVER_SUBLINE_TWO_HEIGHT;
    }
    if unmanaged > 0 {
        height += POPOVER_WARNING_HEIGHT;
    }
    height.clamp(POPOVER_MIN_HEIGHT, POPOVER_MAX_HEIGHT)
}

pub struct TrayPopoverView {
    state: Entity<AppState>,
    anchor: MenuBarAnchor,
    last_height: gpui::Pixels,
}

impl TrayPopoverView {
    pub fn new(
        state: Entity<AppState>,
        anchor: MenuBarAnchor,
        initial_height: gpui::Pixels,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.observe(&state, |this, _, cx| {
            let new_height = preferred_height(this.state.read(cx));
            if new_height != this.last_height {
                this.last_height = new_height;
                platform::style_and_place_menubar_popover(
                    this.anchor,
                    f32::from(POPOVER_WIDTH),
                    f32::from(new_height),
                    f32::from(POPOVER_RADIUS),
                    f32::from(POPOVER_TOP_GAP),
                );
            }
            cx.notify();
        })
        .detach();
        cx.observe_window_activation(window, |_, window, cx| {
            if !window.is_window_active() {
                window.remove_window();
                cx.notify();
            }
        })
        .detach();
        Self {
            state,
            anchor,
            last_height: initial_height,
        }
    }

    fn open_route(&self, route: Option<Route>, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(route) = route {
            self.state.update(cx, |s, cx| s.navigate(route, cx));
        }
        window.remove_window();
        app::show_main_window(cx);
    }

    fn refresh_now(&self, cx: &mut Context<Self>) {
        self.state.update(cx, |s, cx| {
            s.refresh_usage(true, cx);
            s.load_runtimes(cx);
        });
    }

    fn request_quit(&self, window: &mut Window, cx: &mut Context<Self>) {
        window.remove_window();
        self.state.update(cx, |s, cx| s.request_quit(cx));
        if matches!(self.state.read(cx).overlay(), Some(Overlay::Quit(_))) {
            app::show_main_window(cx);
        }
    }
}

impl Render for TrayPopoverView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let is_dark = theme.mode() == Mode::Dark;
        let fg = theme.colors.fg;
        let muted = theme.colors.fg_muted;

        // Completely transparent GPUI surface so macOS's native `NSGlassEffectView` Liquid Glass
        // renders authentic translucency, refraction and rim highlight with zero opaque veil.
        let divider_color = if is_dark {
            white().opacity(POPOVER_DIVIDER_DARK_ALPHA)
        } else {
            black().opacity(POPOVER_DIVIDER_LIGHT_ALPHA)
        };
        let pill_hover = fg.opacity(POPOVER_PILL_HOVER_ALPHA);
        let row_hover = fg.opacity(POPOVER_ROW_HOVER_ALPHA);
        let idle_badge = fg.opacity(POPOVER_BADGE_IDLE_ALPHA);

        let apple_blue = rgb(APPLE_BLUE_HEX);
        let apple_orange = rgb(APPLE_ORANGE_HEX);
        let apple_green = rgb(APPLE_GREEN_HEX);
        let apple_red = rgb(APPLE_RED_HEX);

        let state = self.state.read(cx);
        let (summary_badge, subline_one, subline_two, unmanaged_count) = usage_header(state, cx);
        let runtime_section = build_runtime_rows(state, cx);
        let forward_plugin_rows = build_forward_plugin_rows(state, cx);
        let runtimes_heading = match state.runtimes() {
            Load::Ready(view) if !view.runtimes.is_empty() => tr_args(
                cx,
                keys::TRAY_RUNTIMES_HEADER,
                &[("n", &view.runtimes.len().to_string())],
            ),
            _ => tr(cx, keys::NAV_SESSIONS),
        };
        let extras_heading = tr(cx, keys::TRAY_FORWARDS_PLUGINS_HEADER);

        let mut root = div()
            .size_full()
            .flex()
            .flex_col()
            .rounded(POPOVER_RADIUS)
            .px(POPOVER_PADDING_X)
            .py(POPOVER_PADDING_Y)
            .gap(POPOVER_SECTION_GAP)
            .text_color(fg);

        // 1. Header ("Colab Playground | 2,496.9 CU" + Account + Status/ETA, tight 2px spacing).
        let mut header = div()
            .flex_shrink_0()
            .flex()
            .flex_col()
            .gap(POPOVER_HEADER_LINE_GAP)
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        div()
                            .text_size(POPOVER_TITLE_SIZE)
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(tr(cx, keys::APP_NAME)),
                    )
                    .child(
                        div()
                            .text_size(POPOVER_TITLE_SIZE)
                            .text_color(muted)
                            .child(summary_badge),
                    ),
            )
            .child(
                div()
                    .text_size(POPOVER_CAPTION_SIZE)
                    .text_color(muted)
                    .truncate()
                    .child(subline_one),
            );

        if let Some(line_two) = subline_two {
            header = header.child(
                div()
                    .text_size(POPOVER_CAPTION_SIZE)
                    .text_color(muted)
                    .truncate()
                    .child(line_two),
            );
        }
        if unmanaged_count > 0 {
            header = header.child(
                div()
                    .text_size(POPOVER_CAPTION_SIZE)
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(apple_orange)
                    .truncate()
                    .child(tr_args(
                        cx,
                        keys::TRAY_UNMANAGED_WARNING,
                        &[("n", &unmanaged_count.to_string())],
                    )),
            );
        }

        // 2. Action row between two crisp horizontal dividers (mirrors "Charge to Full Now":
        // clean transparent row at rest, pill highlight on hover).
        let refresh_pill = div()
            .id("popover-refresh-pill")
            .flex_shrink_0()
            .w_full()
            .h(POPOVER_PILL_HEIGHT)
            .flex()
            .items_center()
            .rounded(POPOVER_PILL_RADIUS)
            .hover(move |s| s.bg(pill_hover))
            .cursor_pointer()
            .px_2()
            .text_size(POPOVER_BODY_SIZE)
            .child(tr(cx, keys::TRAY_REFRESH))
            .on_click(cx.listener(|this, _, _, cx| this.refresh_now(cx)));

        // 3. Section 1: Runtimes (mirrors "Energy Mode").
        let mut runtimes_box = div()
            .flex_shrink_0()
            .flex()
            .flex_col()
            .gap(POPOVER_ROW_GAP)
            .child(
                div()
                    .text_size(POPOVER_CAPTION_SIZE)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(fg)
                    .child(runtimes_heading),
            );

        for (idx, row) in runtime_section.into_iter().enumerate() {
            let badge_bg = match row.tone {
                RowTone::Active => apple_blue.into(),
                RowTone::Warning => apple_orange.into(),
                RowTone::Danger => apple_red.into(),
                RowTone::Success => apple_green.into(),
                RowTone::Idle => idle_badge,
            };
            let icon_fg = match row.tone {
                RowTone::Idle => muted,
                _ => white(),
            };
            let route = row.route;
            runtimes_box = runtimes_box.child(
                div()
                    .id(("popover-rt", idx))
                    .flex()
                    .items_center()
                    .gap_2()
                    .rounded(POPOVER_ACTION_RADIUS)
                    .px_1()
                    .py_0p5()
                    .hover(move |s| s.bg(row_hover))
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.open_route(Some(route), window, cx);
                    }))
                    .child(
                        div()
                            .size(POPOVER_ICON_CIRCLE)
                            .rounded(POPOVER_PILL_RADIUS)
                            .bg(badge_bg)
                            .flex()
                            .items_center()
                            .justify_center()
                            .flex_shrink_0()
                            .child(Icon::new(row.icon).size(IconSize::Sm).color(icon_fg)),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .min_w_0()
                            .child(
                                div()
                                    .text_size(POPOVER_BODY_SIZE)
                                    .truncate()
                                    .child(row.title),
                            )
                            .when_some(row.subtitle, |el, sub| {
                                el.child(
                                    div()
                                        .text_size(POPOVER_SUBCAPTION_SIZE)
                                        .text_color(muted)
                                        .truncate()
                                        .child(sub),
                                )
                            }),
                    ),
            );
        }

        // 4. Section 2: Forwards & Plugins (mirrors "Using Significant Energy").
        let mut extras_box = div()
            .flex_shrink_0()
            .flex()
            .flex_col()
            .gap(POPOVER_ROW_GAP)
            .child(
                div()
                    .text_size(POPOVER_CAPTION_SIZE)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(muted)
                    .child(extras_heading),
            );
        for (idx, row) in forward_plugin_rows.into_iter().enumerate() {
            let badge_bg = match row.tone {
                RowTone::Active => apple_blue.into(),
                RowTone::Warning => apple_orange.into(),
                RowTone::Danger => apple_red.into(),
                RowTone::Success => apple_green.into(),
                RowTone::Idle => idle_badge,
            };
            let icon_fg = match row.tone {
                RowTone::Idle => muted,
                _ => white(),
            };
            let route = row.route;
            extras_box = extras_box.child(
                div()
                    .id(("popover-extra", idx))
                    .flex()
                    .items_center()
                    .gap_2()
                    .rounded(POPOVER_ACTION_RADIUS)
                    .px_1()
                    .py_0p5()
                    .hover(move |s| s.bg(row_hover))
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.open_route(Some(route), window, cx);
                    }))
                    .child(
                        div()
                            .size(POPOVER_SMALL_ICON_CIRCLE)
                            .rounded_sm()
                            .bg(badge_bg)
                            .flex()
                            .items_center()
                            .justify_center()
                            .flex_shrink_0()
                            .child(Icon::new(row.icon).size(IconSize::Sm).color(icon_fg)),
                    )
                    .child(
                        div()
                            .text_size(POPOVER_BODY_SIZE)
                            .truncate()
                            .child(row.title),
                    ),
            );
        }

        // 5. Footer ("Open Colab Playground" left, compact "Quit" right).
        let footer = div()
            .flex_shrink_0()
            .h(POPOVER_FOOTER_HEIGHT)
            .flex()
            .items_center()
            .justify_between()
            .gap_2()
            .child(
                div()
                    .id("popover-open-main")
                    .rounded(POPOVER_ACTION_RADIUS)
                    .px_1p5()
                    .py_0p5()
                    .hover(move |s| s.bg(row_hover))
                    .cursor_pointer()
                    .text_size(POPOVER_BODY_SIZE)
                    .child(tr(cx, keys::TRAY_OPEN))
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.open_route(None, window, cx);
                    })),
            )
            .child(
                div()
                    .id("popover-quit")
                    .rounded(POPOVER_ACTION_RADIUS)
                    .px_1p5()
                    .py_0p5()
                    .hover(move |s| s.bg(row_hover))
                    .cursor_pointer()
                    .text_size(POPOVER_CAPTION_SIZE)
                    .text_color(muted)
                    .child(tr(cx, keys::TRAY_QUIT_SHORT))
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.request_quit(window, cx);
                    })),
            );

        let divider = || {
            div()
                .flex_shrink_0()
                .w_full()
                .h(POPOVER_DIVIDER_HEIGHT)
                .bg(divider_color)
        };

        let scrollable_middle = div()
            .id("popover-middle-scroll")
            .flex_1()
            .min_h_0()
            .w_full()
            .flex()
            .flex_col()
            .gap(POPOVER_SECTION_GAP)
            .overflow_y_scroll()
            .overflow_x_hidden()
            .child(runtimes_box)
            .child(divider())
            .child(extras_box);

        root = root
            .child(header)
            .child(divider())
            .child(refresh_pill)
            .child(divider())
            .child(scrollable_middle)
            .child(divider())
            .child(footer);

        root
    }
}

#[derive(Clone, Copy)]
enum RowTone {
    Active,
    Success,
    Warning,
    Danger,
    Idle,
}

struct PopoverRow {
    icon: IconName,
    tone: RowTone,
    title: SharedString,
    subtitle: Option<SharedString>,
    route: Route,
}

fn usage_header(state: &AppState, cx: &App) -> (SharedString, SharedString, Option<SharedString>, u32) {
    let summary = state.usage_summary();
    let badge = if summary.known == 0 {
        tr(cx, keys::TRAY_USAGE_UNKNOWN)
    } else {
        format::cu(cx, summary.balance_cu)
    };

    let account = match state.active_email() {
        Some(email) => tr_args(cx, keys::TRAY_ACCOUNT, &[("email", &email)]),
        None => tr(cx, keys::TRAY_ACCOUNT_NONE),
    };

    let mut details = Vec::new();
    if summary.known > 0 {
        if summary.rate_cu_per_hour > 0.0 {
            let rate = format::cu_rate(cx, summary.rate_cu_per_hour);
            details.push(rate.to_string());
            let eta_secs =
                (summary.balance_cu / summary.rate_cu_per_hour * SECONDS_PER_HOUR).max(0.0);
            if eta_secs.is_finite() {
                let eta_text =
                    format::approx(cx, &format::duration(cx, Duration::from_secs_f64(eta_secs)));
                details.push(tr_args(cx, keys::TRAY_USAGE_ETA, &[("eta", &eta_text)]).to_string());
            }
        } else {
            details.push(tr(cx, keys::TRAY_STATUS_IDLE).to_string());
        }
        if summary.stale {
            details.push(tr(cx, keys::TRAY_USAGE_STALE).to_string());
        }
        if summary.unknown > 0 {
            details.push(
                tr_args(
                    cx,
                    keys::TRAY_USAGE_UNCOUNTED,
                    &[("n", &summary.unknown.to_string())],
                )
                .to_string(),
            );
        }
    }

    let second_line = (!details.is_empty()).then(|| details.join(" · ").into());
    let unmanaged: u32 = state.usage().iter().map(|v| v.unmanaged_runtimes).sum();
    (badge, account, second_line, unmanaged)
}

fn build_runtime_rows(state: &AppState, cx: &App) -> Vec<PopoverRow> {
    match state.runtimes() {
        Load::Idle | Load::Loading => vec![PopoverRow {
            icon: IconName::Server,
            tone: RowTone::Idle,
            title: tr(cx, keys::TRAY_RUNTIMES_LOADING),
            subtitle: None,
            route: Route::Sessions,
        }],
        Load::Failed(_) => vec![PopoverRow {
            icon: IconName::Server,
            tone: RowTone::Danger,
            title: tr(cx, keys::TRAY_RUNTIMES_ERROR),
            subtitle: None,
            route: Route::Sessions,
        }],
        Load::Ready(view) if view.runtimes.is_empty() => vec![PopoverRow {
            icon: IconName::Server,
            tone: RowTone::Idle,
            title: tr(cx, keys::TRAY_RUNTIMES_NONE),
            subtitle: None,
            route: Route::Sessions,
        }],
        Load::Ready(view) => {
            let now = state.sessions_now();
            view.runtimes
                .iter()
                .map(|runtime| runtime_row(runtime, now, cx))
                .collect()
        }
    }
}

fn runtime_row(
    runtime: &Runtime,
    now: Option<std::time::SystemTime>,
    cx: &App,
) -> PopoverRow {
    let label = runtime_label(runtime);
    let title: SharedString = if label == runtime.hardware {
        label.into()
    } else {
        format!("{label} ({})", runtime.hardware).into()
    };

    let mut meta = Vec::new();
    if let Some(region) = runtime.region.as_deref() {
        meta.push(region.to_owned());
    }
    if let Some(rate) = runtime.estimated_rate_cu_per_hour
        && rate > 0.0
    {
        meta.push(format::approx(cx, &format::cu_rate(cx, rate)).to_string());
    }
    if let (Some(stop_at), Some(now)) = (runtime.auto_stop_at, now) {
        let remaining = stop_at.duration_since(now).unwrap_or_default();
        let dur = format::duration(cx, remaining);
        meta.push(tr_args(cx, keys::TRAY_RUNTIME_AUTO_STOP, &[("duration", &dur)]).to_string());
    } else if !runtime.managed {
        meta.push(tr(cx, keys::TRAY_RUNTIME_EXTERNAL).to_string());
    }

    PopoverRow {
        icon: IconName::Server,
        tone: if runtime.managed {
            RowTone::Active
        } else {
            RowTone::Warning
        },
        title,
        subtitle: (!meta.is_empty()).then(|| meta.join(" · ").into()),
        route: Route::Sessions,
    }
}

fn build_forward_plugin_rows(state: &AppState, cx: &App) -> Vec<PopoverRow> {
    let active_tunnels: Vec<&TunnelInfo> = state
        .tunnels()
        .filter(|t| !t.state.is_terminal())
        .collect();
    let plugin_run = state.plugin_run();

    if active_tunnels.is_empty() && plugin_run.is_none() {
        return vec![PopoverRow {
            icon: IconName::Puzzle,
            tone: RowTone::Idle,
            title: tr(cx, keys::TRAY_FORWARDS_PLUGINS_IDLE),
            subtitle: None,
            route: Route::Sessions,
        }];
    }

    let mut rows = Vec::new();
    for tunnel in active_tunnels {
        let (key, tone) = match tunnel.state {
            TunnelState::Up => (keys::TRAY_FORWARD_UP, RowTone::Success),
            TunnelState::Starting => (keys::TRAY_FORWARD_STARTING, RowTone::Active),
            TunnelState::Reconnecting { .. } => (keys::TRAY_FORWARD_RECONNECTING, RowTone::Warning),
            TunnelState::Failed { .. } | TunnelState::Stopped => continue,
        };
        rows.push(PopoverRow {
            icon: IconName::LayoutDashboard,
            tone,
            title: tr_args(
                cx,
                key,
                &[
                    ("local", &tunnel.spec.local_port.to_string()),
                    ("remote", &tunnel.spec.remote_port.to_string()),
                ],
            ),
            subtitle: None,
            route: Route::Sessions,
        });
    }

    if let Some(run) = plugin_run {
        let (key, tone) = match &run.phase {
            RunPhase::Running => (keys::TRAY_PLUGIN_RUNNING, RowTone::Active),
            RunPhase::Ready(_) => (keys::TRAY_PLUGIN_READY, RowTone::Success),
            RunPhase::Failed(_) => (keys::TRAY_PLUGIN_FAILED, RowTone::Danger),
            RunPhase::Cancelled => (keys::TRAY_PLUGIN_CANCELLED, RowTone::Idle),
        };
        rows.push(PopoverRow {
            icon: IconName::Puzzle,
            tone,
            title: tr_args(cx, key, &[("name", &run.plugin)]),
            subtitle: None,
            route: Route::Plugins,
        });
    }

    rows
}
