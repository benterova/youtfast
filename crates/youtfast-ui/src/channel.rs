//! A channel's page, YouTube's way: the header (round avatar, the name,
//! the numbers, Subscribe), the underlined tab bar with the channel's own
//! search at its right, and the tab: a grid of video cards, playlist rows,
//! or the About cards.

use egui::{RichText, Sense, Ui, pos2, vec2};
use youtfast_i18n::{Locale, format as trf, gettext as tr};

use super::{results, widgets};
use youtfast_app::Action;
use youtfast_app::State;
use youtfast_appearance::theme;
use youtfast_core::model::{Channel, ChannelAbout, ChannelHeader, ChannelTab, Fetch, Listing};
use youtfast_core::util;

/// The smallest a video card gets before the grid drops a column.
const CARD_WIDTH: f32 = 280.0;
/// The space between cards, rows and the page's parts.
const GAP: f32 = 8.0;
/// The widest the About cards read well.
const ABOUT_WIDTH: f32 = 720.0;

/// The tabs in the order they show, given what the header knows. Before
/// the header arrives, Shorts and Live cannot be known to exist. An active
/// search keeps its entry at the end.
pub fn tabs(header: Option<&ChannelHeader>, active: &ChannelTab) -> Vec<ChannelTab> {
    let mut tabs = vec![ChannelTab::Videos];
    if let Some(header) = header {
        if header.has_shorts {
            tabs.push(ChannelTab::Shorts);
        }
        if header.has_live {
            tabs.push(ChannelTab::Live);
        }
    }
    tabs.push(ChannelTab::Playlists);
    tabs.push(ChannelTab::About);
    if let ChannelTab::Search(query) = active {
        tabs.push(ChannelTab::Search(query.clone()));
    }
    tabs
}

/// The tab `step` over `visible` from `current`, wrapping around.
pub fn cycle_tab(visible: &[ChannelTab], current: &ChannelTab, step: isize) -> ChannelTab {
    let index = visible
        .iter()
        .position(|tab| same_kind(tab, current))
        .unwrap_or(0);
    let len = visible.len() as isize;
    let next = (index as isize + step).rem_euclid(len);
    // An active Search's entry already carries its query.
    visible[next as usize].clone()
}

/// Two tabs are the same line item when they are the same kind.
fn same_kind(a: &ChannelTab, b: &ChannelTab) -> bool {
    matches!(
        (a, b),
        (ChannelTab::Videos, ChannelTab::Videos)
            | (ChannelTab::Shorts, ChannelTab::Shorts)
            | (ChannelTab::Live, ChannelTab::Live)
            | (ChannelTab::Playlists, ChannelTab::Playlists)
            | (ChannelTab::About, ChannelTab::About)
            | (ChannelTab::Search(_), ChannelTab::Search(_))
    )
}

/// Centred object-fit: cover, preserving the source image's aspect ratio.
fn banner_uv(image: egui::Vec2, target: egui::Vec2) -> egui::Rect {
    let scale = (target.x / image.x).max(target.y / image.y);
    let visible = target / (image * scale);
    egui::Rect::from_center_size(egui::pos2(0.5, 0.5), visible)
}

