//! The live chat for a finger: a list that follows the newest message until it is scrolled back.

use std::collections::HashMap;
use std::sync::Arc;

use egui::text::{LayoutJob, TextFormat, TextWrapping};
use egui::{
    Align, Align2, Color32, CornerRadius, Galley, Id, Pos2, Rect, ScrollArea, Sense, Stroke, Ui,
    UiBuilder, pos2, vec2,
};
use youtfast_app::chat::{Phase, Row};
use youtfast_app::{Action, State};
use youtfast_appearance::icons::Icon;
use youtfast_appearance::theme::{self, Palette};
use youtfast_core::chat::{ChatItem, ChatKind, ChatPiece};
use youtfast_i18n::gettext as tr;

use crate::motion::Reveal;
use crate::widgets::{self, ButtonStyle};

const HEADING: f32 = 56.0;
const MARGIN: f32 = 12.0;
const AVATAR: f32 = 28.0;
/// Between two messages.
const GAP: f32 = 10.0;
/// The side of a picture in the text.
const EMOJI: f32 = 21.0;
const BADGE: f32 = 15.0;
const STICKER: f32 = 72.0;
/// Closer to the end than this, the list follows.
const NEAR: f32 = 40.0;
const SLOT: char = '\u{a0}';

/// "Live chat", or why there is none. True when it was tapped.
pub(super) fn card(ui: &mut Ui, state: &State) -> bool {
    let locale = state.settings.language;
    let off = state.chat_off();
    if !state.has_chat() && off.is_none() {
        return false;
    }
    let palette = &state.palette;
    let title = off.map_or_else(|| tr(locale, "Live chat").into_owned(), str::to_owned);
    let sense = if off.is_some() { Sense::hover() } else { Sense::click() };
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 52.0), sense);
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, off.is_none(), &title)
    });
    let pressed = widgets::press_fade(ui, &response);
    let fill = widgets::mix(palette.surface, palette.surface_hover, pressed);
    ui.painter().rect_filled(rect, CornerRadius::same(12), fill);
    let color = if off.is_some() { palette.secondary } else { palette.text };
    let icon = Rect::from_center_size(pos2(rect.left() + 26.0, rect.center().y), vec2(20.0, 20.0));
    Icon::MessageSquare.image(color, 20.0).paint_at(ui, icon);
    let mut line = LayoutJob::simple_singleline(title, theme::semibold(15.0), color);
    line.wrap = TextWrapping::truncate_at_width(rect.right() - icon.right() - 24.0);
    let line = ui.painter().layout_job(line);
    let at = pos2(icon.right() + 12.0, rect.center().y - line.size().y / 2.0);
    ui.painter().galley(at, line, color);
    response.clicked()
}

/// The chat in the whole of `ui`.
pub(super) fn panel(ui: &mut Ui, state: &mut State, actions: &mut Vec<Action>) {
    let room = ui.max_rect();
    state.chat.on_screen = true;
    ui.painter().rect_filled(room, CornerRadius::ZERO, state.palette.window);
    ui.spacing_mut().item_spacing.y = 0.0;
    heading(ui, state, actions);
    pinned(ui, state);
    let foot = foot(state).map(|(text, retry)| {
        let bar = Rect::from_min_max(pos2(room.left(), room.bottom() - HEADING), room.max);
        said(ui, state, bar, &text, retry, actions);
        bar.top()
    });
    let list = Rect::from_min_max(
        ui.cursor().min,
        pos2(room.right(), foot.unwrap_or(room.bottom())),
    );
    let mut part = ui.new_child(UiBuilder::new().max_rect(list));
    part.set_clip_rect(list.intersect(ui.clip_rect()));
    if state.chat.rows.is_empty() {
        nothing(&mut part, state, list);
    } else {
        messages(&mut part, state, list);
    }
}

