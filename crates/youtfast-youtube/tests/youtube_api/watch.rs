//! Watch pages, comments, Shorts' accessibility counts and playability
//! reasons (`YT-11`), and videos of several channels (`YT-12`).

use serde_json::Value;
use youtfast_youtube::innertube;

#[test]
fn a_watch_page_keeps_the_members_only_badge() {
    let page = serde_json::json!({
        "contents": { "twoColumnWatchNextResults": { "results": { "results": { "contents": [
            { "videoPrimaryInfoRenderer": {
                "title": { "runs": [ { "text": "A members-only video" } ] },
                "badges": [ { "metadataBadgeRenderer": {
                    "style": "BADGE_STYLE_TYPE_MEMBERS_ONLY",
                    "label": "Members only"
                } } ]
            } },
            { "videoSecondaryInfoRenderer": {
                "owner": { "videoOwnerRenderer": {
                    "title": { "runs": [ { "text": "A channel" } ] },
                    "navigationEndpoint": { "browseEndpoint": { "browseId": "UCaaaaaaaaaaaaaaaaaaaaaa" } }
                } },
                "attributedDescription": { "content": "" }
            } }
        ] } } } }
    });
    let details = innertube::watch::parse_details(&page, "ddddddddddd");
    assert_eq!(details.members_only, Some(true));
    assert_eq!(details.title, "A members-only video");
}

#[test]
fn a_watch_page_distinguishes_confirmed_public_from_missing_primary() {
    let public_page = serde_json::json!({
        "contents": { "twoColumnWatchNextResults": { "results": { "results": { "contents": [
            { "videoPrimaryInfoRenderer": {
                "title": { "runs": [ { "text": "Public video" } ] }
            } }
        ] } } } }
    });
    assert_eq!(
        innertube::watch::parse_details(&public_page, "ddddddddddd").members_only,
        Some(false)
    );
    let empty_page = serde_json::json!({});
    assert_eq!(
        innertube::watch::parse_details(&empty_page, "ddddddddddd").members_only,
        None
    );
}

#[test]
fn a_watch_page_reads_likes_chapters_and_comments_wherever_they_are() {
    // No like button, no comments panel: the like entity, the chapter list
    // and the comments section of the page answer instead.
    let page = serde_json::json!({
        "contents": { "twoColumnWatchNextResults": { "results": { "results": { "contents": [
            { "videoPrimaryInfoRenderer": { "title": { "simpleText": "A video" } } },
            { "commentsEntryPointHeaderRenderer": { "commentCount": { "simpleText": "321" } } },
            { "itemSectionRenderer": {
                "sectionIdentifier": "comment-item-section",
                "contents": [ { "continuationItemRenderer": { "continuationEndpoint": {
                    "continuationCommand": { "token": "section-token" }
                } } } ]
            } }
        ] } } } },
        "engagementPanels": [ { "engagementPanelSectionListRenderer": {
            "panelIdentifier": "engagement-panel-macro-markers-description-chapters",
            "content": { "macroMarkersListRenderer": { "contents": [
                { "macroMarkersListItemRenderer": {
                    "title": { "simpleText": "Intro" },
                    "onTap": { "watchEndpoint": { "startTimeSeconds": 0 } }
                } },
                { "macroMarkersListItemRenderer": {
                    "title": { "simpleText": "Intro, again" },
                    "timeDescription": { "simpleText": "0:00" }
                } },
                { "macroMarkersListItemRenderer": {
                    "title": { "simpleText": "Body" },
                    "timeDescription": { "simpleText": "1:05" }
                } }
            ] } }
        } } ],
        "frameworkUpdates": { "entityBatchUpdate": { "mutations": [
            { "payload": { "likeCountEntity": { "likeCountIfIndifferent": { "content": "1,234" } } } }
        ] } }
    });
    let details = innertube::watch::parse_details(&page, "ddddddddddd");
    assert_eq!(details.likes, Some(1_234));
    let chapters: Vec<(&str, u32)> = details
        .chapters
        .iter()
        .map(|chapter| (chapter.name.as_str(), chapter.seconds))
        .collect();
    assert_eq!(chapters, [("Intro", 0), ("Body", 65)]);
    assert_eq!(details.comments_token.as_deref(), Some("section-token"));
    assert_eq!(details.comment_count, Some(321));

    // The like button and the comments panel take precedence.
    let mut page = page;
    page["contents"]["twoColumnWatchNextResults"]["results"]["results"]["contents"][0]["videoPrimaryInfoRenderer"]
        ["videoActions"] = serde_json::json!({ "menuRenderer": {
        "topLevelButtons": [ { "segmentedLikeDislikeButtonViewModel": {
            "likeButtonViewModel": { "likeButtonViewModel": { "toggleButtonViewModel": {
                "toggleButtonViewModel": { "defaultButtonViewModel": {
                    "buttonViewModel": { "title": "42" }
                } }
            } } }
        } } ]
    } });
    page["engagementPanels"].as_array_mut().unwrap().push(
        serde_json::json!({ "engagementPanelSectionListRenderer": {
            "panelIdentifier": "engagement-panel-comments-section",
            "header": { "engagementPanelTitleHeaderRenderer": {
                "contextualInfo": { "simpleText": "1,000" }
            } },
            "content": { "continuationItemRenderer": { "continuationEndpoint": {
                "continuationCommand": { "token": "panel-token" }
            } } }
        } }),
    );
    let details = innertube::watch::parse_details(&page, "ddddddddddd");
    assert_eq!(details.likes, Some(42));
    assert_eq!(details.comments_token.as_deref(), Some("panel-token"));
    assert_eq!(details.comment_count, Some(1_000));
}