pub fn show(ui: &mut Ui, state: &State, channel: &Channel, actions: &mut Vec<Action>) {
    let locale = state.settings.language;

    results::panel(ui, |ui| {
        if !state.page_videos.items().is_empty()
            && !matches!(state.channel_tab, ChannelTab::About | ChannelTab::Playlists)
        {
            results::selection_bar(ui, state, actions);
        }
        egui::ScrollArea::vertical()
            .auto_shrink(false)
            .show(ui, |ui| {
                if let Some(url) = state
                    .channel_header
                    .as_ref()
                    .and_then(|header| header.banner.as_deref())
                {
                    let width = ui.available_width();
                    let height = (width / 6.0).clamp(80.0, 200.0);
                    let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
                    let mut image = youtfast_app::images::remote(ui, url);
                    if let Ok(texture) = image.load_for_size(ui.ctx(), rect.size())
                        && let Some(size) = texture.size()
                    {
                        image = image.uv(banner_uv(size, rect.size()));
                    }
                    image
                        .fit_to_exact_size(rect.size())
                        .corner_radius(egui::CornerRadius::same(theme::RADIUS))
                        .paint_at(ui, rect);
                    ui.add_space(16.0);
                }
                header(ui, state, channel, actions);
                ui.add_space(16.0);
                tab_bar(ui, state, actions);
                ui.add_space(16.0);
                let has_videos = !state.page_videos.items().is_empty();
                if matches!(
                    state.channel_tab,
                    ChannelTab::Videos | ChannelTab::Shorts | ChannelTab::Live
                ) {
                    ui.horizontal_wrapped(|ui| {
                        for &order in youtfast_youtube::innertube::ChannelOrder::ALL {
                            if widgets::chip(
                                ui,
                                &state.palette,
                                tr(locale, order.label()).as_ref(),
                                state.channel_order == order,
                            )
                            .clicked()
                            {
                                actions.push(Action::SetChannelOrder(order));
                            }
                        }
                        if has_videos {
                            results::select_toggle(ui, state, actions);
                        }
                        if matches!(state.channel_tab, ChannelTab::Videos) {
                            crate::downloads::download_all_button(
                                ui,
                                state,
                                state.page_videos.items(),
                                actions,
                            );
                        }
                    });
                    ui.add_space(12.0);
                } else if matches!(state.channel_tab, ChannelTab::Search(_)) && has_videos {
                    ui.horizontal(|ui| {
                        results::select_toggle(ui, state, actions);
                    });
                    ui.add_space(12.0);
                }
                match &state.channel_tab {
                    ChannelTab::About => about(ui, state, actions),
                    ChannelTab::Playlists => playlists(ui, state, actions),
                    tab => videos(ui, state, tab, actions),
                }
            });
    });
}

/// The header: the round avatar, the name in bold, the handle and the
/// numbers in secondary, and Subscribe as the primary pill.
fn header(ui: &mut Ui, state: &State, channel: &Channel, actions: &mut Vec<Action>) {
    let locale = state.settings.language;

    let palette = &state.palette;
    let header = state.channel_header.as_ref();
    let title = header
        .map(|header| header.name.clone())
        .or_else(|| (!channel.name.is_empty()).then(|| channel.name.clone()))
        .unwrap_or_else(|| tr(locale, "Loading…").into_owned());
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(vec2(80.0, 80.0), Sense::hover());
        let avatar = header
            .and_then(|header| header.avatar.as_deref())
            .or(channel.avatar.as_deref());
        widgets::avatar(ui, palette, avatar, &title, rect);
        ui.add_space(8.0);
        ui.vertical(|ui| {
            ui.label(
                RichText::new(&title)
                    .font(theme::bold(24.0))
                    .color(palette.text),
            );
            if let Some(header) = header {
                let mut parts = Vec::new();
                if let Some(handle) = &header.handle {
                    parts.push(handle.clone());
                }
                if let Some(subscribers) = header.subscribers {
                    parts.push(widgets::compact_count_label(
                        subscribers,
                        "{count} subscriber",
                        "{count} subscribers",
                        locale,
                    ));
                }
                if let Some(videos) = header.videos {
                    parts.push(widgets::compact_count_label(
                        videos,
                        "{count} video",
                        "{count} videos",
                        locale,
                    ));
                }
                if !parts.is_empty() {
                    ui.label(
                        RichText::new(parts.join(" · "))
                            .font(theme::regular(14.0))
                            .color(palette.secondary),
                    );
                }
            }
            if channel.id.starts_with("UC") && !channel.name.is_empty() {
                ui.add_space(4.0);
                widgets::subscribe(ui, state, channel, widgets::ButtonStyle::Primary, actions);
            }
        });
    });
}

