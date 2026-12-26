//! Notices shown as toasts at the bottom right.

use super::{
    Action, CornerRadius, Frame, Icon, Margin, RichText, State, Stroke, View, player, theme, tr,
    vec2, widgets,
};

/// The last notice as a toast at the bottom right: an icon (the alert one
/// for a failure), the text, and a button that dismisses it.
pub(super) fn notice_toast(ctx: &egui::Context, state: &State, actions: &mut Vec<Action>) {
    let locale = state.settings.language;

    let reveal = ctx.animate_bool_with_easing(
        egui::Id::new("notice-visible"),
        state.notice.is_some(),
        egui::emath::easing::cubic_out,
    );
    let Some(notice) = &state.notice else {
        return;
    };
    let palette = &state.palette;
    let spec = state.applied_interface_style.spec();
    let is_error = notice.starts_with("Could not");
    let (icon, tint, border) = if is_error {
        (Icon::Alert, palette.red, palette.red.gamma_multiply(0.55))
    } else {
        (Icon::Info, palette.secondary, palette.outline)
    };
    let lift = player::mini_rect(ctx).map_or(0.0, |rect| {
        let screen = ctx.content_rect();
        if rect.right() > screen.right() - 400.0 && rect.bottom() > screen.bottom() - 160.0 {
            (screen.bottom() - rect.top() - 8.0).max(0.0)
        } else {
            0.0
        }
    });
    egui::Area::new(egui::Id::new("notice"))
        .order(egui::Order::Foreground)
        .anchor(
            egui::Align2::RIGHT_BOTTOM,
            vec2(-20.0, -20.0 - lift + 12.0 * (1.0 - reveal)),
        )
        .show(ctx, |ui| {
            Frame::new()
                .fill(palette.overlay)
                .stroke(Stroke::new(1.0, border))
                .corner_radius(CornerRadius::same(spec.card_radius))
                .inner_margin(Margin::symmetric(14, 10))
                .shadow(ui.visuals().popup_shadow)
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.add(icon.image(tint, 18.0));
                        ui.add_space(4.0);
                        ui.vertical(|ui| {
                            ui.set_max_width(320.0);
                            ui.add(
                                egui::Label::new(
                                    RichText::new(youtfast_i18n::message(locale, notice).as_ref())
                                        .font(theme::medium(13.5))
                                        .color(palette.text),
                                )
                                .wrap(),
                            );
                        });
                        let ended = state
                            .cast
                            .ended
                            .as_ref()
                            .map(youtfast_app::cast::Ended::notice);
                        if let Some((text, button)) = ended
                            && text == notice
                            && widgets::button(
                                ui,
                                &widgets::on_card(palette),
                                tr(locale, button).as_ref(),
                                widgets::ButtonStyle::Primary,
                            )
                            .clicked()
                        {
                            actions.push(Action::CastEnded);
                        }
                        match &state.update {
                            youtfast_desktop::updater::UpdateState::Available(release)
                                if matches!(
                                    notice.as_str(),
                                    "A new version of YouTFast is available."
                                        | "A new major version of YouTFast is available."
                                ) =>
                            {
                                let raised = widgets::on_card(palette);
                                if release.can_self_update()
                                    && widgets::button(
                                        ui,
                                        &raised,
                                        tr(locale, "Update now").as_ref(),
                                        widgets::ButtonStyle::Primary,
                                    )
                                    .clicked()
                                {
                                    actions.push(Action::InstallUpdate);
                                }
                                if state.view != View::Settings
                                    && widgets::button(
                                        ui,
                                        &raised,
                                        tr(locale, "About").as_ref(),
                                        if release.can_self_update() {
                                            widgets::ButtonStyle::Normal
                                        } else {
                                            widgets::ButtonStyle::Primary
                                        },
                                    )
                                    .clicked()
                                {
                                    actions.push(Action::Navigate(View::Settings));
                                }
                            }
                            youtfast_desktop::updater::UpdateState::Installed { .. }
                                if matches!(
                                    notice.as_str(),
                                    "Update installed. Restart YouTFast to use the new version."
                                        | "Update ready. Restart YouTFast to finish installing."
                                ) =>
                            {
                                let raised = widgets::on_card(palette);
                                if widgets::button(
                                    ui,
                                    &raised,
                                    tr(locale, "Restart now").as_ref(),
                                    widgets::ButtonStyle::Primary,
                                )
                                .clicked()
                                {
                                    actions.push(Action::RestartToUpdate);
                                }
                            }
                            _ => {}
                        }
                        if widgets::icon_button(ui, Icon::Close, 16.0, tr(locale, "Close").as_ref())
                            .clicked()
                        {
                            actions.push(Action::DismissNotice);
                        }
                    });
                });
        });
}
