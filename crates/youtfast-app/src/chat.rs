//! The live chat beside a stream: what it shows, and when to ask YouTube for more. It asks only while the chat is on
//! the screen.

use std::collections::VecDeque;
use std::sync::Arc;

use youtfast_core::chat::{ChatAction, ChatItem, ChatOffer, ChatPage, ChatViews};

use super::{App, Command, Duration, Instant, State};

/// The most messages that are kept, and the most while older ones are read: those must not go away under the finger.
const KEPT: usize = 200;
const KEPT_READING: usize = 400;
/// New messages come in steps of this length, spread over the time until the next answer. Each step is one frame.
const STEP: Duration = Duration::from_millis(500);
/// An answer that takes longer does not come.
const PATIENCE: Duration = Duration::from_secs(30);
/// After such a time away the chat begins anew, instead of catching up with everything that was missed.
const AWAY: Duration = Duration::from_secs(90);
/// So many failures in a row, and the chat is opened anew: its place in it may be gone.
const ANEW: u32 = 3;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Phase {
    /// Nothing was asked for yet.
    #[default]
    Closed,
    /// The first answer is on its way.
    Loading,
    Open,
    /// The last question failed; the next one follows by itself.
    Lost(String),
    Ended,
}

#[derive(Clone, Debug)]
pub struct Row {
    /// Counts up, also when a message takes the place of another.
    pub number: u64,
    pub item: Arc<ChatItem>,
}

#[derive(Debug, Default)]
pub struct Chat {
    pub phase: Phase,
    pub rows: VecDeque<Row>,
    pub pinned: Option<Arc<ChatItem>>,
    /// The two selections YouTube offers, and whether all messages are chosen.
    pub views: Option<ChatViews>,
    pub all: bool,
    /// Changes with everything that is shown.
    pub revision: u64,
    /// The chat was drawn in the last frame.
    pub on_screen: bool,
    /// The newest message is in sight. The views say so.
    pub follows: bool,
    /// The video it belongs to.
    video: Option<String>,
    /// The token that opens the chat, and the one of the next answer.
    opens: Option<String>,
    next: Option<String>,
    /// The next answer replaces everything.
    anew: bool,
    due: Option<Instant>,
    asked: Option<Instant>,
    answered: Option<Instant>,
    failures: u32,
    generation: u64,
    coming: VecDeque<(Instant, ChatAction)>,
    numbers: u64,
}

impl Chat {
    /// Another video, or the same one with another chat.
    pub(crate) fn reset(&mut self) {
        *self = Self {
            generation: self.generation + 1,
            revision: self.revision + 1,
            follows: true,
            video: self.video.take(),
            ..Self::default()
        };
    }

    pub(crate) fn open(&mut self, token: String) {
        self.reset();
        self.opens = Some(token);
        self.anew = true;
        self.phase = Phase::Loading;
    }

    /// Show these without asking YouTube, for the demo.
    pub fn show(&mut self, actions: impl IntoIterator<Item = ChatAction>) {
        self.phase = Phase::Open;
        self.follows = true;
        for action in actions {
            self.apply(action);
        }
    }

    /// Ask at once, from the start.
    pub(crate) fn retry(&mut self) {
        self.next = None;
        self.asked = None;
        self.due = None;
        self.anew = true;
        self.phase = Phase::Loading;
        self.revision += 1;
    }

    pub(crate) fn choose(&mut self, all: bool) {
        let Some(views) = &self.views else { return };
        if self.all == all {
            return;
        }
        self.opens = Some(if all { &views.all } else { &views.top }.clone());
        self.all = all;
        self.clear();
        self.retry();
    }

    fn clear(&mut self) {
        self.rows.clear();
        self.coming.clear();
        self.pinned = None;
        self.follows = true;
    }

