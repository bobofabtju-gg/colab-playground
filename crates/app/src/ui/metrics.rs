//! Sizes the theme has no token for. They live together so they stay few, named, and easy to
//! check against the theme when it gains a token.
#![expect(
    clippy::disallowed_methods,
    reason = "the one module that turns numbers into sizes"
)]

use ely_gpui_component::theme::{ContainerSize, ControlSize, Theme};
use gpui::{Pixels, Rems, Size, px, rems, size};

pub const WINDOW_SIZE: Size<Pixels> = size(px(1180.0), px(780.0));
pub const WINDOW_MIN_SIZE: Size<Pixels> = size(px(880.0), px(560.0));

pub const POPOVER_WIDTH: Pixels = px(292.0);
pub const POPOVER_MAX_HEIGHT: Pixels = px(540.0);
pub const POPOVER_MIN_HEIGHT: Pixels = px(260.0);
pub const POPOVER_BASE_NO_SUBLINE_HEIGHT: Pixels = px(220.0);
pub const POPOVER_SUBLINE_TWO_HEIGHT: Pixels = px(20.0);
pub const POPOVER_RUNTIME_ROW_HEIGHT: Pixels = px(32.0);
pub const POPOVER_SUBTITLE_EXTRA_HEIGHT: Pixels = px(12.0);
pub const POPOVER_EXTRA_ROW_HEIGHT: Pixels = px(28.0);
pub const POPOVER_WARNING_HEIGHT: Pixels = px(20.0);
pub const POPOVER_BOTTOM_SAFETY: Pixels = px(12.0);
pub const POPOVER_RADIUS: Pixels = px(18.0);
pub const POPOVER_PILL_RADIUS: Pixels = px(999.0);
pub const POPOVER_ACTION_RADIUS: Pixels = px(8.0);
pub const POPOVER_TOP_GAP: Pixels = px(5.0);
pub const POPOVER_ICON_CIRCLE: Pixels = px(24.0);
pub const POPOVER_SMALL_ICON_CIRCLE: Pixels = px(20.0);
pub const POPOVER_DIVIDER_HEIGHT: Pixels = px(1.0);
pub const POPOVER_TITLE_SIZE: Pixels = px(13.0);
pub const POPOVER_BODY_SIZE: Pixels = px(13.0);
pub const POPOVER_CAPTION_SIZE: Pixels = px(12.0);
pub const POPOVER_SUBCAPTION_SIZE: Pixels = px(11.0);
pub const POPOVER_PADDING_X: Pixels = px(14.0);
pub const POPOVER_PADDING_Y: Pixels = px(12.0);
pub const POPOVER_SECTION_GAP: Pixels = px(7.0);
pub const POPOVER_HEADER_LINE_GAP: Pixels = px(2.0);
pub const POPOVER_ROW_GAP: Pixels = px(3.0);
pub const POPOVER_PILL_HEIGHT: Pixels = px(26.0);
pub const POPOVER_FOOTER_HEIGHT: Pixels = px(24.0);
pub const POPOVER_PILL_HOVER_ALPHA: f32 = 0.14;
pub const POPOVER_ROW_HOVER_ALPHA: f32 = 0.10;
pub const POPOVER_DIVIDER_LIGHT_ALPHA: f32 = 0.14;
pub const POPOVER_DIVIDER_DARK_ALPHA: f32 = 0.20;
pub const POPOVER_BADGE_IDLE_ALPHA: f32 = 0.14;
pub const APPLE_BLUE_HEX: u32 = 0x007AFF;
pub const APPLE_ORANGE_HEX: u32 = 0xFF9500;
pub const APPLE_GREEN_HEX: u32 = 0x34C759;
pub const APPLE_RED_HEX: u32 = 0xFF3B30;

pub const RUN_LOG_HEIGHT: Rems = rems(14.0);

/// What a dialog keeps around its scrolling content: the window margin above and below, its
/// padding, title, action row and the gaps between them (about 209 px). Generous on purpose:
/// too much only leaves the dialog a little short, too little makes the dialog's own body
/// scroll as well.
pub const DIALOG_CHROME: Rems = rems(13.5);

pub const DIALOG_SCROLLED_MIN_HEIGHT: Rems = rems(8.0);

/// Ely's dialog card padding (`p_6`).
pub const DIALOG_PADDING: Rems = rems(1.5);

/// One part (hours, minutes or seconds) of a duration field; it follows the control height so
/// it keeps up with density.
pub fn duration_part_width(theme: &Theme) -> Rems {
    const CONTROL_HEIGHTS: f32 = 4.6;
    theme.control_height(ControlSize::Md) * CONTROL_HEIGHTS
}

pub fn path_field_width(theme: &Theme) -> Rems {
    const SMALL_CONTAINERS: f32 = 0.5;
    theme.container_width(ContainerSize::Sm) * SMALL_CONTAINERS
}

pub fn usage_figure_min_width(theme: &Theme) -> Rems {
    const LABEL_WIDTHS: f32 = 0.75;
    theme.label_width() * LABEL_WIDTHS
}
