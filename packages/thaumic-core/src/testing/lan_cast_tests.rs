//! Casts over port 1443 against the fake household: a PCM cast plays from a
//! cloud queue Thaumic serves, reads as UPnP would, stops cleanly, is ended
//! by a takeover, and survives a dropped socket.

use std::sync::Arc;
use std::time::Duration;

use bytes::Bytes;

use crate::events::{SonosEvent, SpeakerRemovalReason, StreamEvent};
use crate::protocol_constants::{SPEAKER_NEVER_FETCHED, SPEAKER_NOT_ANSWERING};
use crate::services::GroupRole;
use crate::sonos::types::TransportState;
use crate::sonos::Route;
use crate::stream::{AudioCodec, AudioFormat};

use super::fake_sonos::Failure;
use super::harness::{both_routes, within, TestSystem};

/// Waits until `done` holds, looking every few milliseconds. The caller
/// bounds the wait with [`within`].
async fn until(done: impl Fn() -> bool) {
    while !done() {
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
}

/// `(namespace, command)` of every Lan command the room at `ip` received.
fn lan_commands(sys: &TestSystem, ip: &str) -> Vec<(String, String)> {
    sys.fake
        .lan_calls()
        .into_iter()
        .filter(|c| c.speaker_ip == ip)
        .map(|c| (c.namespace, c.command))
        .collect()
}

/// How many times the room at `ip` was sent `command`.
fn sent(sys: &TestSystem, ip: &str, command: &str) -> usize {
    lan_commands(sys, ip)
        .iter()
        .filter(|(_, c)| c == command)
        .count()
}

/// Waits until the room at `ip` is polled once more.
async fn polled_again(sys: &TestSystem, ip: &str) {
    let polled = sent(sys, ip, "getPlaybackStatus");
    until(|| sent(sys, ip, "getPlaybackStatus") > polled).await;
}

/// How many cloud queues the room at `ip` was told to load.
fn queue_loads(sys: &TestSystem, ip: &str) -> usize {
    sent(sys, ip, "loadCloudQueue")
}

/// Waits until the services say the cast on the room at `ip` was taken over.
async fn until_taken_over(sys: &TestSystem, ip: &str) {
    sys.events
        .wait_for_stream(|e| {
            matches!(e, StreamEvent::PlaybackStopped { speaker_ip,
                reason: Some(SpeakerRemovalReason::SourceChanged), .. } if speaker_ip == ip)
        })
        .await;
}

/// The commands sent to the room at `ip` that would disturb another app
/// playing there.
fn disturbing(sys: &TestSystem, ip: &str) -> Vec<String> {
    lan_commands(sys, ip)
        .into_iter()
        .map(|(_, c)| c)
        .filter(|c| ["joinSession", "pause", "leaveSession"].contains(&c.as_str()))
        .collect()
}

async fn pcm_system(route: Route, rooms: &[&str]) -> TestSystem {
    TestSystem::builder()
        .speakers(rooms.iter().copied())
        .codec(AudioCodec::Pcm)
        .route(route)
        .build()
        .await
}

both_routes! {
/// Proves: a PCM cast starts on either route with the speaker fetching the
/// stream's own `live.wav` from its address, the services expect that URI,
/// and removing the stream stops the fetch and ends every session.
async fn a_pcm_cast_starts_and_stops_on_either_route(route) {
    within("cast", async {
        let sys = pcm_system(route, &["Kitchen"]).await;
        let kitchen = sys.ip("Kitchen");
        let stream = sys.new_stream();

        let results = sys.start(&stream, &["Kitchen"], false).await;
        assert!(results[0].success, "{results:?}");

        let uri = sys.speaker_uri(&stream);
        let speaker = sys.fake.speaker_named("Kitchen");
        let fetches = speaker.fetches();
        assert_eq!(fetches.len(), 1, "{fetches:?}");
        assert_eq!(fetches[0].url, uri);
        assert_eq!(fetches[0].status, 200);
        assert!(speaker.is_fetching());
        assert_eq!(speaker.current_uri(), uri);
        assert_eq!(
            sys.coordinator().get_expected_stream(&kitchen).as_deref(),
            Some(uri.as_str())
        );

        sys.coordinator().remove_stream_async(&stream).await;
        until(|| !speaker.is_fetching()).await;
        assert_ne!(speaker.transport_state(), TransportState::Playing);
        assert!(sys.sessions().is_empty());
        assert!(sys
            .events
            .playback_stopped()
            .iter()
            .all(|(_, _, reason)| *reason != Some(SpeakerRemovalReason::SourceChanged)));
    })
    .await;
}
}

/// Proves: on port 1443 a cast creates a session on the room's group,
/// follows it, and loads a queue that the speaker reads from its own address
/// (context, then the window for the item) before it fetches the item; no
/// UPnP action is tried; the household's route is held while it plays; and
/// nobody but the speaker may read the queue.
#[tokio::test]
async fn on_port_1443_a_cast_plays_a_queue_only_its_speaker_reads() {
    within("lan cast", async {
        let sys = pcm_system(Route::Lan, &["Kitchen"]).await;
        let kitchen = sys.ip("Kitchen");
        let stream = sys.new_stream();
        let seq = sys.fake.next_seq();

        let results = sys.start(&stream, &["Kitchen"], false).await;
        assert!(results[0].success, "{results:?}");

        let commands = lan_commands(&sys, &kitchen);
        let at = |namespace: &str, command: &str| {
            commands
                .iter()
                .position(|(n, c)| n == namespace && c == command)
                .unwrap_or_else(|| panic!("no {namespace} {command}: {commands:?}"))
        };
        assert!(
            at("playbackSession:1", "createSession") < at("playbackSession:1", "loadCloudQueue")
        );
        assert!(at("playback:1", "subscribe") < at("playbackSession:1", "loadCloudQueue"));
        assert!(at("playbackSession:1", "subscribe") < at("playbackSession:1", "loadCloudQueue"));
        assert!(sys.fake.lan_session("Kitchen").is_some());
        assert!(
            sys.fake.calls_since(seq).is_empty(),
            "{}",
            sys.fake.format_log()
        );

        let reads = sys.fake.queue_reads();
        assert_eq!(reads.len(), 2, "{reads:?}");
        assert!(reads
            .iter()
            .all(|r| r.speaker_ip == kitchen && r.status == 200));
        assert!(reads[0].url.ends_with("/v2.3/context"), "{reads:?}");
        assert!(
            reads[1]
                .url
                .contains("/v2.3/itemWindow?reason=load&itemId="),
            "{reads:?}"
        );
        assert!(
            reads[0].url.contains(&format!("/cq/{stream}/")),
            "{reads:?}"
        );

        assert!(sys.services.route.is_held());

        // This machine is no speaker of the stream: its queue is not found.
        let foreign = reqwest::get(&reads[1].url)
            .await
            .expect("ask for the queue");
        assert_eq!(foreign.status(), 404);
    })
    .await;
}

/// Proves: on port 1443 the cast's state and position read as UPnP gives
/// them (the segment's URL and whole seconds), its state reaches the
/// services as a GENA transport event would, and a resume moments after the
/// start loads nothing again.
#[tokio::test]
async fn on_port_1443_a_cast_reads_as_upnp_would() {
    within("lan status", async {
        let sys = pcm_system(Route::Lan, &["Kitchen"]).await;
        let kitchen = sys.ip("Kitchen");
        let stream = sys.new_stream();
        assert!(sys.start(&stream, &["Kitchen"], false).await[0].success);
        let uri = sys.speaker_uri(&stream);

        let sonos = sys.services.sonos.as_ref();
        assert_eq!(
            sonos.get_transport_info(&kitchen).await.unwrap(),
            TransportState::Playing
        );
        let position = sonos.get_position_info(&kitchen).await.unwrap();
        assert_eq!(position.track_uri, uri);
        assert_eq!(position.rel_time_ms, 5_000);

        sys.events
            .wait_for_sonos(|e| {
                matches!(e, SonosEvent::TransportState { speaker_ip, state: TransportState::Playing,
                    current_uri: Some(current), .. } if *speaker_ip == kitchen && *current == uri)
            })
            .await;
        assert_eq!(
            sys.services
                .sonos_state
                .transport_states
                .get(&kitchen)
                .map(|s| *s),
            Some(TransportState::Playing)
        );

        assert_eq!(queue_loads(&sys, &kitchen), 1);
        sonos.play(&kitchen).await.expect("resume");
        assert_eq!(queue_loads(&sys, &kitchen), 1);
    })
    .await;
}

/// Proves: on port 1443 removing the stream ends the queue, pauses the group
/// and leaves the session, the speaker's own eviction notice for that leave
/// is not taken for a takeover, and the route is no longer held.
#[tokio::test]
async fn on_port_1443_a_stop_pauses_and_leaves_the_session() {
    within("lan stop", async {
        let sys = pcm_system(Route::Lan, &["Kitchen"]).await;
        let kitchen = sys.ip("Kitchen");
        let stream = sys.new_stream();
        assert!(sys.start(&stream, &["Kitchen"], false).await[0].success);

        sys.coordinator().remove_stream_async(&stream).await;

        let commands = lan_commands(&sys, &kitchen);
        let pause = commands
            .iter()
            .position(|(n, c)| n == "playback:1" && c == "pause");
        let leave = commands
            .iter()
            .position(|(n, c)| n == "playbackSession:1" && c == "leaveSession");
        assert!(pause.is_some() && pause < leave, "{commands:?}");
        assert_eq!(sys.fake.lan_session("Kitchen"), None);
        assert!(!sys.services.route.is_held());

        // The eviction our leave causes arrives, and changes nothing.
        tokio::time::sleep(Duration::from_millis(200)).await;
        assert!(!sys.events.stream_events().iter().any(|e| matches!(
            e,
            StreamEvent::PlaybackStopped {
                reason: Some(SpeakerRemovalReason::SourceChanged),
                ..
            }
        )));
    })
    .await;
}

/// Proves: on port 1443 another app taking the group over ends the cast as
/// a source change, and nothing pauses the group after it.
#[tokio::test]
async fn on_port_1443_a_takeover_ends_the_cast_as_a_source_change() {
    within("lan takeover", async {
        let sys = pcm_system(Route::Lan, &["Kitchen"]).await;
        let kitchen = sys.ip("Kitchen");
        let stream = sys.new_stream();
        assert!(sys.start(&stream, &["Kitchen"], false).await[0].success);

        sys.fake.take_over_on_lan("Kitchen");
        until_taken_over(&sys, &kitchen).await;
        until(|| !sys.services.route.is_held()).await;
        assert!(sys.session(&stream, "Kitchen").is_none());
        assert!(!lan_commands(&sys, &kitchen)
            .iter()
            .any(|(_, c)| c == "pause" || c == "leaveSession"));
    })
    .await;
}

/// Proves: on port 1443 a socket the speaker drops is opened again and the
/// cast's session joined again, and the cast carries on.
#[tokio::test]
async fn on_port_1443_a_dropped_socket_rejoins_the_cast() {
    within("lan drop", async {
        let sys = pcm_system(Route::Lan, &["Kitchen"]).await;
        let kitchen = sys.ip("Kitchen");
        let stream = sys.new_stream();
        assert!(sys.start(&stream, &["Kitchen"], false).await[0].success);
        let session = sys.fake.lan_session("Kitchen");

        sys.fake.drop_lan_sockets("Kitchen");
        until(|| {
            lan_commands(&sys, &kitchen)
                .iter()
                .any(|(_, c)| c == "joinSession")
        })
        .await;
        // Followed again on the new socket.
        until(|| {
            lan_commands(&sys, &kitchen)
                .iter()
                .filter(|(n, c)| n == "playbackSession:1" && c == "subscribe")
                .count()
                == 2
        })
        .await;
        assert_eq!(sys.fake.lan_session("Kitchen"), session);
        assert!(sys.session(&stream, "Kitchen").is_some());
        assert!(sys.services.route.is_held());
        assert!(sys.fake.speaker_named("Kitchen").is_fetching());
    })
    .await;
}

both_routes! {
/// Proves: on either route a loud room is turned down to the start limit on
/// its own level before the cast is loaded on it.
async fn a_loud_room_is_turned_down_before_the_cast_plays(route) {
    within("start level", async {
        let sys = pcm_system(route, &["Kitchen"]).await;
        let kitchen = sys.ip("Kitchen");
        sys.fake.speaker_named("Kitchen").set_volume(72);
        let seq = sys.fake.next_seq();
        let stream = sys.new_stream();
        let limit = crate::services::start_volume::StartVolumeRequest {
            limit: Some(30),
            rooms: std::collections::HashMap::new(),
        };

        let results = sys
            .start_with_volume(&stream, &["Kitchen"], false, &limit)
            .await;
        assert!(results[0].success, "{results:?}");
        assert_eq!(sys.fake.speaker_named("Kitchen").volume(), 30);

        if route == Route::Lan {
            let commands = lan_commands(&sys, &kitchen);
            let set = commands
                .iter()
                .position(|(n, c)| n == "playerVolume:1" && c == "setVolume");
            let load = commands.iter().position(|(_, c)| c == "loadCloudQueue");
            assert!(set.is_some() && set < load, "{commands:?}");
        } else {
            let calls = sys.fake.calls_since(seq);
            let first = |action: &str| calls.iter().position(|c| c.is(&kitchen, action));
            assert!(first("SetVolume").is_some() && first("SetVolume") < first("Play"));
        }
    })
    .await;
}
}

/// The household's grouping, as room names.
fn grouping(sys: &TestSystem) -> Vec<Vec<String>> {
    sys.fake.grouping()
}

fn rooms(groups: &[&[&str]]) -> Vec<Vec<String>> {
    groups
        .iter()
        .map(|g| g.iter().map(|n| (*n).to_string()).collect())
        .collect()
}

both_routes! {
/// Proves: on either route a cast to two rooms plays them as one Sonos
/// group, only its coordinator fetching, and the rooms are put back as they
/// were when it stops.
async fn a_cast_to_two_rooms_plays_as_one_group_and_puts_them_back(route) {
    within("rooms", async {
        let sys = pcm_system(route, &["Kitchen", "Patio"]).await;
        let stream = sys.new_stream();

        let results = sys.start_rooms(&stream, &["Kitchen", "Patio"], None).await;
        assert!(results.iter().all(|r| r.success), "{results:?}");
        assert_eq!(grouping(&sys), rooms(&[&["Kitchen", "Patio"]]));
        assert!(sys.fake.speaker_named("Kitchen").is_fetching());
        assert!(!sys.fake.speaker_named("Patio").is_fetching());
        assert!(sys.session(&stream, "Patio").is_some());

        sys.coordinator().remove_stream_async(&stream).await;
        assert_eq!(grouping(&sys), rooms(&[&["Kitchen"], &["Patio"]]));
        assert!(sys.sessions().is_empty());
    })
    .await;
}
}

both_routes! {
/// Proves: on either route a room the household will not let join is left
/// out of the cast, the rest plays, and nothing is left grouped that was not.
/// On port 1443 the refusal is never said: only reading the groups back
/// shows the join did not happen.
async fn a_room_that_will_not_join_is_left_out_and_the_rest_plays(route) {
    within("refused join", async {
        let sys = pcm_system(route, &["Kitchen", "Patio"]).await;
        sys.fake.refuse_join("Patio", "Kitchen");
        let stream = sys.new_stream();

        let results = sys.start_rooms(&stream, &["Kitchen", "Patio"], None).await;
        assert_eq!(
            sys.outcome(&results),
            [("Kitchen".to_string(), true), ("Patio".to_string(), false)]
        );
        assert!(sys.fake.speaker_named("Kitchen").is_fetching());
        assert_eq!(grouping(&sys), rooms(&[&["Kitchen"], &["Patio"]]));
        assert!(sys.session(&stream, "Patio").is_none());
    })
    .await;
}
}

/// Starts a cast on Kitchen, Patio and Den over port 1443, and waits until it
/// plays.
async fn cast_on_three(sys: &TestSystem) -> String {
    let stream = sys.new_stream();
    let rooms = ["Kitchen", "Patio", "Den"];
    let results = sys.start_rooms(&stream, &rooms, None).await;
    assert!(results.iter().all(|r| r.success), "{results:?}");
    until_recorded(sys, &sys.ip("Kitchen"), TransportState::Playing).await;
    stream
}

/// Waits until `leader` leads the cast of `stream` with `follower` in its
/// group, and Kitchen, which led it, has left; then checks that no client was
/// told the cast ended in a room that plays on.
async fn assert_carried_on(sys: &TestSystem, stream: &str, leader: &str, follower: &str) {
    let (leader_ip, kitchen) = (sys.ip(leader), sys.ip("Kitchen"));
    until(|| {
        let role = |room: &str| sys.session(stream, room).map(|s| s.role);
        role(leader) == Some(GroupRole::Coordinator)
            && role(follower) == Some(GroupRole::Slave)
            && sys
                .session(stream, follower)
                .unwrap()
                .coordinator_ip
                .as_deref()
                == Some(leader_ip.as_str())
    })
    .await;
    // The one refresh asked for after that finds the old leader gone.
    let monitor = sys.services.discovery_service.topology_monitor();
    monitor.refresh_asked().await;
    sys.refresh_topology().await;
    until(|| sys.session(stream, "Kitchen").is_none()).await;
    assert!(sys.coordinator().get_stream(stream).is_some());
    assert!(sys.services.route.is_held());
    let stopped = sys.events.playback_stopped();
    let others = stopped.iter().filter(|(_, ip, _)| *ip != kitchen);
    assert_eq!(others.count(), 0, "{stopped:?}");
}

/// Proves: on port 1443 a coordinator taken out of its group in the Sonos app
/// leaves the cast playing in the other rooms, led by the one Sonos promoted.
/// Left paused by the move, that room is told to play once. What that
/// coordinator pushes is enough to know.
#[tokio::test]
async fn on_port_1443_a_cast_plays_on_when_its_leader_is_taken_out() {
    within("leader taken out", async {
        let sys = pcm_system(Route::Lan, &["Kitchen", "Patio", "Den"]).await;
        let patio = sys.ip("Patio");
        let stream = cast_on_three(&sys).await;

        // Asked, it would say where the group went too.
        sys.fake.fail(
            &sys.ip("Kitchen"),
            "playback:1 getPlaybackStatus",
            Failure::Fault(500),
        );
        sys.fake.coordinator_leaves_in_app("Kitchen");
        assert_carried_on(&sys, &stream, "Patio", "Den").await;
        until(|| sys.fake.speaker_named("Patio").is_fetching()).await;
        until_recorded(&sys, &patio, TransportState::Playing).await;
        tokio::time::sleep(Duration::from_secs(3)).await;
        assert_eq!(queue_loads(&sys, &patio), 1);

        // It is an ordinary cast from then on.
        sys.coordinator().remove_stream_async(&stream).await;
        until(|| !sys.services.route.is_held()).await;
        assert!(!sys.fake.speaker_named("Patio").is_fetching());
    })
    .await;
}

/// Proves: with the news of the move lost, the next poll finds it, and the
/// room left paused still plays.
#[tokio::test]
async fn on_port_1443_a_move_nobody_told_us_of_is_followed() {
    within("move untold", async {
        let sys = pcm_system(Route::Lan, &["Kitchen", "Patio", "Den"]).await;
        let patio = sys.ip("Patio");
        let stream = cast_on_three(&sys).await;
        sys.fake.lose_group_moves();
        sys.fake.coordinator_leaves_in_app("Kitchen");
        until(|| {
            let patio = sys.session(&stream, "Patio");
            patio.is_some_and(|s| s.role == GroupRole::Coordinator)
        })
        .await;
        until_recorded(&sys, &patio, TransportState::Playing).await;
        assert_eq!(queue_loads(&sys, &patio), 1);
    })
    .await;
}

/// Casts `codec` on Kitchen, Patio and Den, and has Kitchen, which leads, taken
/// out in the Sonos app just after a poll, with the news of it lost.
async fn moved_untold(codec: AudioCodec) -> (TestSystem, String) {
    let sys = TestSystem::builder()
        .speakers(["Kitchen", "Patio", "Den"])
        .codec(codec)
        .route(Route::Lan)
        .build()
        .await;
    let stream = cast_on_three(&sys).await;
    let kitchen = sys.ip("Kitchen");
    polled_again(&sys, &kitchen).await;
    sys.fake.lose_group_moves();
    sys.fake.coordinator_leaves_in_app("Kitchen");
    (sys, stream)
}

/// Waits until the cast of `stream` plays on in Patio, with Den.
async fn plays_on_in_patio(sys: &TestSystem, stream: &str) {
    assert_carried_on(sys, stream, "Patio", "Den").await;
    until(|| sys.fake.speaker_named("Patio").is_fetching()).await;
    until_recorded(sys, &sys.ip("Patio"), TransportState::Playing).await;
}

/// Proves: so does one whose groups are read before that poll, through the room
/// that left or through another: the cast is looked for on the group it was
/// started on, not on the one its old leader is in by then.
#[tokio::test]
async fn on_port_1443_a_move_is_followed_though_the_groups_were_read_first() {
    let codecs = [AudioCodec::Aac, AudioCodec::Mp3, AudioCodec::Pcm].into_iter();
    let cases = codecs.flat_map(|codec| ["Kitchen", "Patio"].map(|through| (codec, through)));
    let cases = cases.map(|(codec, through)| {
        within("move untold, groups read", async move {
            let (sys, stream) = moved_untold(codec).await;
            let through = sys.ip(through);
            let read = sys.services.sonos.get_zone_group_state(&through).await;
            read.expect("the groups");
            plays_on_in_patio(&sys, &stream).await;
        })
    });
    futures::future::join_all(cases).await;
}

/// Proves: so does one whose rooms are looked up again before that poll: still
/// in the cast's group, they are not taken for rooms that left it.
#[tokio::test]
async fn on_port_1443_a_move_is_followed_though_the_rooms_were_looked_up_first() {
    let codecs = [AudioCodec::Aac, AudioCodec::Mp3, AudioCodec::Pcm].into_iter();
    let cases = codecs.map(|codec| {
        within("move untold, rooms looked up", async move {
            let (sys, stream) = moved_untold(codec).await;
            // As if the cast had started a while ago.
            sys.coordinator().settle_moves();
            sys.refresh_topology().await;
            plays_on_in_patio(&sys, &stream).await;
        })
    });
    futures::future::join_all(cases).await;
}

/// Proves: so does one whose old leader no longer knows where the group went:
/// the list of groups says who leads it.
#[tokio::test]
async fn on_port_1443_a_move_its_old_leader_forgot_is_followed() {
    within("move untold and forgotten", async {
        let (sys, stream) = moved_untold(AudioCodec::Aac).await;
        let refused = Failure::Fault(500);
        sys.fake
            .fail(&sys.ip("Kitchen"), "playback:1 getPlaybackStatus", refused);
        plays_on_in_patio(&sys, &stream).await;
    })
    .await;
}

/// Proves: and one whose new leader cannot be reached when the old one names
/// it: the cast goes there all the same, and plays once it can be.
#[tokio::test]
async fn on_port_1443_a_move_is_followed_to_a_leader_out_of_reach() {
    within("move untold, new leader out of reach", async {
        let (sys, stream) = moved_untold(AudioCodec::Aac).await;
        let kitchen = sys.ip("Kitchen");
        sys.fake.unplug("Patio");
        sys.fake.drop_lan_sockets("Patio");
        polled_again(&sys, &kitchen).await;
        tokio::time::sleep(Duration::from_millis(200)).await;
        sys.fake.plug_in("Patio").await;
        plays_on_in_patio(&sys, &stream).await;
    })
    .await;
}

/// Proves: a cast stays with the room promoted to lead it, though that room is
/// slow to notice and goes on naming the one that left.
#[tokio::test]
async fn on_port_1443_a_moved_cast_stays_with_a_leader_slow_to_notice() {
    let cases = [AudioCodec::Aac, AudioCodec::Pcm].map(|codec| {
        within("new leader slow to notice", async move {
            let sys = TestSystem::builder()
                .speakers(["Kitchen", "Patio", "Den"])
                .codec(codec)
                .route(Route::Lan)
                .build()
                .await;
            let stream = cast_on_three(&sys).await;
            let group = sys.fake.lan_group("Kitchen");
            // How often the room `name` was asked about the cast.
            let asked = |name: &str| {
                let (ip, calls) = (sys.ip(name), sys.fake.lan_calls());
                let of_room = calls.iter().filter(|c| c.speaker_ip == ip);
                let statuses = of_room.filter(|c| c.command == "getPlaybackStatus");
                statuses
                    .filter(|c| c.target.as_ref() == Some(&group))
                    .count()
            };
            sys.fake.hold_lan_groups_on("Patio");
            sys.fake.coordinator_leaves_in_app("Kitchen");
            until(|| asked("Patio") > 0).await;
            let before = asked("Kitchen");
            tokio::time::sleep(Duration::from_secs(1)).await;
            sys.fake.release_grouping();
            plays_on_in_patio(&sys, &stream).await;
            assert_eq!(asked("Kitchen"), before);
        })
    });
    futures::future::join_all(cases).await;
}

/// Proves: music started in the room that left plays on when the cast is
/// stopped, also while the room that leads the cast cannot be reached.
#[tokio::test]
async fn on_port_1443_stopping_a_moved_cast_leaves_its_old_leader_alone() {
    within("move untold, other music in the old leader", async {
        let (sys, stream) = moved_untold(AudioCodec::Aac).await;
        let kitchen = sys.ip("Kitchen");
        sys.fake.unplug("Patio");
        sys.fake.drop_lan_sockets("Patio");
        sys.fake.take_over_unseen("Kitchen");
        polled_again(&sys, &kitchen).await;
        tokio::time::sleep(Duration::from_millis(200)).await;
        sys.coordinator().remove_stream_async(&stream).await;
        assert_eq!(sent(&sys, &kitchen, "pause"), 0);
        let state = sys.fake.speaker_named("Kitchen").transport_state();
        assert_eq!(state, TransportState::Playing);
    })
    .await;
}

/// Proves: a room left paused whose session cannot be joined is shown paused,
/// and plays once told to: the move does not hold it up for good.
#[tokio::test]
async fn on_port_1443_a_promoted_room_that_cannot_be_joined_can_be_resumed() {
    within("not joined after the move", async {
        let sys = pcm_system(Route::Lan, &["Kitchen", "Patio", "Den"]).await;
        let patio = sys.ip("Patio");
        let _stream = cast_on_three(&sys).await;
        sys.fake.refuse_session_joins();
        sys.fake.coordinator_leaves_in_app("Kitchen");
        while !sys.fake.speaker_named("Patio").is_fetching() {
            sys.coordinator().on_http_resume(&patio).await;
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
        until_recorded(&sys, &patio, TransportState::Playing).await;
    })
    .await;
}

/// Proves: a cast stopped just as the household moves it leaves nothing
/// behind on the room it was moved to, nor on the one that leads if the stop
/// takes that room out first.
#[tokio::test]
async fn on_port_1443_a_cast_stopped_as_it_is_moved_ends_where_it_went() {
    within("stopped as it moves", async {
        let sys = pcm_system(Route::Lan, &["Kitchen", "Patio", "Den"]).await;
        let stream = cast_on_three(&sys).await;
        let coordinator = Arc::clone(sys.coordinator());
        tokio::join!(coordinator.remove_stream_async(&stream), async {
            // The stop is under way.
            tokio::task::yield_now().await;
            sys.fake.coordinator_leaves_in_app("Kitchen");
        });
        until(|| !sys.services.route.is_held()).await;
        for room in ["Patio", "Den"] {
            until(|| sys.fake.lan_session(room).is_none()).await;
            assert!(!sys.fake.speaker_named(room).is_fetching(), "{room}");
        }
        assert!(sys.sessions().is_empty(), "{:?}", sys.sessions());
    })
    .await;
}

/// Proves: a room that asks for the stream just after the cast moved to it
/// is still known to take over from the leader before, once, so that it is
/// sent the audio that one was ahead by.
#[tokio::test]
async fn on_port_1443_a_promoted_room_takes_over_from_its_old_leader() {
    within("take over after the move", async {
        let sys = pcm_system(Route::Lan, &["Kitchen", "Patio", "Den"]).await;
        let (kitchen, patio) = (sys.ip("Kitchen"), sys.ip("Patio"));
        let stream = cast_on_three(&sys).await;
        sys.fake.coordinator_leaves_playing_in_app("Kitchen");
        until(|| {
            let patio = sys.session(&stream, "Patio");
            patio.is_some_and(|s| s.role == GroupRole::Coordinator)
        })
        .await;
        let taken_from = || sys.coordinator().leader_followed_by(&stream, &patio);
        assert_eq!(taken_from(), Some(kitchen));
        assert_eq!(taken_from(), None);
    })
    .await;
}

/// Proves: so does an AAC cast, which plays a stream URL and not a queue.
#[tokio::test]
async fn on_port_1443_an_aac_cast_plays_on_when_its_leader_is_taken_out() {
    within("aac, leader taken out", async {
        let sys = TestSystem::builder()
            .speakers(["Kitchen", "Patio", "Den"])
            .codec(AudioCodec::Aac)
            .route(Route::Lan)
            .build()
            .await;
        let stream = cast_on_three(&sys).await;
        sys.fake.coordinator_leaves_in_app("Kitchen");
        assert_carried_on(&sys, &stream, "Patio", "Den").await;
        until(|| sys.fake.speaker_named("Patio").is_fetching()).await;
        until_recorded(&sys, &sys.ip("Patio"), TransportState::Playing).await;
    })
    .await;
}

both_routes! {
/// Proves: a cast of two rooms ends at once when it is stopped, whatever the
/// codec, though the leader has run dry by the time it is told to stop: an
/// AAC cast took 10 s on hardware, on either route (2026-12-22 and 23).
async fn a_cast_run_dry_ends_at_once(route) {
    for codec in [AudioCodec::Aac, AudioCodec::Mp3, AudioCodec::Flac, AudioCodec::Pcm] {
        if codec == AudioCodec::Flac && matches!(route, Route::Lan) {
            continue; // refused there
        }
        within("run dry at stop", async {
            let sys = TestSystem::builder()
                .speakers(["Kitchen", "Office"])
                .codec(codec)
                .route(route)
                .build()
                .await;
            let stream = sys.new_stream();
            let results = sys.start_rooms(&stream, &["Kitchen", "Office"], None).await;
            assert!(results.iter().all(|r| r.success), "{results:?}");
            until(|| sys.fake.speaker_named("Kitchen").is_fetching()).await;

            sys.fake.run_dry();
            let stop = sys.coordinator().remove_stream_async(&stream);
            let stopped = tokio::time::timeout(Duration::from_secs(3), stop).await;
            assert!(stopped.is_ok(), "{codec:?}: the stop went unanswered");
            assert!(!sys.fake.speaker_named("Kitchen").is_fetching());
        })
        .await;
    }
}
}

/// Proves: a promoted room that plays on by itself is not told to load
/// anything, which would break the sound.
#[tokio::test]
async fn on_port_1443_a_promoted_room_that_plays_on_is_left_alone() {
    within("promoted and playing", async {
        let sys = pcm_system(Route::Lan, &["Kitchen", "Patio", "Den"]).await;
        let patio = sys.ip("Patio");
        let stream = cast_on_three(&sys).await;

        sys.fake.coordinator_leaves_playing_in_app("Kitchen");
        assert_carried_on(&sys, &stream, "Patio", "Den").await;
        until_recorded(&sys, &patio, TransportState::Playing).await;
        tokio::time::sleep(Duration::from_secs(3)).await;
        assert_eq!(queue_loads(&sys, &patio), 0);
    })
    .await;
}

/// Proves: a cast that was paused stays paused when its leader is taken out.
#[tokio::test]
async fn on_port_1443_a_paused_cast_stays_paused_when_its_leader_is_taken_out() {
    within("paused, leader taken out", async {
        let sys = pcm_system(Route::Lan, &["Kitchen", "Patio", "Den"]).await;
        let (kitchen, patio) = (sys.ip("Kitchen"), sys.ip("Patio"));
        let stream = cast_on_three(&sys).await;
        sys.fake.pause_in_app("Kitchen");
        until_recorded(&sys, &kitchen, TransportState::Paused).await;

        sys.fake.coordinator_leaves_in_app("Kitchen");
        assert_carried_on(&sys, &stream, "Patio", "Den").await;
        until_recorded(&sys, &patio, TransportState::Paused).await;
        tokio::time::sleep(Duration::from_secs(3)).await;
        assert_eq!(queue_loads(&sys, &patio), 0);
    })
    .await;
}

/// Proves: when another app has the promoted room by the time the cast
/// follows it there, the cast ends in every room as a takeover.
#[tokio::test]
async fn on_port_1443_a_promoted_room_on_another_app_ends_the_cast() {
    within("promoted and taken over", async {
        let sys = pcm_system(Route::Lan, &["Kitchen", "Patio", "Den"]).await;
        cast_on_three(&sys).await;
        sys.fake.coordinator_leaves_in_app("Kitchen");
        sys.fake.take_over_unseen("Patio");
        until_taken_over(&sys, &sys.ip("Patio")).await;
        until(|| !sys.services.route.is_held()).await;
        assert!(sys.sessions().is_empty(), "{:?}", sys.sessions());
    })
    .await;
}

both_routes! {
/// Proves: on either route an AAC cast has the speaker fetch the stream's
/// own `live` URL from its address, the way an `x-rincon-mp3radio` cast is
/// fetched, and removing the stream stops it.
async fn an_aac_cast_is_fetched_as_a_radio_stream_on_either_route(route) {
    within("aac", async {
        let sys = TestSystem::builder()
            .speakers(["Kitchen"])
            .codec(AudioCodec::Aac)
            .route(route)
            .build()
            .await;
        let stream = sys.new_stream();

        let results = sys.start(&stream, &["Kitchen"], false).await;
        assert!(results[0].success, "{results:?}");
        let speaker = sys.fake.speaker_named("Kitchen");
        let fetches = speaker.fetches();
        assert_eq!(fetches.len(), 1, "{fetches:?}");
        assert_eq!(fetches[0].url, sys.stream_url(&stream));
        assert_eq!(fetches[0].status, 200);
        assert!(speaker.is_fetching());

        sys.coordinator().remove_stream_async(&stream).await;
        until(|| !speaker.is_fetching()).await;
        assert!(sys.sessions().is_empty());
    })
    .await;
}
}

/// Proves: on port 1443 an AAC cast is loaded as a stream URL, not a queue,
/// and reads as UPnP gives it: the radio URI, whatever item id the speaker
/// made up for it.
#[tokio::test]
async fn on_port_1443_an_aac_cast_is_a_stream_url_that_reads_as_its_radio_uri() {
    within("lan aac", async {
        let sys = TestSystem::builder()
            .speakers(["Kitchen"])
            .codec(AudioCodec::Aac)
            .route(Route::Lan)
            .build()
            .await;
        let kitchen = sys.ip("Kitchen");
        let stream = sys.new_stream();
        assert!(sys.start(&stream, &["Kitchen"], false).await[0].success);

        let commands = lan_commands(&sys, &kitchen);
        assert!(
            commands.iter().any(|(_, c)| c == "loadStreamUrl"),
            "{commands:?}"
        );
        assert!(
            !commands.iter().any(|(_, c)| c == "loadCloudQueue"),
            "{commands:?}"
        );
        assert!(sys.fake.queue_reads().is_empty());

        let position = sys
            .services
            .sonos
            .get_position_info(&kitchen)
            .await
            .unwrap();
        assert_eq!(position.track_uri, sys.speaker_uri(&stream));
        assert_eq!(
            sys.coordinator().get_expected_stream(&kitchen).as_deref(),
            Some(sys.speaker_uri(&stream).as_str())
        );
    })
    .await;
}

/// Proves: on port 1443 a FLAC cast is refused with the word clients turn
/// into "cast PCM or AAC, or switch UPnP on", before anything is created on
/// the speaker, and the route is not held.
#[tokio::test]
async fn on_port_1443_a_flac_cast_is_refused_with_its_reason() {
    within("lan flac", async {
        let sys = TestSystem::builder()
            .speakers(["Kitchen"])
            .codec(AudioCodec::Flac)
            .route(Route::Lan)
            .build()
            .await;
        let kitchen = sys.ip("Kitchen");
        let stream = sys.new_stream();
        let seq = sys.fake.next_seq();

        let results = sys.start(&stream, &["Kitchen"], false).await;
        assert!(!results[0].success);
        assert_eq!(
            results[0].error.as_deref(),
            Some(crate::protocol_constants::FLAC_NEEDS_UPNP)
        );
        assert!(!lan_commands(&sys, &kitchen)
            .iter()
            .any(|(_, c)| c == "createSession"));
        assert!(sys.fake.calls_since(seq).is_empty());
        assert!(!sys.services.route.is_held());
        assert!(!sys.fake.speaker_named("Kitchen").is_fetching());
    })
    .await;
}

/// Proves: a household whose UPnP is switched off mid-cast moves to port
/// 1443 at the next refresh, the cast is started again there (the speaker
/// fetches the stream afresh, from a queue), the route is held for it, and
/// the stream's client is told its cast moved.
#[tokio::test]
async fn upnp_switched_off_mid_cast_moves_the_cast_to_port_1443() {
    within("re-home", async {
        let sys = pcm_system(Route::Upnp, &["Kitchen"]).await;
        let stream = sys.new_stream();
        assert!(sys.start(&stream, &["Kitchen"], false).await[0].success);
        let speaker = sys.fake.speaker_named("Kitchen");
        assert_eq!(speaker.fetches().len(), 1);

        sys.fake.set_upnp_enabled(false);
        sys.refresh_topology().await;
        assert_eq!(sys.route(), Route::Lan);

        sys.events
            .wait_for_stream(
                |e| matches!(e, StreamEvent::CastMoved { stream_id, .. } if *stream_id == stream),
            )
            .await;
        assert!(sys.fake.lan_session("Kitchen").is_some());
        assert_eq!(speaker.fetches().len(), 2);
        assert_eq!(speaker.fetches()[1].url, sys.speaker_uri(&stream));
        assert!(speaker.is_fetching());
        assert!(sys.services.route.is_held());
        assert!(sys.session(&stream, "Kitchen").is_some());
    })
    .await;
}

/// Proves: with Authentication switched on mid-cast every command is
/// refused and the route is lost, yet a stop still goes to port 1443 where
/// the cast was started: the HTTP side closes (which silences the room), the
/// session is tried, and the cast ends cleanly instead of failing to stop.
#[tokio::test]
async fn with_authentication_on_mid_cast_a_stop_still_ends_the_cast() {
    within("auth stop", async {
        let sys = pcm_system(Route::Lan, &["Kitchen"]).await;
        let kitchen = sys.ip("Kitchen");
        let stream = sys.new_stream();
        assert!(sys.start(&stream, &["Kitchen"], false).await[0].success);

        sys.fake.set_lan_authentication(true);
        assert!(sys.try_refresh_topology().await.is_err());
        assert_eq!(sys.route(), Route::None);
        let seq = sys.fake.next_seq();

        sys.coordinator().remove_stream_async(&stream).await;
        assert!(sys.sessions().is_empty());
        assert!(!sys
            .events
            .stream_events()
            .iter()
            .any(|e| matches!(e, StreamEvent::PlaybackStopFailed { .. })));
        assert!(lan_commands(&sys, &kitchen)
            .iter()
            .any(|(_, c)| c == "leaveSession"));
        // Nothing went to port 1400 to be refused there.
        assert!(
            sys.fake.calls_since(seq).is_empty(),
            "{}",
            sys.fake.format_log()
        );
        assert!(!sys.services.route.is_held());
    })
    .await;
}

/// Proves: a household whose UPnP goes off while port 1443 first refuses
/// (passing through no route at all) still has its cast moved once port
/// 1443 answers.
#[tokio::test]
async fn a_cast_is_moved_even_when_the_route_passes_through_none() {
    within("re-home via none", async {
        let sys = pcm_system(Route::Upnp, &["Kitchen"]).await;
        let stream = sys.new_stream();
        assert!(sys.start(&stream, &["Kitchen"], false).await[0].success);

        sys.fake.set_upnp_enabled(false);
        sys.fake.set_lan_authentication(true);
        assert!(sys.try_refresh_topology().await.is_err());
        assert_eq!(sys.route(), Route::None);

        sys.fake.set_lan_authentication(false);
        sys.refresh_topology().await;
        assert_eq!(sys.route(), Route::Lan);
        sys.events
            .wait_for_stream(
                |e| matches!(e, StreamEvent::CastMoved { stream_id, .. } if *stream_id == stream),
            )
            .await;
        assert!(sys.fake.lan_session("Kitchen").is_some());
    })
    .await;
}

/// Proves: on port 1443 a speaker that fails to answer the topology read
/// leaves the household's route and a live cast's hold as they were; only a
/// refusal (Authentication on) ends the route.
#[tokio::test]
async fn one_speaker_failing_on_port_1443_keeps_the_route() {
    within("unreachable speaker", async {
        let sys = pcm_system(Route::Lan, &["Kitchen", "Office"]).await;
        let stream = sys.new_stream();
        assert!(sys.start(&stream, &["Kitchen"], false).await[0].success);

        for room in ["Kitchen", "Office"] {
            sys.fake
                .fail(&sys.ip(room), "groups:1 getGroups", Failure::Fault(501));
        }
        assert!(sys.try_refresh_topology().await.is_err());
        assert_eq!(sys.route(), Route::Lan);
        assert!(sys.services.route.is_held());
        assert!(sys.session(&stream, "Kitchen").is_some());
    })
    .await;
}

/// Proves: on port 1443 a cast taken over while its socket was down (the
/// eviction lost with it) is found gone when the socket is back, reported
/// as taken over, and whatever took the room is never joined or evicted.
#[tokio::test]
async fn a_takeover_while_the_socket_was_down_is_found_and_not_disturbed() {
    within("takeover while down", async {
        let sys = pcm_system(Route::Lan, &["Kitchen"]).await;
        let kitchen = sys.ip("Kitchen");
        let stream = sys.new_stream();
        assert!(sys.start(&stream, &["Kitchen"], false).await[0].success);

        sys.fake.drop_lan_sockets("Kitchen");
        sys.fake.take_over_on_lan("Kitchen");
        until_taken_over(&sys, &kitchen).await;
        assert_eq!(disturbing(&sys, &kitchen), [""; 0]);
        until(|| !sys.services.route.is_held()).await;
    })
    .await;
}

/// Proves: on port 1443 a room leading a cast of ours that joins another
/// group ends its own cast first, as a join's new transport does on port
/// 1400, so neither its session nor the route's hold is left behind.
#[tokio::test]
async fn a_room_leading_a_cast_ends_it_when_it_joins_another_group() {
    within("join ends own cast", async {
        let sys = pcm_system(Route::Lan, &["Kitchen", "Patio"]).await;
        let kitchen = sys.ip("Kitchen");
        let stream = sys.new_stream();
        assert!(sys.start(&stream, &["Kitchen"], false).await[0].success);
        assert!(sys.services.route.is_held());

        sys.services
            .sonos
            .join_group(&kitchen, &sys.uuid("Patio"))
            .await
            .expect("join");
        assert!(lan_commands(&sys, &kitchen)
            .iter()
            .any(|(_, c)| c == "leaveSession"));
        assert!(!sys.services.route.is_held());
        assert_eq!(
            sys.fake.grouping(),
            [vec!["Kitchen".to_string(), "Patio".to_string()]]
        );
    })
    .await;
}

/// Proves: on port 1443 a load into a live cast's session that fails leaves
/// the cast as it was: still held, still read as the segment it plays.
#[tokio::test]
async fn a_failed_load_into_a_live_cast_keeps_the_cast_as_it_was() {
    within("failed reload", async {
        let sys = pcm_system(Route::Lan, &["Kitchen"]).await;
        let kitchen = sys.ip("Kitchen");
        let stream = sys.new_stream();
        assert!(sys.start(&stream, &["Kitchen"], false).await[0].success);

        sys.fake.fail(
            &kitchen,
            "playbackSession:1 loadCloudQueue",
            Failure::Fault(501),
        );
        let next = format!("{}/1", sys.stream_url(&stream));
        let refused = sys
            .services
            .sonos
            .play_uri(
                &kitchen,
                &next,
                AudioCodec::Pcm,
                &AudioFormat::default(),
                None,
                "",
            )
            .await;
        assert!(refused.is_err());
        assert!(sys.services.route.is_held());
        assert!(sys.fake.lan_session("Kitchen").is_some());
        let position = sys
            .services
            .sonos
            .get_position_info(&kitchen)
            .await
            .unwrap();
        assert_eq!(position.track_uri, sys.speaker_uri(&stream));
    })
    .await;
}

/// Proves: a cast that cannot move when UPnP is switched off mid-cast (FLAC
/// never plays over port 1443) is ended rather than left playing with
/// nothing able to control it, and its client is told why.
#[tokio::test]
async fn a_cast_that_cannot_move_when_upnp_goes_off_is_ended_with_its_reason() {
    within("move failed", async {
        let sys = TestSystem::builder()
            .speakers(["Kitchen"])
            .codec(AudioCodec::Flac)
            .build()
            .await;
        let kitchen = sys.ip("Kitchen");
        let stream = sys.new_stream();
        assert!(sys.start(&stream, &["Kitchen"], false).await[0].success);

        sys.fake.set_upnp_enabled(false);
        sys.refresh_topology().await;
        assert_eq!(sys.route(), Route::Lan);

        sys.events
            .wait_for_stream(|e| {
                matches!(e, StreamEvent::PlaybackStopped { speaker_ip,
                    reason: Some(SpeakerRemovalReason::MoveFailed), .. } if *speaker_ip == kitchen)
            })
            .await;
        assert!(!sys
            .events
            .stream_events()
            .iter()
            .any(|e| matches!(e, StreamEvent::CastMoved { .. })));
        assert!(sys.session(&stream, "Kitchen").is_none());
        until(|| !sys.fake.speaker_named("Kitchen").is_fetching()).await;
        assert!(!sys.services.route.is_held());
    })
    .await;
}

/// Starts a PCM cast on Kitchen over port 1443 with `command` never
/// answered, and returns the error its client gets.
async fn start_with_no_answer_to(command: &str) -> Option<String> {
    let sys = pcm_system(Route::Lan, &["Kitchen"]).await;
    let stream = sys.new_stream();
    sys.fake.fail(&sys.ip("Kitchen"), command, Failure::Hang);
    let results = sys.start(&stream, &["Kitchen"], false).await;
    assert!(!results[0].success);
    results[0].error.clone()
}

/// Proves: on port 1443 a load that goes unanswered with the stream never
/// requested says the speaker never fetched it, as an unanswered Play does.
#[tokio::test]
async fn an_unanswered_load_with_no_request_says_why() {
    let error = start_with_no_answer_to("playbackSession:1 loadCloudQueue").await;
    assert_eq!(error.as_deref(), Some(SPEAKER_NEVER_FETCHED));
}

/// Proves: on port 1443 a speaker that does not answer before it is given
/// anything to load is not said to be blocked.
#[tokio::test]
async fn a_speaker_never_told_to_load_is_not_said_to_be_blocked() {
    let error = start_with_no_answer_to(CREATE_SESSION).await;
    assert_eq!(error.as_deref(), Some(SPEAKER_NOT_ANSWERING));
}

/// Proves: on port 1443 a segment set on a live cast and then played, as a
/// speaker that moved on to one it could not fetch is told, loads once, into
/// the same session, and reads as that segment.
#[tokio::test]
async fn a_segment_set_and_played_on_a_live_cast_loads_once_in_its_session() {
    within("set and play", async {
        let sys = pcm_system(Route::Lan, &["Kitchen"]).await;
        let kitchen = sys.ip("Kitchen");
        let stream = sys.new_stream();
        assert!(sys.start(&stream, &["Kitchen"], false).await[0].success);
        let session = sys.fake.lan_session("Kitchen");

        let sonos = sys.services.sonos.as_ref();
        let next = format!("{}/1", sys.stream_url(&stream));
        sonos
            .set_uri(
                &kitchen,
                &next,
                AudioCodec::Pcm,
                &AudioFormat::default(),
                None,
                "",
            )
            .await
            .expect("set");
        assert_eq!(queue_loads(&sys, &kitchen), 1);
        sonos.play(&kitchen).await.expect("play");
        assert_eq!(queue_loads(&sys, &kitchen), 2);
        assert_eq!(sys.fake.lan_session("Kitchen"), session);
        let position = sonos.get_position_info(&kitchen).await.unwrap();
        assert_eq!(position.track_uri, format!("{next}.wav"));
    })
    .await;
}

/// Waits until the services record the room at `ip` as `state`.
pub(super) async fn until_recorded(sys: &TestSystem, ip: &str, state: TransportState) {
    let states = &sys.services.sonos_state.transport_states;
    until(|| states.get(ip).is_some_and(|s| *s == state)).await;
}

/// Proves: on port 1443 a cast taken over while a load into its session is on
/// its way stays ended when that load fails: the route is not held for it,
/// and the room can be cast to again.
#[tokio::test]
async fn a_takeover_during_a_load_leaves_no_cast_behind() {
    within("takeover during a load", async {
        let sys = pcm_system(Route::Lan, &["Kitchen"]).await;
        let kitchen = sys.ip("Kitchen");
        let stream = sys.new_stream();
        assert!(sys.start(&stream, &["Kitchen"], false).await[0].success);

        let load = "playbackSession:1 loadCloudQueue";
        sys.fake
            .fail(&kitchen, load, Failure::Delay(Duration::from_millis(300)));
        let sonos = Arc::clone(&sys.services.sonos);
        let (ip, next) = (kitchen.clone(), format!("{}/1", sys.stream_url(&stream)));
        let loading = tokio::spawn(async move {
            let format = AudioFormat::default();
            sonos
                .play_uri(&ip, &next, AudioCodec::Pcm, &format, None, "")
                .await
        });
        until(|| queue_loads(&sys, &kitchen) == 2).await;
        sys.fake.take_over_on_lan("Kitchen");
        assert!(loading.await.expect("the load").is_err());
        assert!(!sys.services.route.is_held());

        sys.fake
            .fail(&kitchen, load, Failure::Delay(Duration::ZERO));
        let again = sys.new_stream();
        let results = sys.start(&again, &["Kitchen"], false).await;
        assert!(results[0].success, "{results:?}");
    })
    .await;
}

/// Proves: on port 1443 resuming a cast paused a while ago loads it once,
/// though a Play comes before that load is answered, as the speaker's own
/// request for the stream can send one.
#[tokio::test]
async fn a_resume_loads_the_cast_once() {
    within("resume", async {
        let sys = pcm_system(Route::Lan, &["Kitchen"]).await;
        let kitchen = sys.ip("Kitchen");
        let stream = sys.new_stream();
        assert!(sys.start(&stream, &["Kitchen"], false).await[0].success);
        until_recorded(&sys, &kitchen, TransportState::Playing).await;
        sys.fake.pause_in_app("Kitchen");
        until_recorded(&sys, &kitchen, TransportState::Paused).await;
        tokio::time::sleep(Duration::from_millis(5_100)).await;

        sys.fake.fail(
            &kitchen,
            "playbackSession:1 loadCloudQueue",
            Failure::Delay(Duration::from_millis(300)),
        );
        let (sonos, ip) = (Arc::clone(&sys.services.sonos), kitchen.clone());
        let resuming = tokio::spawn(async move { sonos.play(&ip).await });
        until(|| queue_loads(&sys, &kitchen) == 2).await;
        sys.services.sonos.play(&kitchen).await.expect("a Play");
        resuming.await.expect("the resume").expect("resume");
        until_recorded(&sys, &kitchen, TransportState::Playing).await;
        assert_eq!(queue_loads(&sys, &kitchen), 2);
        assert!(sys.fake.speaker_named("Kitchen").is_fetching());
    })
    .await;
}

/// Proves: on port 1443 a cast paused in the Sonos app moments after it
/// started plays again when its client asks, rather than the Play being
/// taken for one the start is already carrying out.
#[tokio::test]
async fn a_cast_paused_just_after_its_start_can_be_resumed_at_once() {
    within("early resume", async {
        let sys = pcm_system(Route::Lan, &["Kitchen"]).await;
        let kitchen = sys.ip("Kitchen");
        let stream = sys.new_stream();
        assert!(sys.start(&stream, &["Kitchen"], false).await[0].success);
        until_recorded(&sys, &kitchen, TransportState::Playing).await;
        sys.fake.pause_in_app("Kitchen");
        until_recorded(&sys, &kitchen, TransportState::Paused).await;

        assert!(sys.start(&stream, &["Kitchen"], false).await[0].success);
        assert_eq!(queue_loads(&sys, &kitchen), 2);
        until_recorded(&sys, &kitchen, TransportState::Playing).await;
    })
    .await;
}

/// Proves: on port 1443 an AAC cast, whose item the speaker names itself, is
/// found taken over when its socket is back too: another app's item is not
/// taken for the stream, and that app plays on.
#[tokio::test]
async fn an_aac_cast_taken_over_while_its_socket_was_down_is_found_and_not_disturbed() {
    within("aac takeover while down", async {
        let sys = TestSystem::builder()
            .speakers(["Kitchen"])
            .codec(AudioCodec::Aac)
            .route(Route::Lan)
            .build()
            .await;
        let kitchen = sys.ip("Kitchen");
        let stream = sys.new_stream();
        assert!(sys.start(&stream, &["Kitchen"], false).await[0].success);
        until_recorded(&sys, &kitchen, TransportState::Playing).await;

        sys.fake.take_over_unseen("Kitchen");
        sys.fake.drop_lan_sockets("Kitchen");
        until_taken_over(&sys, &kitchen).await;
        assert_eq!(disturbing(&sys, &kitchen), [""; 0]);
        until(|| !sys.services.route.is_held()).await;
    })
    .await;
}

/// Casts AAC to the Kitchen over port 1443, pauses it, and drops its socket
/// after `meanwhile`. The speaker names no item then.
async fn aac_paused_as_its_socket_drops(
    meanwhile: impl FnOnce(&TestSystem),
) -> (TestSystem, String) {
    let sys = TestSystem::builder()
        .speakers(["Kitchen"])
        .codec(AudioCodec::Aac)
        .route(Route::Lan)
        .build()
        .await;
    let kitchen = sys.ip("Kitchen");
    let stream = sys.new_stream();
    assert!(sys.start(&stream, &["Kitchen"], false).await[0].success);
    until_recorded(&sys, &kitchen, TransportState::Playing).await;
    sys.fake.pause_in_app("Kitchen");
    until_recorded(&sys, &kitchen, TransportState::Paused).await;
    meanwhile(&sys);
    sys.fake.drop_lan_sockets("Kitchen");
    (sys, stream)
}

/// Proves: on port 1443 a paused AAC cast whose socket drops is known by its
/// session once that is back: it is not taken for one taken over, and plays on
/// when told to.
#[tokio::test]
async fn a_paused_aac_cast_outlives_its_socket() {
    within("aac paused, socket dropped", async {
        let (sys, stream) = aac_paused_as_its_socket_drops(|_| {}).await;
        tokio::time::sleep(Duration::from_secs(5)).await;
        assert!(sys.session(&stream, "Kitchen").is_some());
        let results = sys.start(&stream, &["Kitchen"], false).await;
        assert!(results[0].success, "{results:?}");
        let kitchen = sys.fake.speaker_named("Kitchen");
        until(|| kitchen.is_fetching()).await;
        assert!(sys.session(&stream, "Kitchen").is_some());
    })
    .await;
}

/// Proves: one that another app took meanwhile, and left idle, is found taken
/// over, and no session of ours is opened over that app's.
#[tokio::test]
async fn a_paused_aac_cast_taken_over_by_an_idle_app_leaves_that_app_its_session() {
    within("aac paused, idle takeover", async {
        let (sys, _) = aac_paused_as_its_socket_drops(|sys| {
            sys.fake.take_over_unseen("Kitchen");
            sys.fake.go_idle("Kitchen");
        })
        .await;
        let kitchen = sys.ip("Kitchen");
        until_taken_over(&sys, &kitchen).await;
        assert_eq!(
            sys.fake.lan_session("Kitchen").as_deref(),
            Some("another app's")
        );
    })
    .await;
}

/// Proves: on port 1443, where a speaker sends no level as a cast ends
/// (Play:1, 2026-12-23), the group's own is read then: during the cast the
/// leader's level was recorded in its place.
#[tokio::test]
async fn on_port_1443_the_group_s_level_is_back_once_the_cast_ends() {
    within("group level", async {
        let sys = pcm_system(Route::Lan, &["Kitchen"]).await;
        let kitchen = sys.ip("Kitchen");
        let speaker = sys.fake.speaker_named("Kitchen");
        speaker.set_volume(4);
        speaker.set_group_volume(8);
        let levels = &sys.services.sonos_state.group_volumes;
        let shown = || levels.get(&kitchen).map(|l| *l);

        let stream = sys.new_stream();
        let results = sys.start_rooms(&stream, &["Kitchen"], None).await;
        assert!(results[0].success, "{results:?}");
        until(|| shown() == Some(4)).await;
        sys.coordinator()
            .stop_playback_speaker(&stream, &kitchen, None)
            .await;
        until(|| shown() == Some(8)).await;
    })
    .await;
}

/// Proves: on port 1443 a cast whose eviction was never heard is found taken
/// over once a load into its session is refused because that is gone, and
/// the app that took the room plays on.
#[tokio::test]
async fn a_load_into_a_session_that_is_gone_finds_the_takeover() {
    within("lost eviction", async {
        let sys = pcm_system(Route::Lan, &["Kitchen"]).await;
        let kitchen = sys.ip("Kitchen");
        let stream = sys.new_stream();
        assert!(sys.start(&stream, &["Kitchen"], false).await[0].success);
        until_recorded(&sys, &kitchen, TransportState::Playing).await;

        sys.fake.take_over_unseen("Kitchen");
        let next = format!("{}/1", sys.stream_url(&stream));
        let format = AudioFormat::default();
        let refused = sys
            .services
            .sonos
            .play_uri(&kitchen, &next, AudioCodec::Pcm, &format, None, "")
            .await;
        assert!(refused.is_err());
        until_taken_over(&sys, &kitchen).await;
        assert_eq!(disturbing(&sys, &kitchen), [""; 0]);
        until(|| !sys.services.route.is_held()).await;
    })
    .await;
}

/// Loads a cast of `codec` into its session again, where the speaker acts on
/// the load but its reply is lost with the socket, and checks that the item
/// it plays then is known as ours.
async fn a_load_whose_reply_is_lost_keeps_the_cast(codec: AudioCodec, load: &str) {
    let sys = TestSystem::builder()
        .speakers(["Kitchen"])
        .codec(codec)
        .route(Route::Lan)
        .build()
        .await;
    let kitchen = sys.ip("Kitchen");
    let stream = sys.new_stream();
    assert!(sys.start(&stream, &["Kitchen"], false).await[0].success);
    until_recorded(&sys, &kitchen, TransportState::Playing).await;

    sys.fake.fail(
        &kitchen,
        &format!("playbackSession:1 {load}"),
        Failure::Delay(Duration::from_millis(300)),
    );
    let url = match codec {
        AudioCodec::Pcm => format!("{}/1", sys.stream_url(&stream)),
        _ => sys.stream_url(&stream),
    };
    let format = AudioFormat::default();
    let (lost, ()) = tokio::join!(
        sys.services
            .sonos
            .play_uri(&kitchen, &url, codec, &format, None, ""),
        async {
            until(|| sent(&sys, &kitchen, load) == 2).await;
            sys.fake.drop_lan_sockets("Kitchen");
        }
    );
    assert!(lost.is_err());
    // Looked into before the speaker acts and after it, and joined again.
    tokio::time::sleep(Duration::from_millis(400)).await;
    sys.fake.drop_lan_sockets("Kitchen");
    let joined = sent(&sys, &kitchen, "joinSession");
    until(|| sent(&sys, &kitchen, "joinSession") > joined).await;
    assert!(sys.services.route.is_held());
    assert!(sys.events.playback_stopped().is_empty());
}

/// Proves: on port 1443 a cast is not taken for taken over when the speaker
/// plays what it was given last and its answer never came.
#[tokio::test]
async fn a_load_whose_reply_is_lost_is_not_a_takeover() {
    within("lost replies", async {
        tokio::join!(
            a_load_whose_reply_is_lost_keeps_the_cast(AudioCodec::Aac, "loadStreamUrl"),
            a_load_whose_reply_is_lost_keeps_the_cast(AudioCodec::Pcm, "loadCloudQueue"),
        );
    })
    .await;
}

const CREATE_SESSION: &str = "playbackSession:1 createSession";

/// Leaves the session creation on Kitchen that is on its way with no answer,
/// and has the next one answered.
async fn lose_the_session_creation(sys: &TestSystem) {
    let kitchen = sys.ip("Kitchen");
    until(|| sent(sys, &kitchen, "createSession") > 0).await;
    sys.fake
        .fail(&kitchen, CREATE_SESSION, Failure::Delay(Duration::ZERO));
}

/// Proves: on port 1443 a start whose session creation goes unanswered, as
/// on a socket that died unnoticed, creates it on a new socket and plays.
#[tokio::test]
async fn a_start_survives_a_socket_that_died_unnoticed() {
    within("start on a dead socket", async {
        let sys = pcm_system(Route::Lan, &["Kitchen"]).await;
        let kitchen = sys.ip("Kitchen");
        let stream = sys.new_stream();
        sys.fake.fail(&kitchen, CREATE_SESSION, Failure::Hang);

        let (results, ()) = tokio::join!(
            sys.start(&stream, &["Kitchen"], false),
            lose_the_session_creation(&sys)
        );
        assert!(results[0].success, "{results:?}");
        assert!(sys.fake.lan_session("Kitchen").is_some());
        assert!(sys.services.route.is_held());
        // Still so once the drop has been looked into.
        until_recorded(&sys, &kitchen, TransportState::Playing).await;
        assert!(sys.services.route.is_held());
        assert_eq!(queue_loads(&sys, &kitchen), 1);
        assert!(sys.events.playback_stopped().is_empty());
    })
    .await;
}

/// Proves: a cast moved to port 1443 survives such a socket too, instead of
/// being ended as one that cannot move.
#[tokio::test]
async fn a_move_to_port_1443_survives_a_socket_that_died_unnoticed() {
    within("move on a dead socket", async {
        let sys = pcm_system(Route::Upnp, &["Kitchen"]).await;
        let stream = sys.new_stream();
        assert!(sys.start(&stream, &["Kitchen"], false).await[0].success);
        sys.fake
            .fail(&sys.ip("Kitchen"), CREATE_SESSION, Failure::Hang);

        sys.fake.set_upnp_enabled(false);
        tokio::join!(sys.refresh_topology(), async {
            lose_the_session_creation(&sys).await;
            sys.fake.drop_lan_sockets("Kitchen");
        });
        sys.events
            .wait_for_stream(
                |e| matches!(e, StreamEvent::CastMoved { stream_id, .. } if *stream_id == stream),
            )
            .await;
        assert!(sys.events.playback_stopped().is_empty());
        assert!(sys.services.route.is_held());
    })
    .await;
}

/// Proves: on port 1443 a cast starts though another room's speaker, listed
/// but not answering, has a subscription to be made: the grouping is read
/// without waiting for it.
#[tokio::test]
async fn a_cast_starts_while_another_speaker_does_not_answer_its_subscription() {
    within("start beside a silent speaker", async {
        let sys = pcm_system(Route::Lan, &["Kitchen", "Office"]).await;
        let office = sys.ip("Office");
        let subscribes = || sent(&sys, &office, "subscribe");
        // Its own level and its group's.
        until(|| subscribes() == 2).await;
        sys.fake
            .fail(&office, "playerVolume:1 subscribe", Failure::Hang);
        sys.fake.drop_lan_sockets("Office");
        // The close reaches the services, which lose the subscriptions.
        tokio::time::sleep(Duration::from_millis(100)).await;

        let stream = sys.new_stream();
        let started = tokio::time::Instant::now();
        let results = sys.start_rooms(&stream, &["Kitchen"], None).await;
        assert!(results[0].success, "{results:?}");
        assert!(started.elapsed() < Duration::from_secs(2));

        // The next refresh asks for them again, and does not wait either.
        sys.refresh_topology().await;
        assert!(started.elapsed() < Duration::from_secs(2));
        until(|| subscribes() >= 4).await;
    })
    .await;
}

/// Proves: nor does one of several rooms: no follower is handed the paused
/// cast, which would play it aloud. Every room ends, the leader last, and
/// each says why.
#[tokio::test]
async fn a_paused_cast_of_several_rooms_does_not_play_as_upnp_goes_off() {
    within("paused group, upnp off", async {
        let sys = pcm_system(Route::Upnp, &["Kitchen", "Office"]).await;
        let stream = sys.new_stream();
        let results = sys.start_rooms(&stream, &["Kitchen", "Office"], None).await;
        assert!(results.iter().all(|r| r.success), "{results:?}");
        sys.fake.pause_in_app("Kitchen");

        sys.fake.set_upnp_enabled(false);
        sys.refresh_topology().await;
        sys.events
            .wait_for_stream(|e| {
                matches!(e, StreamEvent::PlaybackStopped { speaker_ip, .. }
                    if *speaker_ip == sys.ip("Kitchen"))
            })
            .await;

        for room in ["Kitchen", "Office"] {
            assert_eq!(queue_loads(&sys, &sys.ip(room)), 0, "{room} was played");
        }
        let ended: Vec<_> = sys
            .events
            .stream_events()
            .into_iter()
            .filter_map(|e| match e {
                StreamEvent::PlaybackStopped {
                    speaker_ip, reason, ..
                } => Some((speaker_ip, reason)),
                _ => None,
            })
            .collect();
        let failed = Some(SpeakerRemovalReason::MoveFailed);
        assert_eq!(
            ended,
            [(sys.ip("Office"), failed), (sys.ip("Kitchen"), failed)]
        );
    })
    .await;
}

/// Proves: a cast paused when UPnP is switched off does not start playing by
/// itself on port 1443, whether its speaker says it is paused there or, not
/// answering, last reported so: it ends, and its client is told why.
#[tokio::test]
async fn a_paused_cast_does_not_play_as_upnp_goes_off() {
    for (codec, answers) in [
        (AudioCodec::Pcm, true),
        (AudioCodec::Pcm, false),
        (AudioCodec::Aac, true),
    ] {
        within("paused as UPnP goes off", async {
            let sys = TestSystem::builder()
                .speakers(["Kitchen"])
                .codec(codec)
                .build()
                .await;
            let kitchen = sys.ip("Kitchen");
            let stream = sys.new_stream();
            assert!(sys.start(&stream, &["Kitchen"], false).await[0].success);
            says_playing(&sys, Route::Upnp, &stream, "Kitchen").await;
            sys.fake.pause_in_app("Kitchen");
            if !answers {
                let uri = sys.speaker_uri(&stream);
                sys.fake
                    .notify_av_transport(&kitchen, TransportState::Paused, &uri)
                    .await;
                until_recorded(&sys, &kitchen, TransportState::Paused).await;
                sys.fake
                    .fail(&kitchen, "playback:1 getPlaybackStatus", Failure::Hang);
            }

            sys.fake.set_upnp_enabled(false);
            sys.refresh_topology().await;
            assert_eq!(sys.route(), Route::Lan);
            sys.events
                .wait_for_stream(|e| {
                    matches!(
                        e,
                        StreamEvent::PlaybackStopped { .. } | StreamEvent::CastMoved { .. }
                    )
                })
                .await;
            let reason = Some(SpeakerRemovalReason::MoveFailed);
            assert_eq!(
                sys.events.playback_stopped(),
                [(stream, kitchen.clone(), reason)],
                "{codec:?}, answers: {answers}"
            );
            assert_eq!(queue_loads(&sys, &kitchen), 0);
            assert_eq!(sys.fake.speaker_named("Kitchen").fetches().len(), 1);
            assert!(!sys.services.route.is_held());
        })
        .await;
    }
}

/// Refreshes the topology, and waits until the room at `ip` is recorded as
/// `state`.
async fn until_read(sys: &TestSystem, ip: &str, state: TransportState) {
    sys.refresh_topology().await;
    until_recorded(sys, ip, state).await;
}

/// Proves: on port 1443 a room whose cast ended reads as stopped after the
/// next refresh, not as still playing, whether the cast was stopped or its
/// coordinator was taken out of the group in the Sonos app.
#[tokio::test]
async fn on_port_1443_a_room_whose_cast_ended_reads_as_stopped() {
    for stopped in [true, false] {
        within("free after a cast", async {
            let sys = pcm_system(Route::Lan, &["Kitchen", "Patio"]).await;
            let kitchen = sys.ip("Kitchen");
            let stream = sys.new_stream();
            let results = sys.start_rooms(&stream, &["Kitchen", "Patio"], None).await;
            assert!(results.iter().all(|r| r.success), "{results:?}");
            until_recorded(&sys, &kitchen, TransportState::Playing).await;

            if stopped {
                sys.coordinator().remove_stream_async(&stream).await;
            } else {
                sys.fake.coordinator_leaves_in_app("Kitchen");
                until(|| {
                    let patio = sys.session(&stream, "Patio");
                    patio.is_some_and(|s| s.role == GroupRole::Coordinator)
                })
                .await;
            }
            until_read(&sys, &kitchen, TransportState::Stopped).await;
        })
        .await;
    }
}

/// Proves: on port 1443 what a room plays without a cast of ours is read at
/// each refresh: another app's music after a takeover, and its end.
#[tokio::test]
async fn on_port_1443_another_app_s_music_is_read_at_each_refresh() {
    within("another app's music", async {
        let sys = pcm_system(Route::Lan, &["Kitchen"]).await;
        let kitchen = sys.ip("Kitchen");
        until_read(&sys, &kitchen, TransportState::Stopped).await;
        let stream = sys.new_stream();
        assert!(sys.start(&stream, &["Kitchen"], false).await[0].success);
        until_recorded(&sys, &kitchen, TransportState::Playing).await;

        sys.fake.take_over_on_lan("Kitchen");
        until_taken_over(&sys, &kitchen).await;
        until_read(&sys, &kitchen, TransportState::Stopped).await;
        sys.fake.play_music("Kitchen", "x-sonos-spotify:song");
        until_read(&sys, &kitchen, TransportState::Playing).await;
        sys.fake.make_standalone_externally("Kitchen");
        until_read(&sys, &kitchen, TransportState::Stopped).await;
    })
    .await;
}

/// Pushes audio into `stream` in real time, as the extension does, for as long
/// as it lasts. Only with audio does core note which rooms have played it.
fn feed(sys: &TestSystem, stream: &str) {
    let stream = sys.coordinator().get_stream(stream).expect("the stream");
    let frame = Bytes::from(vec![0x11; stream.audio_format.frame_bytes(20)]);
    let stream = Arc::downgrade(&stream);
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(Duration::from_millis(20));
        while let Some(stream) = stream.upgrade() {
            stream.push_frame(frame.clone());
            drop(stream);
            tick.tick().await;
        }
    });
}

