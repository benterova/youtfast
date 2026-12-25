//! Lists of videos as rows on a page: search results, and every other
//! page that shows videos (the feed, Watch later, liked videos, a
//! playlist, a channel). Each list carries its loading, empty and failed
//! states in its place. Also the page frame the list pages share: the
//! page padding and the bold page title.

use egui::{Align, CornerRadius, Layout, RichText, Stroke, Ui, vec2};
use youtfast_i18n::{format as trf, gettext as tr};

use super::{motion, widgets};
use youtfast_app::Action;
use youtfast_app::State;
use youtfast_appearance::icons::Icon;
use youtfast_appearance::theme;
use youtfast_core::model::{Listing, Video, View};

// Keys run before layout. Use the previous frame's column count, including
// partial rows at the end of each date group in Home.
#[derive(Clone)]
struct Grid {
    frame: u64,
    view: View,
    columns: usize,
    groups: Vec<usize>,
}

pub(crate) fn grid(ui: &Ui, state: &State, columns: usize, groups: Vec<usize>) {
    let grid = Grid {
        frame: ui.ctx().cumulative_frame_nr(),
        view: state.view,
        columns: columns.max(1),
        groups,
    };
    ui.data_mut(|data| data.insert_temp(egui::Id::new("listing grid"), grid));
}

impl Grid {
    fn step(&self, cursor: usize, count: usize, key: egui::Key) -> usize {
        let i = self.groups.partition_point(|&start| start <= cursor);
        let start = i.checked_sub(1).map_or(0, |n| self.groups[n]);
        let end = self.groups.get(i).copied().unwrap_or(count).min(count);
        let column = (cursor - start) % self.columns;
        let left = cursor - column;
        let right = (left + self.columns).min(end);
        match key {
            egui::Key::H | egui::Key::ArrowLeft => cursor.saturating_sub(1).max(left),
            egui::Key::L | egui::Key::ArrowRight => (cursor + 1).min(right - 1),
            egui::Key::J if right < count => {
                let limit = self
                    .groups
                    .get(i + usize::from(right == end))
                    .copied()
                    .unwrap_or(count);
                (right + column).min(limit.min(count) - 1)
            }
            egui::Key::K if left > start => cursor - self.columns,
            egui::Key::K if start > 0 => {
                let prev = i.checked_sub(2).map_or(0, |n| self.groups[n]);
                let last_row = start - 1 - (start - 1 - prev) % self.columns;
                (last_row + column).min(start - 1)
            }
            _ => cursor,
        }
    }
}

pub(crate) fn listing_keys(
    ctx: &egui::Context,
    state: &mut State,
    actions: &mut Vec<Action>,
) -> bool {
    use egui::Key;
    if state.keys_open || state.player_menu != youtfast_app::PlayerMenu::Closed {
        return false;
    }
    let Some((key, repeated)) = ctx.input(|input| {
        input.events.iter().find_map(|event| {
            let egui::Event::Key {
                key,
                pressed: true,
                repeat,
                modifiers,
                ..
            } = event
            else {
                return None;
            };
            let matches = match key {
                Key::Enter => modifiers.command && !modifiers.shift && !modifiers.alt,
                Key::H | Key::L => state.view != View::Channel && modifiers.is_none(),
                Key::ArrowLeft | Key::ArrowRight | Key::J | Key::K | Key::Q | Key::W | Key::X => {
                    modifiers.is_none()
                }
                _ => false,
            };
            matches.then_some((*key, *repeat))
        })
    }) else {
        return false;
    };
    if matches!(key, Key::Enter | Key::Q | Key::W | Key::X) {
        if !state.cursor_active || repeated {
            return false;
        }
        let Some(Action::Open(video)) = super::open_at(state, state.cursor) else {
            return false;
        };
        let modifiers = if key == Key::Enter {
            egui::Modifiers::COMMAND
        } else {
            egui::Modifiers::NONE
        };
        ctx.input_mut(|input| input.consume_key(modifiers, key));
        actions.push(match key {
            Key::Enter => Action::OpenVideoTab(video),
            Key::Q => Action::Enqueue { video, next: false },
            Key::W => Action::ToggleWatchLater(video),
            _ => Action::SelectVideo {
                id: video.id,
                index: state.cursor,
                range: false,
            },
        });
        return true;
    }
    let Some(grid) = ctx.data(|d| d.get_temp::<Grid>(egui::Id::new("listing grid"))) else {
        return false;
    };
    if grid.frame + 1 != ctx.cumulative_frame_nr() || grid.view != state.view {
        return false;
    }
    let count = super::cursor_count(state);
    if count == 0 {
        return false;
    }
    ctx.input_mut(|input| input.consume_key(egui::Modifiers::NONE, key));
    if matches!(key, Key::ArrowLeft | Key::ArrowRight) {
        ctx.memory_mut(|memory| memory.move_focus(egui::FocusDirection::None));
    }
    state.cursor = if state.cursor_active {
        grid.step(state.cursor.min(count - 1), count, key)
    } else {
        0
    };
    state.cursor_moved = true;
    state.cursor_active = true;
    true
}