fn heading(ui: &mut Ui, state: &State, actions: &mut Vec<Action>) {
    let locale = state.settings.language;
    let palette = &state.palette;
    let (bar, _) = ui.allocate_exact_size(vec2(ui.available_width(), HEADING), Sense::hover());
    if state.chat.views.is_some() {
        let room = bar.shrink2(vec2(MARGIN, 6.0));
        let left = egui::Layout::left_to_right(Align::Center);
        let mut row = ui.new_child(UiBuilder::new().max_rect(room).layout(left));
        for (label, all) in [("Top chat", false), ("Live chat", true)] {
            if widgets::chip(&mut row, palette, &tr(locale, label), state.chat.all == all).clicked() {
                actions.push(Action::SetChatAll(all));
            }
        }
    } else {
        ui.painter().text(
            pos2(bar.left() + 16.0, bar.center().y),
            Align2::LEFT_CENTER,
            tr(locale, "Live chat"),
            theme::bold(17.0),
            palette.text,
        );
    }
    let button = Rect::from_center_size(
        pos2(bar.right() - HEADING / 2.0, bar.center().y),
        vec2(HEADING, HEADING),
    );
    let middle = egui::Layout::centered_and_justified(egui::Direction::LeftToRight);
    let mut close = ui.new_child(UiBuilder::new().max_rect(button).layout(middle));
    let label = tr(locale, "Close");
    if widgets::icon_button(&mut close, Icon::Close, 20.0, &label).clicked() {
        actions.push(Action::ToggleChat);
    }
    let line = Stroke::new(1.0, widgets::hairline_color(palette));
    ui.painter().hline(bar.x_range(), bar.bottom(), line);
}

/// What the line under the list says, and whether with a button to try again.
fn foot(state: &State) -> Option<(String, bool)> {
    let locale = state.settings.language;
    match &state.chat.phase {
        Phase::Lost(_) => Some((tr(locale, "The chat is not connected.").into_owned(), true)),
        Phase::Ended => Some((tr(locale, "The live chat has ended.").into_owned(), false)),
        _ => None,
    }
}

fn said(
    ui: &mut Ui,
    state: &State,
    bar: Rect,
    text: &str,
    retry: bool,
    actions: &mut Vec<Action>,
) {
    let palette = &state.palette;
    ui.painter().rect_filled(bar, CornerRadius::ZERO, palette.surface);
    let left = pos2(bar.left() + 16.0, bar.center().y);
    ui.painter()
        .text(left, Align2::LEFT_CENTER, text, theme::regular(14.0), palette.secondary);
    if retry {
        let right = egui::Layout::right_to_left(Align::Center);
        let room = bar.shrink2(vec2(MARGIN, 4.0));
        let mut row = ui.new_child(UiBuilder::new().max_rect(room).layout(right));
        let label = tr(state.settings.language, "Retry");
        if widgets::button(&mut row, palette, &label, ButtonStyle::Normal).clicked() {
            actions.push(Action::RetryChat);
        }
    }
}

fn nothing(ui: &mut Ui, state: &State, room: Rect) {
    let locale = state.settings.language;
    match &state.chat.phase {
        Phase::Loading => {
            let middle = Rect::from_center_size(room.center(), vec2(32.0, 32.0));
            let mut middle = ui.new_child(UiBuilder::new().max_rect(middle));
            widgets::spinner(&mut middle, 28.0);
        }
        Phase::Open => {
            ui.painter().text(
                room.center(),
                Align2::CENTER_CENTER,
                tr(locale, "No messages yet"),
                theme::regular(14.0),
                state.palette.secondary,
            );
        }
        _ => {}
    }
}

fn pinned(ui: &mut Ui, state: &State) {
    let Some(item) = state.chat.pinned.clone() else {
        return;
    };
    let palette = &state.palette;
    let open_id = Id::new(("live-chat-pinned", &item.id));
    let open = ui.data(|data| data.get_temp::<bool>(open_id)).unwrap_or(false);
    let width = ui.available_width() - 2.0 * MARGIN;
    let mut text = Text::new(palette.text, 14.0);
    text.author(&item, palette);
    text.pieces(&item.pieces);
    text.job.wrap.max_rows = if open { 10 } else { 2 };
    let text = text.laid(ui, width - 24.0 - 20.0 - 10.0);
    let height = text.galley.size().y + 20.0;
    let (room, response) =
        ui.allocate_exact_size(vec2(ui.available_width(), height + 16.0), Sense::click());
    let card = room.shrink2(vec2(MARGIN, 8.0));
    let pressed = widgets::press_fade(ui, &response);
    let fill = widgets::mix(palette.surface, palette.surface_hover, pressed);
    ui.painter().rect_filled(card, CornerRadius::same(12), fill);
    let pin = Rect::from_min_size(card.min + vec2(12.0, 11.0), vec2(16.0, 16.0));
    Icon::Pin.image(palette.secondary, 16.0).paint_at(ui, pin);
    text.paint(ui, pos2(pin.right() + 10.0, card.top() + 10.0), palette.text);
    if response.clicked() {
        ui.data_mut(|data| data.insert_temp(open_id, !open));
    }
}

