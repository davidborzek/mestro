//! The session protocol loop: auth, request/response matching by
//! message_id, push-event dispatch and the player/queue matching
//! to the display's player.

use super::command::{command_for, command_frame};
use super::external::ExternalTracker;
use super::parse::{
    http_base_from_ws, parse_active_queue, parse_event, parse_media_entry, parse_player, MaEvent,
    PlayerSnapshot,
};
use super::translate;
use super::AuthError;
use super::Config;
use crate::providers::{Enqueue, MediaEntry, SourceCommand, SourceEvent};
use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use std::collections::HashMap;
use tokio_tungstenite::tungstenite::Message;

pub(super) async fn run_session(
    cfg: &Config,
    cmd_rx: &mut tokio::sync::mpsc::UnboundedReceiver<SourceCommand>,
    events: &tokio::sync::mpsc::UnboundedSender<SourceEvent>,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    run_session_settling(cfg, cmd_rx, events, SETTLE).await
}

/// `run_session` with the settle time of the availability switch
/// injected (tests shorten it instead of waiting [`SETTLE`])
async fn run_session_settling(
    cfg: &Config,
    cmd_rx: &mut tokio::sync::mpsc::UnboundedReceiver<SourceCommand>,
    events: &tokio::sync::mpsc::UnboundedSender<SourceEvent>,
    settle: std::time::Duration,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    // (an unconfigured source never reaches this — the retry loop
    // idles on `configured()` instead of dialing)
    // bounded dial: a black-holed route must not swallow
    // Reconnects for minutes
    let (ws, _) = tokio::time::timeout(
        std::time::Duration::from_secs(10),
        tokio_tungstenite::connect_async(cfg.ws_url.clone()),
    )
    .await
    .map_err(|_| std::io::Error::new(std::io::ErrorKind::TimedOut, "connect timeout"))??;
    tracing::info!("ma: connected to {}", cfg.ws_url);
    let (mut sink, mut stream) = ws.split();
    let img_base = http_base_from_ws(&cfg.ws_url);

    let mut msg_id: u64 = 0;
    let mut matched_id: Option<String> = None;
    // since when the matched player has been unavailable (the settle
    // rule of `try_pick`)
    let mut unavailable_since: Option<std::time::Instant> = None;
    // the `unavailable_since` whose settle time already ran a pick: the
    // deadline fires once per outage, not in a loop while nothing
    // better exists (the next player event picks again anyway)
    let mut settle_checked: Option<std::time::Instant> = None;
    // the player each in-flight command was sent for: a late error of
    // a command for a player that is no longer the match is not the
    // new match's
    let mut command_targets: HashMap<u64, String> = HashMap::new();
    // the in-flight players/all requests: only their replies are the
    // full list (other array replies take the same branch below)
    let mut players_list_reqs: std::collections::HashSet<u64> = std::collections::HashSet::new();
    let mut players = Players::new();
    // what the display was last told about the matched player's
    // availability; None = nothing yet, so the first pass of every
    // session reports (a notice from before a reconnect cannot go stale)
    let mut reported_unavailable: Option<Option<String>> = None;
    let mut active_queue_req: Option<u64> = None;
    let mut matched_queue: Option<String> = None;
    // pending player_queues/items request + the index it must ship
    let mut items_req: Option<u64> = None;
    let mut current_index: usize = usize::MAX;
    // pending library request: (message_id, reply key)
    let mut browse_req: Option<(u64, String)> = None;
    // pending music/search request + its query (the stale key)
    let mut search_req: Option<(u64, String)> = None;
    // chained artists/get alongside artist_albums: delivers the
    // artist's own image as a late SubjectImage event
    let mut artist_get_req: Option<(u64, String)> = None;
    let mut shuffle_play = super::shuffle::ShufflePlay::default();
    // the display player's external source (AirPlay & co.) — see external.rs
    let mut external = ExternalTracker::default();

    // first message must be auth (with a message_id — see module docs)
    sink.send(Message::Text(
        command_frame(msg_id, "auth", json!({ "token": cfg.token })).into(),
    ))
    .await?;
    msg_id += 1;
    sink.send(Message::Text(
        command_frame(msg_id, "players/all", json!({})).into(),
    ))
    .await?;
    players_list_reqs.insert(msg_id);
    msg_id += 1;

    loop {
        tokio::select! {
            // nothing else wakes the session when an outage just ends
            // quietly: the settle time must fire on its own
            () = settle_deadline(unavailable_since.filter(|since| Some(*since) != settle_checked), settle) => {
                settle_checked = unavailable_since;
                let pick = try_pick_settling(&mut matched_id, &mut unavailable_since, &players, &cfg.player_name, cfg.own_player_id.as_deref(), std::time::Instant::now(), settle);
                if pick == Pick::Switched {
                    matched_queue = None;
                    active_queue_req = None;
                    items_req = None;
                    current_index = usize::MAX;
                    shuffle_play.cancel();
                    external = ExternalTracker::default();
                    forget_shown_player(events);
                    if let Some(pid) = matched_id.as_deref() {
                        sink.send(Message::Text(command_frame(
                            msg_id,
                            "player_queues/get_active_queue",
                            json!({ "player_id": pid }),
                        ).into()))
                        .await?;
                        active_queue_req = Some(msg_id);
                        msg_id += 1;
                    }
                    // the new player's transport and source: the
                    // players/all reply emits them for the match
                    sink.send(Message::Text(
                        command_frame(msg_id, "players/all", json!({})).into(),
                    ))
                    .await?;
                    players_list_reqs.insert(msg_id);
                    msg_id += 1;
                }
                report_player_availability(matched_id.as_deref(), &players, &mut reported_unavailable, events);
            }
            cmd = cmd_rx.recv() => {
                let Some(cmd) = cmd else { return Ok(()) };
                // live rewire: the connection settings changed —
                // end the attempt, the retry loop re-opens with
                // the fresh config (make() reads it per attempt)
                if matches!(cmd, SourceCommand::Reconnect) { return Ok(()); }
                let Some(player_id) = matched_id.clone() else { continue };
                let queue_id = matched_queue.clone().unwrap_or_default();
                if let SourceCommand::PlayMediaShuffled { uri } = &cmd {
                    if queue_id.is_empty() || uri.is_empty() { continue; }
                    // Older MA ignores play_media's shuffle argument and reads queue state.
                    // Await its shuffle reply so resolution cannot race the setting change.
                    let (command, args) = command_for(&SourceCommand::Shuffle(true), &player_id, &queue_id);
                    command_targets.insert(msg_id, player_id.clone());
                    shuffle_play.start(msg_id, queue_id, uri.clone());
                    sink.send(Message::Text(command_frame(msg_id, command, args).into())).await?;
                    msg_id += 1;
                    continue;
                }
                if matches!(&cmd, SourceCommand::Play | SourceCommand::Pause | SourceCommand::Next
                    | SourceCommand::Prev | SourceCommand::ClearQueue | SourceCommand::PlayMedia { enqueue: Enqueue::Default, .. }
                    | SourceCommand::PlayMediaFrom { .. } | SourceCommand::PlayQueueItem(_)
                    | SourceCommand::Power(false) | SourceCommand::Shuffle(_)) {
                    shuffle_play.cancel();
                }
                // library requests answer out of band and can be
                // slow (provider roundtrips) — remember message_id
                // and reply key so stale answers drop
                match &cmd {
                    SourceCommand::Browse(path) => {
                        browse_req = Some((msg_id, path.clone()));
                    }
                    SourceCommand::Search(query) => {
                        search_req = Some((msg_id, query.clone()));
                    }
                    SourceCommand::ArtistAlbums { item_id, provider } => {
                        browse_req = Some((msg_id, format!("artist-albums:{provider}:{item_id}")));
                    }                    SourceCommand::AlbumTracks { item_id, provider } => {
                        browse_req = Some((msg_id, format!("album-tracks:{provider}:{item_id}")));
                    }
                    SourceCommand::PlaylistTracks { item_id, provider } => {
                        browse_req = Some((msg_id, format!("playlist-tracks:{provider}:{item_id}")));
                    }
                    _ => {}
                }
                let (command, args) = command_for(&cmd, &player_id, &queue_id);
                command_targets.insert(msg_id, player_id.clone());
                sink.send(Message::Text(
                    command_frame(msg_id, command, args).into(),
                ))
                .await?;
                msg_id += 1;

                // artist drills chain artists/get for the artist's
                // own image — it arrives as a late SubjectImage,
                // keyed like the albums reply
                if let SourceCommand::ArtistAlbums { item_id, provider } = &cmd {
                    let key = format!("artist-albums:{provider}:{item_id}");
                    sink.send(Message::Text(
                        command_frame(
                            msg_id,
                            "music/artists/get",
                            json!({
                                "item_id": item_id,
                                "provider_instance_id_or_domain": provider,
                            }),
                        )
                        .into(),
                    ))
                    .await?;
                    artist_get_req = Some((msg_id, key));
                    msg_id += 1;
                }
            }
            msg = stream.next() => {
                let Some(msg) = msg else { return Ok(()) };
                let Message::Text(txt) = msg? else { continue };
                let Ok(v) = serde_json::from_str::<Value>(&txt) else { continue };

                // every reply carries the request's message_id; auth
                // is id 0. A bad token never closes the socket — it
                // answers the auth frame with error_code 23 ("The
                // access token is invalid or has expired.") and 20
                // ("Authentication is required.") on all following
                // commands, while nothing else flows. Bail out so
                // the caller can surface it instead of hanging in a
                // zombie session
                if let Some(id) = v
                    .get("message_id")
                    .and_then(|m| m.as_str())
                    .and_then(|s| s.parse::<u64>().ok())
                {
                    let target = command_targets.remove(&id);
                    if let Some(code) = v.get("error_code").and_then(|c| c.as_i64()) {
                        shuffle_play.reply(id, matched_queue.as_deref().unwrap_or(""), true);
                        let details = v
                            .get("details")
                            .and_then(|d| d.as_str())
                            .unwrap_or("unknown error")
                            .to_string();
                        if id == 0 || code == 20 {
                            return Err(Box::new(AuthError(details)));
                        }
                        if code == PLAYER_UNAVAILABLE_CODE {
                            // one notice on the transition, not a warning
                            // per failed command — and only for the
                            // player the command was sent to, if it is
                            // still the match
                            if target.is_some() && target.as_deref() == matched_id.as_deref() {
                                if let Some(entry) = matched_id.as_ref().and_then(|m| players.get_mut(m)) {
                                    entry.2 = false;
                                }
                                unavailable_since.get_or_insert_with(std::time::Instant::now);
                                report_player_availability(matched_id.as_deref(), &players, &mut reported_unavailable, events);
                            } else {
                                tracing::debug!("ma: command {id} failed for {target:?}, not the matched player: {details}");
                            }
                        } else {
                            tracing::warn!("ma: command {id} failed (code {code}): {details}");
                        }
                        // a failed request must not leave its UI
                        // spinner hanging: resolve the pending
                        // request slots with empty results
                        if let Some((pending_id, key)) = browse_req.clone() {
                            if id == pending_id {
                                browse_req = None;
                                let _ = events.send(SourceEvent::Browse {
                                    key,
                                    entries: Vec::new(),
                                });
                            }
                        }
                        if let Some((pending_id, key)) = search_req.clone() {
                            if id == pending_id {
                                search_req = None;
                                let _ = events.send(SourceEvent::Search {
                                    key,
                                    entries: Vec::new(),
                                });
                            }
                        }
                        continue;
                    }
                    if id == 0
                        && !v.pointer("/result/authenticated")
                            .and_then(|b| b.as_bool())
                            .unwrap_or(false)
                    {
                        return Err(Box::new(AuthError(
                            "server rejected the token".into(),
                        )));
                    }
                    if let Some(command) = shuffle_play.reply(id, matched_queue.as_deref().unwrap_or(""), false) {
                        let queue_id = matched_queue.as_deref().unwrap_or("");
                        let (command, args) = command_for(&command, matched_id.as_deref().unwrap_or(""), queue_id);
                        if let Some(player_id) = matched_id.clone() {
                            command_targets.insert(msg_id, player_id);
                        }
                        sink.send(Message::Text(command_frame(msg_id, command, args).into())).await?;
                        msg_id += 1;
                    }
                }

                if let Some(ev) = parse_event(&v, &img_base) {
                    match ev {
                        MaEvent::Player(p) => {
                            remember_player(&mut players, &p);
                            let pick = try_pick_settling(&mut matched_id, &mut unavailable_since, &players, &cfg.player_name, cfg.own_player_id.as_deref(), std::time::Instant::now(), settle);
                            if pick == Pick::Switched {
                                // the old player's queue, source and pending
                                // requests are void: wipe the display, then
                                // seed it from the new player like a first pick
                                matched_queue = None;
                                items_req = None;
                                current_index = usize::MAX;
                                shuffle_play.cancel();
                                external = ExternalTracker::default();
                                forget_shown_player(events);
                                if let Some(pid) = matched_id.as_deref() {
                                    sink.send(Message::Text(command_frame(
                                        msg_id,
                                        "player_queues/get_active_queue",
                                        json!({ "player_id": pid }),
                                    ).into()))
                                    .await?;
                                    active_queue_req = Some(msg_id);
                                    msg_id += 1;
                                }
                                // the new player's transport and source: the
                                // players/all reply emits them for the match
                                sink.send(Message::Text(
                                    command_frame(msg_id, "players/all", json!({})).into(),
                                ))
                                .await?;
                                players_list_reqs.insert(msg_id);
                                msg_id += 1;
                            }
                            report_player_availability(matched_id.as_deref(), &players, &mut reported_unavailable, events);
                            let relevant = matched_id.as_deref() == Some(p.player_id.as_str());
                            if relevant {
                                let (player_events, back_on_queue) =
                                    translate::player_updated(&p, &mut external, unix_now());
                                for event in player_events {
                                    let _ = events.send(event);
                                }
                                // back on the queue: its current item
                                // and list were not pushed while the
                                // source played — ask again, the reply
                                // re-seeds the display at once
                                if back_on_queue {
                                    if let Some(pid) = matched_id.as_deref() {
                                        sink.send(Message::Text(command_frame(
                                            msg_id,
                                            "player_queues/get_active_queue",
                                            json!({ "player_id": pid }),
                                        ).into()))
                                        .await?;
                                        active_queue_req = Some(msg_id);
                                        msg_id += 1;
                                    }
                                }
                            }
                        }
                        MaEvent::QueueTime { queue_id, elapsed_sec } => {
                            if matched_queue.as_deref() == Some(queue_id.as_str()) {
                                let _ = events.send(SourceEvent::Position(elapsed_sec));
                            }
                        }
                        MaEvent::Queue { queue_id, track, elapsed_sec, current_index: idx, shuffle, repeat } => {
                            if matched_queue.as_deref() == Some(queue_id.as_str()) {
                                current_index = idx;
                                tracing::debug!("ma: queue event shuffle={shuffle} repeat={repeat:?}");
                                for event in translate::queue_updated(track, elapsed_sec, shuffle, repeat) {
                                    let _ = events.send(event);
                                }
                                // queue changed — the item list may
                                // have moved with it; refetch (one request
                                // in flight at a time)
                                if items_req.is_none() {
                                    sink.send(Message::Text(command_frame(
                                        msg_id,
                                        "player_queues/items",
                                        json!({ "queue_id": queue_id }),
                                    ).into()))
                                    .await?;
                                    items_req = Some(msg_id);
                                    msg_id += 1;
                                }
                            }
                        }
                    }
                    continue;
                }

                // reply to player_queues/get_active_queue: resolve the
                // queue of the matched player and seed the full state
                if let Some(want_id) = active_queue_req {
                    let replied = v
                        .get("message_id")
                        .and_then(|m| m.as_str())
                        .and_then(|s| s.parse::<u64>().ok());
                    if replied == Some(want_id) {
                        active_queue_req = None;
                        if let Some(aq) = parse_active_queue(&v, &img_base) {
                            matched_queue = Some(aq.queue_id.clone());
                            current_index = aq.current_index;
                            for event in translate::queue_seed(&aq) {
                                let _ = events.send(event);
                            }
                            // seed the queue view: one full snapshot
                            sink.send(Message::Text(command_frame(
                                msg_id,
                                "player_queues/items",
                                json!({ "queue_id": aq.queue_id }),
                            ).into()))
                            .await?;
                            items_req = Some(msg_id);
                            msg_id += 1;
                        }
                    }
                }

                // chained artists/get: the artist's own image, sent
                // as a late event keyed like the albums reply. The
                // reply is an ARTIST object — no media_type — so
                // parse_media_entry (a track/album parser) yields
                // None here; read the image proxy directly
                if let Some((want_id, key)) = artist_get_req.clone() {
                    let replied = v
                        .get("message_id")
                        .and_then(|m| m.as_str())
                        .and_then(|s| s.parse::<u64>().ok());
                    if replied == Some(want_id) {
                        artist_get_req = None;
                        let pid = v
                            .pointer("/result/image/proxy_id")
                            .and_then(|p| p.as_str())
                            .or_else(|| {
                                v.pointer("/result/metadata/images/0/proxy_id")
                                    .and_then(|p| p.as_str())
                            })
                            .or_else(|| {
                                v.pointer("/result/images/0/proxy_id")
                                    .and_then(|p| p.as_str())
                            });
                        match pid {
                            Some(pid) => {
                                let _ = events.send(SourceEvent::SubjectImage {
                                    key: key.clone(),
                                    image_url: format!(
                                        "{img_base}/imageproxy/{pid}?size=256&fmt=jpg"
                                    ),
                                });
                            }
                            None => tracing::warn!(
                                "artists/get reply for {key} carries no image proxy_id"
                            ),
                        }
                    }
                }

                // reply to music/search: the result carries the
                // categories in one payload (tracks, albums,
                // artists — radio dropped); keyed by the query so
                // stale answers drop silently
                if let Some((want_id, key)) = search_req.clone() {
                    let replied = v
                        .get("message_id")
                        .and_then(|m| m.as_str())
                        .and_then(|s| s.parse::<u64>().ok());
                    if replied == Some(want_id) {
                        search_req = None;
                        if let Some(result) = v.get("result") {
                            let keep = |it: &Value| {
                                let kind =
                                    it.get("media_type").and_then(|k| k.as_str()).unwrap_or("");
                                matches!(kind, "track" | "album" | "artist")
                            };
                            let mut parsed: Vec<MediaEntry> = Vec::new();
                            for cat in ["tracks", "albums", "artists"] {
                                if let Some(items) =
                                    result.get(cat).and_then(|r| r.as_array())
                                {
                                    parsed.extend(
                                        items
                                            .iter()
                                            .filter(|it| keep(it))
                                            .filter_map(|it| parse_media_entry(it, &img_base)),
                                    );
                                }
                            }
                            let _ = events.send(SourceEvent::Search {
                                key: key.clone(),
                                entries: parsed,
                            });
                        }
                    }
                }

                // reply to a library browse/drill: keyed so stale
                // answers (slow provider!) drop silently
                if let Some((want_id, key)) = browse_req.clone() {
                    let replied = v
                        .get("message_id")
                        .and_then(|m| m.as_str())
                        .and_then(|s| s.parse::<u64>().ok());
                    if replied == Some(want_id) {
                        browse_req = None;
                        if let Some(items) = v.get("result").and_then(|r| r.as_array()) {
                            let parsed: Vec<MediaEntry> = items
                                .iter()
                                .filter_map(|it| parse_media_entry(it, &img_base))
                                .collect();
                            let _ = events.send(SourceEvent::Browse {
                                key: key.clone(),
                                entries: parsed,
                            });
                        }
                    }
                }

                // reply to player_queues/items: the queue snapshot
                if let Some(want_id) = items_req {
                    let replied = v
                        .get("message_id")
                        .and_then(|m| m.as_str())
                        .and_then(|s| s.parse::<u64>().ok());
                    if replied == Some(want_id) {
                        items_req = None;
                        if let Some(items) = v.get("result").and_then(|r| r.as_array()) {
                            // an empty reply is valid — it is how a
                            // cleared queue reaches the UI
                            let _ = events.send(translate::queue_items(items, &img_base, current_index));
                        }
                    }
                }

                // reply to players/all: discovery + transport snapshot
                if let Some(result) = v.get("result").and_then(|r| r.as_array()) {
                    let snaps: Vec<PlayerSnapshot> =
                        result.iter().filter_map(|p| parse_player(p, &img_base)).collect();
                    // the full list: a player gone from it is gone
                    let replied = v
                        .get("message_id")
                        .and_then(|m| m.as_str())
                        .and_then(|s| s.parse::<u64>().ok());
                    if replied.is_some_and(|id| players_list_reqs.remove(&id)) {
                        players.retain(|id, _| snaps.iter().any(|p| &p.player_id == id));
                    }
                    for p in &snaps {
                        remember_player(&mut players, p);
                        let relevant = matched_id.as_deref() == Some(p.player_id.as_str());
                        if relevant {
                            let _ = events.send(translate::transport(p));
                        }
                    }
                    let pick = try_pick_settling(&mut matched_id, &mut unavailable_since, &players, &cfg.player_name, cfg.own_player_id.as_deref(), std::time::Instant::now(), settle);
                    if pick == Pick::Switched {
                        // wipe the old player; the block below emits the new
                        // one's state and the queue request after this follows
                        matched_queue = None;
                        active_queue_req = None;
                        items_req = None;
                        current_index = usize::MAX;
                        shuffle_play.cancel();
                        external = ExternalTracker::default();
                        forget_shown_player(events);
                    }
                    report_player_availability(matched_id.as_deref(), &players, &mut reported_unavailable, events);
                    // initial fetch: the pick above happened only now, so
                    // the loop skipped the matched player — emit it once
                    if let Some(id) = matched_id.clone() {
                        if let Some(p) = snaps.iter().find(|p| p.player_id == id) {
                            for event in translate::player_updated(p, &mut external, unix_now()).0 {
                                let _ = events.send(event);
                            }
                        }
                    }
                }

                // after a player is matched, resolve its queue so the
                // queue events can drive metadata and position
                if let (Some(pid), None) = (&matched_id, &matched_queue) {
                    if active_queue_req.is_none() {
                        let mid = msg_id;
                        active_queue_req = Some(mid);
                        sink.send(Message::Text(
                            command_frame(
                                mid,
                                "player_queues/get_active_queue",
                                json!({ "player_id": pid }),
                            )
                            .into(),
                        ))
                        .await?;
                        msg_id += 1;
                    }
                }
            }
        }
    }
}