#[test]
fn comment_button_continuations_keep_replies_and_next_page() {
    let page = serde_json::json!({
        "onResponseReceivedEndpoints": [{
            "appendContinuationItemsAction": { "continuationItems": [
                { "commentThreadRenderer": {
                    "comment": { "commentRenderer": {
                        "commentId": "comment-id",
                        "contentText": { "simpleText": "A comment" }
                    } },
                    "replies": { "commentRepliesRenderer": { "contents": [{
                        "continuationItemRenderer": { "button": { "buttonRenderer": {
                            "command": { "continuationCommand": { "token": "replies-next" } }
                        } } }
                    }] } }
                } },
                { "continuationItemRenderer": { "button": { "buttonRenderer": {
                    "command": { "continuationCommand": { "token": "comments-next" } }
                } } } }
            ] }
        }]
    });
    let (rows, next) = innertube::watch::parse_comments_page(&page, "aaaaaaaaaaa");
    assert_eq!(rows[0].id, "comment-id");
    assert_eq!(rows[0].replies_token.as_deref(), Some("replies-next"));
    assert_eq!(next.as_deref(), Some("comments-next"));
}

fn modern_comment_surface_page(content: &str) -> Value {
    serde_json::json!({
        "onResponseReceivedEndpoints": [{
            "reloadContinuationItemsCommand": { "continuationItems": [{
                "commentThreadRenderer": {
                    "commentViewModel": { "commentViewModel": {
                        "commentId": "comment-id",
                        "commentKey": "comment-entity",
                        "commentSurfaceKey": "surface-entity"
                    } }
                }
            }] }
        }],
        "frameworkUpdates": { "entityBatchUpdate": { "mutations": [
            { "entityKey": "unrelated-surface", "payload": {
                "commentSurfaceEntityPayload": {
                    "voiceReplyContainerViewModel": { "voiceReplyContainerViewModel": {
                        "transcriptText": { "content": "Another comment's transcript" }
                    } }
                }
            } },
            { "entityKey": "comment-entity", "payload": { "commentEntityPayload": {
                "properties": { "commentId": "comment-id", "content": { "content": content } }
            } } },
            { "entityKey": "surface-entity", "payload": {
                "commentSurfaceEntityPayload": {
                    "imageAttachmentViewModel": { "commentImageAttachmentViewModel": {
                        "image": { "sources": [
                            { "url": "https://example.com/small.webp", "width": 160 },
                            { "url": "https://example.com/attachment.webp", "width": 640 }
                        ] }
                    } },
                    "voiceReplyContainerViewModel": { "voiceReplyContainerViewModel": {
                        "transcriptText": { "content": "A voice transcript" }
                    } }
                }
            } }
        ] } }
    })
}

#[test]
fn modern_comment_surfaces_keep_images_and_voice_transcripts() {
    let page = modern_comment_surface_page("");
    let (rows, _) = innertube::watch::parse_comments_page(&page, "aaaaaaaaaaa");
    assert_eq!(
        rows[0].image.as_deref(),
        Some("https://example.com/attachment.webp")
    );
    assert_eq!(
        rows[0].text,
        vec![youtfast_core::model::Span::Text(
            "A voice transcript".into()
        )]
    );
}

#[test]
fn modern_comment_surface_transcripts_do_not_replace_written_content() {
    let page = modern_comment_surface_page("Written content");
    let (rows, _) = innertube::watch::parse_comments_page(&page, "aaaaaaaaaaa");
    assert_eq!(
        rows[0].text,
        vec![youtfast_core::model::Span::Text("Written content".into())]
    );
}

