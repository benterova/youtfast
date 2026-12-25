//! The top bar: brand, search field with suggestions, and the page buttons.

use super::{
    Action, Align, CornerRadius, Frame, Icon, Key, Layout, Margin, RADIUS, Sense, State, Stroke,
    UiBuilder, View, command_line_id, downloads, notifications, tablet, theme, tr, trf, vec2,
    widgets,
};

/// The top bar: back, forward and refresh, the search field centred (Enter
/// searches or opens a link, Esc leaves it), and the keyboard shortcuts'
/// button at the right.
pub(super) fn top_bar(ui: &mut egui::Ui, state: &mut State, actions: &mut Vec<Action>) {
    let locale = state.settings.language;

    let palette = state.palette;
    let spec = state.applied_interface_style.spec();
    let panel_response = egui::Panel::top("top-bar")
        .exact_size(spec.top_bar_height)
        .resizable(false)
        .show_separator_line(false)
        .frame(
            Frame::new()
                .fill(palette.panel)
                .inner_margin(Margin::symmetric(16, 0)),
        )
        .show(ui, |ui| {
            let bar = ui.max_rect();
            let wide = bar.width() > 760.0;
            ui.scope_builder(
                UiBuilder::new()
                    .max_rect(bar)
                    .layout(Layout::left_to_right(Align::Center)),
                |ui| {
                    if widgets::icon_button(
                        ui,
                        Icon::PanelLeft,
                        20.0,
                        tr(locale, "Sidebar (b)").as_ref(),
                    )
                    .clicked()
                    {
                        actions.push(Action::ToggleSidebar);
                    }
                    if wide && brand_mark(ui, &palette).clicked() {
                        actions.push(Action::Navigate(View::Home));
                    }
                    ui.add_enabled_ui(state.can_go_back, |ui| {
                        if widgets::icon_button(
                            ui,
                            Icon::Back,
                            18.0,
                            tr(
                                locale,
                                if cfg!(target_os = "macos") {
                                    "Back (Cmd+[)"
                                } else {
                                    "Back (Alt+←)"
                                },
                            )
                            .as_ref(),
                        )
                        .clicked()
                        {
                            actions.push(Action::Back);
                        }
                    });
                    ui.add_enabled_ui(state.can_go_forward, |ui| {
                        if widgets::icon_button(
                            ui,
                            Icon::Forward,
                            18.0,
                            tr(
                                locale,
                                if cfg!(target_os = "macos") {
                                    "Forward (Cmd+])"
                                } else {
                                    "Forward (Alt+→)"
                                },
                            )
                            .as_ref(),
                        )
                        .clicked()
                        {
                            actions.push(Action::Forward);
                        }
                    });
                    if widgets::icon_button(
                        ui,
                        Icon::Refresh,
                        18.0,
                        tr(
                            locale,
                            if cfg!(target_os = "macos") {
                                "Refresh page (Cmd+R)"
                            } else {
                                "Refresh page (Ctrl+R)"
                            },
                        )
                        .as_ref(),
                    )
                    .clicked()
                    {
                        actions.push(Action::Refresh);
                    }
                },
            );
            ui.scope_builder(
                UiBuilder::new()
                    .max_rect(bar)
                    .layout(Layout::right_to_left(Align::Center)),
                |ui| {
                    if widgets::icon_button(ui, Icon::User, 20.0, tr(locale, "Account").as_ref())
                        .clicked()
                    {
                        actions.push(Action::Navigate(View::Account));
                    }
                    let cast_button = widgets::icon_button(
                        ui,
                        Icon::Cast,
                        20.0,
                        tr(locale, "Cast to TV").as_ref(),
                    );
                    if state.cast.session.is_some() {
                        ui.painter().circle_filled(
                            cast_button.rect.right_top() + vec2(-5.0, 5.0),
                            3.0,
                            palette.accent,
                        );
                    }
                    if cast_button.clicked() {
                        actions.push(Action::Cast(youtfast_cast::Action::Open));
                    }
                    downloads::top_bar_indicator(ui, state, actions);
                    let alerts_count = state.alerts.len();
                    let bell = widgets::icon_button_lazy(ui, Icon::Bell, 20.0, move || {
                        let count = alerts_count.to_string();
                        trf(
                            locale,
                            "Notifications: {count} new",
                            &[("count", count.as_str())],
                        )
                    });
                    if !state.alerts.is_empty() {
                        ui.painter().circle_filled(
                            bell.rect.right_top() + vec2(-5.0, 5.0),
                            4.0,
                            palette.accent,
                        );
                    }
                    let mut open = state.notifications_popup_open;
                    if bell.clicked() {
                        open = !open;
                        if open {
                            state.downloads_popup_open = false;
                            actions.push(Action::VisitNotifications);
                        } else {
                            egui::Popup::close_all(ui.ctx());
                        }
                    }
                    let nested_open = egui::Popup::is_any_open(ui.ctx());
                    let popup = egui::Popup::menu(&bell)
                        .open_bool(&mut open)
                        .close_behavior(egui::PopupCloseBehavior::IgnoreClicks)
                        .show(|ui| notifications::popup(ui, state, actions));
                    if let Some(popup) = popup
                        && !nested_open
                        && !egui::Popup::is_any_open(ui.ctx())
                        && popup.response.clicked_elsewhere()
                        && !bell.clicked()
                    {
                        open = false;
                    }
                    state.notifications_popup_open = open;
                    if widgets::icon_button(
                        ui,
                        Icon::Info,
                        20.0,
                        tr(locale, "Keyboard shortcuts (? / F1)").as_ref(),
                    )
                    .clicked()
                    {
                        state.keys_open = !state.keys_open;
                    }
                },
            );
            // Room for the sidebar, the brand mark when wide, and the three
            // navigation buttons.
            let left = bar.left() + if wide { 296.0 } else { 160.0 };
            let downloads_shown =
                state.settings.downloads.enabled || !state.downloads.items.is_empty();
            let right = bar.right() - if downloads_shown { 196.0 } else { 156.0 };
            let submit_reserve = if spec.show_search_submit_button {
                44.0
            } else {
                0.0
            };
            let width = (right - left - submit_reserve).clamp(80.0, 560.0);
            let center = egui::pos2((left + right - submit_reserve) / 2.0, bar.center().y);
            let field_rect = egui::Rect::from_center_size(center, vec2(width, 36.0));
            ui.scope_builder(
                UiBuilder::new()
                    .max_rect(field_rect)
                    .layout(Layout::left_to_right(Align::Center)),
                |ui| {
                    let submit_label = tr(locale, "Search (Enter)");
                    let mut search = widgets::SearchField::new(command_line_id(), width);
                    if !spec.show_search_submit_button {
                        search = search.submit_icon(submit_label.as_ref());
                    }
                    let usual = keep_focus(ui.ctx());
                    let (field, clicked_submit) = widgets::search_field_with_submit(
                        ui,
                        &palette,
                        &mut state.query,
                        tr(locale, "Search or paste a link").as_ref(),
                        locale,
                        search,
                    );
                    release_focus(ui.ctx(), usual);
                    if field.changed() {
                        state.suggestions.clear();
                        state.suggestion_cursor = None;
                    }
                    if field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                        if let Some(text) = state
                            .suggestion_cursor
                            .and_then(|at| state.suggestions.get(at))
                        {
                            state.query = text.clone();
                        }
                        actions.push(Action::Search(state.query.clone()));
                    } else if clicked_submit {
                        actions.push(Action::Search(state.query.clone()));
                    }
                    suggestions(ui, state, &field, field_rect, actions);
                },
            );
            if spec.show_search_submit_button {
                let button = egui::Rect::from_center_size(
                    egui::pos2(field_rect.right() + 24.0, bar.center().y),
                    vec2(36.0, 36.0),
                );
                ui.scope_builder(
                    UiBuilder::new()
                        .max_rect(button)
                        .layout(Layout::left_to_right(Align::Center)),
                    |ui| {
                        if search_submit_button(ui, &palette, tr(locale, "Search (Enter)").as_ref())
                            .clicked()
                        {
                            actions.push(Action::Search(state.query.clone()));
                        }
                    },
                );
            }
        });
    if spec.hairline_dividers {
        let rect = panel_response.response.rect;
        ui.painter().hline(
            rect.left()..=rect.right(),
            rect.bottom() - 0.5,
            Stroke::new(1.0, widgets::hairline_color(&palette)),
        );
    }
}

