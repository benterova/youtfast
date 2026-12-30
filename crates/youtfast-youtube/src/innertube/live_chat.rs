//! The live chat of a stream or premiere: `live_chat/get_live_chat`, signed out. Reading only.

use serde_json::{Value, json};

use super::client::Client;
use super::edit::{Lookup as _, text};
use youtfast_core::chat::{
    ChatAction, ChatItem, ChatKind, ChatOffer, ChatPage, ChatPiece, ChatViews, PaidColors,
};

/// When YouTube names no time until the next answer, and the shortest and longest that is believed.
const WAIT: u64 = 5_000;
const SHORTEST: u64 = 1_000;
const LONGEST: u64 = 60_000;

pub async fn live_chat(rp: &Client, token: &str) -> Result<ChatPage, String> {
    let page = rp
        .post_raw("live_chat/get_live_chat", &json!({ "continuation": token }), false, None)
        .await
        .map_err(super::text)?;
    Ok(parse_chat(&page))
}

/// What the watch page says about a chat.
pub(super) fn parse_offer(page: &Value) -> ChatOffer {
    let Some(bar) = page.at("/contents/twoColumnWatchNextResults/conversationBar") else {
        return ChatOffer::None;
    };
    if let Some(chat) = bar.get("liveChatRenderer") {
        if chat.get("isReplay").and_then(Value::as_bool) == Some(true) {
            return ChatOffer::Replay;
        }
        if let Some((token, _)) = continuation(chat) {
            return ChatOffer::Live(token);
        }
    }
    let message = bar.at("/conversationBarRenderer/availabilityMessage/messageRenderer/text");
    text(message).map_or(ChatOffer::None, ChatOffer::Off)
}

/// The next token and the wait before it. The key names how YouTube would push the next answer to its own page.
fn continuation(chat: &Value) -> Option<(String, u64)> {
    let next = chat.at("/continuations/0")?.as_object()?.values().next()?;
    let token = next.get("continuation")?.as_str()?.to_owned();
    let wait = next.get("timeoutMs").and_then(Value::as_u64).unwrap_or(WAIT);
    Some((token, wait.clamp(SHORTEST, LONGEST)))
}

pub fn parse_chat(page: &Value) -> ChatPage {
    let Some(chat) = page.at("/continuationContents/liveChatContinuation") else {
        return ChatPage::default();
    };
    let (next, wait) = continuation(chat).unzip();
    let actions = chat.get("actions").and_then(Value::as_array);
    ChatPage {
        actions: actions.into_iter().flatten().filter_map(action).collect(),
        next,
        wait: wait.unwrap_or(WAIT),
        views: views(chat),
    }
}

fn views(chat: &Value) -> Option<ChatViews> {
    let items = chat
        .at("/header/liveChatHeaderRenderer/viewSelector/sortFilterSubMenuRenderer/subMenuItems")?
        .as_array()?;
    // The first shows the messages YouTube thinks best, the second all.
    let token = |index: usize| {
        let token = items.get(index)?.at("/continuation/reloadContinuationData/continuation")?;
        token.as_str().map(str::to_owned)
    };
    Some(ChatViews {
        top: token(0)?,
        all: token(1)?,
    })
}

fn action(value: &Value) -> Option<ChatAction> {
    let (key, action) = value
        .as_object()?
        .iter()
        .find(|(key, _)| key.ends_with("Action") || key.ends_with("Command"))?;
    let id = |key: &str| action.get(key).and_then(Value::as_str).map(str::to_owned);
    match key.as_str() {
        "addChatItemAction" => Some(ChatAction::Add(item(action.get("item")?)?)),
        "replaceChatItemAction" => {
            let target = id("targetItemId")?;
            // A placeholder stands for a message that is still looked at.
            Some(match item(action.get("replacementItem")?) {
                Some(item) => ChatAction::Replace(target, item),
                None => ChatAction::Remove(target),
            })
        }
        "removeChatItemAction" | "markChatItemAsDeletedAction" => {
            Some(ChatAction::Remove(id("targetItemId")?))
        }
        "removeChatItemByAuthorAction" | "markChatItemsByAuthorAsDeletedAction" => {
            Some(ChatAction::RemoveAuthor(id("externalChannelId")?))
        }
        "addBannerToLiveChatCommand" => {
            let banner = action.at("/bannerRenderer/liveChatBannerRenderer/contents")?;
            banner.get("liveChatTextMessageRenderer")?;
            Some(ChatAction::Pin(item(banner)?))
        }
        "removeBannerForLiveChatCommand" => Some(ChatAction::Unpin),
        _ => None,
    }
}