#[test]
fn comment_threads_keep_pinned_priority_in_both_models() {
    for modern in [false, true] {
        for pinned in [false, true] {
            let mut page = modern_comment_surface_page("A comment");
            let thread = &mut page["onResponseReceivedEndpoints"][0]["reloadContinuationItemsCommand"]
                ["continuationItems"][0]["commentThreadRenderer"];
            if !modern {
                thread.as_object_mut().unwrap().remove("commentViewModel");
                thread["comment"] = serde_json::json!({ "commentRenderer": {
                    "commentId": "comment-id",
                    "contentText": { "simpleText": "A comment" }
                } });
            }
            thread["renderingPriority"] = serde_json::json!(if pinned {
                "RENDERING_PRIORITY_PINNED_COMMENT"
            } else {
                "RENDERING_PRIORITY_UNKNOWN"
            });
            let (rows, _) = innertube::watch::parse_comments_page(&page, "aaaaaaaaaaa");
            assert_eq!(rows[0].pinned, pinned, "modern={modern}, pinned={pinned}");
        }
    }
}

#[test]
fn shorts_accessibility_counts_keep_spelled_out_multipliers() {
    for (count, expected) in [
        ("63 million", 63_000_000),
        ("1.5 thousand", 1_500),
        ("2.3 billion", 2_300_000_000),
        ("1,234", 1_234),
        ("63M", 63_000_000),
        ("0", 0),
    ] {
        let short = serde_json::json!({ "shortsLockupViewModel": {
            "entityId": "shorts-shelf-item-aaaaaaaaaaa",
            "thumbnail": { "sources": [{ "url": "https://example.com/short.webp" }] },
            "accessibilityText": format!("A short, {count} views - play Short")
        } });
        let videos = innertube::items::collect_videos_and_ctoken(&short).0;
        assert_eq!(videos[0].views, Some(expected), "count={count}");
    }
}

#[test]
fn yt11_a_bot_check_in_http_200_playability_reason_is_a_request_limit() {
    let value = serde_json::json!({
        "playabilityStatus": {
            "status": "LOGIN_REQUIRED",
            "reason": "Sign in to confirm you're not a bot"
        }
    });
    assert!(innertube::client::response_reports_limit(200, &value));
}

#[test]
fn yt11_a_bot_check_in_http_403_error_message_is_not_an_account_rejection() {
    let value = serde_json::json!({"error": {"message": "Sign in to confirm you're not a bot"}});
    assert!(innertube::client::response_reports_limit(403, &value));
    let value = serde_json::json!({"error": {"message": "Invalid credentials"}});
    assert!(!innertube::client::response_reports_limit(403, &value));
}

#[test]
fn yt11_a_sign_in_reason_without_bot_check_wording_is_not_a_request_limit() {
    let value = serde_json::json!({
        "playabilityStatus": {
            "status": "LOGIN_REQUIRED",
            "reason": "Sign in to confirm your age"
        }
    });
    assert!(!innertube::client::response_reports_limit(200, &value));
}

#[test]
fn yt12_a_video_of_several_channels_is_the_first_ones() {
    let member = |name: &str, id: &str, line: &str| {
        serde_json::json!({ "listItemViewModel": {
            "title": { "content": name, "commandRuns": [ { "onTap": { "innertubeCommand": {
                "browseEndpoint": { "browseId": id } } } } ] },
            "subtitle": { "content": line },
            "leadingAccessory": { "avatarViewModel": { "image": { "sources": [
                { "url": format!("https://yt3.ggpht.com/{id}=s88") } ] } } }
        } })
    };
    let page = serde_json::json!({
        "contents": { "twoColumnWatchNextResults": { "results": { "results": { "contents": [
            { "videoSecondaryInfoRenderer": { "owner": { "videoOwnerRenderer": {
                "attributedTitle": { "content": "One and Two" },
                "navigationEndpoint": { "showDialogCommand": { "panelLoadingStrategy": {
                    "inlineContent": { "dialogViewModel": { "customContent": { "listViewModel": {
                        "listItems": [
                            member("One", "UCaaaaaaaaaaaaaaaaaaaaaa",
                                "\u{200e}\u{2068}@one\u{2069} \u{2022} \u{2068}1.68M subscribers\u{2069}"),
                            member("Two", "UCbbbbbbbbbbbbbbbbbbbbbb",
                                "\u{200e}\u{2068}@two\u{2069} \u{2022} \u{2068}48.1K subscribers\u{2069}")
                        ]
                    } } } }
                } } }
            } } } }
        ] } } } }
    });
    let details = innertube::watch::parse_details(&page, "ddddddddddd");
    assert_eq!(details.channel.name, "One");
    assert_eq!(details.channel.id, "UCaaaaaaaaaaaaaaaaaaaaaa");
    assert_eq!(
        details.channel.avatar.as_deref(),
        Some("https://yt3.ggpht.com/UCaaaaaaaaaaaaaaaaaaaaaa=s88")
    );
    assert_eq!(details.subscribers, Some(1_680_000));
}