/// The tab's name in the bar.
fn tab_label(tab: &ChannelTab, locale: Locale) -> String {
    match tab {
        ChannelTab::Videos => tr(locale, "Videos").into_owned(),
        ChannelTab::Shorts => tr(locale, "Shorts").into_owned(),
        ChannelTab::Live => tr(locale, "Live").into_owned(),
        ChannelTab::Playlists => tr(locale, "Playlists").into_owned(),
        ChannelTab::About => tr(locale, "About").into_owned(),
        ChannelTab::Search(query) => {
            let mut short: String = query.chars().take(24).collect();
            if query.chars().count() > 24 {
                short.push('…');
            }
            trf(locale, "Search: {query}", &[("query", &short)])
        }
    }
}

/// YouTube's tab bar: the names in medium, the current one in `text` over
/// a 2 px underline, the others in `secondary`; a hairline under the bar;
/// the channel's own search at its right.
fn tab_bar(ui: &mut Ui, state: &State, actions: &mut Vec<Action>) {
    let locale = state.settings.language;

    let palette = &state.palette;
    let height = 40.0;
    let bar = ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 24.0;
        for tab in tabs(state.channel_header.as_ref(), &state.channel_tab) {
            let current = same_kind(&tab, &state.channel_tab);
            let galley = ui.painter().layout_no_wrap(
                tab_label(&tab, locale),
                theme::medium(15.0),
                palette.text,
            );
            let (rect, response) =
                ui.allocate_exact_size(vec2(galley.size().x, height), Sense::click());
            response.widget_info(|| {
                egui::WidgetInfo::labeled(
                    egui::WidgetType::Button,
                    ui.is_enabled(),
                    tab_label(&tab, locale),
                )
            });
            if response.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            let color = if current || response.hovered() {
                palette.text
            } else {
                palette.secondary
            };
            let text_at = pos2(rect.left(), rect.center().y - galley.size().y / 2.0);
            ui.painter()
                .galley_with_override_text_color(text_at, galley, color);
            if current {
                let underline = egui::Rect::from_min_max(
                    pos2(rect.left(), rect.bottom() - 2.0),
                    rect.right_bottom(),
                );
                ui.painter().rect_filled(underline, 1.0, palette.text);
            }
            widgets::focus_outline(ui, &response, egui::CornerRadius::same(4));
            if response.clicked() {
                actions.push(Action::SetChannelTab(tab));
            }
        }
    });
    let rect = bar.response.rect;
    ui.painter().hline(
        rect.left()..=rect.right(),
        rect.bottom(),
        egui::Stroke::new(1.0, palette.outline),
    );
    channel_search(ui, state, actions);
}

/// The field that searches this channel: Enter opens the Search tab.
fn channel_search(ui: &mut Ui, state: &State, actions: &mut Vec<Action>) {
    let locale = state.settings.language;

    let mut query = state.channel_query.clone();
    let field = widgets::search_field(
        ui,
        &state.palette,
        &mut query,
        tr(locale, "Search this channel").as_ref(),
        locale,
        widgets::SearchField::new(
            egui::Id::new("channel search"),
            240.0_f32.min(ui.available_width()),
        ),
    );
    // The clear button edits the text without the field's `changed`.
    if query != state.channel_query {
        actions.push(Action::SetChannelQuery(query.clone()));
    }
    if field.lost_focus()
        && ui.input(|input| input.key_pressed(egui::Key::Enter))
        && !query.trim().is_empty()
    {
        actions.push(Action::SetChannelTab(ChannelTab::Search(
            query.trim().to_owned(),
        )));
    }
}