/// Has room `name`, which leads the cast of `stream`, report `state`: over UPnP
/// a NOTIFY says so, and port 1443 has told it already.
pub(super) async fn says(
    sys: &TestSystem,
    route: Route,
    stream: &str,
    name: &str,
    state: TransportState,
) {
    if route == Route::Upnp {
        let uri = sys.session(stream, name).expect("it leads").sonos_uri();
        let ip = sys.ip(name);
        assert_eq!(sys.fake.notify_av_transport(&ip, state, &uri).await, 200);
    }
}

/// Waits until clients are told room `name` plays the cast of `stream`.
async fn says_playing(sys: &TestSystem, route: Route, stream: &str, name: &str) {
    let ip = sys.ip(name);
    says(sys, route, stream, name, TransportState::Playing).await;
    sys.events
        .wait_for_sonos(|e| {
            matches!(e, SonosEvent::TransportState { speaker_ip, state: TransportState::Playing, .. }
                if *speaker_ip == ip)
        })
        .await;
}

/// Casts `codec` to `rooms` over `route`, the first leading, pauses it in the
/// Sonos app and takes its leader out from the client.
async fn remove_paused_leader(
    route: Route,
    codec: AudioCodec,
    rooms: &[&str],
    before: impl FnOnce(&TestSystem),
) -> (TestSystem, String) {
    let sys = TestSystem::builder()
        .speakers(rooms.iter().copied())
        .codec(codec)
        .route(route)
        .build()
        .await;
    let stream = sys.new_stream();
    feed(&sys, &stream);
    let results = sys.start_rooms(&stream, rooms, None).await;
    assert!(results.iter().all(|r| r.success), "{results:?}");
    says_playing(&sys, route, &stream, rooms[0]).await;
    sys.fake.pause_in_app(rooms[0]);
    before(&sys);
    let leader = sys.ip(rooms[0]);
    let stopped = sys
        .coordinator()
        .stop_playback_speaker(&stream, &leader, None)
        .await;
    assert!(stopped.contains(&leader), "{stopped:?}");
    // Long enough for a room the household promoted to be told to play.
    tokio::time::sleep(Duration::from_secs(3)).await;
    (sys, stream)
}

