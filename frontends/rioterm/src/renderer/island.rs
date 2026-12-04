// Copyright (c) 2023-present, Raphael Amorim.
//
// This source code is licensed under the MIT license found in the
// LICENSE file in the root directory of this source tree.
//
// island.rs was originally retired from boo editor
// which is licensed under MIT license.

use crate::context::ContextManager;
use crate::renderer::helpers::spring::Spring;
use rio_backend::config::navigation::TabStyle;
use rio_backend::event::{EventProxy, ProgressReport, ProgressState};
use rio_backend::sugarloaf::text::DrawOpts;
use rio_backend::sugarloaf::{Attributes, Sugarloaf};
use rustc_hash::FxHashMap;
use std::borrow::Cow;
use std::time::Instant;

pub const ISLAND_HEIGHT: f32 = 38.0;
const PROGRESS_BAR_HEIGHT: f32 = 3.0;

const PROGRESS_BAR_TIMEOUT_SECS: u64 = 15;
const TITLE_FONT_SIZE: f32 = 12.0;

const TAB_PADDING_X: f32 = 27.0;
const TAB_GAP: f32 = 6.0;
const TAB_INSET_Y: f32 = 7.0;
const TAB_RADIUS: f32 = 6.0;
const TITLE_ELLIPSIS: char = '…';
/// Bell dot for tabs that rang while in the background, and the gap
/// between it and the tab title. A dot, not a glyph: the UI text layer
/// resolves one font per run, so a bell glyph exists only where an
/// emoji font is installed and resolvable, while a dot renders
/// identically everywhere. Drawn at rect order 1: the tab backgrounds
/// are submitted at order 0 AFTER the title pass, so a same-order dot
/// would be painted over and invisible in every multi-tab strip.
const BELL_DOT_SIZE: f32 = 6.0;
const BELL_DOT_ORDER: u8 = 1;
const BELL_GAP: f32 = 4.0;
const DRAG_THRESHOLD: f32 = 4.0;
const DRAG_ANIMATION_LENGTH: f32 = 0.15;
const DRAG_MAX_DT: f32 = 0.05;
/// A resizing tab's text stays hidden below this share of its slot's
/// width and fades in by `TAB_TEXT_FADE_END`, so an opening tab's title
/// doesn't spill over its neighbors while the tab grows.
const TAB_TEXT_FADE_START: f32 = 0.4;
const TAB_TEXT_FADE_END: f32 = 0.6;
const ISLAND_MARGIN_RIGHT: f32 = 8.0;

/// Color picker constants
const PICKER_SWATCH_SIZE: f32 = 18.0;
const PICKER_SWATCH_GAP: f32 = 4.0;
const PICKER_PADDING: f32 = 6.0;
const PICKER_INPUT_HEIGHT: f32 = 26.0;
const PICKER_INPUT_FONT_SIZE: f32 = 12.0;
const PICKER_INPUT_MARGIN_TOP: f32 = 8.0;
const PICKER_TOP_PADDING: f32 = 4.0;
const PICKER_HEIGHT: f32 = PICKER_TOP_PADDING
    + PICKER_SWATCH_SIZE
    + PICKER_PADDING * 2.0
    + PICKER_INPUT_MARGIN_TOP
    + PICKER_INPUT_HEIGHT
    + PICKER_PADDING;
const PICKER_COLORS: [[f32; 4]; 6] = [
    // red
    [0.86, 0.26, 0.27, 1.0],
    // orange
    [0.90, 0.57, 0.22, 1.0],
    // yellow
    [0.85, 0.78, 0.25, 1.0],
    // green
    [0.34, 0.70, 0.38, 1.0],
    // blue
    [0.30, 0.55, 0.85, 1.0],
    // purple
    [0.68, 0.40, 0.80, 1.0],
];

/// Left margin on macOS to account for traffic light buttons
#[cfg(target_os = "macos")]
const ISLAND_MARGIN_LEFT_MACOS: f32 = 76.0;

const CLOSE_MARGIN_RIGHT: f32 = 14.0;
const CLOSE_GLYPH_HALF: f32 = 3.5;
const CLOSE_MIN_ISLAND_WIDTH: f32 = 64.0;
const CLOSE_HOVER_HALF: f32 = 10.0;
const CLOSE_HOVER_CORNER_RADIUS: f32 = 5.0;
const CLOSE_HIT_HALF_WIDTH: f32 = 10.0;
const CLOSE_ALPHA_IDLE: f32 = 0.55;
const CLOSE_ALPHA_HOVER: f32 = 0.95;
const CLOSE_STROKE_WIDTH: f32 = 1.2;
const INACTIVE_CUSTOM_MUTE: f32 = 0.55;
// Flat tab style (`navigation.tab-style = "flat"`).
// Title padding per side: clears the close button on the left and the
// shortcut hint on the right.
const FLAT_TITLE_PADDING_X: f32 = 36.0;
const FLAT_HINT_MARGIN_RIGHT: f32 = 10.0;
const FLAT_HINT_ALPHA: f32 = 0.6;
const FLAT_SEPARATOR_WIDTH: f32 = 1.0;
// Underline marking the active tab (light over any fill on dark themes).
const FLAT_ACTIVE_INDICATOR_HEIGHT: f32 = 2.0;
const NEW_TAB_BUTTON_WIDTH: f32 = 32.0;
// Session status (OSC 21337): subtitle under the title, dot by the hint.
const FLAT_SUBTITLE_FONT_SIZE: f32 = 10.0;
const FLAT_STATUS_DOT_SIZE: f32 = 7.0;
const FLAT_STATUS_DOT_GAP: f32 = 8.0;
// Extra title padding per side when a status dot sits by the hint.
const FLAT_STATUS_DOT_RESERVE: f32 = 16.0;
// Per-tab OSC 9;4 progress line along the tab's top edge.
const FLAT_PROGRESS_HEIGHT: f32 = 2.0;
// Indeterminate progress, as iTerm2 draws it: a dark trough sweeps the
// tab left to right once per period (seconds). Brightness rises with the
// distance from it, `GAIN` times faster than reaching full brightness
// only opposite the trough, so the far side stays fully lit. Drawn as
// `SLICE`-wide strips, each with its own brightness.
const FLAT_PROGRESS_PERIOD: f32 = 1.5;
const FLAT_PROGRESS_GAIN: f32 = 1.23;
const FLAT_PROGRESS_SLICE: f32 = 1.0;
// iTerm2's progress green.
const FLAT_PROGRESS_GREEN: [f32; 4] = [0.0, 0.86, 0.0, 1.0];
// The `⌥⌘N` window label right of the traffic lights.
#[cfg(target_os = "macos")]
const FLAT_WINDOW_LABEL_WIDTH: f32 = 52.0;
// Gap between the traffic lights' zone and the label.
#[cfg(target_os = "macos")]
const FLAT_WINDOW_LABEL_GAP: f32 = 10.0;
const NEW_TAB_GLYPH_HALF: f32 = 5.0;

struct TabDrag {
    // Index of the dragged tab, follows the tab as it reorders.
    tab_index: usize,
    // Mouse x at press (unscaled), for the drag threshold.
    press_x: f32,
    // press_x − tab_left_x, keeps the grab point under the cursor.
    grab_offset: f32,
    // Latest unscaled mouse x.
    current_x: f32,
    // True once movement exceeded `DRAG_THRESHOLD`.
    started: bool,
}

/// A tab's span as drawn last frame, keyed by its stable id: where its
/// neighbors animate from when tabs open or close.
struct TabFrame {
    id: usize,
    left: f32,
    width: f32,
    custom_color: Option<[f32; 4]>,
}

/// The open tab a closing one stays attached to while it collapses.
#[derive(Clone, Copy, PartialEq)]
enum Glue {
    /// Right edge on this tab's left edge.
    Before(usize),
    /// Left edge on this tab's right edge (the closed tab was last).
    After(usize),
}

impl Glue {
    fn id(self) -> usize {
        match self {
            Glue::Before(id) | Glue::After(id) => id,
        }
    }
}

/// A closed tab collapsing to zero width between its neighbors.
struct ClosingTab {
    glue: Glue,
    width: Spring,
    custom_color: Option<[f32; 4]>,
}

/// Opacity of the text of a tab drawn `width` wide in a `slot`-wide slot.
#[inline]
fn tab_text_fade(width: f32, slot: f32) -> f32 {
    if slot <= 0.0 {
        return 1.0;
    }
    ((width / slot - TAB_TEXT_FADE_START) / (TAB_TEXT_FADE_END - TAB_TEXT_FADE_START))
        .clamp(0.0, 1.0)
}

/// Which end of an overflowing label gives way to the ellipsis.
#[derive(Clone, Copy)]
enum Elide {
    /// Keep the end, like iTerm2: tab titles are mostly a cwd, and the
    /// last path components tell tabs apart while the shared `~/…`
    /// prefix doesn't.
    Head,
    /// Keep the start, for text that reads left to right.
    Tail,
}

fn fit_title_to_width<'a>(
    sugarloaf: &mut Sugarloaf,
    title: &'a str,
    max_width: f32,
    elide: Elide,
) -> Cow<'a, str> {
    let attrs = Attributes::default();
    let char_width = |c| sugarloaf.char_advance(c, attrs, TITLE_FONT_SIZE);
    match elide {
        Elide::Head => fit_title_head_with_widths(title, max_width, char_width),
        Elide::Tail => fit_title_with_widths(title, max_width, char_width),
    }
}

/// Mirror of `fit_title_with_widths`: the longest suffix that still
/// fits once an ellipsis is prepended.
fn fit_title_head_with_widths<'a>(
    title: &'a str,
    max_width: f32,
    mut char_width: impl FnMut(char) -> f32,
) -> Cow<'a, str> {
    let prefix_width = char_width(TITLE_ELLIPSIS);

    // `keep_ix` tracks the first byte offset from which the suffix so
    // far still has room for the prefix, walking right to left.
    let mut accumulated: f32 = 0.0;
    let mut keep_ix: usize = title.len();
    for (ix, c) in title.char_indices().rev() {
        if accumulated + prefix_width <= max_width {
            keep_ix = ix + c.len_utf8();
        }
        accumulated += char_width(c);
        if accumulated > max_width {
            let mut out =
                String::with_capacity(TITLE_ELLIPSIS.len_utf8() + title.len() - keep_ix);
            out.push(TITLE_ELLIPSIS);
            out.push_str(&title[keep_ix..]);
            return Cow::Owned(out);
        }
    }
    Cow::Borrowed(title)
}

fn fit_title_with_widths<'a>(
    title: &'a str,
    max_width: f32,
    mut char_width: impl FnMut(char) -> f32,
) -> Cow<'a, str> {
    let suffix_width = char_width(TITLE_ELLIPSIS);

    // `truncate_ix` tracks the last byte offset at which the prefix so
    // far still has room for the suffix. Updated before adding the next
    // char's width so the moment we detect overflow we already know
    // where to cut.
    let mut accumulated: f32 = 0.0;
    let mut truncate_ix: usize = 0;
    for (ix, c) in title.char_indices() {
        if accumulated + suffix_width <= max_width {
            truncate_ix = ix;
        }
        accumulated += char_width(c);
        if accumulated > max_width {
            let mut out = String::with_capacity(truncate_ix + TITLE_ELLIPSIS.len_utf8());
            out.push_str(&title[..truncate_ix]);
            out.push(TITLE_ELLIPSIS);
            return Cow::Owned(out);
        }
    }
    Cow::Borrowed(title)
}

#[derive(Clone, Copy, PartialEq)]
pub struct TabStripLayout {
    pub left_margin: f32,
    pub tab_width: f32,
    pub tabs_width: f32,
    /// Flat tab style: tabs fill the strip and a `+` slot follows them.
    pub flat: bool,
}

impl TabStripLayout {
    /// Left edge of the `+` new-tab slot, right after the last tab.
    /// Only the flat style has one.
    #[inline]
    pub fn new_tab_button_x(&self) -> Option<f32> {
        self.flat.then_some(self.left_margin + self.tabs_width)
    }

    #[inline]
    pub fn new_tab_button_hit(&self, x_unscaled: f32) -> bool {
        self.new_tab_button_x()
            .is_some_and(|x| (x..x + NEW_TAB_BUTTON_WIDTH).contains(&x_unscaled))
    }

    /// Tab slot under `x_unscaled`, if any.
    #[inline]
    pub fn tab_at(&self, x_unscaled: f32, num_tabs: usize) -> Option<usize> {
        let x_in_tabs = x_unscaled - self.left_margin;
        if num_tabs == 0
            || self.tab_width <= 0.0
            || x_in_tabs < 0.0
            || x_in_tabs >= self.tabs_width
        {
            return None;
        }
        Some(((x_in_tabs / self.tab_width) as usize).min(num_tabs - 1))
    }
}

/// Compute the tab strip layout from the physical window width.
/// `max_tab_width` comes from `navigation.max-tab-width` (logical px);
/// flat tabs ignore it and share the strip minus the `+` slot.
pub fn tab_strip_layout(
    window_width: f32,
    scale_factor: f32,
    num_tabs: usize,
    max_tab_width: f32,
    flat: bool,
) -> TabStripLayout {
    // Flat tabs leave room for the `⌥⌘N` window label after the lights.
    #[cfg(target_os = "macos")]
    let left_margin = if flat {
        ISLAND_MARGIN_LEFT_MACOS + FLAT_WINDOW_LABEL_WIDTH
    } else {
        ISLAND_MARGIN_LEFT_MACOS
    };
    #[cfg(not(target_os = "macos"))]
    let left_margin = 0.0;

    let (right_reserved, max_tab_width) = if flat {
        (NEW_TAB_BUTTON_WIDTH, f32::INFINITY)
    } else {
        (ISLAND_MARGIN_RIGHT, max_tab_width.max(0.0))
    };
    let available_width = (window_width / scale_factor) - right_reserved - left_margin;
    let tab_width = (available_width / num_tabs.max(1) as f32).clamp(0.0, max_tab_width);
    TabStripLayout {
        left_margin,
        tab_width,
        tabs_width: tab_width * num_tabs as f32,
        flat,
    }
}

struct IslandFills {
    inactive: [f32; 4],
    active: [f32; 4],
    outline: Option<[f32; 4]>,
    close_hover: [f32; 4],
}

fn island_fills(bg: [f32; 4]) -> IslandFills {
    let luminance = 0.2126 * bg[0] + 0.7152 * bg[1] + 0.0722 * bg[2];
    if luminance > 0.5 {
        IslandFills {
            inactive: [0.0, 0.0, 0.0, 0.05],
            active: [1.0, 1.0, 1.0, 0.92],
            outline: Some([0.0, 0.0, 0.0, 0.14]),
            close_hover: [0.0, 0.0, 0.0, 0.09],
        }
    } else {
        IslandFills {
            inactive: [1.0, 1.0, 1.0, 0.05],
            active: [1.0, 1.0, 1.0, 0.18],
            outline: None,
            close_hover: [1.0, 1.0, 1.0, 0.14],
        }
    }
}