/// A page's central panel with DESIGN.md's padding: 24 px at the sides,
/// 16 px at the top.
pub fn panel(ui: &mut Ui, add_contents: impl FnOnce(&mut Ui)) {
    let side = if crate::tablet::on(ui.ctx()) { 16 } else { 24 };
    let frame = egui::Frame::central_panel(ui.style()).inner_margin(egui::Margin {
        left: side,
        right: side,
        top: side - 8,
        bottom: 0,
    });
    egui::CentralPanel::default()
        .frame(frame)
        .show(ui, |ui| add_contents(ui));
}

/// A page's own title in bold 24, with a secondary count after it.
pub fn title(ui: &mut Ui, state: &State, title: &str, count: Option<usize>) {
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(title)
                .font(theme::bold(24.0))
                .color(state.palette.text),
        );
        if let Some(count) = count {
            ui.label(
                RichText::new(youtfast_core::util::thousands(count as u64))
                    .font(theme::regular(14.0))
                    .color(state.palette.secondary),
            );
        }
    });
    ui.add_space(12.0);
}

/// Toggle chip that enters or leaves multi-select mode in a video listing header.
pub fn select_toggle(ui: &mut Ui, state: &State, actions: &mut Vec<Action>) {
    let locale = state.settings.language;
    if widgets::toggle_chip(
        ui,
        &state.palette,
        tr(locale, "Select").as_ref(),
        state.is_selecting(),
    )
    .clicked()
    {
        actions.push(Action::ToggleSelectionMode);
    }
}

/// Top selection bar shown above a video listing while multi-select is active.
/// Returns immediately with zero allocations when selection mode is inactive.
pub fn selection_bar(ui: &mut Ui, state: &State, actions: &mut Vec<Action>) {
    if !state.is_selecting() {
        return;
    }
    let locale = state.settings.language;
    let palette = &state.palette;
    let count = state.selection.len();
    let count_str = count.to_string();
    let selected_label = trf(locale, "{count} selected", &[("count", &count_str)]);

    egui::Frame::new()
        .fill(palette.panel)
        .corner_radius(CornerRadius::same(theme::RADIUS + 2))
        .stroke(Stroke::new(1.0, palette.accent.gamma_multiply(0.45)))
        .inner_margin(egui::Margin::symmetric(12, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(8.0, 6.0);
                ui.label(
                    RichText::new(selected_label)
                        .font(theme::semibold(13.5))
                        .color(palette.text),
                );
                ui.add_enabled_ui(count > 0, |ui| {
                    if state.settings.downloads.enabled
                        && widgets::button(
                            ui,
                            palette,
                            tr(locale, "Download").as_ref(),
                            widgets::ButtonStyle::Primary,
                        )
                        .clicked()
                    {
                        actions.push(Action::DownloadSelected);
                    }
                    if widgets::button(
                        ui,
                        palette,
                        tr(locale, "Add to queue").as_ref(),
                        widgets::ButtonStyle::Normal,
                    )
                    .clicked()
                    {
                        actions.push(Action::EnqueueSelected);
                    }
                    if widgets::button(
                        ui,
                        palette,
                        tr(locale, "Watch later").as_ref(),
                        widgets::ButtonStyle::Normal,
                    )
                    .clicked()
                    {
                        actions.push(Action::AddSelectedToWatchLater);
                    }
                    if widgets::button(
                        ui,
                        palette,
                        tr(locale, "Clear").as_ref(),
                        widgets::ButtonStyle::Normal,
                    )
                    .clicked()
                    {
                        actions.push(Action::ClearSelection);
                    }
                });
                if widgets::icon_button(ui, Icon::Close, 16.0, tr(locale, "Cancel").as_ref())
                    .clicked()
                {
                    actions.push(Action::ExitSelectionMode);
                }
            });
        });
    ui.add_space(10.0);
}