/// Checks that none of `rooms` fetches the stream or was given it. What a
/// room following another reports says nothing: it stays PLAYING in a paused
/// group, on hardware too (2026-12-23).
fn assert_quiet(sys: &TestSystem, rooms: &[&str]) {
    for name in rooms {
        let room = sys.fake.speaker_named(name);
        assert!(!room.is_fetching(), "{name}; {:?}", sys.sessions());
        assert_eq!(queue_loads(sys, &sys.ip(name)), 0, "{name} was loaded");
    }
}

both_routes! {
/// Proves: on either route and with any codec, taking the leader of a paused
/// cast out from the client leaves the cast paused in the other rooms, led by
/// one of them.
async fn a_paused_cast_stays_paused_as_its_leader_is_removed(route) {
    for codec in [AudioCodec::Pcm, AudioCodec::Aac] {
        for rooms in [&["Kitchen", "Office"][..], &["Kitchen", "Office", "Den"]] {
            within("paused, leader removed", async {
                let (sys, stream) = remove_paused_leader(route, codec, rooms, |_| {}).await;
                assert_quiet(&sys, &rooms[1..]);
                assert!(sys.session(&stream, "Kitchen").is_none());
                let leads = |name: &&&str| {
                    sys.session(&stream, name).expect("still in the cast").role
                        == GroupRole::Coordinator
                };
                let leaders: Vec<_> = rooms[1..].iter().filter(leads).collect();
                assert_eq!(leaders.len(), 1, "{:?}", sys.sessions());
                let state = sys.fake.speaker_named(leaders[0]).transport_state();
                let radio = codec.is_radio();
                assert_eq!(state == TransportState::Stopped, radio, "{codec:?}: {state:?}");
                assert_eq!(state == TransportState::Paused, !radio, "{codec:?}: {state:?}");
                let ip = sys.ip(leaders[0]);
                assert_eq!(told_states(&sys, &ip).last(), Some(&TransportState::Paused));
                for name in &rooms[1..] {
                    assert_eq!(sys.fake.coordinator_name_of(name), *leaders[0]);
                }
            })
            .await;
        }
    }
}
}