/// A video tab: Videos, Shorts, Live, or search results — a grid of
/// cards with the cursor, paging as the last card scrolls into view.
fn videos(ui: &mut Ui, state: &State, tab: &ChannelTab, actions: &mut Vec<Action>) {
    let locale = state.settings.language;

    let what = match tab {
        ChannelTab::Videos => "videos",
        ChannelTab::Shorts => "shorts",
        ChannelTab::Live => "live streams",
        ChannelTab::Search(_) => "results",
        _ => unreachable!(),
    };
    match &state.page_videos {
        Listing::Idle => {}
        Listing::Loading => results::loading_content(ui, state, what),
        Listing::Failed(error) => results::failed(ui, state, error, actions),
        Listing::Ready(videos) if videos.is_empty() => match tab {
            ChannelTab::Search(query) => results::empty(
                ui,
                state,
                tr(locale, "No results").as_ref(),
                &trf(
                    locale,
                    "No video on this channel matches “{query}”",
                    &[("query", query)],
                ),
            ),
            _ => results::empty(
                ui,
                state,
                &trf(
                    locale,
                    "No content in {tab}",
                    &[("tab", tr(locale, what).as_ref())],
                ),
                tr(locale, "This channel has not posted anything here yet").as_ref(),
            ),
        },
        Listing::Ready(videos) => {
            let (columns, width) = widgets::grid_columns(ui.available_width(), CARD_WIDTH, GAP, 5);
            results::grid(ui, state, columns, Vec::new());
            let row_height = widgets::video_card_height(ui, width);
            let row_count = videos.len().div_ceil(columns);
            let selected_row = state.cursor_moved.then_some(state.cursor / columns);
            results::virtual_rows(ui, row_height, row_count, selected_row, |ui, row| {
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = GAP;
                    let start = row * columns;
                    let end = (start + columns).min(videos.len());
                    for (offset, video) in videos[start..end].iter().enumerate() {
                        let index = start + offset;
                        let selected = state.is_cursor(index);
                        let watched = widgets::watched(state, video);
                        let response =
                            widgets::video_card(ui, state, video, watched, selected, width, locale);
                        if selected && state.cursor_moved {
                            response.clone().scroll_to_me(None);
                        }
                        // The last card visible asks for the next page.
                        if index == videos.len() - 1 && ui.is_rect_visible(response.rect) {
                            actions.push(Action::PrefetchMore);
                        }
                        widgets::video_interactions_at(
                            ui,
                            &response,
                            state,
                            video,
                            Some(index),
                            actions,
                        );
                    }
                });
            });
            ui.add_space(GAP);
            more_row(ui, state, actions);
        }
    }
}

/// The tab's paged list's tail: the page on its way, Retry, or Load more.
fn more_row(ui: &mut Ui, state: &State, actions: &mut Vec<Action>) {
    widgets::more_row(
        ui,
        state,
        &state.page_more_state,
        state.page_more.is_some(),
        actions,
    );
}

/// The playlists tab: rows of thumbnail, name, `N videos`.
fn playlists(ui: &mut Ui, state: &State, actions: &mut Vec<Action>) {
    let locale = state.settings.language;

    match &state.page_playlists {
        Listing::Idle => {}
        Listing::Loading => results::loading_content(ui, state, "playlists"),
        Listing::Failed(error) => results::failed(ui, state, error, actions),
        Listing::Ready(playlists) if playlists.is_empty() => results::empty(
            ui,
            state,
            tr(locale, "No playlists").as_ref(),
            tr(locale, "This channel has no public playlists").as_ref(),
        ),
        Listing::Ready(playlists) => {
            results::virtual_rows(
                ui,
                106.0,
                playlists.len(),
                state.cursor_moved.then_some(state.cursor),
                |ui, index| {
                    let playlist = &playlists[index];
                    let selected = state.is_cursor(index);
                    let response = widgets::playlist_row(
                        ui,
                        &state.palette,
                        playlist,
                        selected,
                        false,
                        locale,
                    );
                    if selected && state.cursor_moved {
                        response.clone().scroll_to_me(None);
                    }
                    if index == playlists.len() - 1 && ui.is_rect_visible(response.rect) {
                        actions.push(Action::PrefetchMore);
                    }
                    if response.clicked() {
                        actions.push(Action::OpenPlaylist {
                            id: playlist.id.clone(),
                            name: playlist.name.clone(),
                        });
                    }
                },
            );
            ui.add_space(GAP);
            more_row(ui, state, actions);
        }
    }
}