struct FlatFills {
    /// Inactive tabs, the traffic-light zone and the `+` slot. The
    /// active tab gets no fill: it shows the terminal background and
    /// reads as part of the pane below.
    inactive: [f32; 4],
    separator: [f32; 4],
    /// Active tab underline, blended over the tab's own fill: light
    /// gray on a black tab, cream on an orange one (iTerm2 "Minimal").
    indicator: [f32; 4],
}

fn flat_fills(bg: [f32; 4]) -> FlatFills {
    let luminance = 0.2126 * bg[0] + 0.7152 * bg[1] + 0.0722 * bg[2];
    let (tint, separator, indicator) = if luminance > 0.5 {
        (
            [0.0, 0.0, 0.0, 0.06],
            [0.0, 0.0, 0.0, 0.12],
            [0.0, 0.0, 0.0, 0.55],
        )
    } else {
        (
            [1.0, 1.0, 1.0, 0.07],
            [1.0, 1.0, 1.0, 0.12],
            [1.0, 1.0, 1.0, 0.75],
        )
    };
    FlatFills {
        inactive: over(bg, tint),
        separator,
        indicator,
    }
}

#[inline]
fn rgb_color(color: rio_backend::config::colors::ColorRgb) -> [f32; 4] {
    [
        color.r as f32 / 255.0,
        color.g as f32 / 255.0,
        color.b as f32 / 255.0,
        1.0,
    ]
}

/// Brightness (`0..=1`) of an indeterminate progress line at `x` on a
/// tab spanning `left..left + width`, `seconds` into the animation: zero
/// at the trough, which sits at the tab's left edge at 0 s and wraps
/// around once per `FLAT_PROGRESS_PERIOD`.
fn indeterminate_brightness(x: f32, left: f32, width: f32, seconds: f32) -> f32 {
    if width <= 0.0 {
        return 0.0;
    }
    let trough = (seconds / FLAT_PROGRESS_PERIOD).fract() * width;
    let offset = (x - left - trough).rem_euclid(width);
    let distance = offset.min(width - offset);
    (FLAT_PROGRESS_GAIN * 2.0 * distance / width).min(1.0)
}

/// Draw an OSC 9;4 progress line along `left..left + width` at `y`, the
/// way iTerm2 does: a partial bar, or for indeterminate progress a full
/// one with a dark trough sweeping it, `seconds` into the animation.
/// Returns whether the line animates.
fn draw_flat_progress(
    sugarloaf: &mut Sugarloaf,
    report: ProgressReport,
    left: f32,
    width: f32,
    y: f32,
    seconds: f32,
) -> bool {
    let (fraction, color) = progress_line(report);
    if report.state != ProgressState::Indeterminate {
        sugarloaf.rect(
            None,
            left,
            y,
            width * fraction,
            FLAT_PROGRESS_HEIGHT,
            color,
            0.0,
            1,
        );
        return false;
    }
    let right = left + width;
    let mut x = left;
    while x < right {
        let slice = FLAT_PROGRESS_SLICE.min(right - x);
        let brightness = indeterminate_brightness(x + slice * 0.5, left, width, seconds);
        // Strips overlap by half a point so rounding never leaves a seam
        // between them.
        sugarloaf.rect(
            None,
            x,
            y,
            (slice + 0.5).min(right - x),
            FLAT_PROGRESS_HEIGHT,
            [
                color[0] * brightness,
                color[1] * brightness,
                color[2] * brightness,
                color[3],
            ],
            0.0,
            1,
        );
        x += slice;
    }
    true
}

/// Share of the tab width and color of a tab's OSC 9;4 progress line.
fn progress_line(report: ProgressReport) -> (f32, [f32; 4]) {
    let fraction = match report.state {
        ProgressState::Indeterminate => 1.0,
        _ => report
            .progress
            .map_or(1.0, |p| f32::from(p.min(100)) / 100.0),
    };
    let color = match report.state {
        ProgressState::Error => [0.96, 0.33, 0.30, 1.0],
        ProgressState::Pause => [0.98, 0.78, 0.25, 1.0],
        _ => FLAT_PROGRESS_GREEN,
    };
    (fraction, color)
}

/// Text color for a tab drawn over `fill`: dark on light, light on dark.
#[inline]
fn contrast_text_color(fill: [f32; 4]) -> [f32; 4] {
    let luminance = 0.2126 * fill[0] + 0.7152 * fill[1] + 0.0722 * fill[2];
    if luminance > 0.5 {
        [0.08, 0.08, 0.08, 1.0]
    } else {
        [0.96, 0.96, 0.96, 1.0]
    }
}

#[inline]
fn over(dst: [f32; 4], src: [f32; 4]) -> [f32; 4] {
    let a = src[3];
    [
        src[0] * a + dst[0] * (1.0 - a),
        src[1] * a + dst[1] * (1.0 - a),
        src[2] * a + dst[2] * (1.0 - a),
        dst[3],
    ]
}

#[allow(clippy::too_many_arguments)]
fn draw_island(
    sugarloaf: &mut Sugarloaf,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    radius: f32,
    fill: [f32; 4],
    outline: Option<[f32; 4]>,
    punch: Option<[f32; 4]>,
    order: u8,
) {
    match outline {
        Some(ring) => {
            sugarloaf.rounded_rect(None, x, y, w, h, ring, 0.05, radius, order);
            let fw = (w - 2.0).max(0.0);
            let fh = (h - 2.0).max(0.0);
            let fr = (radius - 1.0).clamp(0.0, fw.min(fh) / 2.0);
            if let Some(bg) = punch {
                sugarloaf.rounded_rect(
                    None,
                    x + 1.0,
                    y + 1.0,
                    fw,
                    fh,
                    bg,
                    0.05,
                    fr,
                    order,
                );
            }
            sugarloaf.rounded_rect(None, x + 1.0, y + 1.0, fw, fh, fill, 0.05, fr, order);
        }
        None => sugarloaf.rounded_rect(None, x, y, w, h, fill, 0.05, radius, order),
    }
}

#[inline]
fn island_rect(slot_x: f32, tab_width: f32) -> (f32, f32, f32, f32, f32) {
    let x = slot_x + TAB_GAP / 2.0;
    let w = (tab_width - TAB_GAP).max(0.0);
    let y = TAB_INSET_Y;
    let h = ISLAND_HEIGHT - TAB_INSET_Y * 2.0;
    let radius = TAB_RADIUS.min(w / 2.0).min(h / 2.0);
    (x, y, w, h, radius)
}

/// A tab's drawn rect: the inset island, or the whole slot when flat.
#[inline]
fn tab_rect(flat: bool, slot_x: f32, tab_width: f32) -> (f32, f32, f32, f32, f32) {
    if flat {
        (slot_x, 0.0, tab_width, ISLAND_HEIGHT, 0.0)
    } else {
        island_rect(slot_x, tab_width)
    }
}

/// How much width a lone tab's title may occupy, in logical pixels.
///
/// `window_width` is physical, as `render` receives it, while everything
/// drawn is logical, the same conversion `tab_strip_layout` makes.
#[inline]
fn single_title_budget(window_width: f32, scale_factor: f32, left_margin: f32) -> f32 {
    ((window_width / scale_factor)
        - left_margin
        - ISLAND_MARGIN_RIGHT
        - TAB_PADDING_X * 2.0)
        .max(0.0)
}

/// Where a lone tab's title starts: centred on the strip, but never far
/// enough left to sit under the traffic lights on macOS. Physical in,
/// logical out, as above.
#[inline]
fn single_title_x(
    window_width: f32,
    scale_factor: f32,
    text_width: f32,
    left_margin: f32,
) -> f32 {
    (((window_width / scale_factor) - text_width) / 2.0).max(left_margin + TAB_PADDING_X)
}

/// Islands anchor the button to their right edge; flat tabs mirror it
/// to the left, where the shortcut hint doesn't sit.
#[inline]
fn close_button_center(island_x: f32, island_w: f32, flat: bool) -> Option<f32> {
    (island_w >= CLOSE_MIN_ISLAND_WIDTH).then_some(if flat {
        island_x + CLOSE_MARGIN_RIGHT
    } else {
        island_x + island_w - CLOSE_MARGIN_RIGHT
    })
}

#[inline]
fn close_button_center_x(layout: &TabStripLayout, tab_index: usize) -> Option<f32> {
    let slot_x = layout.left_margin + tab_index as f32 * layout.tab_width;
    let (ix, _, iw, _, _) = tab_rect(layout.flat, slot_x, layout.tab_width);
    close_button_center(ix, iw, layout.flat)
}

#[inline]
pub fn close_button_hit(
    layout: &TabStripLayout,
    tab_index: usize,
    x_unscaled: f32,
) -> bool {
    close_button_center_x(layout, tab_index)
        .is_some_and(|cx| (x_unscaled - cx).abs() <= CLOSE_HIT_HALF_WIDTH)
}

fn draw_close_button(
    sugarloaf: &mut Sugarloaf,
    cx: f32,
    color: [f32; 4],
    hover: bool,
    order: u8,
) {
    let cy = ISLAND_HEIGHT / 2.0;
    let r = CLOSE_GLYPH_HALF;
    let alpha = if hover {
        CLOSE_ALPHA_HOVER
    } else {
        CLOSE_ALPHA_IDLE
    };
    let color = [color[0], color[1], color[2], color[3] * alpha];
    sugarloaf.line(
        cx - r,
        cy - r,
        cx + r,
        cy + r,
        CLOSE_STROKE_WIDTH,
        0.0,
        color,
        order,
    );
    sugarloaf.line(
        cx - r,
        cy + r,
        cx + r,
        cy - r,
        CLOSE_STROKE_WIDTH,
        0.0,
        color,
        order,
    );
}

/// Close glyph plus, when hovered, its rounded backdrop.
fn draw_close_button_with_hover(
    sugarloaf: &mut Sugarloaf,
    cx: f32,
    hover_fill: [f32; 4],
    color: [f32; 4],
    hover: bool,
) {
    if hover {
        sugarloaf.rounded_rect(
            None,
            cx - CLOSE_HOVER_HALF,
            ISLAND_HEIGHT / 2.0 - CLOSE_HOVER_HALF,
            CLOSE_HOVER_HALF * 2.0,
            CLOSE_HOVER_HALF * 2.0,
            hover_fill,
            0.05,
            CLOSE_HOVER_CORNER_RADIUS,
            1,
        );
    }
    draw_close_button(sugarloaf, cx, color, hover, 2);
}

/// Digit of the `⌘N` hint for a tab, matching Rio's macOS defaults:
/// ⌘1–⌘8 select by position and ⌘9 the last tab.
#[inline]
fn shortcut_digit(tab_index: usize, num_tabs: usize) -> Option<char> {
    if tab_index >= 8 {
        return (tab_index + 1 == num_tabs).then_some('9');
    }
    char::from_digit(tab_index as u32 + 1, 10)
}

/// Where a shortcut label is anchored on the strip.
enum Anchor {
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    Left(f32),
    Right(f32),
}

/// A dimmed shortcut label such as `⌘3` or `⌥⌘1`. Drawn as two runs: the
/// UI text layer picks one font per run from its first char, and the
/// terminal font may not carry ⌘ or ⌥ — the digit stays in the title's
/// font.
/// Returns the label's left edge.
fn draw_shortcut(
    sugarloaf: &mut Sugarloaf,
    anchor: Anchor,
    symbols: &str,
    digit: char,
    color: [f32; 4],
    bold: bool,
) -> f32 {
    let opts = DrawOpts {
        font_size: TITLE_FONT_SIZE,
        color: color_u8([color[0], color[1], color[2], color[3] * FLAT_HINT_ALPHA]),
        bold,
        ..DrawOpts::default()
    };
    let mut buf = [0u8; 4];
    let digit = digit.encode_utf8(&mut buf);
    let ui = sugarloaf.text_mut();
    let symbols_width = ui.measure(symbols, &opts);
    let x = match anchor {
        Anchor::Left(left) => left,
        Anchor::Right(right) => right - symbols_width - ui.measure(digit, &opts),
    };
    let y = (ISLAND_HEIGHT / 2.0) - (TITLE_FONT_SIZE / 2.);
    ui.draw(x, y, symbols, &opts);
    ui.draw(x + symbols_width, y, digit, &opts);
    x
}

fn draw_new_tab_button(sugarloaf: &mut Sugarloaf, cx: f32, color: [f32; 4]) {
    let cy = ISLAND_HEIGHT / 2.0;
    let r = NEW_TAB_GLYPH_HALF;
    sugarloaf.line(cx - r, cy, cx + r, cy, CLOSE_STROKE_WIDTH, 0.0, color, 2);
    sugarloaf.line(cx, cy - r, cx, cy + r, CLOSE_STROKE_WIDTH, 0.0, color, 2);
}

pub struct Island {
    pub hide_if_single: bool,
    /// Cap on tab width in logical px (`navigation.max-tab-width`).
    pub max_tab_width: f32,
    /// `navigation.tab-style`.
    pub tab_style: TabStyle,
    /// This window's number, shown as `⌥⌘N` by flat tabs (`SelectWindow`).
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    pub window_number: Option<usize>,
    pub inactive_text_color: [f32; 4],
    pub active_text_color: [f32; 4],
    /// Current progress bar state
    progress_state: Option<ProgressState>,
    /// Current progress value (0-100)
    progress_value: Option<u8>,
    /// When the *current* state began. Reset only when transitioning into a
    /// new state, so the indeterminate animation phase is not yanked back to
    /// zero by repeated identical OSC 9;4 reports (issue #1509).
    progress_started_at: Option<Instant>,
    /// Last time we saw an OSC 9;4 report — bumped on every report, used by
    /// the stale-bar dismissal timer. Decoupled from `progress_started_at`
    /// for the same reason.
    progress_last_seen: Option<Instant>,
    /// Progress bar color
    pub progress_bar_color: [f32; 4],
    /// Progress bar error color
    pub progress_bar_error_color: [f32; 4],
    /// Which tab has the color picker open (None = closed)
    color_picker_tab: Option<usize>,
    /// Current rename input text while picker is open
    rename_input: String,
    /// What the rename input opened with. An unedited field is not a
    /// rename: committing it would pin the live title as a custom one.
    rename_original: String,
    /// Caret blink timer
    rename_caret_time: Instant,
    /// The whole rename input is selected (a double-click on the tab opened
    /// it): typing replaces it, Backspace clears it, ←/→ drop the selection.
    rename_selected: bool,
    /// In-progress tab drag (reorder by dragging)
    drag: Option<TabDrag>,
    /// Per-tab x-offset springs: displaced tabs sliding into their slot
    /// and the released tab settling after a drag. Keyed by tab index.
    slide_springs: FxHashMap<usize, Spring>,
    /// Per-tab width-offset springs: tabs growing or shrinking into
    /// their slot after another tab opened or closed. Keyed by tab index.
    resize_springs: FxHashMap<usize, Spring>,
    /// Closed tabs still collapsing.
    closing_tabs: Vec<ClosingTab>,
    /// Every tab's span as drawn last frame.
    tab_frames: Vec<TabFrame>,
    /// Timestamp of the last spring advance, for per-frame dt.
    last_anim_frame: Instant,
    /// Cursor is over the close button — draws the hover backdrop.
    /// Updated on every cursor move by `Screen`.
    close_hover: bool,
    /// Tab under the cursor; flat tabs show their close button only
    /// while hovered.
    hover_tab: Option<usize>,
    /// A flat tab drew an indeterminate progress line last frame, so the
    /// sweep needs frames (`needs_redraw`).
    tab_progress_animating: bool,
    /// Clock for the indeterminate sweep.
    progress_epoch: Instant,
}