/// Brand mark in the top bar: YouTFast's circular fast-forward emblem beside the wordmark.
pub(super) fn brand_mark(
    ui: &mut egui::Ui,
    palette: &youtfast_appearance::theme::Palette,
) -> egui::Response {
    const BRAND_PURPLE: egui::Color32 = egui::Color32::from_rgb(0x8f, 0x6b, 0xff);
    const BRAND_INK: egui::Color32 = egui::Color32::from_rgb(0x0b, 0x0e, 0x0c);

    let galley =
        ui.painter()
            .layout_no_wrap("YouTFast".to_owned(), theme::bold(17.0), palette.text);
    let badge_d = 18.0;
    let gap = 6.0;
    let pad_x = 4.0;
    let total = vec2(pad_x * 2.0 + badge_d + gap + galley.size().x, 32.0);
    let (rect, response) = ui.allocate_exact_size(total, Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, "YouTFast"));
    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let hover = widgets::hover_fade(ui, &response);
    if hover > 0.0 {
        ui.painter().rect_filled(
            rect,
            CornerRadius::same(RADIUS),
            palette.surface_hover.gamma_multiply(hover * 0.7),
        );
    }
    widgets::focus_outline(ui, &response, CornerRadius::same(RADIUS));
    let center = egui::pos2(rect.left() + pad_x + badge_d / 2.0, rect.center().y);
    let radius = badge_d / 2.0;
    let painter = ui.painter();
    painter.circle_filled(center, radius, BRAND_PURPLE);
    // Double fast-forward triangles matching packaging/icons/youtfast-small.svg.
    let s = badge_d / 128.0;
    let pt =
        |x: f32, y: f32| egui::pos2(center.x + (x - 64.0 + 3.0) * s, center.y + (y - 64.0) * s);
    for (x0, x1) in [(30.0, 60.0), (62.0, 92.0)] {
        painter.add(egui::Shape::convex_polygon(
            vec![pt(x0, 42.0), pt(x1, 64.0), pt(x0, 86.0)],
            BRAND_INK,
            Stroke::NONE,
        ));
    }
    painter.galley(
        egui::pos2(
            center.x + radius + gap,
            rect.center().y - galley.size().y / 2.0,
        ),
        galley,
        palette.text,
    );
    response
}