pub fn show(ui: &mut Ui, state: &State, actions: &mut Vec<Action>) {
    let locale = state.settings.language;

    panel(ui, |ui| {
        super::discovery::filters(ui, state, actions);
        if state.search_options.kind != youtfast_youtube::innertube::SearchKind::Videos {
            title(ui, state, tr(locale, "Search results").as_ref(), None);
            super::discovery::other_results(ui, state, actions);
            return;
        }
        let listing = &state.results;
        let has_videos = !listing.items().is_empty();
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new(tr(locale, "Search results").as_ref())
                    .font(theme::bold(24.0))
                    .color(state.palette.text),
            );
            ui.label(
                RichText::new(youtfast_core::util::thousands(listing.items().len() as u64))
                    .font(theme::regular(14.0))
                    .color(state.palette.secondary),
            );
            if has_videos {
                ui.add_space(8.0);
                select_toggle(ui, state, actions);
            }
        });
        ui.add_space(12.0);
        if has_videos {
            selection_bar(ui, state, actions);
        }
        match listing {
            Listing::Idle => {}
            Listing::Loading => loading(ui, state, "results"),
            Listing::Failed(error) => failed(ui, state, error, actions),
            Listing::Ready(videos) if videos.is_empty() => {
                nothing(ui, state, tr(locale, "No results").as_ref())
            }
            Listing::Ready(videos) => rows(ui, state, videos, true, true, actions),
        }
    });
}

/// The rows themselves, in a scroll area.
pub fn video_rows<'a>(
    ui: &mut Ui,
    state: &State,
    videos: impl IntoIterator<Item = &'a Video>,
    actions: &mut Vec<Action>,
) {
    rows(ui, state, videos, false, false, actions);
}

/// [`video_rows`] with the larger thumbnail and taller row the watch page's
/// widened Up next column uses.
pub fn video_rows_large<'a>(
    ui: &mut Ui,
    state: &State,
    videos: impl IntoIterator<Item = &'a Video>,
    actions: &mut Vec<Action>,
) {
    rows(ui, state, videos, true, false, actions);
}

/// [`video_rows`]; `large` draws search's big thumbnails, and `more` ends
/// the list with the continuation's row.
fn rows<'a>(
    ui: &mut Ui,
    state: &State,
    videos: impl IntoIterator<Item = &'a Video>,
    large: bool,
    more: bool,
    actions: &mut Vec<Action>,
) {
    let locale = state.settings.language;

    let videos: Vec<&Video> = videos.into_iter().collect();
    let mut draw = |ui: &mut Ui| {
        let height = if large {
            (ui.available_width() / 2.0).clamp(168.0, 360.0) * 9.0 / 16.0 + 12.0
        } else {
            106.0
        };
        virtual_rows(
            ui,
            height,
            videos.len(),
            state.cursor_moved.then_some(state.cursor),
            |ui, index| {
                let video = videos[index];
                let selected = state.is_cursor(index);
                let watched = widgets::watched(state, video);
                let response = if large {
                    widgets::video_row_large(ui, state, video, watched, selected, locale)
                } else {
                    widgets::video_row(ui, state, video, None, watched, selected, locale)
                };
                if selected && state.cursor_moved {
                    response.clone().scroll_to_me(None);
                }
                let selectable = (state.view != View::Watch).then_some(index);
                widgets::video_interactions_at(ui, &response, state, video, selectable, actions);
            },
        );
        if more {
            more_results(ui, state, actions);
        }
    };
    // Up next and Related share the watch page's own scroll offset.
    if state.view == View::Watch {
        draw(ui);
    } else {
        egui::ScrollArea::vertical()
            .auto_shrink(false)
            .show(ui, draw);
    }
}