impl Island {
    pub fn new(
        inactive_text_color: [f32; 4],
        active_text_color: [f32; 4],
        hide_if_single: bool,
        max_tab_width: f32,
        tab_style: TabStyle,
    ) -> Self {
        Self {
            hide_if_single,
            max_tab_width,
            tab_style,
            window_number: None,
            inactive_text_color,
            active_text_color,
            progress_state: None,
            progress_value: None,
            progress_started_at: None,
            progress_last_seen: None,
            // Default progress bar color (blue-ish)
            progress_bar_color: [0.3, 0.6, 1.0, 1.0],
            // Default error color (red-ish)
            progress_bar_error_color: [1.0, 0.3, 0.3, 1.0],
            color_picker_tab: None,
            rename_input: String::new(),
            rename_original: String::new(),
            rename_caret_time: Instant::now(),
            rename_selected: false,
            drag: None,
            slide_springs: FxHashMap::default(),
            resize_springs: FxHashMap::default(),
            closing_tabs: Vec::new(),
            tab_frames: Vec::new(),
            last_anim_frame: Instant::now(),
            close_hover: false,
            hover_tab: None,
            tab_progress_animating: false,
            progress_epoch: Instant::now(),
        }
    }

    /// Set whether the cursor hovers the active island's close button.
    /// Returns true when the state changed (the caller redraws).
    /// The strip layout `render` draws with; click handling must agree.
    #[inline]
    pub fn layout(
        &self,
        window_width: f32,
        scale_factor: f32,
        num_tabs: usize,
    ) -> TabStripLayout {
        tab_strip_layout(
            window_width,
            scale_factor,
            num_tabs,
            self.max_tab_width,
            self.tab_style == TabStyle::Flat,
        )
    }

    /// Set the hovered tab and whether the cursor is on its close
    /// button. Returns whether anything changed.
    pub fn set_hover(&mut self, tab: Option<usize>, close: bool) -> bool {
        let changed = self.hover_tab != tab || self.close_hover != close;
        self.hover_tab = tab;
        self.close_hover = close;
        changed
    }

    pub fn update_colors(
        &mut self,
        inactive_text_color: [f32; 4],
        active_text_color: [f32; 4],
    ) {
        self.inactive_text_color = inactive_text_color;
        self.active_text_color = active_text_color;
    }

    /// Update the progress bar state from an OSC 9;4 report.
    ///
    /// `progress_last_seen` is bumped on every (non-Remove) report so the
    /// stale-bar dismissal timer keeps the bar alive while the TUI is
    /// actively reporting. `progress_started_at` is reset only when the
    /// state actually transitions, so a TUI sending the same `OSC 9;4;3`
    /// every 100 ms (issue #1509) doesn't yank the indeterminate animation
    /// phase back to zero on every report.
    pub fn set_progress_report(&mut self, report: ProgressReport) {
        match report.state {
            ProgressState::Remove => {
                self.progress_state = None;
                self.progress_value = None;
                self.progress_started_at = None;
                self.progress_last_seen = None;
            }
            new_state => {
                let now = Instant::now();
                self.progress_last_seen = Some(now);

                let transitioning = self.progress_state != Some(new_state);
                self.progress_state = Some(new_state);
                self.progress_value = report.progress;
                if transitioning {
                    self.progress_started_at = Some(now);
                }
            }
        }
    }

    /// Check if the island needs continuous rendering (for animations)
    pub fn needs_redraw(&self) -> bool {
        // A held drag doesn't need continuous frames: the floating tab
        // only moves on CursorMoved (which requests its own redraws);
        // only the slide springs animate between input events.
        matches!(self.progress_state, Some(ProgressState::Indeterminate))
            || self.tab_progress_animating
            || !self.slide_springs.is_empty()
            || !self.resize_springs.is_empty()
            || !self.closing_tabs.is_empty()
    }

    /// Arm a tab drag at mouse press. The drag only `started`s once the
    /// pointer moves past `DRAG_THRESHOLD`.
    pub fn start_drag(&mut self, tab_index: usize, grab_offset: f32, x: f32) {
        self.drag = Some(TabDrag {
            tab_index,
            press_x: x,
            grab_offset,
            current_x: x,
            started: false,
        });
    }

    /// Feed a mouse move into the armed drag. Returns `true` once the
    /// drag is active (threshold exceeded).
    pub fn update_drag(&mut self, x: f32) -> bool {
        match self.drag.as_mut() {
            Some(drag) => {
                drag.current_x = x;
                if !drag.started && (x - drag.press_x).abs() > DRAG_THRESHOLD {
                    drag.started = true;
                }
                drag.started
            }
            None => false,
        }
    }

    /// Whether a drag is armed or active.
    pub fn is_dragging(&self) -> bool {
        self.drag.is_some()
    }

    /// Index of the dragged tab, if a drag is active.
    pub fn drag_index(&self) -> Option<usize> {
        self.drag
            .as_ref()
            .filter(|d| d.started)
            .map(|d| d.tab_index)
    }

    /// Left edge of the floating (dragged) tab, clamped to the tabs
    /// region (`left_margin..left_margin + tabs_width`) — the empty
    /// chrome beyond the last slot is not a valid drop area.
    fn drag_floating_left(&self, layout: &TabStripLayout) -> Option<f32> {
        let drag = self.drag.as_ref().filter(|d| d.started)?;
        let left = drag.current_x - drag.grab_offset;
        // `.max(0.0)` keeps the clamp range valid (min ≤ max) even if a
        // pathologically narrow window makes tabs_width < tab_width.
        let max_left =
            layout.left_margin + (layout.tabs_width - layout.tab_width).max(0.0);
        Some(left.clamp(layout.left_margin, max_left))
    }

    /// Center x of the floating tab — the reference point that decides
    /// which slot the drag targets.
    pub fn drag_center(&self, layout: &TabStripLayout) -> Option<f32> {
        self.drag_floating_left(layout)
            .map(|left| left + layout.tab_width / 2.0)
    }

    /// Finish a drag: seed a settle spring from the floating position
    /// into the slot so the tab slides into place.
    pub fn end_drag(&mut self, layout: &TabStripLayout) {
        if let (Some(floating_left), Some(drag)) = (
            self.drag_floating_left(layout),
            self.drag.as_ref().filter(|d| d.started),
        ) {
            let slot_x = layout.left_margin + drag.tab_index as f32 * layout.tab_width;
            let offset = floating_left - slot_x;
            if offset.abs() > 0.01 {
                let spring = self
                    .slide_springs
                    .entry(drag.tab_index)
                    .or_insert_with(Spring::new);
                spring.position = offset;
            }
        }
        self.drag = None;
    }

    /// Drop an armed/active drag without any settle animation.
    pub fn cancel_drag(&mut self) {
        self.drag = None;
    }

    /// New index of tab `i` after the tab at `from` rotated to `to`.
    fn remap_index(i: usize, from: usize, to: usize) -> usize {
        if i == from {
            to
        } else if from < to && i > from && i <= to {
            i - 1
        } else if to < from && i >= to && i < from {
            i + 1
        } else {
            i
        }
    }

    /// Re-key all per-tab-index state after the tab at `from` moved to
    /// `to` (rotate semantics, matching
    /// `ContextManager::move_current_tab_to`), then seed slide springs
    /// on the displaced tabs so they animate into their new slot.
    pub fn remap_tab_move(&mut self, from: usize, to: usize, tab_width: f32) {
        if from == to {
            return;
        }

        self.slide_springs = self
            .slide_springs
            .drain()
            .map(|(i, v)| (Self::remap_index(i, from, to), v))
            .collect();
        self.resize_springs = self
            .resize_springs
            .drain()
            .map(|(i, v)| (Self::remap_index(i, from, to), v))
            .collect();
        if let Some(picker) = self.color_picker_tab {
            self.color_picker_tab = Some(Self::remap_index(picker, from, to));
        }
        if let Some(ref mut drag) = self.drag {
            drag.tab_index = Self::remap_index(drag.tab_index, from, to);
        }

        // Displaced tabs shifted one slot away from `from` toward `to`'s
        // side; seed (or accumulate into) a spring so each one starts at
        // its old x and slides to the new slot. The moved tab itself ends
        // at `to`, which both ranges exclude — while dragging it floats,
        // and on a keyboard move it jumps (no old position to animate
        // from that wouldn't fight the selection change).
        let (range, delta) = if from < to {
            // Tabs at from+1..=to moved left by one: now at from..to.
            (from..to, tab_width)
        } else {
            // Tabs at to..from moved right by one: now at to+1..=from.
            (to + 1..from + 1, -tab_width)
        };
        for i in range {
            let spring = self.slide_springs.entry(i).or_insert_with(Spring::new);
            spring.position += delta;
        }
    }

    /// Re-key per-tab state after tabs `a` and `b` swapped places —
    /// `ContextManager::move_current_to_prev/next` semantics, which swap
    /// (including the wrap-around end-to-end case) instead of rotating.
    /// Adjacent swaps get slide springs; wrap-around jumps don't (a
    /// full-bar slide reads as glitch, not motion).
    pub fn remap_tab_swap(&mut self, a: usize, b: usize, tab_width: f32) {
        if a == b {
            return;
        }

        let swap_key = |i: usize| {
            if i == a {
                b
            } else if i == b {
                a
            } else {
                i
            }
        };
        self.slide_springs = self
            .slide_springs
            .drain()
            .map(|(i, v)| (swap_key(i), v))
            .collect();
        self.resize_springs = self
            .resize_springs
            .drain()
            .map(|(i, v)| (swap_key(i), v))
            .collect();
        if let Some(picker) = self.color_picker_tab {
            self.color_picker_tab = Some(swap_key(picker));
        }

        if a.abs_diff(b) == 1 {
            let delta = (b as f32 - a as f32) * tab_width;
            let spring = self.slide_springs.entry(a).or_insert_with(Spring::new);
            spring.position += delta;
            let spring = self.slide_springs.entry(b).or_insert_with(Spring::new);
            spring.position -= delta;
        }
    }

    /// Drawn left edge and width of tab `index`: its slot plus any
    /// slide and resize offsets.
    fn tab_span(&self, layout: &TabStripLayout, index: usize) -> (f32, f32) {
        let left = layout.left_margin
            + index as f32 * layout.tab_width
            + self.slide_springs.get(&index).map_or(0.0, |s| s.position);
        let width = layout.tab_width
            + self.resize_springs.get(&index).map_or(0.0, |s| s.position);
        (left, width.max(0.0))
    }

    /// Drawn left edge and width of a closing tab.
    fn closing_span(
        &self,
        tab: &ClosingTab,
        ids: &[usize],
        layout: &TabStripLayout,
    ) -> Option<(f32, f32)> {
        let width = tab.width.position.max(0.0);
        let index = ids.iter().position(|&id| id == tab.glue.id())?;
        let (left, glued_width) = self.tab_span(layout, index);
        Some(match tab.glue {
            Glue::Before(_) => (left - width, width),
            Glue::After(_) => (left + glued_width, width),
        })
    }

    fn reset_tab_animations(&mut self) {
        self.slide_springs.clear();
        self.resize_springs.clear();
        self.closing_tabs.clear();
    }

    /// Animate from last frame's tabs to `ids` when tabs opened or
    /// closed: an opened tab grows out of its left neighbor's right
    /// edge, a closed one collapses in place, and the rest slide and
    /// resize into their new slots. Reorders keep the same ids and
    /// animate through `remap_tab_move`/`remap_tab_swap` instead.
    fn sync_tabs(&mut self, ids: &[usize], layout: &TabStripLayout) {
        let unchanged = self.tab_frames.len() == ids.len()
            && self.tab_frames.iter().all(|f| ids.contains(&f.id));
        if self.tab_frames.is_empty() || unchanged || ids.len() < 2 {
            return;
        }

        let frames = std::mem::take(&mut self.tab_frames);
        let slide = std::mem::take(&mut self.slide_springs);
        let resize = std::mem::take(&mut self.resize_springs);
        let velocity = |springs: &FxHashMap<usize, Spring>, index: Option<usize>| {
            index
                .and_then(|i| springs.get(&i))
                .map_or(0.0, |s| s.velocity)
        };

        // Each tab starts from its old span; an opened one from a zero
        // width span at the edge where the previous tab started.
        let mut edge = layout.left_margin;
        for (index, &id) in ids.iter().enumerate() {
            let old = frames.iter().position(|f| f.id == id);
            let (left, width) =
                old.map_or((edge, 0.0), |i| (frames[i].left, frames[i].width));
            edge = left + width;

            let slot = layout.left_margin + index as f32 * layout.tab_width;
            let offset = left - slot;
            if offset.abs() > 0.01 {
                self.slide_springs.insert(
                    index,
                    Spring {
                        position: offset,
                        velocity: velocity(&slide, old),
                    },
                );
            }
            let offset = width - layout.tab_width;
            if offset.abs() > 0.01 {
                self.resize_springs.insert(
                    index,
                    Spring {
                        position: offset,
                        velocity: velocity(&resize, old),
                    },
                );
            }
        }

        for (old, frame) in frames.iter().enumerate() {
            if ids.contains(&frame.id) {
                continue;
            }
            let glue = frames[old + 1..]
                .iter()
                .find(|f| ids.contains(&f.id))
                .map(|f| Glue::Before(f.id))
                .or_else(|| {
                    frames[..old]
                        .iter()
                        .rev()
                        .find(|f| ids.contains(&f.id))
                        .map(|f| Glue::After(f.id))
                });
            let Some(glue) = glue else {
                continue;
            };
            let mut width = Spring {
                position: frame.width,
                velocity: velocity(&resize, Some(old)),
            };
            // Closing tabs sharing a spot collapse as one: those glued
            // to this tab, or to the same edge as it.
            self.closing_tabs.retain(|tab| {
                let merge = tab.glue.id() == frame.id || tab.glue == glue;
                if merge {
                    width.position += tab.width.position;
                    width.velocity += tab.width.velocity;
                }
                !merge
            });
            self.closing_tabs.push(ClosingTab {
                glue,
                width,
                custom_color: frame.custom_color,
            });
        }
        self.closing_tabs.retain(|tab| ids.contains(&tab.glue.id()));
    }