/// Circular pill search button beside the search input.
pub(super) fn search_submit_button(
    ui: &mut egui::Ui,
    palette: &youtfast_appearance::theme::Palette,
    hint: &str,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(36.0, 36.0), Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, hint));
    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let hover = widgets::hover_fade(ui, &response);
    let press = widgets::press_fade(ui, &response);
    let fill = widgets::mix(
        widgets::mix(palette.surface, palette.surface_hover, hover),
        palette.surface_active,
        press,
    );
    let painter = ui.painter();
    painter.circle_filled(rect.center(), 18.0, fill);
    painter.circle_stroke(
        rect.center(),
        18.0,
        Stroke::new(1.0, palette.outline.gamma_multiply(0.75)),
    );
    widgets::focus_outline(ui, &response, CornerRadius::same(18));
    Icon::Search
        .image(widgets::mix(palette.secondary, palette.text, hover), 18.0)
        .paint_at(
            ui,
            egui::Rect::from_center_size(rect.center(), vec2(18.0, 18.0)),
        );
    response.on_hover_text(hint)
}

fn list_id() -> egui::Id {
    egui::Id::new("search-suggestions")
}

/// Call before the search field is drawn, and [`release_focus`] after it. A press on the open list of suggestions
/// must not take the focus from the field: the list would close, and the on-screen keyboard with it, before the
/// finger lifts, so the tap would reach nothing.
pub(super) fn keep_focus(ctx: &egui::Context) -> egui::SurrenderFocusOn {
    let shown = ctx
        .data(|data| data.get_temp::<(u64, egui::Rect)>(list_id()))
        .filter(|(frame, _)| frame + 1 >= ctx.cumulative_frame_nr())
        .map(|(_, rect)| rect);
    let on_list = shown.is_some_and(|rect| {
        ctx.input(|input| {
            let pointer = &input.pointer;
            (pointer.any_down() || pointer.any_released())
                && pointer
                    .press_origin()
                    .or(pointer.interact_pos())
                    .is_some_and(|at| rect.contains(at))
        })
    });
    ctx.options_mut(|options| {
        let usual = options.input_options.surrender_focus_on;
        if on_list {
            options.input_options.surrender_focus_on = egui::SurrenderFocusOn::Never;
        }
        usual
    })
}

