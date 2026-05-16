use super::{
    common::{
        add_command_xray_overlay, add_input_suggestions_overlays, add_voltron_overlay,
        add_workflow_info_overlay, should_show_terminal_input_message_bar,
        wrap_input_with_terminal_padding_and_focus_handler,
    },
    Input, InputAction, InputDropTargetData,
};

use crate::{
    appearance::Appearance,
    context_chips::spacing,
    features::FeatureFlag,
    settings::{AppEditorSettings, InputModeSettings},
    terminal::{
        block_list_settings::BlockListSettings, block_list_viewport::InputMode,
        settings::TerminalSettings, view::TerminalAction,
    },
};
use warp_core::settings::Setting;
use warpui::{
    elements::{
        Border, Clipped, ConstrainedBox, Container, CornerRadius, CrossAxisAlignment,
        DispatchEventResult, DropTarget, Element, EventHandler, Flex, Hoverable, ParentElement,
        Radius, Rect, SavePosition, Stack, Text,
    },
    presenter::ChildView,
    AppContext, SingletonEntity,
};

// For quick chips styling (reuses the same neutral/surface palette as UDI context chips for visual consistency)
use crate::ui_components::blended_colors;
use warp_core::ui::theme::color::internal_colors;

impl Input {
    /// Renders the terminal mode input when `FeatureFlag::AgentView` is enabled and there is no
    /// active agent view.
    pub(super) fn render_terminal_input(&self, app: &AppContext) -> Box<dyn Element> {
        let appearance = Appearance::as_ref(app);
        let menu_positioning = self.menu_positioning(app);

        let model = self.model.lock();

        // We should likely rework this stack to not need to use `with_constrain_absolute_children`,
        // by reworking the positioning of the children to not depend on this.
        let mut stack = Stack::new().with_constrain_absolute_children();

        let vim_state = self.editor.as_ref(app).vim_state(app);
        let app_editor_settings = AppEditorSettings::as_ref(app);
        let show_vim_status = vim_state.is_some() && *app_editor_settings.vim_status_bar.value();
        let input_mode = *InputModeSettings::as_ref(app).input_mode.value();

        let mut column = Flex::column();

        if matches!(input_mode, InputMode::PinnedToBottom | InputMode::Waterfall) {
            if let Some(banner) = self.render_input_banner(appearance, app, input_mode, false) {
                column.add_child(
                    Container::new(banner)
                        .with_margin_top(spacing::UDI_CHIP_MARGIN)
                        .finish(),
                );
            }
        }

        let prompt_elements = self
            .prompt_render_helper
            .render_universal_developer_input_prompt(&model, appearance, app);

        column.add_child(prompt_elements);

        // Personal Quick-Chips row (daily favorites + context shortcuts) — right above the command input line.
        // v1 implementation: fixed set (edit QUICK_COMMAND_CHIPS const to customize), beautiful UDI-matched styling,
        // click-to-insert. Non-intrusive, always-visible, zero state, leverages existing editor + action paths.
        column.add_child(
            Container::new(self.render_quick_command_chips(appearance, app))
                .with_margin_bottom(4.)
                .finish(),
        );

        let terminal_spacing = TerminalSettings::as_ref(app)
            .terminal_input_spacing(appearance.line_height_ratio(), app);
        column.add_child(
            Container::new(self.render_input_box(show_vim_status, appearance, app))
                .with_margin_top(
                    terminal_spacing.prompt_to_editor_padding
                        * spacing::UDI_PROMPT_BOTTOM_PADDING_FACTOR,
                )
                .finish(),
        );

        if should_show_terminal_input_message_bar(&model, app) {
            column.add_child(
                Clipped::new(ChildView::new(&self.terminal_input_message_bar).finish()).finish(),
            );
        } else if !(matches!(input_mode, InputMode::PinnedToTop)
            && self
                .suggestions_mode_model
                .as_ref(app)
                .is_inline_menu_open())
        {
            column.add_child(
                Container::new(Flex::row().finish())
                    .with_margin_bottom(8.)
                    .finish(),
            );
        }

        if matches!(input_mode, InputMode::PinnedToTop) {
            if let Some(banner) = self.render_input_banner(appearance, app, input_mode, false) {
                column.add_child(
                    Container::new(banner)
                        .with_margin_bottom(spacing::UDI_CHIP_MARGIN)
                        .finish(),
                );
            }
        }

        stack.add_child(wrap_input_with_terminal_padding_and_focus_handler(
            self.focus_handle
                .as_ref()
                .is_some_and(|h| h.is_active_session(app)),
            column.finish(),
            false,
        ));

        if let Some(selected_workflow_state) = self.workflows_state.selected_workflow_state.as_ref()
        {
            if selected_workflow_state.should_show_more_info_view {
                add_workflow_info_overlay(
                    &mut stack,
                    selected_workflow_state,
                    self.size_info(app).pane_height_px().as_f32(),
                    menu_positioning,
                );
            }
        }

        let is_focused = self.focus_handle.as_ref().is_none_or(|h| h.is_focused(app));
        if self.is_voltron_open && is_focused {
            add_voltron_overlay(&mut stack, &self.voltron_view, menu_positioning);
        }

        if is_focused {
            add_input_suggestions_overlays(self, &mut stack, appearance, menu_positioning, app);
        }

        if let Some(token_description) = &self.command_x_ray_description {
            add_command_xray_overlay(
                self,
                &mut stack,
                token_description,
                appearance,
                menu_positioning,
                app,
            );
        }

        let drop_target = DropTarget::new(
            SavePosition::new(stack.finish(), &self.status_free_input_save_position_id()).finish(),
            InputDropTargetData::new(self.weak_view_handle.clone()),
        )
        .finish();

        let hoverable_input = Hoverable::new(self.hoverable_handle.clone(), |_| drop_target)
            .on_hover(|is_hovered, ctx, _app, _position| {
                ctx.dispatch_typed_action(InputAction::SetUDIHovered(is_hovered));
            })
            .on_middle_click(|ctx, _app, _position| {
                ctx.dispatch_typed_action(TerminalAction::MiddleClickOnInput)
            })
            .finish();

        let show_block_dividers = *BlockListSettings::as_ref(app).show_block_dividers.value();

        let input = if show_block_dividers {
            Container::new(hoverable_input)
                .with_border(
                    Border::top(1.)
                        .with_border_color(styles::default_border_color(appearance.theme())),
                )
                .finish()
        } else {
            hoverable_input
        };

        let mut column = Flex::column();
        let is_slash_commands = self.suggestions_mode_model.as_ref(app).is_slash_commands();
        let is_conversation_menu = self
            .suggestions_mode_model
            .as_ref(app)
            .is_conversation_menu();
        let is_prompts_menu = self.suggestions_mode_model.as_ref(app).is_prompts_menu();
        let is_skill_menu = self.suggestions_mode_model.as_ref(app).is_skill_menu();
        let is_inline_history_menu = self
            .suggestions_mode_model
            .as_ref(app)
            .is_inline_history_menu();
        let is_repos_menu = self.suggestions_mode_model.as_ref(app).is_repos_menu();
        let hide_menu = self
            .inline_terminal_menu_positioner
            .as_ref(app)
            .should_hide_inline_menu_for_pane_size(app);
        match input_mode {
            InputMode::PinnedToBottom => {
                column.add_children(
                    [
                        if hide_menu {
                            None
                        } else if is_slash_commands {
                            Some(ChildView::new(&self.inline_slash_commands_view).finish())
                        } else if is_prompts_menu {
                            Some(ChildView::new(&self.inline_prompts_menu_view).finish())
                        } else if is_conversation_menu {
                            Some(ChildView::new(&self.inline_conversation_menu_view).finish())
                        } else if FeatureFlag::ListSkills.is_enabled() && is_skill_menu {
                            Some(ChildView::new(&self.inline_skill_selector_view).finish())
                        } else if is_inline_history_menu {
                            Some(ChildView::new(&self.inline_history_menu_view).finish())
                        } else if is_repos_menu {
                            Some(ChildView::new(&self.inline_repos_menu_view).finish())
                        } else {
                            None
                        },
                        Some(ChildView::new(&self.agent_status_view).finish()),
                        Some(input),
                    ]
                    .into_iter()
                    .flatten(),
                );
            }
            InputMode::PinnedToTop => {
                column.add_children(
                    [
                        Some(input),
                        Some(ChildView::new(&self.agent_status_view).finish()),
                        if hide_menu {
                            None
                        } else if is_slash_commands {
                            Some(ChildView::new(&self.inline_slash_commands_view).finish())
                        } else if is_prompts_menu {
                            Some(ChildView::new(&self.inline_prompts_menu_view).finish())
                        } else if is_conversation_menu {
                            Some(ChildView::new(&self.inline_conversation_menu_view).finish())
                        } else if FeatureFlag::ListSkills.is_enabled() && is_skill_menu {
                            Some(ChildView::new(&self.inline_skill_selector_view).finish())
                        } else if is_inline_history_menu {
                            Some(ChildView::new(&self.inline_history_menu_view).finish())
                        } else if is_repos_menu {
                            Some(ChildView::new(&self.inline_repos_menu_view).finish())
                        } else {
                            None
                        },
                    ]
                    .into_iter()
                    .flatten(),
                );
            }
            InputMode::Waterfall => {
                let should_render_below = self
                    .inline_terminal_menu_positioner
                    .as_ref(app)
                    .should_render_inline_menu_below_input();

                if !hide_menu {
                    if is_slash_commands && !should_render_below {
                        column.add_child(ChildView::new(&self.inline_slash_commands_view).finish());
                    } else if is_prompts_menu && !should_render_below {
                        column.add_child(ChildView::new(&self.inline_prompts_menu_view).finish());
                    } else if is_conversation_menu && !should_render_below {
                        column.add_child(
                            ChildView::new(&self.inline_conversation_menu_view).finish(),
                        );
                    } else if FeatureFlag::ListSkills.is_enabled()
                        && is_skill_menu
                        && !should_render_below
                    {
                        column.add_child(ChildView::new(&self.inline_skill_selector_view).finish());
                    } else if is_inline_history_menu && !should_render_below {
                        column.add_child(ChildView::new(&self.inline_history_menu_view).finish());
                    } else if is_repos_menu && !should_render_below {
                        column.add_child(ChildView::new(&self.inline_repos_menu_view).finish());
                    }
                }

                column.add_children([ChildView::new(&self.agent_status_view).finish(), input]);

                if !hide_menu {
                    if is_slash_commands && should_render_below {
                        column.add_child(ChildView::new(&self.inline_slash_commands_view).finish());
                    } else if is_prompts_menu && should_render_below {
                        column.add_child(ChildView::new(&self.inline_prompts_menu_view).finish());
                    } else if is_conversation_menu && should_render_below {
                        column.add_child(
                            ChildView::new(&self.inline_conversation_menu_view).finish(),
                        );
                    } else if FeatureFlag::ListSkills.is_enabled()
                        && is_skill_menu
                        && should_render_below
                    {
                        column.add_child(ChildView::new(&self.inline_skill_selector_view).finish());
                    } else if is_inline_history_menu && should_render_below {
                        column.add_child(ChildView::new(&self.inline_history_menu_view).finish());
                    } else if is_repos_menu && should_render_below {
                        column.add_child(ChildView::new(&self.inline_repos_menu_view).finish());
                    }
                }
            }
        }

        SavePosition::new(column.finish(), &self.save_position_id()).finish()
    }

