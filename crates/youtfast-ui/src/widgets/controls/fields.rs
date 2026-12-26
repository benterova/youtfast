//! Text entry controls: the styled single-line input and the search field
//! with its embedded search and clear buttons.

use egui::{CornerRadius, CursorIcon, Rect, Response, Sense, Stroke, Ui, pos2, vec2};
use youtfast_i18n::{Locale, gettext as tr};

use crate::widgets::{focus_outline, hover_fade, mix, style_spec};
use youtfast_appearance::icons::Icon;
use youtfast_appearance::theme::{self, Palette};

/// Configuration for [`text_input`].
pub struct TextInputConfig<'a> {
    pub id: egui::Id,
    pub width: f32,
    pub hint: &'a str,
    pub password: bool,
    pub monospace: bool,
    pub char_limit: Option<usize>,
}

/// A polished single-line text input matching the app's surface elevation and
/// focus ring, replacing raw unstyled `egui::TextEdit` boxes.
pub fn text_input(
    ui: &mut Ui,
    palette: &Palette,
    text: &mut String,
    config: TextInputConfig<'_>,
) -> Response {
    let spec = style_spec(ui);
    let height = crate::tablet::target(ui.ctx(), 32.0);
    let width = config.width.min(ui.available_width()).max(60.0);
    let (rect, hover_response) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    let focused = ui.memory(|m| m.has_focus(config.id));
    let focus_t = ui.ctx().animate_bool_with_easing(
        config.id.with("input-focus"),
        focused,
        egui::emath::easing::cubic_out,
    );
    let hover = hover_fade(ui, &hover_response);
    let radius = CornerRadius::same(spec.ctrl_radius);
    let base_fill = if palette.dark {
        mix(palette.window, palette.surface, 0.72)
    } else {
        mix(palette.panel, palette.overlay, 0.7)
    };
    let fill = mix(
        base_fill,
        palette.surface_hover,
        hover * 0.45 + focus_t * 0.35,
    );
    ui.painter().rect_filled(rect, radius, fill);
    let unfocused_border = if spec.sharp_borders {
        palette.outline
    } else {
        palette.outline.gamma_multiply(0.85)
    };
    let border_color = mix(
        unfocused_border,
        mix(palette.text.gamma_multiply(0.45), palette.accent, 0.55),
        focus_t,
    );
    ui.painter().rect_stroke(
        rect,
        radius,
        Stroke::new(1.0 + 0.5 * focus_t, border_color),
        egui::StrokeKind::Inside,
    );
    let inner = rect.shrink2(vec2(10.0, 0.0));
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(inner));
    let mut edit = egui::TextEdit::singleline(text)
        .id(config.id)
        .password(config.password)
        .frame(egui::Frame::NONE)
        .hint_text(egui::RichText::new(config.hint).color(palette.secondary))
        .vertical_align(egui::Align::Center)
        .desired_width(inner.width());
    if config.monospace {
        edit = edit.font(egui::TextStyle::Monospace);
    } else {
        edit = edit.font(theme::regular(13.5));
    }
    if let Some(limit) = config.char_limit {
        edit = edit.char_limit(limit);
    }
    let field = child.add_sized(inner.size(), edit);
    crate::typing::follow(ui, &field, config.password);
    field
}

/// Text edit identity, sizing, and optional embedded submit button.
#[derive(Debug)]
pub struct SearchField<'a> {
    id: egui::Id,
    width: f32,
    return_key: Option<egui::KeyboardShortcut>,
    submit_label: Option<&'a str>,
}

impl<'a> SearchField<'a> {
    /// Creates a search field with a decorative search icon.
    pub fn new(id: egui::Id, width: f32) -> Self {
        Self {
            id,
            width,
            return_key: Some(egui::KeyboardShortcut::new(
                egui::Modifiers::NONE,
                egui::Key::Enter,
            )),
            submit_label: None,
        }
    }

    /// Makes the leading icon a button with a localized accessible name.
    pub fn submit_icon(mut self, label: &'a str) -> Self {
        self.submit_label = Some(label);
        self
    }

    /// Prevents Enter from surrendering text edit focus.
    pub fn keep_focus_on_enter(mut self) -> Self {
        self.return_key = None;
        self
    }
}

/// The search field, the siblings' way: a rounded field with the search
/// icon at its left and a clear button at its right while it has text.
/// Returns the text edit's response (Enter is the caller's to read).
pub fn search_field(
    ui: &mut Ui,
    palette: &Palette,
    text: &mut String,
    hint: &str,
    locale: Locale,
    config: SearchField<'_>,
) -> Response {
    let field = search_field_with_submit(ui, palette, text, hint, locale, config).0;
    crate::keys::focus_filter(ui, &field);
    field
}