/// wall-clock unix seconds: MA stamps its external clock readings with it
fn unix_now() -> f64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0.0, |d| d.as_secs_f64())
}

fn remember_player(players: &mut Players, p: &PlayerSnapshot) {
    players.insert(
        p.player_id.clone(),
        (p.name.clone(), p.playing, p.available, p.has_media),
    );
}

/// MA's error code for a command to a player that is not available
const PLAYER_UNAVAILABLE_CODE: i64 = 10;

/// tell the display when the matched player turns unavailable (its
/// name) or available again (None) — once per change, with one log
/// line naming the player id on the way down
fn report_player_availability(
    matched_id: Option<&str>,
    players: &Players,
    reported: &mut Option<Option<String>>,
    events: &tokio::sync::mpsc::UnboundedSender<SourceEvent>,
) {
    let unavailable = matched_id
        .and_then(|id| players.get(id).map(|entry| (id, entry)))
        .filter(|(_, (_, _, available, _))| !available)
        .map(|(id, (name, ..))| (id.to_string(), name.clone()));
    let name = unavailable.as_ref().map(|(_, name)| name.clone());
    if reported.as_ref() == Some(&name) {
        return;
    }
    if let Some((id, name)) = &unavailable {
        tracing::warn!("ma: player {name:?} ({id}) is unavailable");
    }
    let _ = events.send(SourceEvent::PlayerUnavailable(name.clone()));
    *reported = Some(name);
}