/// What is remembered of the list between two frames.
#[derive(Clone, Default)]
struct List {
    width: f32,
    /// By the number of the message, with the place of the message it was measured for.
    heights: HashMap<u64, (usize, f32)>,
    revision: u64,
    /// The first message in sight and how far its top is above the edge.
    first: Option<(u64, f32)>,
    /// The list goes to its end in the next frame.
    to_end: bool,
}

fn messages(ui: &mut Ui, state: &mut State, room: Rect) {
    let id = Id::new("live-chat-list");
    let mut list: List = ui.data_mut(|data| data.remove_temp(id)).unwrap_or_default();
    let width = room.width();
    if list.width != width {
        list.heights.clear();
        list.width = width;
    }
    let rows: Vec<Row> = state.chat.rows.iter().cloned().collect();
    if list.heights.len() > rows.len() * 2 + 50 {
        let oldest = rows.first().map_or(0, |row| row.number);
        list.heights.retain(|number, _| *number >= oldest);
    }
    let mut tops = Vec::with_capacity(rows.len());
    let mut total = GAP / 2.0;
    for row in &rows {
        let place = Arc::as_ptr(&row.item) as usize;
        let known = list.heights.get(&row.number).filter(|(at, _)| *at == place);
        let height = known.map(|(_, height)| *height).unwrap_or_else(|| {
            let height = draw(ui, &state.palette, &row.item, room.min, width, false);
            list.heights.insert(row.number, (place, height));
            height
        });
        tops.push((total, height));
        total += height + GAP;
    }

    let mut area = ScrollArea::vertical()
        .id_salt("live-chat")
        .auto_shrink(false)
        .stick_to_bottom(true);
    if std::mem::take(&mut list.to_end) {
        area = area.vertical_scroll_offset((total - room.height()).max(0.0));
    } else if !state.chat.follows && list.revision != state.chat.revision {
        // Messages above went or came: those in sight stay where they are.
        if let Some((number, above)) = list.first
            && let Some(at) = rows.iter().position(|row| row.number >= number)
        {
            area = area.vertical_scroll_offset((tops[at].0 + above).max(0.0));
        }
    }
    list.revision = state.chat.revision;
    let shown = area.show_viewport(ui, |ui, seen| {
        ui.set_height(total);
        let origin = ui.min_rect().min;
        for (row, (top, height)) in rows.iter().zip(&tops) {
            if top + height >= seen.top() && *top <= seen.bottom() {
                draw(ui, &state.palette, &row.item, origin + vec2(0.0, *top), width, true);
            }
        }
    });
    let offset = shown.state.offset.y;
    let end = (total - shown.inner_rect.height()).max(0.0);
    state.chat.follows = list.to_end || offset >= end - NEAR;
    list.first = rows
        .iter()
        .zip(&tops)
        .find(|(_, (top, height))| top + height > offset)
        .map(|(row, (top, _))| (row.number, offset - top));

    let locale = state.settings.language;
    let button = Rect::from_center_size(
        pos2(room.center().x, room.bottom() - 36.0),
        vec2(200.0, 48.0),
    );
    let reveal = Reveal::new("live-chat-newest", !state.chat.follows).from(vec2(0.0, 16.0));
    let clicked = reveal.show(ui, |ui| newest(ui, &state.palette, &tr(locale, "Newest messages"), button));
    if clicked == Some(true) {
        list.to_end = true;
        state.chat.follows = true;
        ui.ctx().request_repaint();
    }
    ui.data_mut(|data| data.insert_temp(id, list));
}