/// The end of a list of search results: as soon as it shows, the next page is asked for. After a failure only the
/// button asks.
pub fn more_results(ui: &mut Ui, state: &State, actions: &mut Vec<Action>) {
    let end = egui::Rect::from_min_size(ui.next_widget_position(), vec2(1.0, 1.0));
    let more = state.results_more.is_some();
    widgets::more_row(ui, state, &state.results_more_state, more, actions);
    if more
        && matches!(state.results_more_state, youtfast_core::model::Fetch::Idle)
        && ui.is_rect_visible(end)
    {
        actions.push(Action::PrefetchMore);
    }
}

pub fn virtual_rows(
    ui: &mut Ui,
    height: f32,
    count: usize,
    selected: Option<usize>,
    mut row: impl FnMut(&mut Ui, usize),
) {
    if count == 0 {
        return;
    }
    let stride = height + ui.spacing().item_spacing.y;
    let top = ui.next_widget_position().y;
    let range = visible_rows(
        ui.clip_rect().top() - top,
        ui.clip_rect().bottom() - top,
        stride,
        count,
    );
    let total = egui::Rect::from_min_size(
        egui::pos2(ui.next_widget_position().x, top),
        egui::vec2(
            ui.available_width(),
            stride * count as f32 - ui.spacing().item_spacing.y,
        ),
    );
    if let Some(index) = selected.filter(|index| *index < count) {
        let rect = egui::Rect::from_min_size(
            total.min + egui::vec2(0.0, index as f32 * stride),
            egui::vec2(total.width(), height),
        );
        ui.scroll_to_rect(rect, None);
    }
    if !range.is_empty() {
        let rect = egui::Rect::from_min_max(
            total.min + egui::vec2(0.0, range.start as f32 * stride),
            egui::pos2(total.right(), top + range.end as f32 * stride),
        );
        let mut rows = ui.new_child(egui::UiBuilder::new().max_rect(rect));
        rows.skip_ahead_auto_ids(range.start);
        // Lists beside one another, as the days of the history, share the other id.
        let id = ui.unique_id();
        motion::list(&mut rows, id, total.min, |rows| {
            for index in range {
                let rect = egui::Rect::from_min_size(
                    total.min + egui::vec2(0.0, index as f32 * stride),
                    egui::vec2(total.width(), height),
                );
                let mut item = rows.new_child(egui::UiBuilder::new().id_salt(index).max_rect(rect));
                row(&mut item, index);
                motion::row_ends(&item);
            }
        });
    }
    ui.advance_cursor_after_rect(total);
}

fn visible_rows(top: f32, bottom: f32, stride: f32, count: usize) -> std::ops::Range<usize> {
    let first = ((top / stride).floor().max(0.0) as usize)
        .saturating_sub(1)
        .min(count);
    let last = (((bottom / stride).ceil() + 1.0).max(0.0) as usize).min(count);
    first..last.max(first)
}

/// A video's right-click menu: the queue, and this device's Watch later.
pub fn video_menu(
    response: &egui::Response,
    state: &State,
    video: &Video,
    actions: &mut Vec<Action>,
) {
    if !state.is_selecting() && response.middle_clicked() {
        actions.push(Action::OpenVideoTab(video.clone()));
    }
    response.context_menu(|ui| video_menu_items(ui, state, video, actions));
}

