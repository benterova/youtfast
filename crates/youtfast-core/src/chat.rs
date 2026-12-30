//! The live chat of a stream or premiere: what YouTube sends, in the app's own words.

/// Whether the video being watched has a live chat.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum ChatOffer {
    /// Not a live stream, or nothing is said about a chat.
    #[default]
    None,
    /// The continuation token that opens it.
    Live(String),
    /// There is none, with YouTube's reason.
    Off(String),
    /// The stream is over; its chat could be played back with the video.
    Replay,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ChatPiece {
    Text(String),
    /// A picture in the text. `name` stands for it where there are no pictures.
    Emoji { url: String, name: String },
}

/// Colours as YouTube sends them: alpha, red, green, blue.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PaidColors {
    pub head: u32,
    pub head_text: u32,
    pub body: u32,
    pub body_text: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum ChatKind {
    #[default]
    Message,
    /// A Super Chat or Super Sticker, with the amount as YouTube words it.
    Paid {
        amount: String,
        colors: PaidColors,
        sticker: Option<String>,
    },
    /// A new member, a milestone or gifted memberships, in YouTube's words.
    Member(String),
    /// Something YouTube says itself.
    Notice,
}

impl Default for PaidColors {
    fn default() -> Self {
        Self {
            head: 0xff00_bfa5,
            head_text: 0xff00_0000,
            body: 0xff1d_e9b6,
            body_text: 0xff00_0000,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChatItem {
    pub id: String,
    pub author: String,
    pub author_id: String,
    pub avatar: Option<String>,
    pub pieces: Vec<ChatPiece>,
    pub owner: bool,
    pub moderator: bool,
    pub verified: bool,
    pub member: bool,
    /// The channel's own picture for its members.
    pub badge: Option<String>,
    pub kind: ChatKind,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ChatAction {
    Add(ChatItem),
    /// Another message in the place of this one.
    Replace(String, ChatItem),
    Remove(String),
    /// Everything by this channel.
    RemoveAuthor(String),
    Pin(ChatItem),
    Unpin,
}

/// The two selections of messages, with the token that opens each.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChatViews {
    pub top: String,
    pub all: String,
}

/// One answer of the chat.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChatPage {
    pub actions: Vec<ChatAction>,
    /// The token of the next answer. `None`: the chat is over.
    pub next: Option<String>,
    /// When to ask for it, in milliseconds, as YouTube wishes.
    pub wait: u64,
    /// Only in the first answer.
    pub views: Option<ChatViews>,
}