/// Proves: where the leader refuses to hand its paused group over, the cast
/// ends in every room, and none of them plays it.
#[tokio::test]
async fn a_paused_cast_that_cannot_be_handed_over_ends_quietly() {
    within("paused, hand-over refused", async {
        let rooms = ["Kitchen", "Office"];
        let (sys, stream) = remove_paused_leader(Route::Upnp, AudioCodec::Pcm, &rooms, |sys| {
            let kitchen = sys.ip("Kitchen");
            sys.fake
                .fail(&kitchen, "DelegateGroupCoordinationTo", Failure::Fault(402));
        })
        .await;
        assert_quiet(&sys, &rooms);
        assert!(sys.sessions().is_empty(), "{:?}", sys.sessions());
        assert!(sys.coordinator().get_stream(&stream).is_none());
    })
    .await;
}

/// Proves: so does a paused cast whose leader is lost, which can hand nothing
/// over.
#[tokio::test]
async fn a_paused_cast_whose_leader_is_lost_ends_quietly() {
    within("paused, leader lost", async {
        let sys = pcm_system(Route::Lan, &["Kitchen", "Office"]).await;
        let kitchen = sys.ip("Kitchen");
        let stream = sys.new_stream();
        let results = sys.start_rooms(&stream, &["Kitchen", "Office"], None).await;
        assert!(results.iter().all(|r| r.success), "{results:?}");
        sys.fake.pause_in_app("Kitchen");
        until_recorded(&sys, &kitchen, TransportState::Paused).await;
        sys.fake.unplug("Kitchen");
        sys.coordinator()
            .stop_playback_speaker(&stream, &kitchen, Some(SpeakerRemovalReason::SpeakerLost))
            .await;
        tokio::time::sleep(Duration::from_secs(2)).await;
        assert_quiet(&sys, &["Office"]);
        assert!(sys.sessions().is_empty(), "{:?}", sys.sessions());
    })
    .await;
}