    /// Check if the progress bar should be auto-dismissed due to timeout.
    /// Uses `progress_last_seen` (heartbeat), not `progress_started_at`, so
    /// a long-running TUI that keeps reporting stays visible.
    fn check_progress_timeout(&mut self) {
        if let Some(last_seen) = self.progress_last_seen {
            if last_seen.elapsed().as_secs() >= PROGRESS_BAR_TIMEOUT_SECS {
                self.progress_state = None;
                self.progress_value = None;
                self.progress_started_at = None;
                self.progress_last_seen = None;
            }
        }
    }

    /// Render the progress bar below the tab strip, or at the top when hidden.
    fn render_progress_bar(
        &mut self,
        sugarloaf: &mut Sugarloaf,
        window_width: f32,
        scale_factor: f32,
        y_position: f32,
    ) {
        // Check for timeout first
        self.check_progress_timeout();

        let state = match self.progress_state {
            Some(s) => s,
            None => return, // No progress bar to render
        };

        let width = window_width / scale_factor;

        // Flat tabs: the iTerm2-style line, across the window.
        if self.tab_style == TabStyle::Flat {
            let seconds = self
                .progress_started_at
                .map_or(0.0, |t| t.elapsed().as_secs_f32());
            let report = ProgressReport {
                state,
                progress: self.progress_value,
            };
            draw_flat_progress(sugarloaf, report, 0.0, width, y_position, seconds);
            return;
        }

        // Determine color based on state
        let color = match state {
            ProgressState::Error => self.progress_bar_error_color,
            _ => self.progress_bar_color,
        };

        match state {
            ProgressState::Remove => {
                // Should not reach here, but just in case
            }
            ProgressState::Set | ProgressState::Error | ProgressState::Pause => {
                // Render progress bar with specific percentage
                let progress = self.progress_value.unwrap_or(0) as f32 / 100.0;
                let bar_width = width * progress;

                if bar_width > 0.0 {
                    sugarloaf.rect(
                        None,
                        0.0,
                        y_position,
                        bar_width,
                        PROGRESS_BAR_HEIGHT,
                        color,
                        0.0, // Same depth as other rects
                        0,
                    );
                }
            }
            ProgressState::Indeterminate => {
                // For indeterminate, show a pulsing/moving indicator.
                // Phase is anchored to `progress_started_at` (set only on
                // state transition) — using `progress_last_seen` here would
                // freeze the bar at position 0 for any TUI that heartbeats
                // its OSC 9;4;3 faster than `cycle_ms`. (Issue #1509.)
                let elapsed = self
                    .progress_started_at
                    .map(|t| t.elapsed().as_millis() as f32)
                    .unwrap_or(0.0);

                // Move the bar from left to right over 2 seconds, then repeat
                let cycle_ms = 2000.0;
                let position = (elapsed % cycle_ms) / cycle_ms;
                let bar_fraction = 0.2; // 20% of width
                let bar_width = width * bar_fraction;
                let x_pos = position * (width - bar_width);

                sugarloaf.rect(
                    None,
                    x_pos,
                    y_position,
                    bar_width,
                    PROGRESS_BAR_HEIGHT,
                    color,
                    0.0,
                    0,
                );
            }
        }
    }

    /// Get the height of the island
    #[inline]
    pub fn height(&self) -> f32 {
        ISLAND_HEIGHT
    }

    /// Render tabs using equal-width layout
    #[inline]
    pub fn render(
        &mut self,
        sugarloaf: &mut Sugarloaf,
        dimensions: (f32, f32, f32),
        context_manager: &ContextManager<EventProxy>,
        bg_color: [f32; 4],
    ) {
        let (window_width, _window_height, scale_factor) = dimensions;
        let num_tabs = context_manager.len();
        let current_tab_index = context_manager.current_index();

        // iTerm2-style `⌥⌘N` window label right of the traffic lights,
        // kept while the tabs themselves are hidden.
        #[cfg(target_os = "macos")]
        if self.tab_style == TabStyle::Flat {
            if let Some(digit) = self
                .window_number
                .filter(|n| (1..=9).contains(n))
                .and_then(|n| char::from_digit(n as u32, 10))
            {
                draw_shortcut(
                    sugarloaf,
                    Anchor::Left(ISLAND_MARGIN_LEFT_MACOS + FLAT_WINDOW_LABEL_GAP),
                    "⌥⌘",
                    digit,
                    self.inactive_text_color,
                    true,
                );
            }
        }

        // Immediate-mode: no cached ids to hide. If we early-return
        // without drawing, the tabs just don't appear this frame.
        if self.hide_if_single && num_tabs == 1 {
            // No tab strip — drop any leftover drag/slide state so
            // `needs_redraw` doesn't keep frames alive for invisible
            // tabs.
            self.drag = None;
            self.reset_tab_animations();
            self.tab_frames.clear();
            self.render_progress_bar(sugarloaf, window_width, scale_factor, 0.0);
            return;
        }

        // A lone tab draws as a centred title with no island, and cannot be
        // reordered. A drag can only start with two or more tabs, but one can
        // outlive the second tab (its shell exits mid-drag), and that would
        // float an island where the title belongs.
        if num_tabs == 1 {
            self.drag = None;
            self.reset_tab_animations();
        }

        // A reorder that didn't come from this drag (tab closed via
        // shell exit, keyboard move) breaks the drag.tab_index ==
        // current_index invariant — drop the drag instead of floating
        // a phantom tab over the wrong slot.
        if self
            .drag
            .as_ref()
            .is_some_and(|d| d.tab_index != current_tab_index)
        {
            self.drag = None;
        }

        // Advance the slide and resize springs (reorder, open and close
        // animations) by this frame's dt; settled springs drop out.
        let now = Instant::now();
        let dt = now
            .duration_since(self.last_anim_frame)
            .as_secs_f32()
            .min(DRAG_MAX_DT);
        self.last_anim_frame = now;
        self.slide_springs
            .retain(|_, s| s.update(dt, DRAG_ANIMATION_LENGTH));
        self.resize_springs
            .retain(|_, s| s.update(dt, DRAG_ANIMATION_LENGTH));
        self.closing_tabs
            .retain_mut(|tab| tab.width.update(dt, DRAG_ANIMATION_LENGTH));

        let layout = self.layout(window_width, scale_factor, num_tabs);
        let tab_ids: Vec<usize> =
            (0..num_tabs).map(|i| context_manager.tab_id(i)).collect();
        self.sync_tabs(&tab_ids, &layout);
        let TabStripLayout {
            left_margin,
            tab_width,
            flat,
            ..
        } = layout;

        // Active drag: the dragged tab is skipped in the slot loop and
        // drawn floating (after the loop, on a higher layer) instead.
        let drag_index = self.drag_index();
        let floating_left = self.drag_floating_left(&layout);

        // Adaptive island fills, derived from the effective window bg
        // each frame so OSC 11 and theme changes stay coherent. The
        // strip itself keeps the plain window background — the islands
        // float directly on it, with no strip tint or border lines.
        let fills = island_fills(bg_color);

        // Flat style tints the strip instead: the traffic-light zone and
        // the `+` slot here, inactive tabs in the loop below.
        let flat_fills = flat_fills(bg_color);
        let title_padding = if flat {
            FLAT_TITLE_PADDING_X
        } else {
            TAB_PADDING_X
        };
        if flat {
            sugarloaf.rect(
                None,
                0.0,
                0.0,
                left_margin,
                ISLAND_HEIGHT,
                flat_fills.inactive,
                0.0,
                0,
            );
            if let Some(button_x) = layout.new_tab_button_x() {
                let strip_right = window_width / scale_factor;
                sugarloaf.rect(
                    None,
                    button_x,
                    0.0,
                    (strip_right - button_x).max(0.0),
                    ISLAND_HEIGHT,
                    flat_fills.inactive,
                    0.0,
                    0,
                );
                sugarloaf.line(
                    button_x,
                    0.0,
                    button_x,
                    ISLAND_HEIGHT,
                    FLAT_SEPARATOR_WIDTH,
                    0.0,
                    flat_fills.separator,
                    1,
                );
                draw_new_tab_button(
                    sugarloaf,
                    button_x + NEW_TAB_BUTTON_WIDTH / 2.0,
                    self.inactive_text_color,
                );
            }
        }

        let mut tab_progress_animating = false;

        // Render each tab
        for tab_index in 0..num_tabs {
            // The dragged tab floats — drawn after the loop instead.
            if Some(tab_index) == drag_index {
                continue;
            }

            let is_active = tab_index == current_tab_index;

            // Slot plus any offsets of a tab still animating into it.
            let (tab_x, tab_w) = self.tab_span(&layout, tab_index);

            // Get title for this tab, then truncate with a leading
            // ellipsis so overflowing titles can't bleed into the next
            // tab or past the left edge (issue #1508).
            let raw_title = self.get_title_for_tab(context_manager, tab_index);
            if raw_title.is_empty() {
                continue;
            }
            // A lone tab has nothing to be distinguished from, so it gets no
            // island at all: just its title, centred across the strip. That
            // leaves the width of the window to spend on the title, and no
            // fill to carry a custom colour, which moves to the text.
            let single = num_tabs == 1;

            // A flat tab's custom color as drawn: inactive tabs mute it
            // toward the strip. The result also picks the text color.
            let flat_custom_fill = if flat && !single {
                context_manager.custom_color(tab_index).map(|mut custom| {
                    if !is_active {
                        custom[3] *= INACTIVE_CUSTOM_MUTE;
                    }
                    custom
                })
            } else {
                None
            };

            let text_color = if single {
                match context_manager.custom_color(tab_index) {
                    Some(mut custom) => {
                        custom[3] = 1.0;
                        custom
                    }
                    None => self.active_text_color,
                }
            } else if let Some(fill) = flat_custom_fill {
                let mut base = if is_active {
                    bg_color
                } else {
                    flat_fills.inactive
                };
                base[3] = 1.0;
                contrast_text_color(over(base, fill))
            } else if is_active {
                self.active_text_color
            } else {
                self.inactive_text_color
            };
            let text_fade = if single {
                1.0
            } else {
                tab_text_fade(tab_w, tab_width)
            };
            let text_color = [
                text_color[0],
                text_color[1],
                text_color[2],
                text_color[3] * text_fade,
            ];

            let title_opts = DrawOpts {
                font_size: TITLE_FONT_SIZE,
                color: color_u8(text_color),
                ..DrawOpts::default()
            };

            // The bell mark is its own text run: the UI text layer resolves
            // a single font per draw from the run's first char, so gluing it
            // onto the title would shape the whole title in the emoji font.
            let bell = context_manager.bell(tab_index);
            let bell_width = if bell { BELL_DOT_SIZE + BELL_GAP } else { 0.0 };

            // Flat tabs show a pane's OSC 21337 status: a subtitle under
            // the title and a dot by the shortcut hint.
            let session_status = if flat && !single {
                context_manager.tab_session_status(tab_index).cloned()
            } else {
                None
            };
            let subtitle = session_status.as_ref().and_then(|s| s.status.clone());
            let dot_reserve = if session_status
                .as_ref()
                .is_some_and(|s| s.indicator.is_some())
            {
                FLAT_STATUS_DOT_RESERVE
            } else {
                0.0
            };

            let max_text_width = if single {
                single_title_budget(window_width, scale_factor, left_margin) - bell_width
            } else {
                tab_w - (title_padding + dot_reserve) * 2.0 - bell_width
            }
            .max(0.0);
            let title =
                fit_title_to_width(sugarloaf, &raw_title, max_text_width, Elide::Head);

            // UI text always paints in a final pass above every rect,
            // so the floating tab's opaque background can't occlude
            // titles passing underneath it — skip a title once the
            // floating tab intrudes past the slot's text padding (the
            // widest a centered title can reach).
            let hidden_by_drag = floating_left.is_some_and(|fl| {
                let overlap = (tab_x + tab_w).min(fl + tab_width) - tab_x.max(fl);
                overlap > TAB_PADDING_X
            });

            if !hidden_by_drag && text_fade > 0.0 {
                // Measure → centre → draw. Immediate mode, no cached
                // text_id bookkeeping. The bell mark and the title are
                // centred as one group.
                let text_width =
                    sugarloaf.text_mut().measure(&title, &title_opts) + bell_width;
                let text_x = if single {
                    single_title_x(window_width, scale_factor, text_width, left_margin)
                } else {
                    tab_x + (tab_w - text_width) / 2.0
                };
                // A subtitle lifts the title so the pair stays centred.
                let text_y = if subtitle.is_some() {
                    (ISLAND_HEIGHT - TITLE_FONT_SIZE - FLAT_SUBTITLE_FONT_SIZE) / 2.0
                        - 1.0
                } else {
                    (ISLAND_HEIGHT / 2.0) - (TITLE_FONT_SIZE / 2.)
                };
                if bell {
                    // Centered on the title's lowercase body, not the strip:
                    // the em box hangs from `text_y` with its optical middle
                    // about two thirds down, so a strip-centered dot rides
                    // visibly high next to lowercase titles.
                    let dot_y =
                        text_y + TITLE_FONT_SIZE * (2.0 / 3.0) - BELL_DOT_SIZE / 2.0;
                    sugarloaf.rounded_rect(
                        None,
                        text_x,
                        dot_y,
                        BELL_DOT_SIZE,
                        BELL_DOT_SIZE,
                        text_color,
                        0.0,
                        BELL_DOT_SIZE / 2.0,
                        BELL_DOT_ORDER,
                    );
                }
                sugarloaf.text_mut().draw(
                    text_x + bell_width,
                    text_y,
                    &title,
                    &title_opts,
                );

                if let Some(subtitle) = &subtitle {
                    let color = session_status
                        .as_ref()
                        .and_then(|s| s.status_color)
                        .map(rgb_color)
                        .map(|c| [c[0], c[1], c[2], c[3] * text_fade])
                        .unwrap_or([
                            text_color[0],
                            text_color[1],
                            text_color[2],
                            0.7 * text_fade,
                        ]);
                    let opts = DrawOpts {
                        font_size: FLAT_SUBTITLE_FONT_SIZE,
                        color: color_u8(color),
                        ..DrawOpts::default()
                    };
                    let subtitle = fit_title_to_width(
                        sugarloaf,
                        subtitle,
                        max_text_width,
                        Elide::Tail,
                    );
                    let ui = sugarloaf.text_mut();
                    let width = ui.measure(&subtitle, &opts);
                    ui.draw(
                        tab_x + (tab_w - width) / 2.0,
                        text_y + TITLE_FONT_SIZE + 2.0,
                        &subtitle,
                        &opts,
                    );
                }
            }

            // Nothing is drawn behind a lone title.
            if single {
                continue;
            }

            if flat {
                // The active tab keeps the terminal background. A custom
                // color goes over the slot, muted for inactive tabs like
                // the island style.
                if !is_active {
                    sugarloaf.rect(
                        None,
                        tab_x,
                        0.0,
                        tab_w,
                        ISLAND_HEIGHT,
                        flat_fills.inactive,
                        0.0,
                        0,
                    );
                }
                if let Some(fill) = flat_custom_fill {
                    sugarloaf.rect(None, tab_x, 0.0, tab_w, ISLAND_HEIGHT, fill, 0.0, 0);
                }
                if is_active {
                    sugarloaf.rect(
                        None,
                        tab_x,
                        ISLAND_HEIGHT - FLAT_ACTIVE_INDICATOR_HEIGHT,
                        tab_w,
                        FLAT_ACTIVE_INDICATOR_HEIGHT,
                        flat_fills.indicator,
                        0.0,
                        1,
                    );
                }
                // Separator between tabs; the `+` slot draws its own.
                if tab_index > 0 {
                    sugarloaf.line(
                        tab_x,
                        0.0,
                        tab_x,
                        ISLAND_HEIGHT,
                        FLAT_SEPARATOR_WIDTH,
                        0.0,
                        flat_fills.separator,
                        1,
                    );
                }
                if let Some(report) = context_manager.tab_progress(tab_index) {
                    tab_progress_animating |= draw_flat_progress(
                        sugarloaf,
                        report,
                        tab_x,
                        tab_w,
                        0.0,
                        self.progress_epoch.elapsed().as_secs_f32(),
                    );
                }
                let mut hint_left = tab_x + tab_w - FLAT_HINT_MARGIN_RIGHT;
                if cfg!(target_os = "macos") && !hidden_by_drag && text_fade > 0.0 {
                    if let Some(digit) = shortcut_digit(tab_index, num_tabs) {
                        hint_left = draw_shortcut(
                            sugarloaf,
                            Anchor::Right(hint_left),
                            "⌘",
                            digit,
                            text_color,
                            false,
                        ) - FLAT_STATUS_DOT_GAP;
                    }
                }
                if let Some(indicator) = session_status
                    .as_ref()
                    .and_then(|s| s.indicator)
                    .filter(|_| text_fade > 0.0)
                {
                    let color = rgb_color(indicator);
                    sugarloaf.rounded_rect(
                        None,
                        hint_left - FLAT_STATUS_DOT_SIZE,
                        (ISLAND_HEIGHT - FLAT_STATUS_DOT_SIZE) / 2.0,
                        FLAT_STATUS_DOT_SIZE,
                        FLAT_STATUS_DOT_SIZE,
                        [color[0], color[1], color[2], color[3] * text_fade],
                        0.0,
                        FLAT_STATUS_DOT_SIZE / 2.0,
                        1,
                    );
                }
                // Like iTerm2, the close button only shows on the hovered tab.
                if self.hover_tab == Some(tab_index) && !hidden_by_drag {
                    if let Some(cx) = close_button_center(tab_x, tab_w, true) {
                        draw_close_button_with_hover(
                            sugarloaf,
                            cx,
                            fills.close_hover,
                            text_color,
                            self.close_hover,
                        );
                    }
                }
                continue;
            }

            // Rounded island for this tab. A custom color (picker /
            // color-automation) becomes the island fill: the active
            // tab keeps it vivid while inactive siblings are muted
            // toward the strip — a white "active" overlay would
            // bleach custom colors to pastel on light themes, so the
            // hierarchy is carried by the mute instead.
            let (ix, iy, iw, ih, radius) = island_rect(tab_x, tab_w);
            let fill = match context_manager.custom_color(tab_index) {
                Some(mut custom) => {
                    if !is_active {
                        custom[3] *= INACTIVE_CUSTOM_MUTE;
                    }
                    custom
                }
                None => {
                    if is_active {
                        fills.active
                    } else {
                        fills.inactive
                    }
                }
            };
            draw_island(
                sugarloaf,
                ix,
                iy,
                iw,
                ih,
                radius,
                fill,
                fills.outline,
                Some(bg_color),
                0,
            );

            if is_active && num_tabs > 1 {
                if let Some(cx) = close_button_center(ix, iw, false) {
                    draw_close_button_with_hover(
                        sugarloaf,
                        cx,
                        fills.close_hover,
                        self.active_text_color,
                        self.close_hover,
                    );
                }
            }
        }

        // Closed tabs collapsing between their neighbors, drawn as an
        // inactive tab without its text.
        if num_tabs > 1 {
            for tab in &self.closing_tabs {
                let Some((left, width)) = self.closing_span(tab, &tab_ids, &layout)
                else {
                    continue;
                };
                let custom = tab.custom_color.map(|mut custom| {
                    custom[3] *= INACTIVE_CUSTOM_MUTE;
                    custom
                });
                if flat {
                    sugarloaf.rect(
                        None,
                        left,
                        0.0,
                        width,
                        ISLAND_HEIGHT,
                        flat_fills.inactive,
                        0.0,
                        0,
                    );
                    if let Some(fill) = custom {
                        sugarloaf.rect(
                            None,
                            left,
                            0.0,
                            width,
                            ISLAND_HEIGHT,
                            fill,
                            0.0,
                            0,
                        );
                    }
                    if left > left_margin {
                        sugarloaf.line(
                            left,
                            0.0,
                            left,
                            ISLAND_HEIGHT,
                            FLAT_SEPARATOR_WIDTH,
                            0.0,
                            flat_fills.separator,
                            1,
                        );
                    }
                } else {
                    let (ix, iy, iw, ih, radius) = island_rect(left, width);
                    if iw > 0.0 {
                        draw_island(
                            sugarloaf,
                            ix,
                            iy,
                            iw,
                            ih,
                            radius,
                            custom.unwrap_or(fills.inactive),
                            fills.outline,
                            Some(bg_color),
                            0,
                        );
                    }
                }
            }
        }

        // Draw the floating (dragged) tab above the slot tabs.
        if let (Some(drag_idx), Some(floating_x)) = (drag_index, floating_left) {
            let (ix, iy, iw, ih, radius) = tab_rect(flat, floating_x, tab_width);

            // Soft elevation: a slightly inflated dark halo behind the
            // lifted island so it reads as floating over the strip.
            sugarloaf.rounded_rect(
                None,
                ix - 2.0,
                iy - 1.0,
                iw + 4.0,
                ih + 3.0,
                [0.0, 0.0, 0.0, 0.18],
                0.05,
                radius + 2.0,
                11,
            );

            let fill = match context_manager.custom_color(drag_idx) {
                Some(mut custom) => {
                    custom[3] = 1.0;
                    custom
                }
                None => {
                    let mut base = bg_color;
                    base[3] = 1.0;
                    // A dragged flat tab is the active one: plain background.
                    if flat {
                        base
                    } else {
                        over(base, fills.active)
                    }
                }
            };
            draw_island(
                sugarloaf,
                ix,
                iy,
                iw,
                ih,
                radius,
                fill,
                if flat { None } else { fills.outline },
                None,
                11,
            );

            if let Some(cx) = close_button_center(ix, iw, flat) {
                draw_close_button(sugarloaf, cx, self.active_text_color, false, 12);
            }

            let raw_title = self.get_title_for_tab(context_manager, drag_idx);
            if !raw_title.is_empty() {
                let max_text_width = (tab_width - title_padding * 2.0).max(0.0);
                let title = fit_title_to_width(
                    sugarloaf,
                    &raw_title,
                    max_text_width,
                    Elide::Head,
                );
                let title_opts = DrawOpts {
                    font_size: TITLE_FONT_SIZE,
                    color: color_u8(self.active_text_color),
                    ..DrawOpts::default()
                };
                let ui = sugarloaf.text_mut();
                let text_width = ui.measure(&title, &title_opts);
                let text_x = floating_x + (tab_width - text_width) / 2.0;
                let text_y = (ISLAND_HEIGHT / 2.0) - (TITLE_FONT_SIZE / 2.);
                ui.draw(text_x, text_y, &title, &title_opts);
            }
        }

        let mut frames = std::mem::take(&mut self.tab_frames);
        frames.clear();
        frames.extend(tab_ids.iter().enumerate().map(|(index, &id)| {
            let (left, width) = match floating_left.filter(|_| drag_index == Some(index))
            {
                Some(left) => (left, tab_width),
                None => self.tab_span(&layout, index),
            };
            TabFrame {
                id,
                left,
                width,
                custom_color: context_manager.custom_color(index),
            }
        }));
        self.tab_frames = frames;

        // Render color picker if open
        if let Some(picker_tab) = self.color_picker_tab {
            if picker_tab < num_tabs {
                let picker_tab_x = left_margin + picker_tab as f32 * tab_width;
                let selected = context_manager.custom_color(picker_tab);
                self.render_color_picker(sugarloaf, picker_tab_x, tab_width, selected);
            }
        }

        self.tab_progress_animating = tab_progress_animating;

        // Render the progress bar below the island. Flat tabs draw
        // progress on the tab that reported it instead.
        if !(flat && num_tabs > 1) {
            self.render_progress_bar(
                sugarloaf,
                window_width,
                scale_factor,
                ISLAND_HEIGHT,
            );
        }
    }