fn newest(ui: &mut Ui, palette: &Palette, label: &str, rect: Rect) -> bool {
    let response = ui.interact(rect, Id::new("live-chat-to-newest"), Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, label));
    let pressed = widgets::press_fade(ui, &response);
    let pill = rect.shrink2(vec2(0.0, 3.0));
    let fill = palette.text.lerp_to_gamma(palette.secondary, 0.5 * pressed);
    ui.painter().rect_filled(pill, CornerRadius::same(21), fill);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), theme::semibold(14.0), palette.window);
    let width = galley.size().x + 24.0;
    let left = pill.center().x - width / 2.0;
    let icon = Rect::from_min_size(pos2(left, pill.center().y - 9.0), vec2(18.0, 18.0));
    Icon::ChevronDown.image(palette.window, 18.0).paint_at(ui, icon);
    let at = pos2(icon.right() + 6.0, pill.center().y - galley.size().y / 2.0);
    ui.painter().galley(at, galley, palette.window);
    response.clicked()
}

/// One message with its top left corner at `at`. Returns its height; without `paint` it is only measured.
fn draw(ui: &mut Ui, palette: &Palette, item: &ChatItem, at: Pos2, width: f32, paint: bool) -> f32 {
    let left = at.x + MARGIN;
    let inside = width - 2.0 * MARGIN;
    match &item.kind {
        ChatKind::Notice => {
            let mut text = Text::new(palette.secondary, 13.0);
            text.pieces(&item.pieces);
            let text = text.laid(ui, inside);
            if paint {
                text.paint(ui, pos2(left, at.y), palette.secondary);
            }
            text.galley.size().y
        }
        ChatKind::Message => {
            let mut text = Text::new(palette.text, 14.0);
            text.author(item, palette);
            text.pieces(&item.pieces);
            let beside = AVATAR + 10.0;
            let text = text.laid(ui, inside - beside);
            let size = text.galley.size().y;
            if paint {
                avatar(ui, palette, item, pos2(left, at.y));
                // One line sits in the middle of the picture beside it.
                let down = ((AVATAR - size) / 2.0).max(0.0);
                text.paint(ui, pos2(left + beside, at.y + down), palette.text);
            }
            size.max(AVATAR)
        }
        ChatKind::Paid {
            amount,
            colors,
            sticker,
        } => {
            let look = Card {
                line: amount,
                head: color(colors.head),
                head_text: color(colors.head_text),
                body: color(colors.body),
                body_text: color(colors.body_text),
                sticker: sticker.as_deref(),
            };
            look.draw(ui, palette, item, pos2(left, at.y), inside, paint)
        }
        ChatKind::Member(line) => {
            let look = Card {
                line,
                head: Color32::from_rgb(0x0f, 0x7a, 0x45),
                head_text: Color32::WHITE,
                body: Color32::from_rgb(0x0b, 0x62, 0x37),
                body_text: Color32::WHITE,
                sticker: None,
            };
            look.draw(ui, palette, item, pos2(left, at.y), inside, paint)
        }
    }
}

fn color(argb: u32) -> Color32 {
    let [a, r, g, b] = argb.to_be_bytes();
    Color32::from_rgba_unmultiplied(r, g, b, a)
}

fn avatar(ui: &Ui, palette: &Palette, item: &ChatItem, at: Pos2) {
    let rect = Rect::from_min_size(at, vec2(AVATAR, AVATAR));
    widgets::avatar(ui, palette, item.avatar.as_deref(), &item.author, rect);
}

/// A Super Chat or a membership: who and what on the head, the message under it.
struct Card<'a> {
    line: &'a str,
    head: Color32,
    head_text: Color32,
    body: Color32,
    body_text: Color32,
    sticker: Option<&'a str>,
}