/// the old player's media must not stay on screen after a switch: an
/// ended external source and an empty queue wipe it; the new player's
/// own events and queue seed fill the display again
fn forget_shown_player(events: &tokio::sync::mpsc::UnboundedSender<SourceEvent>) {
    let _ = events.send(SourceEvent::ExternalEnded);
    let _ = events.send(SourceEvent::Queue {
        items: Vec::new(),
        current_index: usize::MAX,
    });
}

type Players = HashMap<String, (String, bool, bool, bool)>;

/// what a pick pass did to the matched player
#[derive(Debug, PartialEq)]
enum Pick {
    Kept,
    First,
    Switched,
}

/// ranks up to here (configured name, own squeezelite) are worth
/// leaving a fallback for
const PREFERRED_RANK: u8 = 1;

/// how long the matched player stays unavailable before an available
/// one of the same tier replaces it: a momentary `available=false`
/// must not reset the display (and, flipping back, ping-pong)
const SETTLE: std::time::Duration = std::time::Duration::from_secs(5);

/// (tier, not the own player, unavailable, not playing): lower is
/// better. The tiebreak only orders players inside one tier, so
/// several entries with the configured name (stale ghosts of the same
/// squeezelite) resolve to the one that is really there
type Rank = (u8, bool, bool, bool);