pub(crate) fn video_menu_items(
    ui: &mut Ui,
    state: &State,
    video: &Video,
    actions: &mut Vec<Action>,
) {
    let locale = state.settings.language;
    if ui.button(tr(locale, "Open in new tab").as_ref()).clicked() {
        actions.push(Action::OpenVideoTab(video.clone()));
        ui.close();
    }
    if ui.button(tr(locale, "Play next").as_ref()).clicked() {
        actions.push(Action::Enqueue {
            video: video.clone(),
            next: true,
        });
        ui.close();
    }
    if ui.button(tr(locale, "Add to queue").as_ref()).clicked() {
        actions.push(Action::Enqueue {
            video: video.clone(),
            next: false,
        });
        ui.close();
    }
    let later = state.library.in_watch_later(&video.id);
    let label = if later {
        "Remove from Watch later"
    } else {
        "Watch later on this device"
    };
    if ui.button(tr(locale, label).as_ref()).clicked() {
        actions.push(Action::ToggleWatchLater(video.clone()));
        ui.close();
    }
    if state.settings.downloads.enabled && !video.live {
        match state.download_button_state(&video.id) {
            youtfast_app::DownloadButtonState::Deleting => {
                ui.add_enabled(false, egui::Button::new(tr(locale, "Deleting…").as_ref()));
            }
            youtfast_app::DownloadButtonState::Finished => {
                ui.add_enabled(
                    false,
                    egui::Button::new(tr(locale, "Downloaded ✓").as_ref()),
                );
            }
            youtfast_app::DownloadButtonState::None | youtfast_app::DownloadButtonState::Failed => {
                if ui.button(tr(locale, "Download").as_ref()).clicked() {
                    actions.push(Action::Download {
                        video: video.clone(),
                        quality: None,
                    });
                    ui.close();
                }
            }
            _ => {
                ui.add_enabled(false, egui::Button::new(tr(locale, "Queued").as_ref()));
            }
        }
    }
    video_filter_menu_items(ui, state, video, actions);
    widgets::save_to_playlist_menu(ui, state, video, actions);
    if ui.button(tr(locale, "Copy link")).clicked() {
        actions.push(Action::CopyLink(video.url()));
        ui.close();
    }
    if ui.button(tr(locale, "Open in browser")).clicked() {
        actions.push(Action::OpenUrl(video.url()));
        ui.close();
    }
}

/// Feed-filtering items ("Not interested" and "Don't recommend channel") shared
/// by the card overflow menu and right-click menu; omitted on Channel pages.
pub(crate) fn video_filter_menu_items(
    ui: &mut Ui,
    state: &State,
    video: &Video,
    actions: &mut Vec<Action>,
) {
    if state.view == youtfast_core::model::View::Channel {
        return;
    }
    let locale = state.settings.language;
    let can_hide = !state.library.is_video_hidden(&video.id);
    let block_channel = video
        .channel_id
        .as_deref()
        .filter(|id| !id.is_empty() && !state.library.is_channel_blocked(id));
    if !can_hide && block_channel.is_none() {
        return;
    }
    ui.separator();
    if can_hide && ui.button(tr(locale, "Not interested").as_ref()).clicked() {
        actions.push(Action::HideVideo(video.id.clone()));
        ui.close();
    }
    if let Some(channel_id) = block_channel
        && ui
            .button(tr(locale, "Don't recommend channel").as_ref())
            .clicked()
    {
        actions.push(Action::BlockChannel(youtfast_core::model::Channel {
            id: channel_id.to_owned(),
            name: video.channel.clone().unwrap_or_default(),
            avatar: video.channel_avatar.clone(),
        }));
        ui.close();
    }
}

/// Keep the list's proportions in place while its first page is loading.
pub fn loading(ui: &mut Ui, state: &State, what: &'static str) {
    let locale = state.settings.language;

    ui.label(
        RichText::new(trf(
            locale,
            "Loading {what}…",
            &[("what", tr(locale, what).as_ref())],
        ))
        .color(state.palette.secondary),
    );
    ui.add_space(12.0);
    egui::ScrollArea::vertical()
        .auto_shrink(false)
        .show(ui, |ui| {
            loading_placeholders(ui, state);
        });
}

/// The placeholder content and label of [`loading`], without a scroll area.
pub fn loading_content(ui: &mut Ui, state: &State, what: &'static str) {
    let locale = state.settings.language;

    ui.label(
        RichText::new(trf(
            locale,
            "Loading {what}…",
            &[("what", tr(locale, what).as_ref())],
        ))
        .color(state.palette.secondary),
    );
    ui.add_space(12.0);
    loading_placeholders(ui, state);
}