impl Card<'_> {
    fn draw(
        &self,
        ui: &mut Ui,
        palette: &Palette,
        item: &ChatItem,
        at: Pos2,
        width: f32,
        paint: bool,
    ) -> f32 {
        let beside = 12.0 + AVATAR + 10.0;
        let mut head = Text::new(self.head_text, 14.0);
        head.say(&item.author, theme::medium(13.0), self.head_text);
        head.say("\n", theme::medium(13.0), self.head_text);
        head.say(self.line, theme::bold(14.0), self.head_text);
        let head = head.laid(ui, width - beside - 12.0);
        let head_height = head.galley.size().y.max(AVATAR) + 16.0;
        let body = (!item.pieces.is_empty()).then(|| {
            let mut body = Text::new(self.body_text, 14.0);
            body.pieces(&item.pieces);
            body.laid(ui, width - 24.0)
        });
        let mut body_height = body.as_ref().map_or(0.0, |body| body.galley.size().y + 16.0);
        if self.sticker.is_some() {
            body_height += STICKER + 16.0;
        }
        let height = head_height + body_height;
        if !paint {
            return height;
        }
        let card = Rect::from_min_size(at, vec2(width, height));
        let radius = CornerRadius::same(12);
        ui.painter().rect_filled(card, radius, self.body);
        let mut top = card;
        top.set_height(head_height);
        let top_radius = if body_height > 0.0 {
            CornerRadius { sw: 0, se: 0, ..radius }
        } else {
            radius
        };
        ui.painter().rect_filled(top, top_radius, self.head);
        avatar(ui, palette, item, at + vec2(12.0, (head_height - AVATAR) / 2.0));
        let down = (head_height - head.galley.size().y) / 2.0;
        head.paint(ui, at + vec2(beside, down), self.head_text);
        if let Some(url) = self.sticker {
            let rect = Rect::from_min_size(
                pos2(at.x + 12.0, top.bottom() + 8.0),
                vec2(STICKER, STICKER),
            );
            picture(ui, url, rect);
        }
        if let Some(body) = body {
            let at = pos2(at.x + 12.0, card.bottom() - 8.0 - body.galley.size().y);
            body.paint(ui, at, self.body_text);
        }
        height
    }
}

/// A picture as large as it fits in `rect`.
fn picture(ui: &Ui, url: &str, rect: Rect) {
    if ui.is_rect_visible(rect) {
        youtfast_app::images::remote(ui, url)
            .fit_to_exact_size(rect.size())
            .paint_at(ui, rect);
    }
}

enum Picture {
    Remote(String),
    Icon(Icon, Color32),
}

/// Text with pictures in it. Each has two spaces that do not break, with room for it between them.
struct Text {
    job: LayoutJob,
    size: f32,
    color: Color32,
    pictures: Vec<(Picture, f32)>,
}

struct Laid {
    galley: Arc<Galley>,
    pictures: Vec<(Picture, f32)>,
}

impl Text {
    fn new(color: Color32, size: f32) -> Self {
        Self {
            job: LayoutJob::default(),
            size,
            color,
            pictures: Vec::new(),
        }
    }

    fn say(&mut self, text: &str, font: egui::FontId, color: Color32) {
        let text = text.replace(SLOT, " ");
        self.job.append(&text, 0.0, TextFormat::simple(font, color));
    }

    fn picture(&mut self, picture: Picture, side: f32) {
        let slot = SLOT.to_string();
        let mut format = TextFormat::simple(theme::regular(self.size), self.color);
        self.job.append(&slot, 0.0, format.clone());
        format.extra_letter_spacing = side;
        self.job.append(&slot, 0.0, format);
        self.pictures.push((picture, side));
    }

    /// The name as its rank colours it, and the badges.
    fn author(&mut self, item: &ChatItem, palette: &Palette) {
        let color = if item.owner {
            palette.yellow
        } else if item.moderator {
            palette.blue
        } else if item.member {
            palette.green
        } else {
            palette.secondary
        };
        self.say(&item.author, theme::semibold(self.size - 1.0), color);
        if item.verified {
            self.picture(Picture::Icon(Icon::Check, palette.secondary), BADGE);
        }
        if item.moderator {
            self.picture(Picture::Icon(Icon::Wrench, palette.blue), BADGE);
        }
        if let Some(badge) = &item.badge {
            self.picture(Picture::Remote(badge.clone()), BADGE);
        }
        self.say("  ", theme::regular(self.size), self.color);
    }

    fn pieces(&mut self, pieces: &[ChatPiece]) {
        for piece in pieces {
            match piece {
                ChatPiece::Text(text) => {
                    let text = text.replace(['\n', '\r'], " ");
                    self.say(&text, theme::regular(self.size), self.color);
                }
                ChatPiece::Emoji { url, .. } => {
                    self.picture(Picture::Remote(url.clone()), EMOJI);
                    // Where a row of them can break.
                    self.say(" ", theme::regular(3.0), self.color);
                }
            }
        }
    }