/// completes when an outage that began at `since` has lasted `settle`;
/// pending without one
async fn settle_deadline(since: Option<std::time::Instant>, settle: std::time::Duration) {
    match since {
        Some(since) => {
            tokio::time::sleep_until(tokio::time::Instant::from_std(since + settle)).await
        }
        None => std::future::pending().await,
    }
}

/// [`try_pick_settling`] with the production settle time
#[cfg(test)]
fn try_pick(
    matched_id: &mut Option<String>,
    unavailable_since: &mut Option<std::time::Instant>,
    players: &Players,
    want: &str,
    own: Option<&str>,
    now: std::time::Instant,
) -> Pick {
    try_pick_settling(
        matched_id,
        unavailable_since,
        players,
        want,
        own,
        now,
        SETTLE,
    )
}

/// pick the display's player, best first: the configured name (exact),
/// the device's own squeezelite, playing, has media and available,
/// available, the rest. Inside a tier the own player goes first, then
/// an available one, then a playing one, then the smallest id.
/// The first pick takes the best one. Afterwards the match moves only
/// - at once, to a better identity in the preferred tiers (the
///   configured name or the own squeezelite appeared) — never down;
/// - after the match has been unavailable for [`SETTLE`], to an
///   available player of the preferred tiers;
/// - at once, when the match vanished from the list.
///
/// Availability and "playing" alone never switch at once and never
/// switch back: no flicker between fallbacks or equally good twins.
/// `unavailable_since` is the clock of the settle rule, kept by the
/// caller; `now` is the session's time. The session also wakes itself
/// when `settle` runs out (`settle_deadline`).
fn try_pick_settling(
    matched_id: &mut Option<String>,
    unavailable_since: &mut Option<std::time::Instant>,
    players: &Players,
    want: &str,
    own: Option<&str>,
    now: std::time::Instant,
    settle: std::time::Duration,
) -> Pick {
    let rank_of =
        |id: &String, (name, playing, avail, media): &(String, bool, bool, bool)| -> Rank {
            let tier = if !want.is_empty() && name == want {
                0
            } else if own == Some(id.as_str()) {
                PREFERRED_RANK
            } else if *playing {
                2
            } else if *media && *avail {
                3
            } else if *avail {
                4
            } else {
                5
            };
            (tier, own != Some(id.as_str()), !*avail, !*playing)
        };
    let best_of = |only_available: bool| {
        players
            .iter()
            .filter(|(_, entry)| !only_available || entry.2)
            .min_by_key(|(id, entry)| (rank_of(id, entry), (*id).clone()))
    };
    let Some((best_id, best_entry)) = best_of(false) else {
        return Pick::Kept;
    };
    let (mut best_id, mut best_entry) = (best_id, best_entry);
    let outcome = match matched_id.as_ref() {
        None => Pick::First,
        Some(current) => match players.get(current) {
            None => Pick::Switched,
            Some(entry) => {
                let current_rank = rank_of(current, entry);
                if entry.2 {
                    *unavailable_since = None;
                } else {
                    unavailable_since.get_or_insert(now);
                }
                let best_rank = rank_of(best_id, best_entry);
                let better_identity = (best_rank.0, best_rank.1) < (current_rank.0, current_rank.1);
                let settled = unavailable_since.is_some_and(|since| now - since >= settle);
                if best_rank.0 <= PREFERRED_RANK && better_identity && (best_entry.2 || !entry.2) {
                    Pick::Switched
                } else if settled {
                    // the unavailable match yields to an available
                    // player of its own tier or better
                    match best_of(true) {
                        Some((id, candidate))
                            if id != current
                                && rank_of(id, candidate).0
                                    <= current_rank.0.min(PREFERRED_RANK) =>
                        {
                            (best_id, best_entry) = (id, candidate);
                            Pick::Switched
                        }
                        _ => return Pick::Kept,
                    }
                } else {
                    return Pick::Kept;
                }
            }
        },
    };
    let name = &best_entry.0;
    match outcome {
        Pick::Switched => tracing::info!("switching to player {name:?} ({best_id})"),
        _ => tracing::info!("showing player {name:?} ({best_id})"),
    }
    *matched_id = Some(best_id.clone());
    *unavailable_since = (!best_entry.2).then_some(now);
    outcome
}