    // === Personal Quick-Chips row implementation (v2) ===
    // Thin, beautiful row of personal daily command favorites rendered directly above the input editor
    // in Terminal/UDI mode (when AgentView not active). Reuses exact UDI chip paddings, surfaces,
    // borders, and fonts for perfect visual harmony with existing context chips.
    // Clicking a chip replaces the input buffer with the command (user hits Enter to run or edits first).
    // v2: chips are grouped by purpose (git / build / shell) with thin vertical separators in between.
    // To customize: edit the QUICK_COMMAND_CHIP_GROUPS const below.
    // Note: chips use a fallback "lively" resting style (slightly stronger background + brighter border)
    // rather than a true hover state, because true hover requires a per-chip `MouseStateHandle` to be
    // stored on the `Input` struct (in `input.rs`), which is out of this file's scope.
    // Future: per-workspace persistence, true MouseState-driven hover, command-family accent colors,
    // integrate into render_agent_input + classic, dynamic/smart chips (current branch, open file).
    const QUICK_COMMAND_CHIP_GROUPS: &[&[(&'static str, &'static str)]] = &[
        // Group A: git
        &[
            ("git st", "git status"),
            ("git diff", "git diff"),
            ("git log -5", "git log --oneline -n 5"),
            ("git push", "git push"),
        ],
        // Group B: build
        &[
            ("cargo ck", "cargo check"),
            ("cargo clippy", "cargo clippy"),
        ],
        // Group C: shell
        &[("ls -la", "ls -la"), ("clear", "clear")],
    ];

