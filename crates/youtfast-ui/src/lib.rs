//! The views. They draw from [`State`] and the player's status and push
//! [`Action`]s; `App::apply` carries them out after the frame. The only
//! state a view changes itself is its own (the search text, the seek bar
//! while it is dragged).
//!
//! The shell is the siblings' (Spotifast, ZapFast): a top bar with the
//! search field, a sidebar of views and subscribed channels, notices as
//! toasts at the bottom right, and `?` for the keyboard shortcuts.

use std::borrow::Cow;

use youtfast_i18n::{format as trf, gettext as tr};
mod account;
#[cfg(test)]
mod bench;
mod cast;
mod discovery;
mod downloads;
mod extras;
mod keys;
pub use player::release_speed_hold;
mod channel;
mod library;
mod motion;
mod notifications;
mod palette;
mod player;
mod results;
mod settings;
mod shortcuts;
mod sidebar;
mod tablet;
mod toast;
mod topbar;
mod typing;
mod video_tabs;
mod watch;
mod widgets;
mod youtube_pause;
use shortcuts::{cursor_count, keys_overlay, open_at};
use sidebar::{sidebar, sidebar_buttons, sidebar_views};
use toast::notice_toast;
use topbar::top_bar;

use egui::{
    Align, CornerRadius, Frame, Key, Layout, Margin, RichText, Sense, Stroke, UiBuilder, vec2,
};

use youtfast_app::Action;
use youtfast_app::{AccountState, State};
use youtfast_appearance::icons::Icon;
use youtfast_appearance::theme::{self, RADIUS};
use youtfast_core::model::{ChannelTab, Fetch, View};
use youtfast_mpv::{Status, VideoSurface};
use youtfast_storage::settings::SidebarButton;

/// The search field's widget id, so `/` can focus it.
fn command_line_id() -> egui::Id {
    egui::Id::new("command-line")
}

/// One frame of the views: everything drawn, then a held speed-up released
/// (the [`youtfast_app::Views`] the application calls).
pub fn frame(
    ui: &mut egui::Ui,
    state: &mut State,
    status: Option<&Status>,
    surface: Option<&VideoSurface>,
    actions: &mut Vec<Action>,
) {
    typing::speak(ui.ctx(), state.settings.language);
    if state.tablet.on {
        show_tablet(ui, state, status, surface, actions);
    } else {
        show(ui, state, status, surface, actions);
    }
    palette::restore_focus(ui.ctx(), state);
    keys::remember_editor(ui.ctx());
    ui.ctx()
        .data_mut(|d| d.remove::<bool>(egui::Id::new("focus-filter")));
    release_speed_hold(ui.ctx(), state, actions);
}

/// The tablet's frame: its own pages, and the desktop's dialogs over them.
fn show_tablet(
    ui: &mut egui::Ui,
    state: &mut State,
    status: Option<&Status>,
    surface: Option<&VideoSurface>,
    actions: &mut Vec<Action>,
) {
    state.scrolling.apply(ui.ctx());
    if !state.cast.open {
        keys::handle(ui.ctx(), state, status, actions);
    }
    let palette_keys = palette::take_keys(ui.ctx(), state);
    if let Some(group) = state.settings_group.take() {
        settings::jump_to(ui.ctx(), group);
    }
    tablet::show(ui, state, status, surface, actions);
    notice_toast(ui.ctx(), state, actions);
    if state.keys_open {
        keys_overlay(ui.ctx(), state);
    }
    if state.palette_open {
        palette::show(ui.ctx(), state, status, palette_keys, actions);
    }
    cast::show(ui.ctx(), state, actions);
    downloads::modals(ui.ctx(), state, actions);
    motion::popups(ui.ctx());
}

pub fn show(
    ui: &mut egui::Ui,
    state: &mut State,
    status: Option<&Status>,
    surface: Option<&VideoSurface>,
    actions: &mut Vec<Action>,
) {
    state.scrolling.apply(ui.ctx());
    if !state.cast.open {
        keys::handle(ui.ctx(), state, status, actions);
    }
    let palette_keys = palette::take_keys(ui.ctx(), state);
    if let Some(group) = state.settings_group.take() {
        settings::jump_to(ui.ctx(), group);
    }
    if state.view == View::Watch && state.fullscreen {
        watch::fullscreen(ui, state, status, surface, actions);
        if state.keys_open {
            keys_overlay(ui.ctx(), state);
        }
        if state.palette_open {
            palette::show(ui.ctx(), state, status, palette_keys, actions);
        }
        cast::show(ui.ctx(), state, actions);
        return;
    }
    top_bar(ui, state, actions);
    youtube_pause::show(ui, state);
    video_tabs::show(ui, state, actions);
    if !(state.view == View::Watch && state.settings.theater) {
        sidebar(ui, state, actions);
    }
    ui.push_id(state.navigation_key(), |ui| {
        let page_scroll = std::mem::take(&mut state.page_scroll);
        if page_scroll != 0.0 {
            ui.scroll_with_delta_animation(
                vec2(0.0, page_scroll),
                egui::style::ScrollAnimation::none(),
            );
            ui.ctx().request_discard("key scroll");
        }
        page(ui, state, status, surface, actions);
    });
    // The video goes on in the corner while other pages show.
    if state.view != View::Watch && !state.mini_closed && !state.pip_open {
        player::mini(ui.ctx(), state, status, surface, actions);
    }
    if state.pip_open && state.watching.is_some() {
        player::pip(ui.ctx(), state, surface);
    }
    notice_toast(ui.ctx(), state, actions);
    if state.keys_open {
        keys_overlay(ui.ctx(), state);
    }
    if state.palette_open {
        palette::show(ui.ctx(), state, status, palette_keys, actions);
    }
    cast::show(ui.ctx(), state, actions);
    downloads::modals(ui.ctx(), state, actions);
}

/// The page of the open view.
fn page(
    ui: &mut egui::Ui,
    state: &mut State,
    status: Option<&Status>,
    surface: Option<&VideoSurface>,
    actions: &mut Vec<Action>,
) {
    match state.view {
        View::Home => library::home(ui, state, actions),
        View::Results => results::show(ui, state, actions),
        View::Watch => watch::show(ui, state, status, surface, actions),
        View::Subscriptions => library::subscriptions(ui, state, actions),
        View::History => library::history(ui, state, actions),
        View::WatchLater => library::watch_later(ui, state, actions),
        View::Downloads => downloads::show(ui, state, actions),
        View::Liked => library::liked(ui, state, actions),
        View::Playlists => library::playlists(ui, state, actions),
        View::Playlist => library::page(ui, state, actions),
        View::Notifications => notifications::show(ui, state, actions),
        View::Channel => {
            if let Some(youtfast_app::Page::Channel(channel)) = &state.page {
                channel::show(ui, state, channel, actions);
            }
        }
        View::Account => account::show(ui, state, actions),
        View::Settings => settings::show(ui, state, actions),
    }
}

#[cfg(test)]
mod tests;