#[cfg(test)]
mod tests {
    use super::*;

    const OWN: &str = "02:00:00:00:00:01";

    /// (id, name, playing, available, has_media)
    fn players(entries: &[(&str, &str, bool, bool, bool)]) -> Players {
        entries
            .iter()
            .map(|&(id, name, playing, avail, media)| {
                (id.to_string(), (name.to_string(), playing, avail, media))
            })
            .collect()
    }

    fn idle(id: &str, name: &str) -> (String, (String, bool, bool, bool)) {
        (id.to_string(), (name.to_string(), false, true, false))
    }

    /// one pass without a settle clock: availability alone never
    /// switches here, only the identity rules do
    fn pick(
        matched: &mut Option<String>,
        players: &Players,
        want: &str,
        own: Option<&str>,
    ) -> Pick {
        try_pick(
            matched,
            &mut None,
            players,
            want,
            own,
            std::time::Instant::now(),
        )
    }

    fn pick_once(players: &Players, want: &str, own: Option<&str>) -> Option<String> {
        let mut matched = None;
        pick(&mut matched, players, want, own);
        matched
    }

    #[test]
    fn the_own_player_wins_over_a_playing_fallback() {
        let all = players(&[
            ("aa:web", "Web (Firefox on Linux)", true, true, true),
            (OWN, "Living Room", false, true, false),
        ]);
        assert_eq!(pick_once(&all, "", Some(OWN)).as_deref(), Some(OWN));
    }

    #[test]
    fn a_fallback_is_replaced_when_the_own_player_appears() {
        let mut all = players(&[("aa:web", "Web (Firefox on Linux)", true, true, true)]);
        let mut matched = None;
        assert_eq!(pick(&mut matched, &all, "", Some(OWN)), Pick::First);
        assert_eq!(matched.as_deref(), Some("aa:web"));
        all.extend([idle(OWN, "Living Room")]);
        assert_eq!(pick(&mut matched, &all, "", Some(OWN)), Pick::Switched);
        assert_eq!(matched.as_deref(), Some(OWN));
        // settled: nothing moves on the next pass
        assert_eq!(pick(&mut matched, &all, "", Some(OWN)), Pick::Kept);
    }

    #[test]
    fn the_configured_name_wins_over_the_own_player() {
        let all = players(&[
            (OWN, "Living Room", false, true, false),
            ("bb:kitchen", "Kitchen", false, true, false),
        ]);
        assert_eq!(
            pick_once(&all, "Kitchen", Some(OWN)).as_deref(),
            Some("bb:kitchen")
        );
    }

    #[test]
    fn the_configured_name_replaces_the_own_player_when_it_appears() {
        let mut all = players(&[(OWN, "Living Room", false, true, false)]);
        let mut matched = None;
        pick(&mut matched, &all, "Kitchen", Some(OWN));
        assert_eq!(matched.as_deref(), Some(OWN));
        all.extend([idle("bb:kitchen", "Kitchen")]);
        assert_eq!(
            pick(&mut matched, &all, "Kitchen", Some(OWN)),
            Pick::Switched
        );
        assert_eq!(matched.as_deref(), Some("bb:kitchen"));
    }

    #[test]
    fn the_configured_name_is_never_left_for_the_own_player() {
        let all = players(&[
            (OWN, "Living Room", true, true, true),
            ("bb:kitchen", "Kitchen", false, false, false),
        ]);
        let mut matched = Some("bb:kitchen".to_string());
        assert_eq!(pick(&mut matched, &all, "Kitchen", Some(OWN)), Pick::Kept);
        assert_eq!(matched.as_deref(), Some("bb:kitchen"));
    }

    #[test]
    fn without_an_own_id_the_auto_rank_decides_as_before() {
        let all = players(&[
            ("aa:idle", "Idle", false, true, false),
            ("bb:media", "Media", false, true, true),
            ("cc:playing", "Playing", true, true, true),
        ]);
        assert_eq!(pick_once(&all, "", None).as_deref(), Some("cc:playing"));
        let all = players(&[
            ("aa:idle", "Idle", false, true, false),
            ("bb:media", "Media", false, true, true),
        ]);
        assert_eq!(pick_once(&all, "", None).as_deref(), Some("bb:media"));
        let all = players(&[
            ("bb:gone", "Gone", false, false, false),
            ("aa:idle", "Idle", false, true, false),
        ]);
        assert_eq!(pick_once(&all, "", None).as_deref(), Some("aa:idle"));
    }

    #[test]
    fn an_own_id_that_is_not_listed_falls_back_to_the_auto_rank() {
        let all = players(&[("aa:web", "Web", false, true, false)]);
        assert_eq!(pick_once(&all, "", Some(OWN)).as_deref(), Some("aa:web"));
    }

    #[test]
    fn fallbacks_never_replace_each_other() {
        let mut all = players(&[("zz:idle", "Idle", false, true, false)]);
        let mut matched = None;
        pick(&mut matched, &all, "", Some(OWN));
        // a better-ranked fallback shows up, and a "playing" one too
        all.extend([
            (
                "aa:playing".to_string(),
                ("Playing".to_string(), true, true, true),
            ),
            idle("bb:idle", "Other"),
        ]);
        assert_eq!(pick(&mut matched, &all, "", Some(OWN)), Pick::Kept);
        assert_eq!(matched.as_deref(), Some("zz:idle"));
    }

    const GHOST: &str = "00:00:00:00:00:00";
    const STALE: &str = "02:00:00:00:00:02";

    fn same_name_trio() -> Players {
        players(&[
            (GHOST, "Living Room", false, false, false),
            (STALE, "Living Room", false, false, false),
            (OWN, "Living Room", false, true, false),
        ])
    }

    #[test]
    fn the_own_available_player_wins_among_players_with_the_configured_name() {
        assert_eq!(
            pick_once(&same_name_trio(), "Living Room", Some(OWN)).as_deref(),
            Some(OWN)
        );
    }

    #[test]
    fn an_available_name_match_beats_unavailable_ones_without_an_own_id() {
        assert_eq!(
            pick_once(&same_name_trio(), "Living Room", None).as_deref(),
            Some(OWN)
        );
    }

    #[test]
    fn the_ghost_is_replaced_when_the_own_player_appears() {
        let mut all = players(&[
            (GHOST, "Living Room", false, false, false),
            (STALE, "Living Room", false, false, false),
        ]);
        let mut matched = None;
        assert_eq!(
            pick(&mut matched, &all, "Living Room", Some(OWN)),
            Pick::First
        );
        assert_eq!(matched.as_deref(), Some(GHOST));
        all.extend([idle(OWN, "Living Room")]);
        assert_eq!(
            pick(&mut matched, &all, "Living Room", Some(OWN)),
            Pick::Switched
        );
        assert_eq!(matched.as_deref(), Some(OWN));
        assert_eq!(
            pick(&mut matched, &all, "Living Room", Some(OWN)),
            Pick::Kept
        );
    }

    use std::time::{Duration, Instant};

    fn set_available(all: &mut Players, id: &str, available: bool) {
        if let Some(entry) = all.get_mut(id) {
            entry.2 = available;
        }
    }