both_routes! {
/// Proves: a room handed a paused cast it has led before stays paused too: the
/// request it makes as it takes over is not read as it being played again.
async fn a_paused_cast_stays_paused_in_a_room_that_led_it_before(route) {
    within("paused, led before", async {
        let sys = pcm_system(route, &["Kitchen", "Office"]).await;
        let (kitchen, office) = (sys.ip("Kitchen"), sys.ip("Office"));
        let stream = sys.new_stream();
        feed(&sys, &stream);
        let results = sys.start_rooms(&stream, &["Kitchen", "Office"], None).await;
        assert!(results.iter().all(|r| r.success), "{results:?}");
        until(|| sys.fake.speaker_named("Kitchen").is_fetching()).await;

        sys.coordinator().stop_playback_speaker(&stream, &kitchen, None).await;
        until(|| sys.fake.speaker_named("Office").is_fetching()).await;
        let results = sys.start_rooms(&stream, &["Kitchen", "Office"], None).await;
        assert!(results.iter().all(|r| r.success), "{results:?}");
        assert_eq!(sys.fake.coordinator_name_of("Kitchen"), "Office");
        until(|| sys.fake.speaker_named("Office").is_fetching()).await;

        sys.fake.pause_in_app("Office");
        let loads = queue_loads(&sys, &kitchen);
        let from = sys.fake.next_seq();
        sys.coordinator().stop_playback_speaker(&stream, &office, None).await;
        tokio::time::sleep(Duration::from_secs(3)).await;
        let room = sys.fake.speaker_named("Kitchen");
        assert_eq!(room.transport_state(), TransportState::Paused, "{:?}", sys.sessions());
        assert!(!room.is_fetching());
        assert_eq!(queue_loads(&sys, &kitchen), loads);
        assert!(!sys.fake.calls_since(from).iter().any(|c| c.is(&kitchen, "Play")));
        let session = sys.session(&stream, "Kitchen").expect("still in the cast");
        assert_eq!(session.role, GroupRole::Coordinator);
    })
    .await;
}
}