    fn render_quick_command_chips(
        &self,
        appearance: &Appearance,
        _app: &AppContext,
    ) -> Box<dyn Element> {
        let mut row = Flex::row().with_cross_axis_alignment(CrossAxisAlignment::Center);
        let groups = Self::QUICK_COMMAND_CHIP_GROUPS;
        for (group_idx, group) in groups.iter().enumerate() {
            if group_idx > 0 {
                // Visual separator between groups: 1px wide x ~14px tall vertical line.
                row.add_child(Self::render_quick_chip_separator(appearance));
            }
            for &(label, command) in group.iter() {
                row.add_child(Self::render_one_quick_chip(label, command, appearance));
            }
        }
        row.finish()
    }

    fn render_quick_chip_separator(appearance: &Appearance) -> Box<dyn Element> {
        let theme = appearance.theme();
        let line = Rect::new()
            .with_background_color(theme.outline().into())
            .finish();
        let sized = ConstrainedBox::new(line)
            .with_width(1.0)
            .with_height(14.0)
            .finish();
        Container::new(sized).with_horizontal_margin(6.).finish()
    }

    fn render_one_quick_chip(
        label: &'static str,
        command: &'static str,
        appearance: &Appearance,
    ) -> Box<dyn Element> {
        let theme = appearance.theme();
        let font_size = appearance.monospace_font_size() - 1.0;
        let font_family = appearance.monospace_font_family();

        // Light themes made the original chips read as disabled. Use main text and
        // a foreground wash so the row stays visible without looking like primary UI.
        let text_color = blended_colors::text_main(theme, theme.background().into_solid());

        let text = Text::new_inline(label, font_family, font_size)
            .with_color(text_color.into())
            .with_style(warpui::fonts::Properties::default().weight(warpui::fonts::Weight::Bold))
            .with_line_height_ratio(appearance.line_height_ratio())
            .finish();

        // Fallback "lively" resting style (see header comment). Background bumped from 8 -> 12
        // and border bumped from neutral_5 -> neutral_6 so chips read as interactive without
        // needing a real hover state.
        let inner_chip = Container::new(text)
            .with_background(theme.foreground().with_opacity(12))
            .with_border(Border::all(1.0).with_border_color(internal_colors::neutral_6(theme)))
            .with_corner_radius(CornerRadius::with_all(Radius::Pixels(6.0)))
            .with_vertical_padding(spacing::UDI_CHIP_VERTICAL_PADDING)
            .with_horizontal_padding(spacing::UDI_CHIP_HORIZONTAL_PADDING)
            .finish();

        // Destructive accent: 2px error-color left edge (visually layered on outside).
        // Today's chip set has no destructive entries — future-proofs the row.
        let chip = if is_destructive_command(command) {
            Container::new(inner_chip)
                .with_border(
                    Border::left(2.0).with_border_color(crate::ai::blocklist::error_color(theme)),
                )
                .with_margin_right(spacing::UDI_CHIP_MARGIN)
                .finish()
        } else {
            Container::new(inner_chip)
                .with_margin_right(spacing::UDI_CHIP_MARGIN)
                .finish()
        };

        EventHandler::new(chip)
            .on_left_mouse_down(move |ctx, _app, _pos| {
                ctx.dispatch_typed_action(InputAction::InsertQuickCommand(command));
                DispatchEventResult::StopPropagation
            })
            .finish()
    }
}