pub(super) fn release_focus(ctx: &egui::Context, usual: egui::SurrenderFocusOn) {
    ctx.options_mut(|options| options.input_options.surrender_focus_on = usual);
}

/// YouTube's suggestions under the search field while it is focused; ↑/↓
/// pick one for Enter, a click or a tap searches it. The list ends above the
/// on-screen keyboard and scrolls when it has more.
pub(super) fn suggestions(
    ui: &mut egui::Ui,
    state: &mut State,
    field: &egui::Response,
    field_rect: egui::Rect,
    actions: &mut Vec<Action>,
) {
    if state.suggestions.is_empty() || state.query.trim().is_empty() || !field.has_focus() {
        return;
    }
    let (down, up) = ui.input(|input| {
        (
            input.key_pressed(Key::ArrowDown),
            input.key_pressed(Key::ArrowUp),
        )
    });
    let last = state.suggestions.len() - 1;
    if down {
        state.suggestion_cursor = Some(state.suggestion_cursor.map_or(0, |at| (at + 1).min(last)));
    }
    if up {
        state.suggestion_cursor = state.suggestion_cursor.and_then(|at| at.checked_sub(1));
    }
    let palette = state.palette;
    let top = field_rect.bottom() + 4.0;
    // The frame's margins and a gap below it.
    let room = (ui.ctx().content_rect().bottom() - top - 12.0 - 6.0).max(60.0);
    let mut chosen = None;
    let area = egui::Area::new(list_id().with("area"))
        .order(egui::Order::Foreground)
        .fixed_pos(egui::pos2(field_rect.left(), top))
        .show(ui.ctx(), |ui| {
            Frame::new()
                .fill(palette.overlay)
                .stroke(Stroke::new(1.0, palette.outline))
                .corner_radius(CornerRadius::same(RADIUS + 4))
                .inner_margin(Margin::same(6))
                .shadow(ui.visuals().popup_shadow)
                .show(ui, |ui| {
                    let row_width = (field_rect.width() - 12.0).max(40.0);
                    ui.set_width(row_width);
                    ui.spacing_mut().item_spacing.y = 2.0;
                    egui::ScrollArea::vertical()
                        .id_salt(&state.query)
                        .max_height(room)
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            for (index, text) in state.suggestions.iter().enumerate() {
                                let (rect, response) = ui.allocate_exact_size(
                                    vec2(row_width, tablet::target(ui.ctx(), 34.0)),
                                    Sense::click(),
                                );
                                let selected = state.suggestion_cursor == Some(index);
                                let hover = widgets::hover_fade(ui, &response);
                                if selected || hover > 0.0 {
                                    let fill = if selected {
                                        palette.surface_active
                                    } else {
                                        palette.surface_hover.gamma_multiply(hover)
                                    };
                                    ui.painter().rect_filled(
                                        rect,
                                        CornerRadius::same(theme::RADIUS_SMALL + 2),
                                        fill,
                                    );
                                }
                                let icon = egui::Rect::from_center_size(
                                    egui::pos2(rect.left() + 14.0, rect.center().y),
                                    vec2(14.0, 14.0),
                                );
                                Icon::Search
                                    .image(
                                        widgets::mix(palette.secondary, palette.text, hover),
                                        14.0,
                                    )
                                    .paint_at(ui, icon);
                                ui.painter().text(
                                    egui::pos2(rect.left() + 34.0, rect.center().y),
                                    egui::Align2::LEFT_CENTER,
                                    text,
                                    theme::regular(14.0),
                                    palette.text,
                                );
                                if response
                                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                                    .clicked()
                                {
                                    chosen = Some(text.clone());
                                }
                            }
                        });
                });
        });
    let frame = ui.ctx().cumulative_frame_nr();
    ui.ctx()
        .data_mut(|data| data.insert_temp(list_id(), (frame, area.response.rect)));
    if let Some(text) = chosen {
        state.tablet.more = false;
        state.query.clone_from(&text);
        state.suggestions.clear();
        state.suggestion_cursor = None;
        // The keyboard goes away with the focus.
        field.surrender_focus();
        actions.push(Action::Search(text));
    }
}
