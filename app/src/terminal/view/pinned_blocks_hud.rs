//! Pinned Blocks HUD strip — renders up to 3 mini "command DNA" cards at the top of the
//! terminal viewport for blocks the user has explicitly pinned via the right-click menu.
//!
//! Visual anatomy of one card (left to right):
//!   `[3px accent bar][4px dot] short_title  meta(dur · rel)  status(✓ / ✗ / AI)  [X]`
//!
//! - Accent / dot colors come from the command-family classifier
//!   (`BlockListElement::command_family_accent_color`) so `git ...` cards are cyan,
//!   `cargo ...` cards are red, etc. AI cards use `ai_brand_color`.
//! - Card body click dispatches `TerminalAction::JumpToPinnedBlock { block_id }`.
//! - The small hover "X" dispatches `TerminalAction::UnpinBlock { block_id }`.
//! - "Ghost" cards (block pruned from blocklist but snapshot still present) are
//!   rendered using the persisted `command` / `exit_code` / `is_ai` snapshot fields.
//!
//! This module is a thin presentation layer — all state mutation happens in
//! `TerminalView::{pin_block, unpin_block, unpin_all, jump_to_pinned_block}`.

use pathfinder_color::ColorU;
use warpui::elements::ConstrainedBox;
use warpui::elements::{
    Border, Container, CornerRadius, CrossAxisAlignment, DispatchEventResult, Empty, EventHandler,
    Fill, Flex, Icon, ParentElement, Radius, Text,
};
use warpui::AppContext;
use warpui::Element;

use crate::ai::blocklist::{ai_brand_color, error_color};
use crate::appearance::Appearance;
use crate::terminal::block_list_element::{BlockListElement, COMMAND_FAMILY_ACCENT_WIDTH};
use crate::terminal::model::terminal_model::TerminalModel;
use crate::terminal::view::action::TerminalAction;
use crate::terminal::view::TerminalView;
use crate::util::color::coloru_with_opacity;