/// The About tab: the description, the links and the details, each a card
/// under its heading.
fn about(ui: &mut Ui, state: &State, actions: &mut Vec<Action>) {
    match &state.channel_about {
        Fetch::Idle => {}
        Fetch::Loading => results::loading_content(ui, state, "channel information"),
        Fetch::Failed(error) => results::failed(ui, state, error, actions),
        Fetch::Ready(about) => {
            // set_max_width also widens: a narrow window would cut
            // the text off at its edge instead of wrapping it.
            ui.set_max_width(ABOUT_WIDTH.min(ui.available_width()));
            about_cards(ui, state, about, actions);
        }
    }
}

/// A label in secondary and its value in text, one line of a card's grid.
fn detail(ui: &mut Ui, state: &State, label: &'static str, value: &str) {
    let locale = state.settings.language;

    ui.label(
        RichText::new(tr(locale, label).as_ref())
            .font(theme::regular(14.0))
            .color(state.palette.secondary),
    );
    ui.label(
        RichText::new(value)
            .font(theme::regular(14.0))
            .color(state.palette.text),
    );
    ui.end_row();
}

/// Description, Links and More info, YouTube's About in cards.
fn about_cards(ui: &mut Ui, state: &State, about: &ChannelAbout, actions: &mut Vec<Action>) {
    let locale = state.settings.language;

    let palette = &state.palette;
    let header = &state.channel_header;
    if !about.description.is_empty() {
        widgets::section(
            ui,
            palette,
            tr(locale, "Description").as_ref(),
            None,
            |ui| {
                widgets::card(ui, palette, |ui| {
                    ui.label(
                        RichText::new(&about.description)
                            .font(theme::regular(14.0))
                            .color(palette.text),
                    );
                });
            },
        );
        ui.add_space(24.0);
    }
    if !about.links.is_empty() {
        widgets::section(ui, palette, tr(locale, "Links").as_ref(), None, |ui| {
            widgets::card(ui, palette, |ui| {
                egui::Grid::new("channel links")
                    .num_columns(2)
                    .spacing(vec2(24.0, GAP))
                    .show(ui, |ui| {
                        for (title, url) in &about.links {
                            ui.label(
                                RichText::new(title)
                                    .font(theme::regular(14.0))
                                    .color(palette.secondary),
                            );
                            let link = ui.link(
                                RichText::new(url)
                                    .font(theme::regular(14.0))
                                    .color(palette.blue),
                            );
                            if link.clicked() {
                                actions.push(Action::OpenUrl(url.clone()));
                            }
                            ui.end_row();
                        }
                    });
            });
        });
        ui.add_space(24.0);
    }
    widgets::section(ui, palette, tr(locale, "More info").as_ref(), None, |ui| {
        widgets::card(ui, palette, |ui| {
            egui::Grid::new("channel details")
                .num_columns(2)
                .spacing(vec2(24.0, GAP))
                .show(ui, |ui| {
                    if let Some(handle) = header.as_ref().and_then(|header| header.handle.clone()) {
                        detail(ui, state, "Handle", &handle);
                    }
                    let subscribers = about
                        .subscribers
                        .or_else(|| header.as_ref().and_then(|header| header.subscribers));
                    if let Some(count) = subscribers {
                        detail(ui, state, "Subscribers", &util::compact(count));
                    }
                    let videos = about
                        .videos
                        .or_else(|| header.as_ref().and_then(|header| header.videos));
                    if let Some(count) = videos {
                        detail(ui, state, "Videos", &util::compact(count));
                    }
                    if let Some(views) = about.views {
                        detail(ui, state, "Views", &util::thousands(views));
                    }
                    if let Some(created) = &about.created {
                        detail(ui, state, "Joined", created);
                    }
                    if let Some(country) = &about.country {
                        detail(ui, state, "Country", country);
                    }
                    detail(ui, state, "Address", &about.url);
                });
        });
    });
}

#[cfg(test)]
mod tests;