both_routes! {
/// Proves: a paused cast its leader handed over plays in the room that took it
/// once that room asks for the stream again, as it does when Play is pressed.
async fn a_paused_cast_handed_over_can_be_resumed(route) {
    within("paused, leader removed, resumed", async {
        let rooms = ["Kitchen", "Office"];
        let (sys, _) = remove_paused_leader(route, AudioCodec::Pcm, &rooms, |_| {}).await;
        assert_quiet(&sys, &["Office"]);
        assert!(sys.coordinator().on_http_resume(&sys.ip("Office")).await);
        until(|| sys.fake.speaker_named("Office").is_fetching()).await;
        assert_eq!(
            sys.fake.speaker_named("Office").transport_state(),
            TransportState::Playing
        );
    })
    .await;
}
}

/// Proves: on port 1443 a paused cast is followed to the room that took it
/// though the news of the move is lost, and stays paused there.
#[tokio::test]
async fn a_paused_cast_stays_paused_though_the_move_is_not_told() {
    within("paused, move untold", async {
        let rooms = ["Kitchen", "Office", "Den"];
        let (sys, stream) = remove_paused_leader(Route::Lan, AudioCodec::Pcm, &rooms, |sys| {
            sys.fake.lose_group_moves();
        })
        .await;
        assert_quiet(&sys, &rooms[1..]);
        let sessions = sys.sessions();
        assert_eq!(sessions.len(), 2, "{sessions:?}");
        assert!(sessions.iter().all(|s| s.stream_id == stream));
    })
    .await;
}