    /// Toggle the color picker for a given tab index
    pub fn toggle_color_picker(
        &mut self,
        tab_index: usize,
        current_title: &str,
        context_manager: &mut ContextManager<EventProxy>,
    ) {
        if self.color_picker_tab == Some(tab_index) {
            self.apply_rename(context_manager);
            self.color_picker_tab = None;
        } else {
            self.color_picker_tab = Some(tab_index);
            // Initialize rename input with custom title or current displayed title
            self.rename_input = context_manager
                .custom_title(tab_index)
                .map(str::to_string)
                .unwrap_or_else(|| current_title.to_string());
            self.rename_original = self.rename_input.clone();
            self.rename_caret_time = Instant::now();
            self.rename_selected = false;
        }
    }

    /// Open the picker on `tab_index` to rename it, with the title selected
    /// so that typing replaces it (a double-click on the tab, as in Finder).
    /// A picker open on another tab is closed first, keeping its rename.
    pub fn open_rename(
        &mut self,
        tab_index: usize,
        current_title: &str,
        context_manager: &mut ContextManager<EventProxy>,
    ) {
        if self.color_picker_tab != Some(tab_index) {
            self.close_color_picker(context_manager);
            self.toggle_color_picker(tab_index, current_title, context_manager);
        }
        self.rename_selected = !self.rename_input.is_empty();
        self.rename_caret_time = Instant::now();
    }

    /// Close the color picker, applying any pending rename
    pub fn close_color_picker(
        &mut self,
        context_manager: &mut ContextManager<EventProxy>,
    ) {
        if self.color_picker_tab.is_some() {
            self.apply_rename(context_manager);
        }
        self.color_picker_tab = None;
    }

    /// Dismiss the picker WITHOUT committing a pending rename. Used when the
    /// tab set changes underneath it (e.g. a tab close), where the anchored
    /// index may no longer point at the same tab.
    pub fn dismiss_color_picker(&mut self) {
        self.color_picker_tab = None;
    }

    /// Apply the rename input as a custom title for the current picker tab
    fn apply_rename(&mut self, context_manager: &mut ContextManager<EventProxy>) {
        if let Some(tab) = self.color_picker_tab {
            // Opening the picker to pick a color must not freeze the title.
            if self.rename_input == self.rename_original {
                return;
            }
            let trimmed = self.rename_input.trim().to_string();
            let title = (!trimmed.is_empty()).then_some(trimmed);
            context_manager.set_custom_title(tab, title);
        }
    }

    /// Handle keyboard input while the color picker (with rename field) is open.
    /// Returns true if input was consumed.
    /// Handle one key event for the rename input. The caller
    /// (`has_key_wait`'s `Modal::IslandRename` arm) already verified
    /// the picker is open via `active_modal` and consumes the event
    /// unconditionally, so there is nothing to return.
    pub fn handle_rename_input(
        &mut self,
        key_event: &rio_window::event::KeyEvent,
        context_manager: &mut ContextManager<EventProxy>,
    ) {
        use rio_window::event::ElementState;
        use rio_window::keyboard::{Key, NamedKey};

        if key_event.state != ElementState::Pressed {
            return; // consume release events too
        }

        match &key_event.logical_key {
            Key::Named(NamedKey::Escape) => {
                // Cancel — discard input, close picker
                self.color_picker_tab = None;
            }
            Key::Named(NamedKey::Enter) => {
                // Confirm — apply rename and close
                self.apply_rename(context_manager);
                self.color_picker_tab = None;
            }
            Key::Named(NamedKey::Backspace) => {
                if self.rename_selected {
                    self.rename_input.clear();
                    self.rename_selected = false;
                } else {
                    self.rename_input.pop();
                }
                self.rename_caret_time = Instant::now();
            }
            Key::Named(
                NamedKey::ArrowLeft
                | NamedKey::ArrowRight
                | NamedKey::Home
                | NamedKey::End,
            ) => {
                // The caret only lives at the end: these just drop the
                // selection, to edit the title instead of replacing it.
                self.rename_selected = false;
                self.rename_caret_time = Instant::now();
            }
            _ => {
                if let Some(text) = key_event.text.as_ref() {
                    self.append_rename_text(text.as_str());
                }
            }
        }
    }

    /// Append committed or typed text to the rename input, applying
    /// the shared overlay input policy (`is_printable_text`) so the
    /// key path and the IME commit path can never drift. Returns
    /// whether text was actually appended (same contract as
    /// `CommandPalette::append_query`).
    pub fn append_rename_text(&mut self, text: &str) -> bool {
        if self.color_picker_tab.is_none() || !crate::renderer::is_printable_text(text) {
            return false;
        }
        if self.rename_selected {
            self.rename_input.clear();
            self.rename_selected = false;
        }
        self.rename_input.push_str(text);
        self.rename_caret_time = Instant::now();
        true
    }