    /// The question to ask now, and when to look again.
    fn tick(&mut self, now: Instant, wanted: bool) -> (Option<(u64, String)>, Option<Duration>) {
        if !wanted {
            return (None, None);
        }
        self.release(now);
        let mut ask = None;
        if matches!(self.phase, Phase::Loading | Phase::Open | Phase::Lost(_)) {
            if self.asked.is_some_and(|at| now.duration_since(at) >= PATIENCE) {
                self.failed("YouTube did not answer.".to_owned(), now);
            }
            if self.asked.is_none() && self.due.is_none_or(|due| due <= now) {
                if self.answered.is_some_and(|at| now.duration_since(at) > AWAY) || self.failures >= ANEW {
                    self.anew = true;
                }
                let token = if self.anew { &self.opens } else { &self.next };
                if let Some(token) = token.clone().or_else(|| self.opens.clone()) {
                    self.generation += 1;
                    self.asked = Some(now);
                    ask = Some((self.generation, token));
                }
            }
        }
        let waits = [
            self.asked.map(|at| at + PATIENCE),
            self.due.filter(|_| self.asked.is_none()),
            self.coming.front().map(|(at, _)| *at),
        ];
        let next = waits.into_iter().flatten().min();
        (ask, next.map(|at| at.saturating_duration_since(now)))
    }

    pub(crate) fn answer(&mut self, generation: u64, result: Result<ChatPage, String>, now: Instant) {
        if generation != self.generation || self.asked.is_none() {
            return;
        }
        let page = match result {
            Ok(page) => page,
            Err(error) => return self.failed(error, now),
        };
        self.asked = None;
        self.failures = 0;
        self.answered = Some(now);
        let first = std::mem::take(&mut self.anew);
        if first {
            self.clear();
        }
        if let Some(views) = page.views {
            self.views.get_or_insert(views);
        }
        let wait = Duration::from_millis(page.wait);
        self.due = page.next.is_some().then_some(now + wait);
        self.phase = if page.next.is_some() {
            Phase::Open
        } else {
            Phase::Ended
        };
        self.next = page.next;
        self.revision += 1;
        // What is still to come is late now.
        for (at, _) in &mut self.coming {
            *at = now;
        }
        let steps = (wait.min(Duration::from_secs(10)).as_millis() / STEP.as_millis()).max(1) as usize;
        let count = page.actions.len().max(1);
        for (index, action) in page.actions.into_iter().enumerate() {
            let step = if first { 0 } else { index * steps / count };
            self.coming.push_back((now + STEP * step as u32, action));
        }
        self.release(now);
    }

    fn failed(&mut self, error: String, now: Instant) {
        self.asked = None;
        self.failures += 1;
        let wait = Duration::from_secs(1 << self.failures.min(6)).min(Duration::from_secs(60));
        self.due = Some(now + wait);
        self.phase = Phase::Lost(error);
        self.revision += 1;
    }

    fn release(&mut self, now: Instant) {
        while self.coming.front().is_some_and(|(at, _)| *at <= now) {
            if let Some((_, action)) = self.coming.pop_front() {
                self.apply(action);
                self.revision += 1;
            }
        }
        let most = if self.follows { KEPT } else { KEPT_READING };
        while self.rows.len() > most {
            self.rows.pop_front();
        }
    }

    fn row(&mut self, item: ChatItem) -> Row {
        self.numbers += 1;
        Row {
            number: self.numbers,
            item: Arc::new(item),
        }
    }

    fn apply(&mut self, action: ChatAction) {
        match action {
            ChatAction::Add(item) => {
                if self.rows.iter().all(|row| row.item.id != item.id) {
                    let row = self.row(item);
                    self.rows.push_back(row);
                }
            }
            ChatAction::Replace(id, item) => {
                match self.rows.iter().position(|row| row.item.id == id) {
                    Some(at) => self.rows[at].item = Arc::new(item),
                    None => self.apply(ChatAction::Add(item)),
                }
            }
            ChatAction::Remove(id) => {
                self.rows.retain(|row| row.item.id != id);
                if self.pinned.as_ref().is_some_and(|item| item.id == id) {
                    self.pinned = None;
                }
            }
            ChatAction::RemoveAuthor(author) => {
                self.rows.retain(|row| row.item.author_id != author);
            }
            ChatAction::Pin(item) => self.pinned = Some(Arc::new(item)),
            ChatAction::Unpin => self.pinned = None,
        }
    }
}