    #[test]
    fn a_name_match_unavailable_for_the_settle_time_yields_to_an_available_one() {
        let mut all = players(&[
            ("aa:first", "Living Room", false, true, false),
            ("bb:second", "Living Room", false, true, false),
        ]);
        let (mut matched, mut since) = (None, None);
        let t0 = Instant::now();
        try_pick(&mut matched, &mut since, &all, "Living Room", None, t0);
        assert_eq!(matched.as_deref(), Some("aa:first"));
        set_available(&mut all, "aa:first", false);
        // within the settle time nothing moves
        let early = t0 + SETTLE - Duration::from_millis(1);
        assert_eq!(
            try_pick(&mut matched, &mut since, &all, "Living Room", None, t0),
            Pick::Kept
        );
        assert_eq!(
            try_pick(&mut matched, &mut since, &all, "Living Room", None, early),
            Pick::Kept
        );
        assert_eq!(
            try_pick(
                &mut matched,
                &mut since,
                &all,
                "Living Room",
                None,
                t0 + SETTLE
            ),
            Pick::Switched
        );
        assert_eq!(matched.as_deref(), Some("bb:second"));
    }

    #[test]
    fn a_momentary_unavailable_toggle_never_causes_a_switch_storm() {
        // the reviewer's sequence: A playing, B idle, same name, A matched
        let mut all = players(&[
            ("aa:a", "Living Room", true, true, true),
            ("bb:b", "Living Room", false, true, false),
        ]);
        let (mut matched, mut since) = (None, None);
        let mut now = Instant::now();
        let mut switches = 0;
        try_pick(&mut matched, &mut since, &all, "Living Room", None, now);
        assert_eq!(matched.as_deref(), Some("aa:a"));
        for _ in 0..6 {
            set_available(&mut all, "aa:a", false);
            now += Duration::from_secs(1);
            switches += usize::from(
                try_pick(&mut matched, &mut since, &all, "Living Room", None, now)
                    == Pick::Switched,
            );
            set_available(&mut all, "aa:a", true);
            now += Duration::from_secs(1);
            switches += usize::from(
                try_pick(&mut matched, &mut since, &all, "Living Room", None, now)
                    == Pick::Switched,
            );
        }
        assert_eq!(switches, 0, "short toggles must not move the match");
        assert_eq!(matched.as_deref(), Some("aa:a"));
    }

    #[test]
    fn a_long_outage_switches_once_and_the_recovered_player_does_not_take_it_back() {
        let mut all = players(&[
            ("aa:a", "Living Room", true, true, true),
            ("bb:b", "Living Room", false, true, false),
        ]);
        let (mut matched, mut since) = (None, None);
        let mut now = Instant::now();
        let mut switches = 0;
        try_pick(&mut matched, &mut since, &all, "Living Room", None, now);
        for _ in 0..4 {
            set_available(&mut all, "aa:a", false);
            for _ in 0..8 {
                now += Duration::from_secs(1);
                switches += usize::from(
                    try_pick(&mut matched, &mut since, &all, "Living Room", None, now)
                        == Pick::Switched,
                );
            }
            // A is back and playing again: same tier, no switch back
            set_available(&mut all, "aa:a", true);
            now += Duration::from_secs(1);
            switches += usize::from(
                try_pick(&mut matched, &mut since, &all, "Living Room", None, now)
                    == Pick::Switched,
            );
        }
        assert_eq!(switches, 1);
        assert_eq!(matched.as_deref(), Some("bb:b"));
    }

    #[test]
    fn the_own_player_appearing_switches_at_once_without_a_settle_time() {
        let mut all = players(&[(GHOST, "Living Room", false, false, false)]);
        let (mut matched, mut since) = (None, None);
        let now = Instant::now();
        try_pick(
            &mut matched,
            &mut since,
            &all,
            "Living Room",
            Some(OWN),
            now,
        );
        all.extend([idle(OWN, "Living Room")]);
        assert_eq!(
            try_pick(
                &mut matched,
                &mut since,
                &all,
                "Living Room",
                Some(OWN),
                now
            ),
            Pick::Switched
        );
        assert_eq!(matched.as_deref(), Some(OWN));
    }

    #[test]
    fn the_configured_name_appearing_switches_at_once() {
        let mut all = players(&[("aa:web", "Web", true, true, true)]);
        let (mut matched, mut since) = (None, None);
        let now = Instant::now();
        try_pick(&mut matched, &mut since, &all, "Living Room", None, now);
        all.extend([idle("bb:same", "Living Room")]);
        assert_eq!(
            try_pick(&mut matched, &mut since, &all, "Living Room", None, now),
            Pick::Switched
        );
    }

    #[test]
    fn a_matched_player_that_left_the_list_is_replaced_at_once() {
        let mut all = players(&[
            ("aa:web", "Web", true, true, true),
            ("bb:idle", "Idle", false, true, false),
        ]);
        let (mut matched, mut since) = (None, None);
        let now = Instant::now();
        try_pick(&mut matched, &mut since, &all, "", None, now);
        assert_eq!(matched.as_deref(), Some("aa:web"));
        all.remove("aa:web");
        assert_eq!(
            try_pick(&mut matched, &mut since, &all, "", None, now),
            Pick::Switched
        );
        assert_eq!(matched.as_deref(), Some("bb:idle"));
    }

    #[test]
    fn the_own_player_becoming_available_replaces_an_unavailable_twin() {
        let mut all = players(&[
            (GHOST, "Living Room", false, false, false),
            (OWN, "Living Room", false, false, false),
        ]);
        let mut matched = Some(GHOST.to_string());
        assert_eq!(
            pick(&mut matched, &all, "Living Room", Some(OWN)),
            Pick::Switched
        );
        assert_eq!(matched.as_deref(), Some(OWN));
        all.extend([idle(OWN, "Living Room")]);
        assert_eq!(
            pick(&mut matched, &all, "Living Room", Some(OWN)),
            Pick::Kept
        );
    }

    #[test]
    fn equally_good_twins_never_flip_flop() {
        let all = players(&[
            ("aa:first", "Living Room", false, true, false),
            ("bb:second", "Living Room", false, true, false),
        ]);
        let mut matched = Some("bb:second".to_string());
        for _ in 0..3 {
            assert_eq!(pick(&mut matched, &all, "Living Room", None), Pick::Kept);
            assert_eq!(matched.as_deref(), Some("bb:second"));
        }
    }

    #[test]
    fn an_unavailable_name_match_is_not_left_for_a_fallback() {
        let all = players(&[
            ("aa:gone", "Living Room", false, false, false),
            ("bb:web", "Web", true, true, true),
        ]);
        let mut matched = Some("aa:gone".to_string());
        assert_eq!(pick(&mut matched, &all, "Living Room", None), Pick::Kept);
        assert_eq!(matched.as_deref(), Some("aa:gone"));
    }

    fn reports(
        events: &mut tokio::sync::mpsc::UnboundedReceiver<SourceEvent>,
    ) -> Vec<Option<String>> {
        let mut seen = Vec::new();
        while let Ok(event) = events.try_recv() {
            if let SourceEvent::PlayerUnavailable(name) = event {
                seen.push(name);
            }
        }
        seen
    }

    #[test]
    fn the_unavailable_matched_player_is_reported_once_per_change() {
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let mut reported = None;
        let mut all = players(&[(GHOST, "Living Room", false, false, false)]);
        // the first pass reports, repeated passes stay quiet
        for _ in 0..3 {
            report_player_availability(Some(GHOST), &all, &mut reported, &tx);
        }
        assert_eq!(reports(&mut rx), vec![Some("Living Room".to_string())]);
        // back: the notice clears, once
        all.extend([idle(GHOST, "Living Room")]);
        report_player_availability(Some(GHOST), &all, &mut reported, &tx);
        report_player_availability(Some(GHOST), &all, &mut reported, &tx);
        assert_eq!(reports(&mut rx), vec![None]);
    }