fn item(value: &Value) -> Option<ChatItem> {
    let (key, row) = value.as_object()?.iter().next()?;
    let kind = match key.as_str() {
        "liveChatTextMessageRenderer" => ChatKind::Message,
        "liveChatPaidMessageRenderer" => ChatKind::Paid {
            amount: text(row.get("purchaseAmountText"))?,
            colors: colors(row, "headerBackgroundColor", "headerTextColor", "bodyBackgroundColor", "bodyTextColor"),
            sticker: None,
        },
        "liveChatPaidStickerRenderer" => ChatKind::Paid {
            amount: text(row.get("purchaseAmountText"))?,
            colors: colors(
                row,
                "moneyChipBackgroundColor",
                "moneyChipTextColor",
                "backgroundColor",
                "authorNameTextColor",
            ),
            sticker: picture(row.get("sticker"), 96),
        },
        "liveChatMembershipItemRenderer" => ChatKind::Member(
            text(row.get("headerPrimaryText")).or_else(|| text(row.get("headerSubtext")))?,
        ),
        "liveChatSponsorshipsGiftPurchaseAnnouncementRenderer" => {
            let header = row.at("/header/liveChatSponsorshipsHeaderRenderer")?;
            let mut item = person(header);
            item.id = row.get("id")?.as_str()?.to_owned();
            item.author_id = string(row, "authorExternalChannelId");
            item.kind = ChatKind::Member(text(header.get("primaryText"))?);
            return Some(item);
        }
        "liveChatSponsorshipsGiftRedemptionAnnouncementRenderer" => {
            ChatKind::Member(text(row.get("message"))?)
        }
        "liveChatViewerEngagementMessageRenderer" => ChatKind::Notice,
        _ => return None,
    };
    let mut item = person(row);
    item.id = row.get("id")?.as_str()?.to_owned();
    if key != "liveChatSponsorshipsGiftRedemptionAnnouncementRenderer" {
        item.pieces = pieces(row.get("message"));
    }
    let empty = item.pieces.is_empty();
    item.kind = kind;
    let says_nothing = matches!(item.kind, ChatKind::Message | ChatKind::Notice) && empty;
    (!says_nothing).then_some(item)
}

fn string(row: &Value, key: &str) -> String {
    row.get(key).and_then(Value::as_str).unwrap_or_default().to_owned()
}

/// Who wrote it, with the badges.
fn person(row: &Value) -> ChatItem {
    let mut item = ChatItem {
        author: text(row.get("authorName")).unwrap_or_default(),
        author_id: string(row, "authorExternalChannelId"),
        avatar: picture(row.get("authorPhoto"), 64),
        ..ChatItem::default()
    };
    let badges = row.get("authorBadges").and_then(Value::as_array);
    for badge in badges.into_iter().flatten() {
        let Some(badge) = badge.get("liveChatAuthorBadgeRenderer") else {
            continue;
        };
        match badge.at("/icon/iconType").and_then(Value::as_str) {
            Some("OWNER") => item.owner = true,
            Some("MODERATOR") => item.moderator = true,
            Some("VERIFIED") => item.verified = true,
            _ => {
                if let Some(picture) = picture(badge.get("customThumbnail"), 32) {
                    item.member = true;
                    item.badge = Some(picture);
                }
            }
        }
    }
    item
}

fn colors(row: &Value, head: &str, head_text: &str, body: &str, body_text: &str) -> PaidColors {
    let usual = PaidColors::default();
    let color = |key: &str, usual: u32| {
        let color = row.get(key).and_then(Value::as_u64);
        color.and_then(|color| u32::try_from(color).ok()).unwrap_or(usual)
    };
    PaidColors {
        head: color(head, usual.head),
        head_text: color(head_text, usual.head_text),
        body: color(body, usual.body),
        body_text: color(body_text, usual.body_text),
    }
}

/// The smallest picture that is at least this wide, else the largest there is.
fn picture(value: Option<&Value>, width: u64) -> Option<String> {
    let all = value?.get("thumbnails")?.as_array()?;
    let wide = |picture: &&Value| picture.get("width").and_then(Value::as_u64).unwrap_or(0);
    let enough = all.iter().filter(|picture| wide(picture) >= width).min_by_key(wide);
    let url = enough.or_else(|| all.iter().max_by_key(wide))?.get("url")?.as_str()?;
    Some(match url.strip_prefix("//") {
        Some(rest) => format!("https://{rest}"),
        None => url.to_owned(),
    })
    .filter(|url| url.starts_with("https://"))
}

fn pieces(message: Option<&Value>) -> Vec<ChatPiece> {
    let Some(message) = message else {
        return Vec::new();
    };
    let Some(runs) = message.get("runs").and_then(Value::as_array) else {
        let text = text(Some(message)).filter(|text| !text.is_empty());
        return text.map(ChatPiece::Text).into_iter().collect();
    };
    let mut pieces: Vec<ChatPiece> = Vec::new();
    for run in runs {
        if let Some(emoji) = run.get("emoji") {
            let shortcut = emoji.at("/shortcuts/0").and_then(Value::as_str);
            let own = emoji.get("isCustomEmoji").and_then(Value::as_bool) == Some(true);
            let character = emoji.get("emojiId").and_then(Value::as_str).filter(|_| !own);
            let name = character.or(shortcut).unwrap_or("□").to_owned();
            match picture(emoji.get("image"), 48) {
                Some(url) => pieces.push(ChatPiece::Emoji { url, name }),
                None => push(&mut pieces, &name),
            }
        } else if let Some(text) = run.get("text").and_then(Value::as_str) {
            push(&mut pieces, text);
        }
    }
    pieces
}