/// Returns true when `cmd` contains a known destructive shell pattern. Case-insensitive
/// substring match — chips matching these get an error-tinted left edge accent so the row
/// stays future-proof when destructive chips are added.
fn is_destructive_command(cmd: &str) -> bool {
    let lower = cmd.to_ascii_lowercase();
    const DESTRUCTIVE_PATTERNS: &[&str] = &[
        "rm -rf",
        "rm -fr",
        "git push --force",
        "git push -f",
        "git reset --hard",
        "git clean -fd",
        "docker system prune",
        "kubectl delete",
        "drop table",
    ];
    DESTRUCTIVE_PATTERNS.iter().any(|p| lower.contains(p))
}

pub mod styles {
    use pathfinder_color::ColorU;
    use warp_core::ui::theme::WarpTheme;

    pub fn default_border_color(theme: &WarpTheme) -> ColorU {
        theme.outline().into()
    }
}

#[cfg(test)]
mod tests {
    use super::is_destructive_command;

    #[test]
    fn destructive_positive_cases() {
        assert!(is_destructive_command("rm -rf /tmp/foo"));
        assert!(is_destructive_command("git push --force"));
        assert!(is_destructive_command("git reset --hard HEAD~1"));
        assert!(is_destructive_command("DROP TABLE users"));
        assert!(is_destructive_command("kubectl delete pod my-pod"));
    }

    #[test]
    fn destructive_negative_cases() {
        assert!(!is_destructive_command("git status"));
        assert!(!is_destructive_command("ls -la"));
    }
}