impl State {
    /// The video being watched has a live chat, or had one until it ended.
    pub fn has_chat(&self) -> bool {
        self.chat.phase != Phase::Closed
    }

    /// Why there is none though the stream is live.
    pub fn chat_off(&self) -> Option<&str> {
        match self.details.ready().map(|details| &details.chat) {
            Some(ChatOffer::Off(reason)) if self.watching_live() => Some(reason),
            _ => None,
        }
    }

    pub fn chat_open(&self) -> bool {
        self.settings.live_chat && self.has_chat()
    }

    /// The chat of the video that is watched, once its details are there.
    fn offer_chat(&mut self) {
        let watching = self.watching.as_ref().map(|video| &video.id);
        if self.chat.video.as_ref() != watching {
            self.chat.reset();
            self.chat.video = watching.cloned();
        }
        if self.has_chat() {
            return;
        }
        if let Some(details) = self.details.ready()
            && Some(&details.id) == self.chat.video.as_ref()
            && let ChatOffer::Live(token) = &details.chat
        {
            self.chat.open(token.clone());
        }
    }
}

impl App {
    pub(crate) fn chat_tick(&mut self, ctx: &egui::Context) {
        self.state.offer_chat();
        let seen = std::mem::take(&mut self.state.chat.on_screen);
        let visible = ctx.input(|input| input.viewport().visible() != Some(false));
        let wanted = seen && visible && !self.state.tablet.locked;
        let (ask, again) = self.state.chat.tick(Instant::now(), wanted);
        if let Some((generation, token)) = ask {
            self.backend.send(Command::LoadChat { generation, token });
        }
        if let Some(again) = again {
            ctx.request_repaint_after(again);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use youtfast_core::model::Fetch;

    fn item(id: &str, author: &str) -> ChatItem {
        ChatItem {
            id: id.into(),
            author_id: author.into(),
            ..ChatItem::default()
        }
    }

    fn page(ids: std::ops::Range<usize>, next: Option<&str>) -> ChatPage {
        ChatPage {
            actions: ids
                .map(|id| ChatAction::Add(item(&id.to_string(), "a")))
                .collect(),
            next: next.map(str::to_owned),
            wait: 10_000,
            views: Some(ChatViews {
                top: "TOP".into(),
                all: "ALL".into(),
            }),
        }
    }

    const SECOND: Duration = Duration::from_secs(1);

    fn open() -> (Chat, Instant) {
        let now = Instant::now();
        let mut chat = Chat::default();
        chat.open("OPEN".into());
        let (ask, _) = chat.tick(now, true);
        let (generation, token) = ask.unwrap();
        assert_eq!(token, "OPEN");
        chat.answer(generation, Ok(page(0..20, Some("NEXT"))), now);
        assert_eq!((chat.phase.clone(), chat.rows.len()), (Phase::Open, 20));
        (chat, now)
    }

    #[test]
    fn it_asks_when_youtube_wishes_and_only_while_it_is_seen() {
        let (mut chat, now) = open();
        let (ask, again) = chat.tick(now + SECOND, true);
        assert_eq!((ask, again), (None, Some(SECOND * 9)));
        assert_eq!(chat.tick(now + SECOND * 20, false), (None, None));
        let (ask, _) = chat.tick(now + SECOND * 20, true);
        assert_eq!(ask.unwrap().1, "NEXT");
        // One question at a time.
        assert_eq!(chat.tick(now + SECOND * 21, true).0, None);
    }

    #[test]
    fn new_messages_come_little_by_little_and_the_oldest_go() {
        let (mut chat, now) = open();
        let now = now + SECOND * 10;
        let (generation, _) = chat.tick(now, true).0.unwrap();
        chat.answer(generation, Ok(page(20..60, Some("NEXT"))), now);
        assert_eq!(chat.rows.len(), 22);
        let (_, again) = chat.tick(now, true);
        assert_eq!(again, Some(STEP));
        chat.tick(now + SECOND * 9 + STEP, true);
        assert_eq!(chat.rows.len(), 60);
        for reads in [true, false] {
            chat.follows = !reads;
            for id in 100..1000 {
                chat.apply(ChatAction::Add(item(&id.to_string(), "a")));
            }
            chat.release(now);
            assert_eq!(chat.rows.len(), if reads { KEPT_READING } else { KEPT });
        }
    }

    #[test]
    fn a_long_absence_or_several_failures_begin_anew() {
        let (mut chat, now) = open();
        let (ask, _) = chat.tick(now + AWAY + SECOND, true);
        assert_eq!(ask.unwrap().1, "OPEN");

        let (mut chat, now) = open();
        let mut now = now + SECOND * 10;
        for (wait, token) in [(2, "NEXT"), (4, "NEXT"), (8, "NEXT"), (16, "OPEN")] {
            let (ask, _) = chat.tick(now, true);
            let (generation, asked) = ask.unwrap();
            assert_eq!(asked, token);
            chat.answer(generation, Err("offline".into()), now);
            assert_eq!(chat.phase, Phase::Lost("offline".into()));
            assert_eq!(chat.rows.len(), 20);
            let (ask, again) = chat.tick(now, true);
            assert_eq!((ask, again), (None, Some(SECOND * wait)));
            now += SECOND * wait;
        }
        // The button does not wait.
        chat.retry();
        assert!(chat.tick(now - SECOND * 5, true).0.is_some());
    }

    #[test]
    fn a_question_without_an_answer_is_given_up() {
        let (mut chat, now) = open();
        let (first, _) = chat.tick(now + SECOND * 10, true).0.unwrap();
        chat.tick(now + SECOND * 41, true);
        assert!(matches!(chat.phase, Phase::Lost(_)));
        // Its late answer changes nothing.
        chat.answer(first, Ok(page(50..60, Some("X"))), now + SECOND * 42);
        assert_eq!(chat.rows.len(), 20);
    }

    #[test]
    fn an_ended_chat_stays_and_asks_no_more() {
        let (mut chat, now) = open();
        let (generation, _) = chat.tick(now + SECOND * 10, true).0.unwrap();
        chat.answer(generation, Ok(ChatPage::default()), now + SECOND * 10);
        assert_eq!((chat.phase.clone(), chat.rows.len()), (Phase::Ended, 20));
        assert_eq!(chat.tick(now + SECOND * 500, true), (None, None));
    }

    #[test]
    fn removed_messages_go_and_replaced_ones_keep_their_place() {
        let (mut chat, _) = open();
        chat.apply(ChatAction::Remove("3".into()));
        chat.apply(ChatAction::Replace("4".into(), item("4b", "b")));
        assert_eq!(chat.rows[3].item.id, "4b");
        chat.apply(ChatAction::Pin(item("pin", "c")));
        chat.apply(ChatAction::RemoveAuthor("a".into()));
        assert_eq!(chat.rows.len(), 1);
        assert!(chat.pinned.is_some());
        chat.apply(ChatAction::Unpin);
        assert!(chat.pinned.is_none());
    }

    #[test]
    fn the_chat_goes_with_its_video() {
        let mut state = State::default();
        let watch = |state: &mut State, id: &str, chat: ChatOffer| {
            state.watching = Some(youtfast_core::model::Video::from_id(id.into()));
            state.details = Fetch::Ready(youtfast_core::model::Details {
                id: "a".into(),
                chat,
                ..Default::default()
            });
            state.offer_chat();
        };
        watch(&mut state, "a", ChatOffer::Live("OPEN".into()));
        assert!(state.chat_open());
        state.settings.live_chat = false;
        assert!(state.has_chat() && !state.chat_open());
        // The details are still those of the video before.
        watch(&mut state, "b", ChatOffer::Live("OPEN".into()));
        assert!(!state.has_chat());
        watch(&mut state, "a", ChatOffer::Replay);
        assert!(!state.has_chat());
    }

    #[test]
    fn choosing_all_messages_opens_the_other_chat() {
        let (mut chat, now) = open();
        chat.choose(true);
        assert!(chat.rows.is_empty() && chat.phase == Phase::Loading);
        assert_eq!(chat.tick(now, true).0.unwrap().1, "ALL");
    }
}