fn push(pieces: &mut Vec<ChatPiece>, text: &str) {
    match pieces.last_mut() {
        Some(ChatPiece::Text(last)) => last.push_str(text),
        _ if text.is_empty() => {}
        _ => pieces.push(ChatPiece::Text(text.to_owned())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CHAT: &str = include_str!("live_chat_sample.json");

    fn page() -> ChatPage {
        parse_chat(&serde_json::from_str(CHAT).unwrap())
    }

    fn added(page: &ChatPage) -> Vec<&ChatItem> {
        let added = page.actions.iter().filter_map(|action| match action {
            ChatAction::Add(item) => Some(item),
            _ => None,
        });
        added.collect()
    }

    #[test]
    fn the_wait_and_the_next_token_are_youtubes() {
        let page = page();
        assert_eq!((page.next.as_deref(), page.wait), (Some("NEXT"), 10_000));
        let views = page.views.unwrap();
        assert_eq!((views.top.as_str(), views.all.as_str()), ("TOP", "ALL"));
    }

    #[test]
    fn a_message_has_its_author_badges_text_and_emoji() {
        let page = page();
        let item = added(&page)[0];
        assert_eq!((item.author.as_str(), item.author_id.as_str()), ("@ana", "UCana"));
        assert!(item.moderator && item.member && !item.owner && !item.verified);
        assert_eq!(item.badge.as_deref(), Some("https://yt3.ggpht.com/badge=s32"));
        assert_eq!(item.avatar.as_deref(), Some("https://yt4.ggpht.com/ana=s64"));
        let emoji = |url: &str, name: &str| ChatPiece::Emoji {
            url: url.into(),
            name: name.into(),
        };
        assert_eq!(
            item.pieces,
            [
                ChatPiece::Text("hello world ".into()),
                emoji("https://yt3.ggpht.com/wave=w48", ":_wave:"),
                emoji("https://fonts.gstatic.com/fire.png", "🔥"),
            ]
        );
    }

    #[test]
    fn money_and_memberships_keep_youtubes_words() {
        let page = page();
        let items = added(&page);
        let ChatKind::Paid { amount, colors, .. } = &items[1].kind else {
            panic!("{:?}", items[1]);
        };
        assert_eq!((amount.as_str(), colors.head), ("€5.00", 0xff00_bfa5));
        let ChatKind::Paid { sticker, .. } = &items[2].kind else {
            panic!("{:?}", items[2]);
        };
        assert_eq!(sticker.as_deref(), Some("https://lh3.googleusercontent.com/sticker"));
        assert_eq!(items[3].kind, ChatKind::Member("Welcome to the club!".into()));
        assert_eq!(items[4].kind, ChatKind::Member("Gifted 5 memberships".into()));
        assert_eq!(items[4].author, "@gil");
        assert_eq!(items[5].kind, ChatKind::Notice);
        assert_eq!(items.len(), 6);
    }

    #[test]
    fn messages_are_replaced_removed_and_pinned() {
        let page = page();
        let rest: Vec<_> = page
            .actions
            .iter()
            .filter(|action| !matches!(action, ChatAction::Add(_)))
            .collect();
        assert!(matches!(rest[0], ChatAction::Replace(id, item) if id == "p1" && item.id == "p1"));
        assert_eq!(rest[1], &ChatAction::Remove("m1".into()));
        assert_eq!(rest[2], &ChatAction::RemoveAuthor("UCana".into()));
        assert!(matches!(rest[3], ChatAction::Pin(item) if item.owner));
        assert_eq!(rest[4], &ChatAction::Unpin);
        assert_eq!(rest.len(), 5);
    }

    #[test]
    fn an_answer_without_a_chat_is_its_end() {
        assert_eq!(parse_chat(&json!({ "responseContext": {} })).next, None);
        let over = json!({ "continuationContents": { "liveChatContinuation": { "actions": [] } } });
        assert_eq!(parse_chat(&over).next, None);
    }

    #[test]
    fn the_watch_page_offers_a_chat_refuses_it_or_says_nothing() {
        let page = |bar: Value| {
            json!({ "contents": { "twoColumnWatchNextResults": { "conversationBar": bar } } })
        };
        let chat = |replay: bool| {
            page(json!({ "liveChatRenderer": {
                "continuations": [{ "reloadContinuationData": { "continuation": "OPEN" } }],
                "isReplay": replay,
            } }))
        };
        assert_eq!(parse_offer(&chat(false)), ChatOffer::Live("OPEN".into()));
        assert_eq!(parse_offer(&chat(true)), ChatOffer::Replay);
        let off = page(json!({ "conversationBarRenderer": { "availabilityMessage": {
            "messageRenderer": { "text": { "runs": [{ "text": "Chat is disabled for this live stream." }] } },
        } } }));
        let reason = "Chat is disabled for this live stream.";
        assert_eq!(parse_offer(&off), ChatOffer::Off(reason.into()));
        assert_eq!(parse_offer(&json!({})), ChatOffer::None);
    }
}