    fn laid(mut self, ui: &Ui, width: f32) -> Laid {
        self.job.wrap.max_width = width;
        Laid {
            galley: ui.painter().layout_job(self.job),
            pictures: self.pictures,
        }
    }
}

/// Where the pictures of a text are, from its top left corner, in their order.
fn slots(galley: &Galley) -> Vec<Pos2> {
    let mut ends = Vec::new();
    for row in &galley.rows {
        let middle = row.pos.y + row.row.size.y / 2.0;
        for glyph in row.row.glyphs.iter().filter(|glyph| glyph.chr == SLOT) {
            ends.push((row.pos.x + glyph.pos.x, glyph.advance_width, middle));
        }
    }
    ends.chunks_exact(2)
        .map(|pair| {
            let left = pair[0].0.min(pair[1].0);
            let right = (pair[0].0 + pair[0].1).max(pair[1].0 + pair[1].1);
            pos2(left.midpoint(right), pair[0].2)
        })
        .collect()
}

impl Laid {
    fn paint(&self, ui: &Ui, at: Pos2, color: Color32) {
        ui.painter().galley(at, self.galley.clone(), color);
        if self.pictures.is_empty() {
            return;
        }
        for ((picture_, side), middle) in self.pictures.iter().zip(slots(&self.galley)) {
            let rect = Rect::from_center_size(at + middle.to_vec2(), vec2(*side, *side));
            match picture_ {
                Picture::Remote(url) => picture(ui, url, rect),
                Picture::Icon(icon, color) => icon.image(*color, *side).paint_at(ui, rect),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn in_ui<R>(contents: impl FnOnce(&mut Ui) -> R) -> R {
        let ctx = egui::Context::default();
        theme::install_fonts(&ctx);
        let mut contents = Some(contents);
        let mut result = None;
        let _ = ctx.run_ui(egui::RawInput::default(), |ui| {
            if let Some(contents) = contents.take() {
                result = Some(contents(ui));
            }
        });
        result.unwrap()
    }

    fn emoji(count: usize) -> Vec<ChatPiece> {
        let emoji = ChatPiece::Emoji {
            url: "https://example.invalid/e.png".into(),
            name: ":e:".into(),
        };
        vec![emoji; count]
    }

    #[test]
    fn every_picture_has_its_room_in_the_text_also_when_it_wraps() {
        in_ui(|ui| {
            let mut text = Text::new(Color32::WHITE, 14.0);
            text.say("@someone\u{a0}else", theme::semibold(13.0), Color32::WHITE);
            text.pieces(&emoji(30));
            let laid = text.laid(ui, 200.0);
            let places = slots(&laid.galley);
            assert_eq!(places.len(), 30);
            assert!(laid.galley.rows.len() > 3);
            for place in &places {
                assert!(place.x - EMOJI / 2.0 >= -0.5, "{place:?}");
                assert!(place.x + EMOJI / 2.0 <= 200.5, "{place:?}");
            }
            for pair in places.windows(2) {
                let same_row = pair[0].y == pair[1].y;
                assert!(!same_row || pair[1].x - pair[0].x >= EMOJI, "{pair:?}");
            }
        });
    }

    #[test]
    fn a_card_is_higher_with_a_message() {
        in_ui(|ui| {
            let palette = State::default().palette;
            let mut item = ChatItem {
                author: "@a".into(),
                kind: ChatKind::Paid {
                    amount: "€5.00".into(),
                    colors: Default::default(),
                    sticker: None,
                },
                ..ChatItem::default()
            };
            let short = draw(ui, &palette, &item, Pos2::ZERO, 380.0, false);
            item.pieces = vec![ChatPiece::Text("hello ".repeat(40))];
            assert!(draw(ui, &palette, &item, Pos2::ZERO, 380.0, false) > short + 40.0);
        });
    }

    #[test]
    fn colours_come_as_youtube_writes_them() {
        assert_eq!(color(0xff1d_e9b6), Color32::from_rgb(0x1d, 0xe9, 0xb6));
    }
}