fn loading_placeholders(ui: &mut Ui, state: &State) -> Vec<egui::Rect> {
    use youtfast_core::model::{ChannelTab, View};
    let mark = motion::Mark::new(ui);
    let cards = state.view == View::Home
        || (state.view == View::Channel
            && matches!(
                state.channel_tab,
                ChannelTab::Videos | ChannelTab::Shorts | ChannelTab::Live | ChannelTab::Search(_)
            ));
    let mut rects = Vec::new();
    if cards {
        let gap = 16.0;
        let (columns, width) = widgets::grid_columns(ui.available_width(), 280.0, gap, 5);
        for _ in 0..3 {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for _ in 0..columns {
                    let height = widgets::video_card_height(ui, width);
                    let (rect, _) =
                        ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::hover());
                    let thumb =
                        egui::Rect::from_min_size(rect.min, egui::vec2(width, width * 9.0 / 16.0));
                    placeholder(ui, state, thumb);
                    placeholder(
                        ui,
                        state,
                        egui::Rect::from_min_size(
                            thumb.left_bottom() + egui::vec2(0.0, 12.0),
                            egui::vec2(width * 0.9, 14.0),
                        ),
                    );
                    placeholder(
                        ui,
                        state,
                        egui::Rect::from_min_size(
                            thumb.left_bottom() + egui::vec2(0.0, 36.0),
                            egui::vec2(width * 0.6, 12.0),
                        ),
                    );
                    rects.push(rect);
                }
            });
            ui.add_space(gap);
        }
    } else {
        let channels = state.view == View::Subscriptions
            || (state.view == View::Results
                && state.search_options.kind == youtfast_youtube::innertube::SearchKind::Channels);
        let large = state.view == View::Results
            && state.search_options.kind == youtfast_youtube::innertube::SearchKind::Videos;
        let width = ui.available_width();
        let thumbnail_width = if channels {
            48.0
        } else if large {
            (width / 2.0).clamp(168.0, 360.0)
        } else {
            168.0
        };
        let height = if channels {
            64.0
        } else if large {
            thumbnail_width * 9.0 / 16.0 + 12.0
        } else {
            106.0
        };
        for _ in 0..6 {
            let (rect, _) = ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::hover());
            let thumb = egui::Rect::from_min_size(
                rect.min + egui::vec2(0.0, 8.0),
                egui::vec2(thumbnail_width, if channels { 48.0 } else { height - 12.0 }),
            );
            if channels {
                ui.painter()
                    .circle_filled(thumb.center(), 24.0, state.palette.surface);
            } else {
                placeholder(ui, state, thumb);
            }
            let text_left = thumb.right() + 16.0;
            let available = (rect.right() - text_left).max(0.0);
            placeholder(
                ui,
                state,
                egui::Rect::from_min_size(
                    egui::pos2(text_left, rect.top() + 16.0),
                    egui::vec2(available * 0.85, 14.0),
                ),
            );
            placeholder(
                ui,
                state,
                egui::Rect::from_min_size(
                    egui::pos2(text_left, rect.top() + 40.0),
                    egui::vec2(available * 0.55, 12.0),
                ),
            );
            rects.push(rect);
        }
    }
    motion::placeholders(ui, mark);
    rects
}

fn placeholder(ui: &Ui, state: &State, rect: egui::Rect) {
    if ui.is_rect_visible(rect) {
        ui.painter()
            .rect_filled(rect, theme::RADIUS, state.palette.surface);
    }
}

/// The empty state: a centred title, then what would fill the list.
pub fn nothing(ui: &mut Ui, state: &State, hint: &str) {
    let locale = state.settings.language;

    empty(ui, state, tr(locale, "Nothing here").as_ref(), hint);
}

/// An empty state with its own title.
pub fn empty(ui: &mut Ui, state: &State, title: &str, hint: &str) {
    centered(ui, |ui| {
        ui.label(
            RichText::new(title)
                .font(theme::semibold(16.0))
                .color(state.palette.text),
        );
        ui.label(
            RichText::new(hint)
                .font(theme::regular(14.0))
                .color(state.palette.secondary),
        );
    });
}

/// The error in red, and Retry.
pub fn failed(ui: &mut Ui, state: &State, error: &str, actions: &mut Vec<Action>) {
    let locale = state.settings.language;

    centered(ui, |ui| {
        ui.label(
            RichText::new(youtfast_i18n::message(locale, error).as_ref())
                .font(theme::regular(14.0))
                .color(state.palette.red),
        );
        ui.add_space(8.0);
        if super::youtube_pause::request_button(ui, state, "Retry") {
            actions.push(Action::Refresh);
        }
    });
}

pub fn centered(ui: &mut Ui, add_contents: impl FnOnce(&mut Ui)) {
    ui.with_layout(Layout::top_down(Align::Center), |ui| {
        ui.add_space(ui.available_height() * 0.25);
        add_contents(ui);
    });
}

#[cfg(test)]
mod tests;