/// Render the pinned-blocks HUD strip. Returns `None` when there is nothing to render
/// (no pins, alt-screen active, or agent view in fullscreen mode).
pub fn render_pinned_blocks_hud(
    view: &TerminalView,
    model: &TerminalModel,
    appearance: &Appearance,
    app: &AppContext,
) -> Option<Box<dyn Element>> {
    if view.pinned_block_ids.is_empty() {
        return None;
    }

    if model.is_alt_screen_active() {
        return None;
    }
    if view.agent_view_controller.as_ref(app).is_fullscreen() {
        return None;
    }

    let theme = appearance.theme();
    let block_list = model.block_list();
    let padding_x = view.size_info.padding_x_px().as_f32();
    let now_ms = chrono::Utc::now().timestamp_millis();

    let mut cards: Vec<Box<dyn Element>> = Vec::new();

    // Up to 3 cards, in pin order.
    for block_id in view.pinned_block_ids.iter().take(3) {
        let live_block = block_list.block_with_id(block_id);
        let Some(snap) = view.pinned_block_snapshots.get(block_id) else {
            continue;
        };

        // -------- Color: command family (or AI brand for AI blocks) --------
        let family_color = if snap.is_ai {
            ai_brand_color(theme)
        } else {
            let cmd = live_block
                .map(|b| b.command_to_string())
                .unwrap_or_else(|| snap.command.clone());
            BlockListElement::command_family_accent_color(&cmd, theme)
                .unwrap_or_else(|| theme.outline().into())
        };

        // -------- Status indicator: ✓ / ✗ / AI --------
        let (status_sym, status_color) = if snap.is_ai {
            ("AI", ai_brand_color(theme))
        } else if snap.exit_code == Some(0) {
            // Calm green via the theme's terminal ansi palette (matches command-family accents).
            let green = {
                use warp_core::ui::theme::AnsiColorIdentifier;
                AnsiColorIdentifier::Green
                    .to_ansi_color(&theme.terminal_colors().normal)
                    .into()
            };
            ("\u{2713}", green) // ✓
        } else {
            ("\u{2717}", error_color(theme)) // ✗
        };

        // -------- Title --------
        let title = if snap.is_ai && !snap.short_title.starts_with("AI") {
            format!("AI: {}", snap.short_title)
        } else {
            snap.short_title.clone()
        };
        let title_text = Text::new(
            title,
            appearance.ui_font_family(),
            appearance.ui_font_size() - 2.,
        )
        .with_color(theme.foreground().into_solid())
        .finish();

        // -------- Meta line: relative time (e.g. "3m" / "2h") --------
        let rel_time_str = format_relative_unix_ms(now_ms, snap.pinned_at_unix_ms);
        let meta_text = if let Some(rel) = rel_time_str {
            Some(
                Text::new(
                    rel,
                    appearance.ui_font_family(),
                    appearance.ui_font_size() - 3.,
                )
                .with_color(theme.sub_text_color(theme.surface_2()).into())
                .finish(),
            )
        } else {
            None
        };

        // -------- Status glyph element --------
        let status_text_str: String = status_sym.to_string();
        let status_text = Text::new(
            status_text_str,
            appearance.ui_font_family(),
            appearance.ui_font_size() - 1.,
        )
        .with_color(status_color)
        .finish();

        // -------- Tiny color dot (4px circle in family color) --------
        let dot = ConstrainedBox::new(
            Container::new(Empty::new().finish())
                .with_background(Fill::Solid(family_color))
                .with_corner_radius(CornerRadius::with_all(Radius::Pixels(2.)))
                .finish(),
        )
        .with_width(4.)
        .with_height(4.)
        .finish();

        // -------- 3px left accent bar --------
        let accent = ConstrainedBox::new(
            Container::new(Empty::new().finish())
                .with_background(Fill::Solid(coloru_with_opacity(family_color, 200)))
                .finish(),
        )
        .with_width(COMMAND_FAMILY_ACCENT_WIDTH)
        .with_height(18.)
        .finish();

        // -------- Hoverable "X" unpin button --------
        let unpin_id = block_id.clone();
        let x_icon = ConstrainedBox::new(
            Icon::new(
                "bundled/svg/close.svg",
                Into::<ColorU>::into(theme.sub_text_color(theme.surface_2())),
            )
            .finish(),
        )
        .with_width(10.)
        .with_height(10.)
        .finish();
        let x_button = EventHandler::new(
            Container::new(x_icon)
                .with_padding_left(4.)
                .with_padding_right(2.)
                .with_padding_top(2.)
                .with_padding_bottom(2.)
                .finish(),
        )
        .on_left_mouse_down(move |ctx, _app, _pos| {
            ctx.dispatch_typed_action(TerminalAction::UnpinBlock {
                block_id: unpin_id.clone(),
            });
            DispatchEventResult::StopPropagation
        })
        .finish();

        // -------- Inner content row --------
        let mut inner = Flex::row()
            .with_cross_axis_alignment(CrossAxisAlignment::Center)
            .with_spacing(4.)
            .with_child(dot)
            .with_child(title_text);
        if let Some(m) = meta_text {
            inner = inner.with_child(m);
        }
        inner = inner.with_child(status_text);

        // -------- Card body: accent bar + (clickable) inner + X button --------
        let body_inner_id = block_id.clone();
        let clickable_inner = EventHandler::new(
            Container::new(inner.finish())
                .with_padding_left(6.)
                .with_padding_right(6.)
                .with_padding_top(4.)
                .with_padding_bottom(4.)
                .finish(),
        )
        .on_left_mouse_down(move |ctx, _app, _pos| {
            ctx.dispatch_typed_action(TerminalAction::JumpToPinnedBlock {
                block_id: body_inner_id.clone(),
            });
            DispatchEventResult::StopPropagation
        })
        .finish();

        let card_row = Flex::row()
            .with_cross_axis_alignment(CrossAxisAlignment::Center)
            .with_child(accent)
            .with_child(clickable_inner)
            .with_child(x_button)
            .finish();

        // -------- Card container — mirror user-bubble style from view_impl/query.rs:
        //   surface_2 background, 6px corner radius, light border, 8px padding.
        let card = Container::new(card_row)
            .with_background(theme.surface_2())
            .with_border(Border::all(1.).with_border_fill(theme.outline().with_opacity(80)))
            .with_corner_radius(CornerRadius::with_all(Radius::Pixels(6.)))
            .with_padding_left(2.)
            .with_padding_right(4.)
            .with_padding_top(2.)
            .with_padding_bottom(2.)
            .with_margin_right(6.) // 6px gap between cards
            .finish();

        cards.push(card);
    }

    if cards.is_empty() {
        return None;
    }

    let mut row = Flex::row().with_cross_axis_alignment(CrossAxisAlignment::Center);
    for card in cards {
        row = row.with_child(card);
    }

    let strip = Container::new(row.finish())
        .with_background(theme.surface_2().with_opacity(12))
        .with_border(Border::bottom(1.).with_border_fill(theme.surface_3().with_opacity(55)))
        .with_padding_left(padding_x)
        .with_padding_right(padding_x)
        .with_padding_top(4.)
        .with_padding_bottom(4.)
        .finish();

    Some(strip)
}

/// Format millisecond delta as a compact relative-time string ("3m", "2h").
/// Returns `None` when `pinned_at_unix_ms` is zero (legacy snapshots that pre-date
/// the `pinned_at_unix_ms` field — they will deserialize with the `#[serde(default)]` value).
fn format_relative_unix_ms(now_ms: i64, pinned_ms: i64) -> Option<String> {
    if pinned_ms <= 0 {
        return None;
    }
    let diff_ms = (now_ms - pinned_ms).max(0);
    let secs = diff_ms / 1000;
    if secs < 60 {
        Some(format!("{}s", secs.max(1)))
    } else if secs < 3600 {
        Some(format!("{}m", secs / 60))
    } else if secs < 86_400 {
        Some(format!("{}h", secs / 3600))
    } else {
        Some(format!("{}d", secs / 86_400))
    }
}