both_routes! {
/// Proves: a paused cast whose leader another cast takes ends without playing
/// in the room left over, which is not told that it was taken.
async fn a_paused_cast_whose_leader_is_taken_ends_quietly(route) {
    within("paused, leader taken", async {
        let sys = pcm_system(route, &["Kitchen", "Office"]).await;
        let office = sys.ip("Office");
        let first = sys.new_stream();
        feed(&sys, &first);
        let results = sys.start_rooms(&first, &["Kitchen", "Office"], None).await;
        assert!(results.iter().all(|r| r.success), "{results:?}");
        sys.fake.pause_in_app("Kitchen");

        let second = sys.new_stream();
        let results = sys.start_rooms(&second, &["Kitchen"], None).await;
        assert!(results.iter().all(|r| r.success), "{results:?}");
        tokio::time::sleep(Duration::from_secs(3)).await;

        assert_quiet(&sys, &["Office"]);
        assert!(sys.session(&second, "Kitchen").is_some());
        assert_eq!(sys.sessions().len(), 1, "{:?}", sys.sessions());
        let told: Vec<_> = sys
            .events
            .stream_events()
            .into_iter()
            .filter_map(|e| match e {
                StreamEvent::PlaybackStopped { speaker_ip, reason, .. } if speaker_ip == office => {
                    Some(reason)
                }
                _ => None,
            })
            .collect();
        assert_eq!(told, [Some(SpeakerRemovalReason::PlaybackStopped)]);
    })
    .await;
}
}

