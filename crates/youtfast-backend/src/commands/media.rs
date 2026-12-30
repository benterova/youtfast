use crate::{CommentsKey, Context, Event};
use youtfast_youtube::innertube;

pub(super) async fn playlist_more(
    context: &Context,
    generation: u64,
    id: String,
    more: innertube::More,
) {
    let result = innertube::more_videos(&context.rp, &more).await;
    context.send(Event::PlayingPlaylist {
        generation,
        id,
        result,
    });
}

pub(super) async fn details(context: &Context, generation: u64, id: String, allow_probe: bool) {
    let rp = if allow_probe {
        context.rp.for_user_request()
    } else {
        context.rp.clone()
    };
    let result = innertube::details(&rp, &id).await;
    if let Err(error) = &result {
        log::warn!("loading the details of {id} failed: {error}");
    }
    context.send(Event::Details {
        generation,
        result: Box::new(result),
    });
}

pub(super) async fn extras(context: &Context, generation: u64, id: String, language: String) {
    let result = youtfast_youtube::extras::load(&context.rp, &id, &language).await;
    context.send(Event::Extras { generation, result });
}

pub(super) async fn comments(
    context: &Context,
    generation: u64,
    key: CommentsKey,
    video_id: String,
    token: String,
    allow_probe: bool,
    visitor_data: Option<String>,
) {
    let rp = if allow_probe {
        context.rp.for_user_request()
    } else {
        context.rp.clone()
    };
    let result = innertube::comments(&rp, &token, visitor_data.as_deref(), &video_id).await;
    if let Err(error) = &result {
        log::warn!("loading comments failed: {error}");
    }
    context.send(Event::Comments {
        generation,
        key,
        token,
        result,
    });
}

pub(super) async fn live_chat(context: &Context, generation: u64, token: String) {
    let result = innertube::live_chat(&context.rp, &token).await;
    if let Err(error) = &result {
        log::warn!("loading the live chat failed: {error}");
    }
    context.send(Event::Chat { generation, result });
}

pub(super) async fn segments(context: &Context, id: String) {
    let lookup = id.clone();
    match tokio::task::spawn_blocking(move || youtfast_youtube::sponsorblock::segments(&lookup))
        .await
    {
        Ok(Ok(segments)) => context.send(Event::Segments { id, segments }),
        Ok(Err(error)) => log::warn!("{error}"),
        Err(error) => log::warn!("the SponsorBlock lookup stopped: {error}"),
    }
}