    #[test]
    fn a_switch_to_another_player_clears_the_notice() {
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let mut reported = None;
        let all = players(&[
            (GHOST, "Living Room", false, false, false),
            (OWN, "Living Room", false, true, false),
        ]);
        report_player_availability(Some(GHOST), &all, &mut reported, &tx);
        report_player_availability(Some(OWN), &all, &mut reported, &tx);
        assert_eq!(
            reports(&mut rx),
            vec![Some("Living Room".to_string()), None]
        );
    }

    #[test]
    fn a_new_session_reports_again_so_the_notice_survives_a_reconnect() {
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let all = players(&[(GHOST, "Living Room", false, false, false)]);
        for _ in 0..2 {
            // each run_session starts with nothing reported
            let mut reported = None;
            report_player_availability(Some(GHOST), &all, &mut reported, &tx);
        }
        assert_eq!(
            reports(&mut rx),
            vec![
                Some("Living Room".to_string()),
                Some("Living Room".to_string())
            ]
        );
    }

    #[test]
    fn no_matched_player_means_no_notice() {
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let mut reported = None;
        report_player_availability(None, &Players::new(), &mut reported, &tx);
        assert_eq!(reports(&mut rx), vec![None]);
    }

    #[tokio::test]
    async fn a_command_failing_with_code_10_raises_the_notice() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let cfg = Config {
            ws_url: format!("ws://{}/ws", listener.local_addr().unwrap()),
            token: String::new(),
            player_name: "Living Room".to_string(),
            own_player_id: None,
        };
        let (events_tx, mut events_rx) = tokio::sync::mpsc::unbounded_channel();
        let (cmd_tx, mut cmd_rx) = tokio::sync::mpsc::unbounded_channel();
        let session = tokio::spawn(async move {
            let _ = run_session(&cfg, &mut cmd_rx, &events_tx).await;
        });
        let (stream, _) = listener.accept().await.unwrap();
        let mut ws = tokio_tungstenite::accept_async(stream).await.unwrap();
        assert_eq!(next_command(&mut ws).await.0, "auth");
        assert_eq!(next_command(&mut ws).await.0, "players/all");
        let send = |value: Value| Message::Text(value.to_string().into());
        ws.send(send(
            json!({"message_id": "0", "result": {"authenticated": true}}),
        ))
        .await
        .unwrap();
        ws.send(send(json!({
            "message_id": "1",
            "result": [player_json(OWN, "Living Room")],
        })))
        .await
        .unwrap();
        assert_eq!(
            next_command(&mut ws).await.0,
            "player_queues/get_active_queue"
        );
        cmd_tx.send(SourceCommand::Play).unwrap();
        let (command, _) = next_command(&mut ws).await;
        assert_eq!(command, "players/cmd/play");
        ws.send(send(json!({
            "message_id": "3",
            "error_code": 10,
            "details": "Living Room is unavailable.",
        })))
        .await
        .unwrap();
        // the session is still reading: a second failure must not report again
        cmd_tx.send(SourceCommand::Pause).unwrap();
        next_command(&mut ws).await;
        ws.send(send(json!({
            "message_id": "4",
            "error_code": 10,
            "details": "Living Room is unavailable.",
        })))
        .await
        .unwrap();
        // closing the socket ends the session after it read every frame
        // (dropping the command sender instead could end it first)
        drop(ws);
        session.await.unwrap();
        drop(cmd_tx);
        assert_eq!(
            reports(&mut events_rx),
            vec![None, Some("Living Room".to_string())]
        );
    }

    #[tokio::test]
    async fn a_late_code_10_for_the_old_player_does_not_mark_the_new_match() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let cfg = Config {
            ws_url: format!("ws://{}/ws", listener.local_addr().unwrap()),
            token: String::new(),
            player_name: "Living Room".to_string(),
            own_player_id: Some(OWN.to_string()),
        };
        let (events_tx, mut events_rx) = tokio::sync::mpsc::unbounded_channel();
        let (cmd_tx, mut cmd_rx) = tokio::sync::mpsc::unbounded_channel();
        let session = tokio::spawn(async move {
            let _ = run_session(&cfg, &mut cmd_rx, &events_tx).await;
        });
        let (stream, _) = listener.accept().await.unwrap();
        let mut ws = tokio_tungstenite::accept_async(stream).await.unwrap();
        assert_eq!(next_command(&mut ws).await.0, "auth");
        assert_eq!(next_command(&mut ws).await.0, "players/all");
        let send = |value: Value| Message::Text(value.to_string().into());
        let unavailable_json = |id: &str| {
            let mut player = player_json(id, "Living Room");
            player["available"] = json!(false);
            player
        };
        ws.send(send(
            json!({"message_id": "0", "result": {"authenticated": true}}),
        ))
        .await
        .unwrap();
        // only the ghost is listed: it is matched
        ws.send(send(json!({
            "message_id": "1",
            "result": [unavailable_json(GHOST)],
        })))
        .await
        .unwrap();
        let (command, args) = next_command(&mut ws).await;
        assert_eq!(command, "player_queues/get_active_queue");
        assert_eq!(args["player_id"], GHOST);
        // a command goes to the ghost (message_id 3) ...
        cmd_tx.send(SourceCommand::Play).unwrap();
        let (command, args) = next_command(&mut ws).await;
        assert_eq!(command, "players/cmd/play");
        assert_eq!(args["player_id"], GHOST);
        // ... then the own player appears and is matched and confirmed
        ws.send(send(json!({
            "event": "player_updated",
            "object_id": OWN,
            "data": player_json(OWN, "Living Room"),
        })))
        .await
        .unwrap();
        let (command, args) = next_command(&mut ws).await;
        assert_eq!(command, "player_queues/get_active_queue");
        assert_eq!(args["player_id"], OWN);
        assert_eq!(next_command(&mut ws).await.0, "players/all");
        ws.send(send(json!({
            "message_id": "5",
            "result": [unavailable_json(GHOST), player_json(OWN, "Living Room")],
        })))
        .await
        .unwrap();
        // the ghost's late answer
        ws.send(send(json!({
            "message_id": "3",
            "error_code": 10,
            "details": "Living Room is unavailable.",
        })))
        .await
        .unwrap();
        drop(ws);
        session.await.unwrap();
        drop(cmd_tx);
        // the ghost's notice, cleared by the switch — and nothing after it
        assert_eq!(
            reports(&mut events_rx),
            vec![Some("Living Room".to_string()), None]
        );
    }

    /// a session over a local socket whose settle time is `settle`;
    /// A and B (same name, both available) are listed, A is matched
    async fn twins_session(
        settle: std::time::Duration,
    ) -> (
        tokio_tungstenite::WebSocketStream<tokio::net::TcpStream>,
        tokio::task::JoinHandle<()>,
        tokio::sync::mpsc::UnboundedReceiver<SourceEvent>,
        tokio::sync::mpsc::UnboundedSender<SourceCommand>,
    ) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let cfg = Config {
            ws_url: format!("ws://{}/ws", listener.local_addr().unwrap()),
            token: String::new(),
            player_name: "Living Room".to_string(),
            own_player_id: None,
        };
        let (events_tx, events_rx) = tokio::sync::mpsc::unbounded_channel();
        let (cmd_tx, mut cmd_rx) = tokio::sync::mpsc::unbounded_channel();
        let session = tokio::spawn(async move {
            let _ = run_session_settling(&cfg, &mut cmd_rx, &events_tx, settle).await;
        });
        let (stream, _) = listener.accept().await.unwrap();
        let mut ws = tokio_tungstenite::accept_async(stream).await.unwrap();
        assert_eq!(next_command(&mut ws).await.0, "auth");
        assert_eq!(next_command(&mut ws).await.0, "players/all");
        let send = |value: Value| Message::Text(value.to_string().into());
        ws.send(send(
            json!({"message_id": "0", "result": {"authenticated": true}}),
        ))
        .await
        .unwrap();
        ws.send(send(json!({
            "message_id": "1",
            "result": [player_json("aa:a", "Living Room"), player_json("bb:b", "Living Room")],
        })))
        .await
        .unwrap();
        let (command, args) = next_command(&mut ws).await;
        assert_eq!(command, "player_queues/get_active_queue");
        assert_eq!(args["player_id"], "aa:a");
        (ws, session, events_rx, cmd_tx)
    }

    fn unavailable_update(id: &str) -> Message {
        let mut player = player_json(id, "Living Room");
        player["available"] = json!(false);
        Message::Text(
            json!({"event": "player_updated", "object_id": id, "data": player})
                .to_string()
                .into(),
        )
    }

    #[tokio::test]
    async fn the_settle_time_switches_on_its_own_without_a_follow_up_event() {
        let settle = std::time::Duration::from_millis(150);
        let (mut ws, session, mut events_rx, cmd_tx) = twins_session(settle).await;
        ws.send(unavailable_update("aa:a")).await.unwrap();
        // silence from here on: only the deadline can move the match
        let (command, args) = next_command(&mut ws).await;
        assert_eq!(command, "player_queues/get_active_queue");
        assert_eq!(args["player_id"], "bb:b");
        assert_eq!(next_command(&mut ws).await.0, "players/all");
        drop(ws);
        session.await.unwrap();
        drop(cmd_tx);
        // the first pass says "available", then A's notice goes up and
        // comes down with the switch
        assert_eq!(
            reports(&mut events_rx),
            vec![None, Some("Living Room".to_string()), None]
        );
    }

    #[tokio::test]
    async fn an_outage_without_a_better_player_does_not_spin_or_switch() {
        let settle = std::time::Duration::from_millis(100);
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let cfg = Config {
            ws_url: format!("ws://{}/ws", listener.local_addr().unwrap()),
            token: String::new(),
            player_name: "Living Room".to_string(),
            own_player_id: None,
        };
        let (events_tx, mut events_rx) = tokio::sync::mpsc::unbounded_channel();
        let (cmd_tx, mut cmd_rx) = tokio::sync::mpsc::unbounded_channel();
        let session = tokio::spawn(async move {
            let _ = run_session_settling(&cfg, &mut cmd_rx, &events_tx, settle).await;
        });
        let (stream, _) = listener.accept().await.unwrap();
        let mut ws = tokio_tungstenite::accept_async(stream).await.unwrap();
        assert_eq!(next_command(&mut ws).await.0, "auth");
        assert_eq!(next_command(&mut ws).await.0, "players/all");
        let send = |value: Value| Message::Text(value.to_string().into());
        ws.send(send(
            json!({"message_id": "0", "result": {"authenticated": true}}),
        ))
        .await
        .unwrap();
        ws.send(send(
            json!({"message_id": "1", "result": [player_json("aa:a", "Living Room")]}),
        ))
        .await
        .unwrap();
        assert_eq!(
            next_command(&mut ws).await.0,
            "player_queues/get_active_queue"
        );
        ws.send(unavailable_update("aa:a")).await.unwrap();
        // several settle times pass: A stays matched, nothing is sent
        let quiet = tokio::time::timeout(settle * 6, ws.next()).await;
        assert!(quiet.is_err(), "the session must stay quiet: {quiet:?}");
        drop(ws);
        session.await.unwrap();
        drop(cmd_tx);
        assert_eq!(
            reports(&mut events_rx),
            vec![None, Some("Living Room".to_string())]
        );
    }

    fn player_json(id: &str, name: &str) -> Value {
        json!({
            "player_id": id,
            "name": name,
            "playback_state": "idle",
            "available": true,
            "current_media": null,
        })
    }

    /// the next command frame of the session: (command, args)
    async fn next_command<S>(ws: &mut S) -> (String, Value)
    where
        S: futures_util::Stream<Item = Result<Message, tokio_tungstenite::tungstenite::Error>>
            + Unpin,
    {
        let frame = tokio::time::timeout(std::time::Duration::from_secs(5), ws.next())
            .await
            .expect("the session sent nothing")
            .expect("socket closed")
            .expect("socket error");
        let v: Value = serde_json::from_str(frame.to_text().unwrap()).unwrap();
        (
            v["command"].as_str().unwrap().to_string(),
            v["args"].clone(),
        )
    }

    #[tokio::test]
    async fn the_own_player_appearing_late_takes_over_and_the_old_state_is_wiped() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let cfg = Config {
            ws_url: format!("ws://{}/ws", listener.local_addr().unwrap()),
            token: String::new(),
            player_name: String::new(),
            own_player_id: Some(OWN.to_string()),
        };
        let (events_tx, mut events_rx) = tokio::sync::mpsc::unbounded_channel();
        let (cmd_tx, mut cmd_rx) = tokio::sync::mpsc::unbounded_channel();
        let session = tokio::spawn(async move {
            let _ = run_session(&cfg, &mut cmd_rx, &events_tx).await;
        });

        let (stream, _) = listener.accept().await.unwrap();
        let mut ws = tokio_tungstenite::accept_async(stream).await.unwrap();
        assert_eq!(next_command(&mut ws).await.0, "auth");
        assert_eq!(next_command(&mut ws).await.0, "players/all");
        let send = |value: Value| Message::Text(value.to_string().into());
        ws.send(send(
            json!({"message_id": "0", "result": {"authenticated": true}}),
        ))
        .await
        .unwrap();
        // MA is still restarting squeezelite: only the web player is listed
        ws.send(send(json!({
            "message_id": "1",
            "result": [player_json("aa:web", "Web (Firefox on Linux)")],
        })))
        .await
        .unwrap();
        let (command, args) = next_command(&mut ws).await;
        assert_eq!(command, "player_queues/get_active_queue");
        assert_eq!(args["player_id"], "aa:web");

        // squeezelite is back
        ws.send(send(json!({
            "event": "player_updated",
            "object_id": OWN,
            "data": player_json(OWN, "Living Room"),
        })))
        .await
        .unwrap();
        let (command, args) = next_command(&mut ws).await;
        assert_eq!(command, "player_queues/get_active_queue");
        assert_eq!(args["player_id"], OWN);

        // the old player's queue is gone from the display
        drop(cmd_tx);
        session.await.unwrap();
        let mut seen = Vec::new();
        while let Ok(event) = events_rx.try_recv() {
            seen.push(event);
        }
        assert!(
            seen.iter().any(|e| matches!(
                e,
                SourceEvent::Queue { items, .. } if items.is_empty()
            )),
            "an empty queue must wipe the old player's list"
        );
        assert!(
            seen.iter().any(|e| matches!(e, SourceEvent::ExternalEnded)),
            "an external source of the old player must not linger"
        );
    }
}