both_routes! {
/// Proves: a leader found not to answer as it is removed from a paused cast
/// leaves the cast like the other rooms, and none of them plays.
async fn a_paused_cast_ends_quietly_as_its_removed_leader_does_not_answer(route) {
    within("paused, leader unplugged", async {
        let rooms = ["Kitchen", "Office"];
        let (sys, _) = remove_paused_leader(route, AudioCodec::Pcm, &rooms, |sys| {
            let kitchen = sys.ip("Kitchen");
            let states = &sys.services.sonos_state.transport_states;
            states.insert(kitchen, TransportState::Paused);
            sys.fake.unplug("Kitchen");
        })
        .await;
        assert_quiet(&sys, &["Office"]);
        assert!(sys.sessions().is_empty(), "{:?}", sys.sessions());
    })
    .await;
}
}

/// The states clients were told for the room at `ip`, in order.
fn told_states(sys: &TestSystem, ip: &str) -> Vec<TransportState> {
    let events = sys.events.sonos_events();
    let of_room = |e| match e {
        SonosEvent::TransportState {
            speaker_ip, state, ..
        } if speaker_ip == ip => Some(state),
        _ => None,
    };
    events.into_iter().filter_map(of_room).collect()
}

both_routes! {
/// Proves: clients are told that a paused AAC cast is paused, though Sonos,
/// which plays it as radio, says it stopped; and that it stopped when it is
/// stopped, or has not played yet.
async fn a_paused_radio_cast_is_told_as_paused(route) {
    within("radio paused", async {
        let sys = TestSystem::builder()
            .speakers(["Kitchen"])
            .codec(AudioCodec::Aac)
            .route(route)
            .build()
            .await;
        let kitchen = sys.ip("Kitchen");
        let stream = sys.new_stream();
        feed(&sys, &stream);
        let results = sys.start_rooms(&stream, &["Kitchen"], None).await;
        assert!(results.iter().all(|r| r.success), "{results:?}");
        says(&sys, route, &stream, "Kitchen", TransportState::Stopped).await;
        assert!(!told_states(&sys, &kitchen).contains(&TransportState::Paused));

        says_playing(&sys, route, &stream, "Kitchen").await;
        // The extension starts the cast again whenever it hears it plays.
        let results = sys.start_rooms(&stream, &["Kitchen"], None).await;
        assert!(results.iter().all(|r| r.success), "{results:?}");
        sys.fake.pause_in_app("Kitchen");
        assert_eq!(sys.fake.speaker_named("Kitchen").transport_state(), TransportState::Stopped);
        says(&sys, route, &stream, "Kitchen", TransportState::Stopped).await;
        until(|| told_states(&sys, &kitchen).last() == Some(&TransportState::Paused)).await;
        assert!(sys.session(&stream, "Kitchen").is_some());
    })
    .await;
}
}

both_routes! {
/// Proves: an AAC cast whose leader is removed while it plays is told as paused
/// when it is paused in the room promoted, though that room may say it plays
/// before its session says it leads.
async fn a_promoted_radio_cast_is_told_as_paused(route) {
    within("radio promoted, then paused", async {
        let sys = TestSystem::builder()
            .speakers(["Kitchen", "Office"])
            .codec(AudioCodec::Aac)
            .route(route)
            .build()
            .await;
        let (kitchen, office) = (sys.ip("Kitchen"), sys.ip("Office"));
        let stream = sys.new_stream();
        feed(&sys, &stream);
        let results = sys.start_rooms(&stream, &["Kitchen", "Office"], None).await;
        assert!(results.iter().all(|r| r.success), "{results:?}");
        says_playing(&sys, route, &stream, "Kitchen").await;

        let stopped = sys.coordinator().stop_playback_speaker(&stream, &kitchen, None).await;
        assert_eq!(stopped, [kitchen]);
        let leads = || sys.session(&stream, "Office").is_some_and(|s| s.role == GroupRole::Coordinator);
        until(leads).await;
        let plays = || sys.fake.speaker_named("Office").is_fetching();
        until(plays).await;
        says_playing(&sys, route, &stream, "Office").await;

        sys.fake.pause_in_app("Office");
        says(&sys, route, &stream, "Office", TransportState::Stopped).await;
        until(|| told_states(&sys, &office).last() == Some(&TransportState::Paused)).await;
    })
    .await;
}
}