    /// Check if a click hits a color swatch in the picker.
    /// Returns true if the click was consumed.
    pub fn handle_color_picker_click(
        &mut self,
        mouse_x: f32,
        mouse_y: f32,
        scale_factor: f32,
        window_width: f32,
        num_tabs: usize,
        context_manager: &mut ContextManager<EventProxy>,
    ) -> bool {
        let picker_tab = match self.color_picker_tab {
            Some(t) => t,
            None => return false,
        };

        let mouse_x_unscaled = mouse_x / scale_factor;
        let mouse_y_unscaled = mouse_y / scale_factor;

        // Compute the same tab layout as render()
        let TabStripLayout {
            left_margin,
            tab_width,
            ..
        } = self.layout(window_width, scale_factor, num_tabs);
        let tab_x = left_margin + picker_tab as f32 * tab_width;

        // Picker is rendered just below the island
        let picker_y = ISLAND_HEIGHT;

        // Check if click is within picker vertical range
        if mouse_y_unscaled < picker_y || mouse_y_unscaled > picker_y + PICKER_HEIGHT {
            // Click outside picker — apply rename and close
            self.apply_rename(context_manager);
            self.color_picker_tab = None;
            return false;
        }

        // Total picker width — N color swatches + 1 reset swatch
        let slot_count = PICKER_COLORS.len() + 1;
        let total_swatches_width = slot_count as f32 * PICKER_SWATCH_SIZE
            + (slot_count - 1) as f32 * PICKER_SWATCH_GAP;
        let picker_start_x = tab_x + (tab_width - total_swatches_width) / 2.0;

        // Check each swatch
        let swatch_y = picker_y + PICKER_PADDING + PICKER_TOP_PADDING;
        let swatch_y_end = swatch_y + PICKER_SWATCH_SIZE;
        for (i, color) in PICKER_COLORS.iter().enumerate() {
            let swatch_x =
                picker_start_x + i as f32 * (PICKER_SWATCH_SIZE + PICKER_SWATCH_GAP);
            if mouse_x_unscaled >= swatch_x
                && mouse_x_unscaled <= swatch_x + PICKER_SWATCH_SIZE
                && mouse_y_unscaled >= swatch_y
                && mouse_y_unscaled <= swatch_y_end
            {
                context_manager.set_custom_color(picker_tab, Some(*color));
                self.apply_rename(context_manager);
                self.color_picker_tab = None;
                return true;
            }
        }

        // Reset swatch — clears any custom color for this tab
        let reset_x = picker_start_x
            + PICKER_COLORS.len() as f32 * (PICKER_SWATCH_SIZE + PICKER_SWATCH_GAP);
        if mouse_x_unscaled >= reset_x
            && mouse_x_unscaled <= reset_x + PICKER_SWATCH_SIZE
            && mouse_y_unscaled >= swatch_y
            && mouse_y_unscaled <= swatch_y_end
        {
            context_manager.set_custom_color(picker_tab, None);
            self.apply_rename(context_manager);
            self.color_picker_tab = None;
            return true;
        }

        // Clicked in picker area but not on a swatch
        true
    }

    /// Render the color picker dropdown below a tab
    fn render_color_picker(
        &mut self,
        sugarloaf: &mut Sugarloaf,
        tab_x: f32,
        tab_width: f32,
        selected_color: Option<[f32; 4]>,
    ) {
        let padding = PICKER_PADDING;
        let bg_y = ISLAND_HEIGHT;

        // Compute total swatches width to derive the consistent inner content width
        // N color swatches + 1 reset swatch
        let slot_count = PICKER_COLORS.len() + 1;
        let total_swatches_width = slot_count as f32 * PICKER_SWATCH_SIZE
            + (slot_count - 1) as f32 * PICKER_SWATCH_GAP;
        let inner_width = total_swatches_width;
        let bg_width = inner_width + padding * 2.0;
        let bg_x = tab_x + (tab_width - bg_width) / 2.0;
        let content_x = bg_x + padding;

        // Background
        sugarloaf.rounded_rect(
            None,
            bg_x,
            bg_y,
            bg_width,
            PICKER_HEIGHT,
            [0.15, 0.15, 0.15, 1.0],
            0.0,
            4.0,
            10,
        );

        // Swatches — aligned to content_x
        let swatch_y = bg_y + padding + PICKER_TOP_PADDING;
        for (i, color) in PICKER_COLORS.iter().enumerate() {
            let sx = content_x + i as f32 * (PICKER_SWATCH_SIZE + PICKER_SWATCH_GAP);
            let is_selected = selected_color == Some(*color);

            // Draw white border behind selected swatch
            if is_selected {
                let border = 2.0;
                sugarloaf.rounded_rect(
                    None,
                    sx - border,
                    swatch_y - border,
                    PICKER_SWATCH_SIZE + border * 2.0,
                    PICKER_SWATCH_SIZE + border * 2.0,
                    [1.0, 1.0, 1.0, 1.0],
                    0.0,
                    4.0,
                    10,
                );
            }

            sugarloaf.rounded_rect(
                None,
                sx,
                swatch_y,
                PICKER_SWATCH_SIZE,
                PICKER_SWATCH_SIZE,
                *color,
                0.0,
                3.0,
                10,
            );
        }

        // Reset swatch — neutral box with a diagonal slash, selected when no color is set
        let reset_x = content_x
            + PICKER_COLORS.len() as f32 * (PICKER_SWATCH_SIZE + PICKER_SWATCH_GAP);
        let reset_selected = selected_color.is_none();
        if reset_selected {
            let border = 2.0;
            sugarloaf.rounded_rect(
                None,
                reset_x - border,
                swatch_y - border,
                PICKER_SWATCH_SIZE + border * 2.0,
                PICKER_SWATCH_SIZE + border * 2.0,
                [1.0, 1.0, 1.0, 1.0],
                0.0,
                4.0,
                10,
            );
        }
        sugarloaf.rounded_rect(
            None,
            reset_x,
            swatch_y,
            PICKER_SWATCH_SIZE,
            PICKER_SWATCH_SIZE,
            [0.22, 0.22, 0.22, 1.0],
            0.0,
            3.0,
            10,
        );
        let slash_inset = 3.0;
        sugarloaf.line(
            reset_x + slash_inset,
            swatch_y + PICKER_SWATCH_SIZE - slash_inset,
            reset_x + PICKER_SWATCH_SIZE - slash_inset,
            swatch_y + slash_inset,
            1.5,
            0.0,
            [0.86, 0.26, 0.27, 1.0],
            10,
        );

        // Rename text input — same left/right edge as swatches
        let input_y = swatch_y + PICKER_SWATCH_SIZE + PICKER_INPUT_MARGIN_TOP;
        let input_x = content_x;
        let input_width = inner_width;

        // Input background
        sugarloaf.rounded_rect(
            None,
            input_x,
            input_y,
            input_width,
            PICKER_INPUT_HEIGHT,
            [0.10, 0.10, 0.10, 1.0],
            0.0,
            3.0,
            10,
        );

        let text_inset = 6.0;
        let text_x = input_x + text_inset;
        let max_text_width = input_width - text_inset * 2.0;
        let text_y = input_y + (PICKER_INPUT_HEIGHT - PICKER_INPUT_FONT_SIZE) / 2.0;

        let text_color = if self.rename_input.is_empty() {
            [0.45, 0.45, 0.45, 1.0]
        } else {
            [0.93, 0.93, 0.93, 1.0]
        };
        let rename_opts = DrawOpts {
            font_size: PICKER_INPUT_FONT_SIZE,
            color: color_u8(text_color),
            ..DrawOpts::default()
        };

        // Determine visible text: trim from the front if it overflows.
        let display_text: String = if self.rename_input.is_empty() {
            "Tab title...".to_string()
        } else {
            let input = self.rename_input.as_str();
            let chars: Vec<char> = input.chars().collect();
            let ui = sugarloaf.text_mut();
            let mut start = 0;
            let full_width = ui.measure(input, &rename_opts);
            if full_width > max_text_width {
                let mut lo = 0;
                let mut hi = chars.len();
                while lo < hi {
                    let mid = (lo + hi) / 2;
                    let substr: String = chars[mid..].iter().collect();
                    let w = ui.measure(&substr, &rename_opts);
                    if w > max_text_width {
                        lo = mid + 1;
                    } else {
                        hi = mid;
                    }
                }
                start = lo;
            }
            chars[start..].iter().collect()
        };

        // Selected title (opened by a double-click): highlight behind the text.
        let selected = self.rename_selected && !self.rename_input.is_empty();
        if selected {
            let selection_width = sugarloaf
                .text_mut()
                .measure(&display_text, &rename_opts)
                .min(max_text_width);
            sugarloaf.rounded_rect(
                None,
                text_x - 1.0,
                input_y + 3.0,
                selection_width + 2.0,
                PICKER_INPUT_HEIGHT - 6.0,
                [0.20, 0.38, 0.68, 1.0],
                0.0,
                2.0,
                10,
            );
        }

        let rendered_width =
            sugarloaf
                .text_mut()
                .draw(text_x, text_y, &display_text, &rename_opts);
        let rendered_width = if self.rename_input.is_empty() {
            0.0
        } else {
            rendered_width
        };

        // Blinking caret, hidden while the title is selected (as in macOS fields).
        let elapsed = self.rename_caret_time.elapsed().as_millis();
        let show_caret = !selected && (elapsed / 500).is_multiple_of(2);
        if show_caret {
            let caret_x = text_x + rendered_width;
            if caret_x <= input_x + input_width {
                sugarloaf.rect(
                    None,
                    caret_x,
                    input_y + 4.0,
                    1.5,
                    PICKER_INPUT_HEIGHT - 8.0,
                    [0.93, 0.93, 0.93, 1.0],
                    0.0,
                    10,
                );
            }
        }
    }

    /// Whether the color picker is currently open
    pub fn is_color_picker_open(&self) -> bool {
        self.color_picker_tab.is_some()
    }

    /// Get the title text for a specific tab index: the one displayed
    /// chain, shared with the native titlebar.
    fn get_title_for_tab(
        &self,
        context_manager: &ContextManager<EventProxy>,
        tab_index: usize,
    ) -> String {
        context_manager.displayed_title_for_tab(tab_index)
    }
}