/// Returns the text edit response and whether the embedded search button activated.
pub fn search_field_with_submit(
    ui: &mut Ui,
    palette: &Palette,
    text: &mut String,
    hint: &str,
    locale: Locale,
    SearchField {
        id,
        width,
        return_key,
        submit_label,
    }: SearchField<'_>,
) -> (Response, bool) {
    let spec = style_spec(ui);
    let height = crate::tablet::target(ui.ctx(), 36.0);
    let (rect, hover_response) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    let focused = ui.memory(|memory| memory.has_focus(id));
    let focus_t = ui.ctx().animate_bool(id.with("focused"), focused);
    let hover = hover_fade(ui, &hover_response);
    let fill = mix(palette.surface, palette.surface_hover, hover.max(focus_t));
    let radius = CornerRadius::same((height / 2.0) as u8);
    ui.painter().rect_filled(rect, radius, fill);
    let unfocused_border = if spec.sharp_borders {
        palette.outline
    } else {
        palette.outline.gamma_multiply(0.75)
    };
    let border_color = mix(
        unfocused_border,
        mix(palette.text.gamma_multiply(0.5), palette.accent, 0.45),
        focus_t,
    );
    ui.painter().rect_stroke(
        rect,
        radius,
        Stroke::new(1.0 + 0.5 * focus_t, border_color),
        egui::StrokeKind::Inside,
    );
    let clear = !text.is_empty();
    let field_rect = Rect::from_min_max(
        pos2(rect.left() + 36.0, rect.top()),
        pos2(
            rect.right() - if clear { 34.0 } else { 14.0 },
            rect.bottom(),
        ),
    );
    let mut field_ui = ui.new_child(egui::UiBuilder::new().max_rect(field_rect));
    let response = field_ui.add_sized(
        field_rect.size(),
        egui::TextEdit::singleline(text)
            .id(id)
            .return_key(return_key)
            .frame(egui::Frame::NONE)
            .hint_text(egui::RichText::new(hint).color(palette.secondary))
            .font(theme::regular(14.0))
            .vertical_align(egui::Align::Center)
            .desired_width(field_rect.width()),
    );
    crate::typing::follow(ui, &response, false);
    let search_center = pos2(rect.left() + 20.0, rect.center().y);
    let submitted = if let Some(label) = submit_label {
        let button = Rect::from_center_size(
            search_center,
            egui::Vec2::splat(crate::tablet::target(ui.ctx(), 28.0).min(rect.height() - 4.0)),
        );
        let submit = ui.interact(button, id.with("submit"), Sense::click());
        submit.widget_info(|| {
            egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), label)
        });
        paint_search_button(ui, palette, &submit, Icon::Search, 16.0);
        submit.clicked()
    } else {
        Icon::Search
            .image(mix(palette.secondary, palette.text, focus_t), 16.0)
            .paint_at(ui, Rect::from_center_size(search_center, vec2(16.0, 16.0)));
        false
    };
    if clear {
        let button = Rect::from_center_size(
            pos2(rect.right() - 20.0, rect.center().y),
            egui::Vec2::splat(crate::tablet::target(ui.ctx(), 24.0).min(rect.height() - 4.0)),
        );
        let clear_response = ui.interact(button, id.with("clear"), Sense::click());
        clear_response.widget_info(|| {
            egui::WidgetInfo::labeled(
                egui::WidgetType::Button,
                ui.is_enabled(),
                format!("{}: {hint}", tr(locale, "Clear")),
            )
        });
        paint_search_button(ui, palette, &clear_response, Icon::Close, 15.0);
        if clear_response.clicked() {
            text.clear();
            ui.memory_mut(|memory| memory.request_focus(id));
        }
    }
    (response, submitted)
}

fn paint_search_button(ui: &Ui, palette: &Palette, response: &Response, icon: Icon, size: f32) {
    let hover = hover_fade(ui, response);
    let center = response.rect.center();
    let radius = response.rect.width() / 2.0;
    if response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    if hover > 0.0 {
        ui.painter()
            .circle_filled(center, radius, palette.surface_active.gamma_multiply(hover));
    }
    focus_outline(ui, response, CornerRadius::same(radius as u8));
    icon.image(mix(palette.secondary, palette.text, hover), size)
        .paint_at(ui, Rect::from_center_size(center, vec2(size, size)));
}