#[inline]
fn color_u8(c: [f32; 4]) -> [u8; 4] {
    [
        (c[0].clamp(0.0, 1.0) * 255.0) as u8,
        (c[1].clamp(0.0, 1.0) * 255.0) as u8,
        (c[2].clamp(0.0, 1.0) * 255.0) as u8,
        (c[3].clamp(0.0, 1.0) * 255.0) as u8,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn island_geometry_invariants() {
        const {
            assert!(TAB_INSET_Y * 2.0 < ISLAND_HEIGHT);
            assert!(CLOSE_MARGIN_RIGHT + CLOSE_HIT_HALF_WIDTH < CLOSE_MIN_ISLAND_WIDTH);
            assert!(CLOSE_HOVER_HALF * 2.0 <= ISLAND_HEIGHT - TAB_INSET_Y * 2.0);
        }
    }

    /// The regression that shipped: `window_width` is physical while draws
    /// are logical, so centring on it put the title off the right edge of a
    /// 2x display and nothing appeared at all.
    #[test]
    fn single_title_is_centred_in_logical_pixels() {
        // 1600 physical at 2x is an 800pt strip, so a 100pt title starts at
        // 350, not at 750 (which would be centred on the physical width and
        // sit past the right edge).
        let x = single_title_x(1600.0, 2.0, 100.0, 0.0);
        assert_eq!(x, 350.0);
        assert!(x + 100.0 <= 800.0, "title must stay on screen: {x}");

        // At 1x the two agree, which is why this only showed up on retina.
        assert_eq!(single_title_x(800.0, 1.0, 100.0, 0.0), 350.0);
    }

    #[test]
    fn single_title_never_reaches_under_the_traffic_lights() {
        let margin = 76.0;
        // A title wider than the strip would centre at a negative x.
        let x = single_title_x(1600.0, 2.0, 900.0, margin);
        assert_eq!(x, margin + TAB_PADDING_X);
    }

    #[test]
    fn single_title_budget_leaves_both_margins() {
        // 800pt strip, no left margin: full width less the right margin and
        // the padding on each side.
        assert_eq!(
            single_title_budget(1600.0, 2.0, 0.0),
            800.0 - ISLAND_MARGIN_RIGHT - TAB_PADDING_X * 2.0
        );
        // The macOS left margin comes off the top of that.
        assert_eq!(
            single_title_budget(1600.0, 2.0, 76.0),
            800.0 - 76.0 - ISLAND_MARGIN_RIGHT - TAB_PADDING_X * 2.0
        );
        // A window too narrow to hold any text yields no budget, not a
        // negative one that would underflow the truncation.
        assert_eq!(single_title_budget(100.0, 2.0, 76.0), 0.0);
    }

    /// A lone title gets far more room than a tab slot would give it, which
    /// is the point of dropping the island.
    #[test]
    fn single_title_budget_beats_a_tab_slot() {
        let slot = tab_strip_layout(1600.0, 2.0, 1, 240.0, false).tab_width;
        let slot_budget = (slot - TAB_PADDING_X * 2.0).max(0.0);
        assert!(
            single_title_budget(1600.0, 2.0, 0.0) > slot_budget,
            "expected more than a slot's {slot_budget}"
        );
    }

    #[test]
    fn island_rect_insets_slot_and_clamps_radius() {
        // Slot at x=100, width 180 → island inset by half the gap on
        // each side and TAB_INSET_Y vertically.
        let (x, y, w, h, radius) = island_rect(100.0, 180.0);
        assert_eq!(x, 100.0 + TAB_GAP / 2.0);
        assert_eq!(y, TAB_INSET_Y);
        assert_eq!(w, 180.0 - TAB_GAP);
        assert_eq!(h, ISLAND_HEIGHT - TAB_INSET_Y * 2.0);
        assert_eq!(radius, TAB_RADIUS);

        let (_, _, w, h, radius) = island_rect(0.0, 4.0);
        assert_eq!(w, 0.0);
        assert_eq!(radius, 0.0);
        assert!(radius <= h / 2.0);
    }

    #[test]
    fn island_fills_adapt_to_background_luminance() {
        let dark = island_fills([0.06, 0.05, 0.06, 1.0]);
        let light = island_fills([0.98, 0.98, 0.97, 1.0]);
        // Dark themes lighten the islands (white overlays); light
        // themes recess inactive cards (black overlay) and elevate the
        // active one (near-opaque white).
        assert_eq!(dark.inactive[0], 1.0);
        assert_eq!(light.inactive[0], 0.0);
        // The active step must stay well above the inactive step —
        // sub-10% deltas disappear on laptop panels.
        assert!(dark.active[3] >= dark.inactive[3] + 0.1);
        // On light themes the active island must read as the brighter,
        // elevated card: a strong white overlay against the recessed
        // black-tinted inactive fill.
        assert_eq!(light.active[0], 1.0);
        assert!(light.active[3] >= 0.8);
        // White overlays can't brighten a near-white bg, so light
        // themes must carry the card silhouette with an outline ring;
        // dark themes get by on shade steps alone.
        assert!(light.outline.is_some());
        assert!(dark.outline.is_none());
    }

    #[test]
    fn over_composites_source_over_destination() {
        let dst = [0.2, 0.4, 0.6, 1.0];
        let out = over(dst, [1.0, 1.0, 1.0, 0.25]);
        assert!((out[0] - 0.4).abs() < 1e-6);
        assert!((out[1] - 0.55).abs() < 1e-6);
        assert!((out[2] - 0.7).abs() < 1e-6);
        assert_eq!(out[3], 1.0);
        // Zero-alpha source is a no-op; full-alpha replaces.
        assert_eq!(over(dst, [0.9, 0.1, 0.3, 0.0]), dst);
        assert_eq!(over(dst, [0.9, 0.1, 0.3, 1.0]), [0.9, 0.1, 0.3, 1.0]);
    }

    #[test]
    fn test_island_initialization() {
        let inactive_color = [0.5, 0.5, 0.5, 1.0];
        let active_color = [0.9, 0.9, 0.9, 1.0];

        let island =
            Island::new(inactive_color, active_color, true, 240.0, TabStyle::Island);

        assert_eq!(island.inactive_text_color, inactive_color);
        assert_eq!(island.active_text_color, active_color);
        assert!(island.hide_if_single);
    }

    #[test]
    fn test_island_height() {
        let island = Island::new(
            [0.8, 0.8, 0.8, 1.0],
            [1.0, 1.0, 1.0, 1.0],
            false,
            240.0,
            TabStyle::Island,
        );
        assert_eq!(island.height(), ISLAND_HEIGHT);
    }

    fn test_island() -> Island {
        Island::new(
            [0.5, 0.5, 0.5, 1.0],
            [0.9, 0.9, 0.9, 1.0],
            false,
            240.0,
            TabStyle::Island,
        )
    }

    #[test]
    fn progress_first_report_seeds_started_and_seen() {
        let mut island = test_island();
        island.set_progress_report(ProgressReport {
            state: ProgressState::Indeterminate,
            progress: None,
        });
        assert!(island.progress_started_at.is_some());
        assert!(island.progress_last_seen.is_some());
        assert_eq!(island.progress_state, Some(ProgressState::Indeterminate));
    }

    #[test]
    fn progress_repeated_same_state_keeps_started_at_stable() {
        // Issue #1509: a TUI that heartbeats `OSC 9;4;3` (or any same-state
        // report) must NOT restart the indeterminate animation phase, or the
        // pulsing block snaps back to the left edge on every report.
        let mut island = test_island();
        island.set_progress_report(ProgressReport {
            state: ProgressState::Indeterminate,
            progress: None,
        });
        let first_started = island.progress_started_at.unwrap();
        let first_seen = island.progress_last_seen.unwrap();

        // Sleep so a subsequent Instant::now() is observably later — the
        // started_at field must stay equal while last_seen advances.
        std::thread::sleep(std::time::Duration::from_millis(15));
        island.set_progress_report(ProgressReport {
            state: ProgressState::Indeterminate,
            progress: None,
        });

        assert_eq!(
            island.progress_started_at,
            Some(first_started),
            "started_at must not move on a same-state heartbeat"
        );
        assert!(
            island.progress_last_seen.unwrap() > first_seen,
            "last_seen must advance on every report"
        );
    }

    #[test]
    fn progress_state_transition_resets_started_at() {
        // Set → Indeterminate is a real state change, so the animation
        // anchor should be reseated. (Set has no animation, but the
        // started_at field still becomes meaningful as soon as we hit
        // Indeterminate.)
        let mut island = test_island();
        island.set_progress_report(ProgressReport {
            state: ProgressState::Set,
            progress: Some(50),
        });
        let first = island.progress_started_at.unwrap();

        std::thread::sleep(std::time::Duration::from_millis(15));
        island.set_progress_report(ProgressReport {
            state: ProgressState::Indeterminate,
            progress: None,
        });

        assert!(
            island.progress_started_at.unwrap() > first,
            "transitioning into a new state must move started_at forward"
        );
        assert_eq!(island.progress_state, Some(ProgressState::Indeterminate));
    }

    #[test]
    fn progress_set_value_change_does_not_reseat_started_at() {
        // Same `Set` state with a different percentage is still the same
        // state — only the value updates. started_at stays put; the bar
        // just redraws at the new fraction.
        let mut island = test_island();
        island.set_progress_report(ProgressReport {
            state: ProgressState::Set,
            progress: Some(20),
        });
        let first = island.progress_started_at.unwrap();

        std::thread::sleep(std::time::Duration::from_millis(15));
        island.set_progress_report(ProgressReport {
            state: ProgressState::Set,
            progress: Some(60),
        });

        assert_eq!(island.progress_started_at, Some(first));
        assert_eq!(island.progress_value, Some(60));
    }

    /// Each char = 1.0 wide, including the ellipsis. Easy arithmetic.
    fn fixed_unit_width(_c: char) -> f32 {
        1.0
    }

    fn rendered_width(s: &str, char_width: impl FnMut(char) -> f32) -> f32 {
        s.chars().map(char_width).sum()
    }

    #[test]
    fn title_fits_is_returned_unchanged() {
        assert_eq!(
            fit_title_with_widths("hello", 10.0, fixed_unit_width),
            "hello"
        );
        assert_eq!(fit_title_with_widths("hi", 2.0, fixed_unit_width), "hi");
    }

    #[test]
    fn title_that_fits_borrows_without_allocating() {
        // Confirms the zero-allocation "no truncation" hot path: when the
        // full title fits, the returned Cow must stay Borrowed so the
        // render loop doesn't allocate a new String every frame.
        let out = fit_title_with_widths("ok", 10.0, fixed_unit_width);
        assert!(
            matches!(out, Cow::Borrowed(_)),
            "expected borrowed, got {out:?}"
        );
    }

    #[test]
    fn title_zero_budget_returns_ellipsis() {
        // Historically this was short-circuited to return the full title;
        // now it falls through the loop and returns "…" consistently with
        // tiny-but-positive budgets.
        assert_eq!(fit_title_with_widths("abc", 0.0, fixed_unit_width), "…");
    }

    #[test]
    fn title_overflow_gets_ellipsized_and_fits_budget() {
        // "hello world" budgeted at 5 → best we can do without exceeding
        // is "hell" (4) + "…" (1) = 5. Anything more overflows.
        let out = fit_title_with_widths("hello world", 5.0, fixed_unit_width);
        assert_eq!(out, "hell…");
        assert!(
            rendered_width(&out, fixed_unit_width) <= 5.0,
            "truncated width {} must be ≤ budget 5",
            rendered_width(&out, fixed_unit_width)
        );
    }

    #[test]
    fn title_respects_budget_with_wide_chars() {
        // Mixed widths: 'W' = 2.0, others (including ellipsis) = 1.0.
        // Title "WxWxW", budget 4.0. Walk:
        // ix=0 W: before add, 0+1(suffix) ≤ 4 → truncate_ix=0; accum→2
        // ix=1 x: 2+1 ≤ 4 → truncate_ix=1; accum→3
        // ix=2 W: 3+1 ≤ 4 → truncate_ix=2; accum→5; 5>4 → cut.
        // Output: title[..2] + "…" = "Wx…", width 2+1+1 = 4 ≤ 4 ✓
        let widths = |c: char| if c == 'W' { 2.0 } else { 1.0 };
        let out = fit_title_with_widths("WxWxW", 4.0, widths);
        assert_eq!(out, "Wx…");
        assert!(rendered_width(&out, widths) <= 4.0);
    }

    #[test]
    fn title_truncation_preserves_utf8_boundaries() {
        // Each emoji/char = 2.0 wide; ellipsis = 2.0.
        // Title "🎟🎟🎟" = 6.0. Budget 4.0 → one emoji + "…" = 4.0 ≤ 4 ✓.
        // Crucial: the byte index we cut at must be on a UTF-8 boundary.
        let w = |_c: char| 2.0;
        let out = fit_title_with_widths("🎟🎟🎟", 4.0, w);
        assert_eq!(out, "🎟…");
        assert!(out.chars().count() == 2, "{out:?} should be 2 graphemes");
    }

    #[test]
    fn title_budget_smaller_than_ellipsis_still_returns_ellipsis() {
        // Budget 0.5 < ellipsis_width 1.0: first char overflows, prefix is
        // empty, we return just "…" so the user at least sees *something*
        // indicating truncation rather than a blank tab label.
        let out = fit_title_with_widths("abc", 0.5, fixed_unit_width);
        assert_eq!(out, "…");
    }

    #[test]
    fn title_empty_input_returned_as_is() {
        assert_eq!(fit_title_with_widths("", 10.0, fixed_unit_width), "");
    }

    #[test]
    fn title_exact_fit_not_truncated() {
        // Title "abcd" = 4.0, budget 4.0 → fits exactly, no truncation.
        assert_eq!(fit_title_with_widths("abcd", 4.0, fixed_unit_width), "abcd");
    }

    #[test]
    fn title_head_fits_is_borrowed_unchanged() {
        let out = fit_title_head_with_widths("abcd", 4.0, fixed_unit_width);
        assert!(matches!(out, Cow::Borrowed("abcd")), "got {out:?}");
        assert_eq!(fit_title_head_with_widths("", 10.0, fixed_unit_width), "");
    }

    #[test]
    fn title_head_overflow_keeps_the_end() {
        // "~/a/Pastemind" budgeted at 10 → "…" + the last 9 chars.
        let out = fit_title_head_with_widths("~/a/Pastemind", 10.0, fixed_unit_width);
        assert_eq!(out, "…Pastemind");
        assert!(rendered_width(&out, fixed_unit_width) <= 10.0);
    }

    #[test]
    fn title_head_respects_budget_with_wide_chars() {
        // 'W' = 2.0, others = 1.0. "WxWxW" at budget 4 → "…xW" (1+1+2).
        let widths = |c: char| if c == 'W' { 2.0 } else { 1.0 };
        let out = fit_title_head_with_widths("WxWxW", 4.0, widths);
        assert_eq!(out, "…xW");
        assert!(rendered_width(&out, widths) <= 4.0);
    }

    #[test]
    fn title_head_truncation_preserves_utf8_boundaries() {
        let w = |_c: char| 2.0;
        assert_eq!(fit_title_head_with_widths("🎟🎟🎟", 4.0, w), "…🎟");
    }

    #[test]
    fn title_head_budget_smaller_than_ellipsis_returns_ellipsis() {
        assert_eq!(
            fit_title_head_with_widths("abc", 0.5, fixed_unit_width),
            "…"
        );
        assert_eq!(
            fit_title_head_with_widths("abc", 0.0, fixed_unit_width),
            "…"
        );
    }

    #[test]
    fn tab_strip_layout_geometry() {
        // 1000 physical px @ 2x scale → 500 logical px window. Slots
        // stay below the cap here, so the math matches the old
        // fill-the-strip layout.
        let layout = tab_strip_layout(1000.0, 2.0, 4, 240.0, false);
        #[cfg(target_os = "macos")]
        {
            assert_eq!(layout.left_margin, ISLAND_MARGIN_LEFT_MACOS);
            assert_eq!(layout.tab_width, (500.0 - 8.0 - 76.0) / 4.0);
            assert_eq!(layout.tabs_width, layout.tab_width * 4.0);
        }
        #[cfg(not(target_os = "macos"))]
        {
            assert_eq!(layout.left_margin, 0.0);
            assert_eq!(layout.tab_width, 123.0);
            assert_eq!(layout.tabs_width, 492.0);
        }
        // Zero tabs clamps the divisor.
        assert!(tab_strip_layout(1000.0, 2.0, 0, 240.0, false)
            .tab_width
            .is_finite());
    }

    #[test]
    fn tab_strip_layout_caps_slot_width() {
        let layout = tab_strip_layout(3000.0, 2.0, 2, 240.0, false);
        assert_eq!(layout.tab_width, 240.0);
        assert_eq!(layout.tabs_width, 480.0);

        // The cap is configurable via navigation.max-tab-width.
        let layout = tab_strip_layout(3000.0, 2.0, 2, 280.0, false);
        assert_eq!(layout.tab_width, 280.0);
        assert_eq!(layout.tabs_width, 560.0);
        // The tabs region ends well before the 1500 logical px strip.
        assert!(layout.left_margin + layout.tabs_width < 1500.0);

        // Pathologically narrow window: width clamps at 0 instead of
        // going negative.
        let layout = tab_strip_layout(10.0, 2.0, 4, 240.0, false);
        assert_eq!(layout.tab_width, 0.0);
        assert_eq!(layout.tabs_width, 0.0);
    }

    #[test]
    fn flat_layout_fills_strip_up_to_new_tab_button() {
        // 3000 physical px @ 2x → 1500 logical px. Flat tabs ignore the
        // max-tab-width cap and end exactly where the `+` slot starts,
        // which itself ends at the window edge.
        let layout = tab_strip_layout(3000.0, 2.0, 2, 240.0, true);
        let button_x = layout.new_tab_button_x().unwrap();
        assert!(layout.tab_width > 240.0);
        assert_eq!(button_x, layout.left_margin + layout.tabs_width);
        assert_eq!(button_x + NEW_TAB_BUTTON_WIDTH, 1500.0);

        assert!(layout.new_tab_button_hit(button_x + 1.0));
        assert!(!layout.new_tab_button_hit(button_x - 1.0));

        // Islands have no `+` slot.
        let island = tab_strip_layout(3000.0, 2.0, 2, 240.0, false);
        assert_eq!(island.new_tab_button_x(), None);
        assert!(!island.new_tab_button_hit(1499.0));
    }

    #[test]
    fn flat_close_button_sits_left_clear_of_the_title() {
        let layout = TabStripLayout {
            left_margin: 0.0,
            tab_width: 180.0,
            tabs_width: 360.0,
            flat: true,
        };
        let cx = close_button_center_x(&layout, 1).unwrap();
        assert_eq!(cx, 180.0 + CLOSE_MARGIN_RIGHT);
        // The hit box ends before the widest centred title starts.
        assert!(cx + CLOSE_HIT_HALF_WIDTH <= 180.0 + FLAT_TITLE_PADDING_X);
        assert!(close_button_hit(&layout, 1, cx));
    }

    #[test]
    fn tab_at_maps_x_to_slots() {
        let layout = TabStripLayout {
            left_margin: 76.0,
            tab_width: 100.0,
            tabs_width: 300.0,
            flat: true,
        };
        assert_eq!(layout.tab_at(10.0, 3), None);
        assert_eq!(layout.tab_at(76.0, 3), Some(0));
        assert_eq!(layout.tab_at(250.0, 3), Some(1));
        assert_eq!(layout.tab_at(375.0, 3), Some(2));
        assert_eq!(layout.tab_at(376.0, 3), None);
    }

    #[test]
    fn colored_tab_text_contrasts_with_its_fill() {
        // iTerm-like orange: dark text when active...
        let orange = [0.93, 0.69, 0.37, 1.0];
        assert!(contrast_text_color(orange)[0] < 0.5);
        // ...and light text once muted over a dark strip.
        let mut muted = orange;
        muted[3] *= INACTIVE_CUSTOM_MUTE;
        let strip = flat_fills([0.0, 0.0, 0.0, 1.0]).inactive;
        assert!(contrast_text_color(over(strip, muted))[0] > 0.5);
    }

    #[test]
    fn active_underline_is_light_over_any_fill_on_dark_themes() {
        let indicator = flat_fills([0.0, 0.0, 0.0, 1.0]).indicator;
        // Black active tab: light gray.
        let on_black = over([0.0, 0.0, 0.0, 1.0], indicator);
        assert!(on_black[0] > 0.7 && (on_black[0] - on_black[2]).abs() < 0.01);
        // Orange active tab: cream, still warm.
        let on_orange = over([0.93, 0.69, 0.37, 1.0], indicator);
        assert!(on_orange[0] > 0.95 && on_orange[2] > 0.8 && on_orange[0] > on_orange[2]);
        // Light themes get a dark underline instead.
        assert!(flat_fills([0.98, 0.98, 0.98, 1.0]).indicator[0] < 0.5);
    }

    #[test]
    fn progress_line_follows_state() {
        let report = |state, progress| ProgressReport { state, progress };
        let (full, green) = progress_line(report(ProgressState::Indeterminate, None));
        assert_eq!(full, 1.0);
        assert!(green[1] > green[0]);
        assert_eq!(progress_line(report(ProgressState::Set, Some(40))).0, 0.4);
        let (_, red) = progress_line(report(ProgressState::Error, Some(100)));
        assert!(red[0] > red[1]);
    }

    #[test]
    fn indeterminate_trough_sweeps_left_to_right() {
        let (left, width) = (100.0, 200.0);
        let at = |x: f32, seconds: f32| indeterminate_brightness(x, left, width, seconds);
        // The trough starts at the left edge, fully lit opposite it.
        assert_eq!(at(left, 0.0), 0.0);
        assert_eq!(at(left + width * 0.5, 0.0), 1.0);
        // Brightness rises linearly away from it, on both sides.
        let near = at(left + 20.0, 0.0);
        assert!((near - FLAT_PROGRESS_GAIN * 0.2).abs() < 1e-4);
        assert!((at(left + width - 20.0, 0.0) - near).abs() < 1e-4);
        // A quarter period later it sits a quarter of the way across...
        let quarter = FLAT_PROGRESS_PERIOD * 0.25;
        assert!(at(left + width * 0.25, quarter) < 1e-4);
        assert!(at(left, quarter) > 0.0);
        // ...and after a full period it is back at the left edge.
        assert!(at(left, FLAT_PROGRESS_PERIOD) < 1e-4);
        // A wide band opposite the trough stays at full brightness.
        let lit = (0..200)
            .filter(|&i| at(left + i as f32, 0.0) >= 1.0)
            .count();
        assert!((30..50).contains(&lit), "{lit}");
    }

    #[test]
    fn shortcut_digits_follow_default_bindings() {
        assert_eq!(shortcut_digit(0, 3), Some('1'));
        assert_eq!(shortcut_digit(7, 12), Some('8'));
        // ⌘9 is "last tab", not "ninth tab".
        assert_eq!(shortcut_digit(8, 9), Some('9'));
        assert_eq!(shortcut_digit(8, 12), None);
        assert_eq!(shortcut_digit(11, 12), Some('9'));
    }

    #[test]
    fn remap_tab_move_forward_rotates_indices() {
        // Move tab 1 → 3: tabs 2 and 3 shift left by one.
        assert_eq!(Island::remap_index(1, 1, 3), 3);
        assert_eq!(Island::remap_index(2, 1, 3), 1);
        assert_eq!(Island::remap_index(3, 1, 3), 2);
        assert_eq!(Island::remap_index(0, 1, 3), 0);
        assert_eq!(Island::remap_index(4, 1, 3), 4);
    }

    #[test]
    fn remap_tab_move_backward_rotates_indices() {
        // Move tab 3 → 0: tabs 0, 1, 2 shift right by one.
        assert_eq!(Island::remap_index(3, 3, 0), 0);
        assert_eq!(Island::remap_index(0, 3, 0), 1);
        assert_eq!(Island::remap_index(1, 3, 0), 2);
        assert_eq!(Island::remap_index(2, 3, 0), 3);
        assert_eq!(Island::remap_index(4, 3, 0), 4);
    }

    #[test]
    fn typing_replaces_a_selected_rename_and_appends_otherwise() {
        let mut island = test_island();
        island.color_picker_tab = Some(0);

        // Opened by a double-click: the whole title is selected.
        island.rename_input = "zsh".to_string();
        island.rename_selected = true;
        assert!(island.append_rename_text("w"));
        assert!(island.append_rename_text("eb"));
        assert_eq!(island.rename_input, "web");
        assert!(!island.rename_selected);

        // Opened from the color picker: nothing selected, typing appends.
        island.rename_input = "zsh".to_string();
        assert!(island.append_rename_text("!"));
        assert_eq!(island.rename_input, "zsh!");
    }

    #[test]
    fn remap_tab_move_carries_picker_and_springs() {
        let mut island = test_island();
        island.color_picker_tab = Some(3);

        // Tab 1 → 3 (rotate): the open picker shifts 3 → 2. Per-tab colors
        // and titles now live on the tab in ContextManager (see
        // context::test::test_custom_color_* / test_custom_title_*), so they
        // no longer need remapping here.
        island.remap_tab_move(1, 3, 100.0);
        assert_eq!(island.color_picker_tab, Some(2));

        // Displaced tabs (now at 1 and 2) got slide springs of +width.
        assert_eq!(island.slide_springs.len(), 2);
        assert_eq!(island.slide_springs.get(&1).unwrap().position, 100.0);
        assert_eq!(island.slide_springs.get(&2).unwrap().position, 100.0);
    }

    #[test]
    fn drag_threshold_gates_start() {
        let mut island = test_island();
        island.start_drag(0, 10.0, 50.0);
        assert!(island.is_dragging());
        assert_eq!(island.drag_index(), None, "not started below threshold");
        assert!(!island.update_drag(52.0));
        assert!(island.update_drag(58.0), "8px exceeds threshold");
        assert_eq!(island.drag_index(), Some(0));
        island.cancel_drag();
        assert!(!island.is_dragging());
    }

    fn test_layout() -> TabStripLayout {
        TabStripLayout {
            left_margin: 0.0,
            tab_width: 100.0,
            tabs_width: 400.0,
            flat: false,
        }
    }

    #[test]
    fn close_button_anchors_to_island_right_edge() {
        // Full-width slot: slot 1 spans 180..360, island 183..354, so
        // the button centers at 354 - CLOSE_MARGIN_RIGHT.
        let layout = TabStripLayout {
            left_margin: 0.0,
            tab_width: 180.0,
            tabs_width: 360.0,
            flat: false,
        };
        let cx = close_button_center_x(&layout, 1).unwrap();
        assert_eq!(
            cx,
            180.0 + TAB_GAP / 2.0 + (180.0 - TAB_GAP) - CLOSE_MARGIN_RIGHT
        );
        // The whole forgiving hit box stays inside the island.
        assert!(cx + CLOSE_HIT_HALF_WIDTH <= 360.0 - TAB_GAP / 2.0);

        // Narrow islands (many tabs) drop the button — no hit box, so
        // rendering and click handling agree via the shared helper.
        let narrow = TabStripLayout {
            left_margin: 0.0,
            tab_width: 60.0,
            tabs_width: 600.0,
            flat: false,
        };
        assert_eq!(close_button_center_x(&narrow, 3), None);
    }

    #[test]
    fn close_hit_box_clears_the_title_budget() {
        // A max-width centered title on slot 0 ends at
        // slot_right - TAB_PADDING_X; the close hit box must start at
        // or after that point, or clicking visible title glyphs would
        // close the tab.
        let layout = TabStripLayout {
            left_margin: 0.0,
            tab_width: 180.0,
            tabs_width: 360.0,
            flat: false,
        };
        let cx = close_button_center_x(&layout, 0).unwrap();
        let title_max_right = layout.tab_width - TAB_PADDING_X;
        assert!(cx - CLOSE_HIT_HALF_WIDTH >= title_max_right);
    }

    #[test]
    fn drag_center_clamps_to_strip() {
        let mut island = test_island();
        // Tab 0 grabbed 10px from its left edge, tabs region spans
        // 0..400 with 100-wide slots.
        island.start_drag(0, 10.0, 50.0);
        island.update_drag(200.0); // started
        let center = island.drag_center(&test_layout()).unwrap();
        assert_eq!(center, 190.0 + 50.0);

        // Dragged far right: floating left clamps to 300, center 350.
        island.update_drag(1000.0);
        assert_eq!(island.drag_center(&test_layout()), Some(350.0));

        // Far left: clamps to 0, center 50.
        island.update_drag(-500.0);
        assert_eq!(island.drag_center(&test_layout()), Some(50.0));
    }

    #[test]
    fn end_drag_seeds_settle_spring() {
        let mut island = test_island();
        island.start_drag(2, 0.0, 200.0);
        island.update_drag(250.0); // floating left = 250, slot x = 200
        island.end_drag(&test_layout());
        assert!(!island.is_dragging());
        let spring = island.slide_springs.get(&2).unwrap();
        assert_eq!(spring.position, 50.0);
    }

    fn strip(num_tabs: usize, tab_width: f32) -> TabStripLayout {
        TabStripLayout {
            left_margin: 0.0,
            tab_width,
            tabs_width: tab_width * num_tabs as f32,
            flat: true,
        }
    }

    /// An island that drew `ids` in `tab_width` slots last frame.
    fn island_with_frames(ids: &[usize], tab_width: f32) -> Island {
        let mut island = test_island();
        island.tab_frames = ids
            .iter()
            .enumerate()
            .map(|(index, &id)| TabFrame {
                id,
                left: index as f32 * tab_width,
                width: tab_width,
                custom_color: None,
            })
            .collect();
        island
    }

    #[test]
    fn opened_tab_grows_from_previous_right_edge() {
        let mut island = island_with_frames(&[1, 2, 3], 100.0);
        let layout = strip(4, 75.0);
        island.sync_tabs(&[1, 2, 3, 4], &layout);

        // Open tabs start where they were drawn.
        assert_eq!(island.tab_span(&layout, 0), (0.0, 100.0));
        assert_eq!(island.tab_span(&layout, 1), (100.0, 100.0));
        assert_eq!(island.tab_span(&layout, 2), (200.0, 100.0));
        // The new one starts empty at the old strip's right edge.
        assert_eq!(island.tab_span(&layout, 3), (300.0, 0.0));
        assert!(island.closing_tabs.is_empty());
    }

    #[test]
    fn closed_tab_collapses_in_place() {
        let mut island = island_with_frames(&[1, 2, 3], 100.0);
        let layout = strip(2, 150.0);
        island.sync_tabs(&[1, 3], &layout);

        assert_eq!(island.tab_span(&layout, 0), (0.0, 100.0));
        assert_eq!(island.tab_span(&layout, 1), (200.0, 100.0));
        assert_eq!(island.closing_tabs.len(), 1);
        let closing = &island.closing_tabs[0];
        assert!(closing.glue == Glue::Before(3));
        assert_eq!(
            island.closing_span(closing, &[1, 3], &layout),
            Some((100.0, 100.0))
        );
    }

    #[test]
    fn closed_last_tab_stays_after_its_left_neighbor() {
        let mut island = island_with_frames(&[1, 2, 3], 100.0);
        let layout = strip(2, 150.0);
        island.sync_tabs(&[1, 2], &layout);

        let closing = &island.closing_tabs[0];
        assert!(closing.glue == Glue::After(2));
        assert_eq!(
            island.closing_span(closing, &[1, 2], &layout),
            Some((200.0, 100.0))
        );
    }

    #[test]
    fn adjacent_closed_tabs_collapse_as_one() {
        let mut island = island_with_frames(&[1, 2, 3, 4], 100.0);
        let layout = strip(2, 200.0);
        island.sync_tabs(&[1, 4], &layout);

        assert_eq!(island.closing_tabs.len(), 1);
        assert_eq!(
            island.closing_span(&island.closing_tabs[0], &[1, 4], &layout),
            Some((100.0, 200.0))
        );
    }

    #[test]
    fn closing_a_tab_absorbs_the_collapse_glued_to_it() {
        let mut island = island_with_frames(&[1, 2, 3], 100.0);
        island.sync_tabs(&[1, 2], &strip(2, 150.0));
        // Tab 2 closes too before tab 3 finished collapsing after it.
        island.tab_frames = vec![
            TabFrame {
                id: 1,
                left: 0.0,
                width: 120.0,
                custom_color: None,
            },
            TabFrame {
                id: 2,
                left: 120.0,
                width: 120.0,
                custom_color: None,
            },
        ];
        island.closing_tabs[0].width.position = 60.0;
        island.sync_tabs(&[1, 5], &strip(2, 150.0));

        assert_eq!(island.closing_tabs.len(), 1);
        let closing = &island.closing_tabs[0];
        assert!(closing.glue == Glue::After(1));
        assert_eq!(closing.width.position, 180.0);
    }

    #[test]
    fn reorder_and_first_frame_do_not_animate() {
        let mut island = test_island();
        island.sync_tabs(&[1, 2], &strip(2, 100.0));
        assert!(island.resize_springs.is_empty());

        let mut island = island_with_frames(&[1, 2, 3], 100.0);
        island.sync_tabs(&[2, 1, 3], &strip(3, 100.0));
        assert!(island.slide_springs.is_empty());
        assert!(island.resize_springs.is_empty());
        assert!(island.closing_tabs.is_empty());
        assert_eq!(island.tab_frames.len(), 3, "frames kept until redrawn");
    }

    #[test]
    fn opening_tab_text_fades_in_past_the_threshold() {
        assert_eq!(tab_text_fade(0.0, 100.0), 0.0);
        assert_eq!(tab_text_fade(40.0, 100.0), 0.0);
        assert!((tab_text_fade(50.0, 100.0) - 0.5).abs() < 1e-5);
        assert_eq!(tab_text_fade(60.0, 100.0), 1.0);
        // Tabs widening after a close stay fully visible.
        assert_eq!(tab_text_fade(100.0, 150.0), 1.0);
        assert_eq!(tab_text_fade(10.0, 0.0), 1.0);
    }

    #[test]
    fn progress_remove_clears_all_progress_state() {
        let mut island = test_island();
        island.set_progress_report(ProgressReport {
            state: ProgressState::Set,
            progress: Some(50),
        });
        island.set_progress_report(ProgressReport {
            state: ProgressState::Remove,
            progress: None,
        });
        assert!(island.progress_state.is_none());
        assert!(island.progress_value.is_none());
        assert!(island.progress_started_at.is_none());
        assert!(island.progress_last_seen.is_none());
    }
}
