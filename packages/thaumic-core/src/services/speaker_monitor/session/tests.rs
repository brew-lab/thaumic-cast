//! Tests of the session's poll schedule, and of the session driven through
//! the monitor loop and through polls applied by hand.

use super::*;

mod dither {
    use super::super::*;
    use crate::services::speaker_monitor::session::report::largest_phase_gap_ms;

    /// Kolmogorov-Smirnov critical value at p = 0.01 for `n` samples.
    fn ks_critical(n: usize) -> f64 {
        1.628 / (n as f64).sqrt()
    }

    /// Kolmogorov-Smirnov statistic of `samples` against the uniform
    /// distribution on `[0, span)`.
    fn ks_uniform(samples: &mut [f64], span: f64) -> f64 {
        samples.sort_unstable_by(f64::total_cmp);
        let n = samples.len() as f64;
        samples
            .iter()
            .enumerate()
            .map(|(i, x)| {
                let f = x / span;
                (f - i as f64 / n).max((i as f64 + 1.0) / n - f)
            })
            .fold(0.0, f64::max)
    }

    /// Sends `count` polls from `session` the way the monitor loop does,
    /// each at its own dithered moment and the first `start_ms` into the
    /// second, and returns where in the second each one went.
    fn poll_phases(session: &mut SpeakerSession, start_ms: u64, count: usize) -> Vec<f64> {
        let origin = tokio::time::Instant::now();
        let mut sent_ms = start_ms;
        (0..count)
            .map(|_| {
                session.mark_polled_at(origin + Duration::from_millis(sent_ms), 1);
                let phase = (sent_ms % 1000) as f64;
                sent_ms += session.next_poll_after.as_millis() as u64;
                phase
            })
            .collect()
    }

    /// The same polls under the old dither: read from the wall clock's
    /// sub-second part at the 500 ms wake-up that sent each poll, the
    /// wall clock running `wall_offset_ms` ahead of the wake-ups' grid.
    fn wall_clock_phases(wall_offset_ms: u64, count: usize) -> Vec<f64> {
        let mut sent_ms = 0;
        (0..count)
            .map(|_| {
                let wake = sent_ms / POLL_INTERVAL_MS * POLL_INTERVAL_MS;
                let dither = (wake + wall_offset_ms) % MONITOR_POLL_DITHER_MS;
                let phase = (sent_ms % 1000) as f64;
                sent_ms += MONITOR_POLL_INTERVAL_MS + dither;
                phase
            })
            .collect()
    }

    #[test]
    fn dither_draws_cover_the_second() {
        let critical = ks_critical(500);
        for start_ms in [0, 250, 500] {
            let mut session = SpeakerSession::new(false, 42);
            let mut phases = poll_phases(&mut session, start_ms, 500);
            let d = ks_uniform(&mut phases, 1000.0);
            assert!(
                d < critical,
                "monitor-only polls from phase {start_ms}: D={d:.3}"
            );

            let mut video = SpeakerSession::new(true, 42);
            let mut phases = poll_phases(&mut video, start_ms, 500);
            let d = ks_uniform(&mut phases, 1000.0);
            assert!(
                d < critical,
                "video sync polls from phase {start_ms}: D={d:.3}"
            );
        }
        let mut session = SpeakerSession::new(false, 7);
        let mut draws: Vec<f64> = (0..500)
            .map(|_| session.next_dither_ms(1000) as f64)
            .collect();
        assert!(draws.iter().all(|d| (0.0..1000.0).contains(d)));
        let d = ks_uniform(&mut draws, 1000.0);
        assert!(d < critical, "raw draws: D={d:.3}");
        assert_eq!(session.next_dither_ms(0), 0);
    }

    #[test]
    fn dither_is_independent_of_wall_clock_phase() {
        // The draws depend on the seed alone: the same seed gives the
        // same intervals whenever they are drawn.
        let mut straight = SpeakerSession::new(false, 99);
        let mut paused = SpeakerSession::new(false, 99);
        for i in 0..40 {
            straight.mark_polled(1);
            if i % 10 == 0 {
                std::thread::sleep(Duration::from_millis(3));
            }
            paused.mark_polled(1);
            assert_eq!(straight.next_poll_after, paused.next_poll_after);
        }

        // Where the old wall-clock dither collapsed onto a few points,
        // the draw still fills the second.
        for wall_offset_ms in [0, 2, 250, 252] {
            let mut old = wall_clock_phases(wall_offset_ms, 72);
            let old_gap = largest_phase_gap_ms(&mut old).expect("polls");
            assert!(
                old_gap >= 245.0,
                "offset {wall_offset_ms}: the old dither left {old_gap:.0} ms"
            );
            let mut session = SpeakerSession::new(false, wall_offset_ms);
            let mut new = poll_phases(&mut session, wall_offset_ms, 72);
            let new_gap = largest_phase_gap_ms(&mut new).expect("polls");
            assert!(
                new_gap < 120.0,
                "offset {wall_offset_ms}: the draw left {new_gap:.0} ms"
            );
        }
    }

    #[test]
    fn phase_gap_reported_under_120ms_at_72_polls() {
        for seed in 1..=20 {
            let mut session = SpeakerSession::new(false, seed);
            let mut phases = poll_phases(&mut session, 0, 72);
            let gap = largest_phase_gap_ms(&mut phases).expect("polls");
            assert!(gap < 120.0, "seed {seed}: {gap:.0} ms");
        }
    }

    #[test]
    fn phase_gap_counts_the_gap_that_wraps_round_the_second() {
        assert_eq!(largest_phase_gap_ms(&mut []), None);
        assert_eq!(largest_phase_gap_ms(&mut [400.0]), Some(1000.0));
        assert_eq!(largest_phase_gap_ms(&mut [990.0, 10.0]), Some(980.0));
        assert_eq!(
            largest_phase_gap_ms(&mut [100.0, 900.0, 500.0]),
            Some(400.0)
        );
        assert_eq!(
            largest_phase_gap_ms(&mut [0.0, 250.0, 500.0, 750.0]),
            Some(250.0)
        );
    }

    #[test]
    fn sessions_seeded_from_different_speakers_draw_apart() {
        let ip = |s: &str| s.parse::<IpAddr>().expect("address");
        let a = dither_seed(&("s".to_string(), ip("192.168.1.10")));
        let b = dither_seed(&("s".to_string(), ip("192.168.1.11")));
        assert_ne!(a, b);
    }
}

mod polling {
    use super::super::*;
    use crate::testing::released_log::ReleasedLog;
    use tokio_util::sync::CancellationToken;

    use crate::error::SoapResult;
    use crate::events::{EventEmitter, LatencyEvent, PlayoutLatency, PlayoutSource};
    use crate::events::{NetworkEvent, SonosEvent, StreamEvent, TopologyEvent};
    use crate::protocol_constants::POSITION_POLL_TIMEOUT_MS;
    use crate::runtime::TokioSpawner;
    use crate::services::speaker_monitor::monitor::{
        apply_poll_result, elapsed_with_inserted, LeaderLossSignal, SpeakerMonitor, HELD_MEASURE,
    };
    use crate::services::speaker_monitor::session::report::SPEAKER_REPORT_INTERVAL;
    use crate::services::speaker_monitor::{GenaTransport, TimelineEntry, TransportStateView};
    use crate::sonos::traits::SonosPlayback;
    use crate::state::StreamingConfig;
    use crate::stream::low_delay::FIRST_SEGMENT;
    use crate::stream::tap::test_support::{
        started_low_delay_tap, started_tap, started_tap_with_codec, started_tap_with_declared_end,
        started_tap_with_drift,
    };
    use crate::stream::StreamRegistry;
    use crate::stream::{AudioCodec, AudioFormat, LowDelay, StreamMetadata};
    use async_trait::async_trait;

    const HUNG_IPS: [&str; 3] = ["192.168.1.10", "192.168.1.12", "192.168.1.13"];
    const HUNG_IP: &str = HUNG_IPS[0];
    const HEALTHY_IP: &str = "192.168.1.11";

    /// How long each test watches the speakers.
    const WATCH: Duration = Duration::from_millis(5500);

    /// Speaker double: the [`HUNG_IPS`] never answer within ten seconds,
    /// every other speaker answers at once. Records when each
    /// `GetPositionInfo` call starts.
    struct FakeSpeakers {
        stream_id: String,
        calls: parking_lot::Mutex<Vec<(String, tokio::time::Instant)>>,
        /// One that plays what it is given and says where it is.
        player: parking_lot::Mutex<Option<Arc<Player>>>,
    }

    impl FakeSpeakers {
        fn new(stream_id: &str) -> Arc<Self> {
            Arc::new(Self {
                stream_id: stream_id.to_string(),
                calls: parking_lot::Mutex::new(Vec::new()),
                player: parking_lot::Mutex::new(None),
            })
        }

        fn calls_to(&self, ip: &str) -> Vec<tokio::time::Instant> {
            self.calls
                .lock()
                .iter()
                .filter(|(called, _)| called == ip)
                .map(|(_, at)| *at)
                .collect()
        }
    }

    #[async_trait]
    impl SonosPlayback for FakeSpeakers {
        async fn play_uri(
            &self,
            _: &str,
            _: &str,
            _: AudioCodec,
            _: &AudioFormat,
            _: Option<&StreamMetadata>,
            _: &str,
        ) -> SoapResult<()> {
            Ok(())
        }
        async fn set_uri(
            &self,
            _: &str,
            _: &str,
            _: AudioCodec,
            _: &AudioFormat,
            _: Option<&StreamMetadata>,
            _: &str,
        ) -> SoapResult<()> {
            Ok(())
        }
        async fn set_next_uri(
            &self,
            _: &str,
            _: &crate::sonos::traits::NextItem<'_>,
        ) -> SoapResult<()> {
            Ok(())
        }
        async fn play(&self, _: &str) -> SoapResult<()> {
            Ok(())
        }
        async fn stop(&self, _: &str) -> SoapResult<()> {
            Ok(())
        }
        async fn switch_to_queue(&self, _: &str, _: &str) -> SoapResult<()> {
            Ok(())
        }
        async fn get_position_info(&self, ip: &str) -> SoapResult<PositionInfo> {
            self.calls
                .lock()
                .push((ip.to_string(), tokio::time::Instant::now()));
            if HUNG_IPS.contains(&ip) {
                tokio::time::sleep(Duration::from_secs(10)).await;
            }
            let player = self.player.lock().clone();
            if let Some(player) = player {
                let gone = player.gone.load(std::sync::atomic::Ordering::Relaxed);
                tokio::time::sleep(Duration::from_millis(if gone { 10_000 } else { 17 })).await;
                return Ok(player.position());
            }
            Ok(PositionInfo {
                track_uri: format!("http://10.0.0.1:1400/stream/{}/live.wav", self.stream_id),
                rel_time_ms: 0,
            })
        }
        async fn get_transport_info(&self, _: &str) -> SoapResult<TransportState> {
            Ok(TransportState::Playing)
        }
        async fn probe(&self, _: &str) -> SoapResult<()> {
            Ok(())
        }
        async fn join_group(&self, _: &str, _: &str) -> SoapResult<()> {
            Ok(())
        }
        async fn leave_group(&self, _: &str) -> SoapResult<()> {
            Ok(())
        }
        async fn hand_over_group(&self, _: &str, _: &str) -> SoapResult<Option<String>> {
            unimplemented!()
        }

        async fn rejoin_group(&self, _: &str, _: &str) -> SoapResult<()> {
            Ok(())
        }
    }

    struct NoEvents;

    impl EventEmitter for NoEvents {
        fn emit_stream(&self, _: StreamEvent) {}
        fn emit_sonos(&self, _: SonosEvent) {}
        fn emit_network(&self, _: NetworkEvent) {}
        fn emit_topology(&self, _: TopologyEvent) {}
        fn emit_latency(&self, _: LatencyEvent) {}
    }

    /// Keeps the network events the monitor sends.
    #[derive(Default)]
    struct NetworkEvents(parking_lot::Mutex<Vec<NetworkEvent>>);

    impl NetworkEvents {
        /// The states of the speaker health events sent for `ip`, in order.
        fn health_states(&self, ip: &str) -> Vec<crate::events::SpeakerHealthState> {
            self.0
                .lock()
                .iter()
                .filter_map(|e| match e {
                    NetworkEvent::SpeakerHealth {
                        speaker_ip, state, ..
                    } if speaker_ip == ip => Some(*state),
                    _ => None,
                })
                .collect()
        }
    }

    impl EventEmitter for NetworkEvents {
        fn emit_stream(&self, _: StreamEvent) {}
        fn emit_sonos(&self, _: SonosEvent) {}
        fn emit_network(&self, event: NetworkEvent) {
            self.0.lock().push(event);
        }
        fn emit_topology(&self, _: TopologyEvent) {}
        fn emit_latency(&self, _: LatencyEvent) {}
    }

    /// GENA double that has heard nothing.
    struct NoGena;

    impl TransportStateView for NoGena {
        fn gena_transport(&self, _: &str) -> Option<GenaTransport> {
            None
        }
    }

    /// A running monitor over a live stream, and the speaker double it polls.
    struct Harness {
        monitor: SpeakerMonitor,
        speakers: Arc<FakeSpeakers>,
        events: Arc<NetworkEvents>,
        stream_id: String,
        /// The speakers reported as maybe lost.
        lost: tokio::sync::mpsc::Receiver<LeaderLossSignal>,
    }

    impl Harness {
        async fn start(cancel: &CancellationToken) -> Self {
            let registry = Arc::new(StreamRegistry::new(StreamingConfig::default()));
            let stream_id = registry
                .create_stream(AudioCodec::Pcm, AudioFormat::default(), 200, 10, false)
                .expect("stream");
            let speakers = FakeSpeakers::new(&stream_id);
            let events = Arc::new(NetworkEvents::default());
            let (lost_tx, lost) = tokio::sync::mpsc::channel(8);
            let monitor = SpeakerMonitor::new(
                Arc::clone(&speakers) as Arc<dyn SonosPlayback>,
                registry,
                Arc::clone(&events) as Arc<dyn EventEmitter>,
                Arc::new(NoGena),
                cancel.clone(),
                TokioSpawner::new(tokio::runtime::Handle::current()),
                Some(lost_tx),
            );
            monitor.start();
            Self {
                monitor,
                speakers,
                events,
                stream_id,
                lost,
            }
        }

        /// `ip` fetches the stream: its connection starts an epoch and
        /// registers. The returned tap is the open connection.
        fn fetch(&self, ip: &str, monitor: bool) -> Arc<ConnectionTap> {
            let tap = started_tap(&self.stream_id, ip, monitor);
            self.monitor.registrar().register(&tap);
            tap
        }
    }

    /// Starts a monitor watching three hung speakers and one healthy one,
    /// all already fetching a live stream with video sync, and returns the
    /// speaker double and the open connections.
    async fn watch_hung_and_healthy_speakers(
        cancel: &CancellationToken,
    ) -> (Arc<FakeSpeakers>, Vec<Arc<ConnectionTap>>) {
        let harness = Harness::start(cancel).await;
        let mut taps = Vec::new();
        for ip in HUNG_IPS.iter().chain([&HEALTHY_IP]) {
            taps.push(harness.fetch(ip, false));
            harness
                .monitor
                .start_video_sync(&harness.stream_id, ip)
                .await;
        }
        (harness.speakers, taps)
    }

    #[tokio::test(start_paused = true)]
    async fn a_hung_speaker_does_not_delay_another_speakers_polls_by_more_than_50ms() {
        let cancel = CancellationToken::new();
        let (speakers, _taps) = watch_hung_and_healthy_speakers(&cancel).await;
        tokio::time::sleep(WATCH).await;
        cancel.cancel();

        let healthy = speakers.calls_to(HEALTHY_IP);
        // At most 1.5 s apart (500 ms plus the full dither): at least four
        // in 5.5 s. A loop that waited out each hung speaker's 1.5 s
        // timeout in turn would be blocked almost the whole time.
        assert!(
            healthy.len() >= 4,
            "healthy speaker polled {} times in {WATCH:?}",
            healthy.len()
        );
        // Each poll is sent at its own dithered moment, so consecutive
        // polls are never further apart than the longest dithered interval.
        // One held up by the hung speaker would overshoot it.
        let longest = POLL_INTERVAL_MS + POLL_DITHER_MS;
        for pair in healthy.windows(2) {
            let gap = pair[1].saturating_duration_since(pair[0]).as_millis() as u64;
            assert!(
                gap <= longest + 50,
                "healthy speaker polled {gap} ms after its previous poll"
            );
        }
    }

    /// The monitor wakes every 500 ms, but polls must not land on that
    /// grid: the reserve bounds only narrow if the polls' phase against the
    /// speaker's whole-second RelTime is spread across the second. On the
    /// grid every poll hits one of two phases and the estimate stalls at
    /// about half a second wide, which is what the first field run showed.
    #[tokio::test(start_paused = true)]
    async fn polls_are_sent_at_their_dithered_moment_not_on_the_tick() {
        let cancel = CancellationToken::new();
        let (speakers, _taps) = watch_hung_and_healthy_speakers(&cancel).await;
        // The dither is random, and about one poll in five lands near the grid by
        // chance: in a minute, not all of some sixty can.
        tokio::time::sleep(Duration::from_secs(60)).await;
        cancel.cancel();

        let healthy = speakers.calls_to(HEALTHY_IP);
        let first = *healthy.first().expect("speaker was polled");
        let tick = POLL_INTERVAL_MS as u128;
        let off_grid = healthy
            .iter()
            .skip(1)
            .filter(|at| {
                let offset = at.saturating_duration_since(first).as_millis() % tick;
                offset.min(tick - offset) > 50
            })
            .count();
        assert!(
            off_grid >= 1,
            "every one of {} polls landed on the monitor's 500 ms tick",
            healthy.len()
        );
    }

    #[tokio::test(start_paused = true)]
    async fn a_hung_speaker_is_polled_again_only_after_its_poll_times_out() {
        let cancel = CancellationToken::new();
        let (speakers, _taps) = watch_hung_and_healthy_speakers(&cancel).await;
        tokio::time::sleep(WATCH).await;
        cancel.cancel();

        let hung = speakers.calls_to(HUNG_IP);
        assert!(
            hung.len() >= 2,
            "a poll that never answers must be abandoned, not waited on: {} polls",
            hung.len()
        );
        for pair in hung.windows(2) {
            let gap = pair[1].duration_since(pair[0]);
            assert!(
                gap >= Duration::from_millis(POSITION_POLL_TIMEOUT_MS),
                "second poll issued {gap:?} after the first, while it was still in flight"
            );
        }
    }

    /// Replaces `a_plain_cast_never_polls_the_speakers`: with monitoring on
    /// (the default) a plain cast polls the speaker that fetches, at the
    /// monitor-only cadence, and never a speaker that does not fetch — a
    /// grouped slave, here one that video sync was even asked for.
    #[tokio::test(start_paused = true)]
    async fn a_plain_cast_polls_only_fetching_speakers_within_budget() {
        const FETCHING: &str = "192.168.1.20";
        const SLAVE: &str = "192.168.1.21";
        let cancel = CancellationToken::new();
        let harness = Harness::start(&cancel).await;
        let _tap = harness.fetch(FETCHING, true);
        harness
            .monitor
            .start_video_sync(&harness.stream_id, SLAVE)
            .await;

        let watch = Duration::from_millis(6200);
        tokio::time::sleep(watch).await;
        cancel.cancel();

        let polls = harness.speakers.calls_to(FETCHING);
        // First poll at once, then every 2-3 s: two or three in 6.2 s.
        assert!(
            (2..=4).contains(&polls.len()),
            "fetching speaker polled {} times in {watch:?}",
            polls.len()
        );
        for pair in polls.windows(2) {
            assert!(
                pair[1].duration_since(pair[0]) >= Duration::from_millis(MONITOR_POLL_INTERVAL_MS),
                "monitor-only polls closer than the base interval"
            );
        }
        assert!(
            harness.speakers.calls_to(SLAVE).is_empty(),
            "a speaker that never fetches must never be polled"
        );
    }

    /// Off restores the old behaviour: a plain cast is not polled at all,
    /// and video sync still works.
    #[tokio::test(start_paused = true)]
    async fn speaker_monitor_off_never_polls() {
        const PLAIN: &str = "192.168.1.30";
        const SYNCED: &str = "192.168.1.31";
        let cancel = CancellationToken::new();
        let harness = Harness::start(&cancel).await;
        let _plain = harness.fetch(PLAIN, false);
        let _synced = harness.fetch(SYNCED, false);
        harness
            .monitor
            .start_video_sync(&harness.stream_id, SYNCED)
            .await;

        tokio::time::sleep(Duration::from_millis(2600)).await;
        cancel.cancel();

        assert!(
            harness.speakers.calls_to(PLAIN).is_empty(),
            "with monitoring off a cast without video sync must not poll"
        );
        assert!(
            harness.speakers.calls_to(SYNCED).len() >= 2,
            "video sync keeps polling whatever the setting"
        );
    }

    /// A monitored speaker's health reaches clients from its first tick,
    /// naming its stream, so a client learns the speaker is measured
    /// before the first 30 s report; an unmonitored plain cast sends none.
    #[tokio::test(start_paused = true)]
    async fn a_monitored_speaker_reports_its_health_and_an_unmonitored_one_does_not() {
        use crate::events::SpeakerHealthState;
        const MONITORED: &str = "192.168.1.40";
        const PLAIN: &str = "192.168.1.41";
        let cancel = CancellationToken::new();
        let harness = Harness::start(&cancel).await;
        let _monitored = harness.fetch(MONITORED, true);
        let _plain = harness.fetch(PLAIN, false);

        tokio::time::sleep(Duration::from_millis(1200)).await;
        cancel.cancel();

        assert_eq!(
            harness.events.health_states(MONITORED),
            vec![SpeakerHealthState::Locking],
            "one event on the first tick, and no repeat while the state holds"
        );
        let named_stream = harness.events.0.lock().iter().all(|e| match e {
            NetworkEvent::SpeakerHealth { stream_id, .. } => *stream_id == harness.stream_id,
            _ => true,
        });
        assert!(
            named_stream,
            "the event names the stream the speaker fetches"
        );
        assert!(
            harness.events.health_states(PLAIN).is_empty(),
            "a speaker that is not polled has no health to report"
        );
    }

    /// A compressed connection's reserve is never measured, so its
    /// speaker is reported unmeasured from the first tick; "locking"
    /// would stand for the whole cast.
    #[tokio::test(start_paused = true)]
    async fn a_monitored_speaker_on_a_compressed_stream_reports_unmeasured() {
        use crate::events::SpeakerHealthState;
        const COMPRESSED: &str = "192.168.1.42";
        const PCM: &str = "192.168.1.43";
        let cancel = CancellationToken::new();
        let harness = Harness::start(&cancel).await;
        let compressed =
            started_tap_with_codec(&harness.stream_id, COMPRESSED, true, AudioCodec::Aac);
        harness.monitor.registrar().register(&compressed);
        let _pcm = harness.fetch(PCM, true);

        tokio::time::sleep(Duration::from_millis(1200)).await;
        cancel.cancel();

        assert_eq!(
            harness.events.health_states(COMPRESSED),
            vec![SpeakerHealthState::Unmeasured],
        );
        assert_eq!(
            harness.events.health_states(PCM),
            vec![SpeakerHealthState::Locking],
            "a PCM connection beside it is reported as before"
        );
    }

    /// The unmeasured event carries no reserve figures and no drift mode:
    /// there is no reserve to report or to steer.
    #[test]
    fn an_unmeasured_speaker_reports_no_reserve_figures() {
        let aac = started_tap_with_codec("stream", HUNG_IP, true, AudioCodec::Aac);
        let mut session = SpeakerSession::new(false, 0);
        session.attach(&aac);
        answer_polls(&mut session, &aac, 10);

        assert_eq!(session.health_state(), MonitorState::Unmeasured);
        match session.health_event("stream", HUNG_IP.parse().unwrap(), session.health_state()) {
            NetworkEvent::SpeakerHealth {
                state,
                reserve_ms,
                reserve_acked,
                floor_ms,
                head_start_ms,
                time_to_floor_s,
                drift_mode,
                notice,
                ..
            } => {
                assert_eq!(state, crate::events::SpeakerHealthState::Unmeasured);
                assert_eq!(reserve_ms, None);
                assert!(!reserve_acked);
                assert_eq!(floor_ms, None);
                assert_eq!(head_start_ms, None);
                assert_eq!(time_to_floor_s, None);
                assert_eq!(drift_mode, None);
                assert!(notice.is_none());
            }
            other => panic!("not a speaker health event: {other:?}"),
        }

        // The same polls on a PCM connection: still locking, as before.
        let pcm = started_tap("stream", HUNG_IP, true);
        let mut session = SpeakerSession::new(false, 0);
        session.attach(&pcm);
        answer_polls(&mut session, &pcm, 10);
        assert_eq!(session.health_state(), MonitorState::Locking);
    }

    /// A speaker found playing something else is reported dormant without
    /// the figures of a reserve it is no longer building.
    #[test]
    fn a_dormant_speaker_reports_dormant() {
        let mut session = SpeakerSession::new(false, 0);
        session.monitor = true;
        session.dormant = true;
        assert!(session.reports_health());
        assert_eq!(session.health_state(), MonitorState::Dormant);
        match session.health_event("stream", HUNG_IP.parse().unwrap(), MonitorState::Dormant) {
            NetworkEvent::SpeakerHealth {
                state,
                reserve_ms,
                target_ms,
                ..
            } => {
                assert_eq!(state, crate::events::SpeakerHealthState::Dormant);
                assert_eq!(reserve_ms, None);
                assert_eq!(target_ms, None);
            }
            other => panic!("not a speaker health event: {other:?}"),
        }
    }

    fn poll(poll_id: u64, outcome: Result<PositionInfo, String>) -> PollResult {
        PollResult {
            key: ("stream".to_string(), HUNG_IP.parse().unwrap()),
            poll_id,
            epoch_id: 0,
            stream_elapsed_ms: 1000,
            rtt_ms: 10,
            sent_at: Instant::now(),
            answered_at: Instant::now(),
            delivered_ms_at_send: None,
            delivered_ms_at_answer: None,
            net_inserted_ms: 0.0,
            outcome,
            transport: None,
            held: None,
        }
    }

    fn ours(rel_time_ms: u64) -> PositionInfo {
        PositionInfo {
            track_uri: "http://10.0.0.1:1400/stream/stream/live.wav".to_string(),
            rel_time_ms,
        }
    }

    #[test]
    fn three_failed_polls_back_off_until_the_speaker_answers() {
        let mut session = SpeakerSession::new(true, 0);
        for poll_id in 1..=BACKOFF_AFTER_FAILURES as u64 {
            session.mark_polled(0);
            assert!(session.next_poll_after < Duration::from_millis(BACKOFF_POLL_INTERVAL_MS));
            session.in_flight = Some(poll_id);
            apply_poll_result(
                &mut session,
                poll(poll_id, Err("timeout".into())),
                &NoEvents,
                None,
            );
            assert_eq!(session.in_flight, None);
        }
        session.mark_polled(0);
        assert_eq!(
            session.next_poll_after,
            Duration::from_millis(BACKOFF_POLL_INTERVAL_MS)
        );

        session.in_flight = Some(99);
        let answer = PositionInfo {
            track_uri: String::new(),
            rel_time_ms: 0,
        };
        apply_poll_result(&mut session, poll(99, Ok(answer)), &NoEvents, None);
        assert_eq!(session.consecutive_failures, 0);
        session.mark_polled(0);
        assert!(session.next_poll_after < Duration::from_millis(BACKOFF_POLL_INTERVAL_MS));
    }

    /// The leader watch hears of a speaker from its first failed poll, and
    /// again at each one after that, but not once it answers.
    #[test]
    fn a_speaker_is_reported_lost_from_its_first_failed_poll_on() {
        let mut session = SpeakerSession::new(true, 0);
        let fail = |session: &mut SpeakerSession, poll_id: u64| {
            session.in_flight = Some(poll_id);
            apply_poll_result(
                session,
                poll(poll_id, Err("refused".into())),
                &NoEvents,
                None,
            )
        };
        let reported: Vec<bool> = (1..=4).map(|id| fail(&mut session, id)).collect();
        assert_eq!(reported, [true, true, true, true]);

        session.in_flight = Some(5);
        assert!(!apply_poll_result(
            &mut session,
            poll(5, Ok(ours(0))),
            &NoEvents,
            None
        ));
        assert!(fail(&mut session, 6));
    }

    #[test]
    fn an_answer_to_a_poll_the_session_no_longer_awaits_is_ignored() {
        let mut session = SpeakerSession::new(true, 0);
        session.in_flight = Some(2);
        apply_poll_result(
            &mut session,
            poll(1, Err("timeout".into())),
            &NoEvents,
            None,
        );
        assert_eq!(session.in_flight, Some(2));
        assert_eq!(session.consecutive_failures, 0);
    }

    #[test]
    fn a_speaker_playing_another_track_is_left_alone_until_it_fetches_again() {
        let log = ReleasedLog::record();
        let mut session = SpeakerSession::new(false, 0);
        let tap = started_tap("stream", HUNG_IP, true);
        session.attach(&tap);
        assert!(session.wants_polls());

        let elsewhere = || PositionInfo {
            track_uri: "x-sonos-spotify:harrowgate".to_string(),
            rel_time_ms: 5000,
        };
        // Attaching syncs the session to the connection's epoch, so the
        // answers must belong to it to count.
        let epoch_id = tap.epoch().expect("started").id;
        let answer = |poll_id| PollResult {
            epoch_id,
            ..poll(poll_id, Ok(elsewhere()))
        };
        session.in_flight = Some(1);
        apply_poll_result(&mut session, answer(1), &NoEvents, None);
        assert!(
            session.wants_polls(),
            "one odd answer does not end monitoring"
        );
        session.in_flight = Some(2);
        apply_poll_result(&mut session, answer(2), &NoEvents, None);
        assert!(!session.wants_polls(), "dormant until the next fetch");
        assert_eq!(
            log.lines_with("something else (x-sonos-spotify:…)").len(),
            1
        );
        assert_eq!(log.lines_with("harrowgate"), [""; 0]);

        let refetch = started_tap("stream", HUNG_IP, true);
        session.attach(&refetch);
        assert!(session.wants_polls(), "a new fetch re-arms the session");
    }

    #[test]
    fn a_poll_while_the_speaker_is_known_paused_is_not_measured() {
        let mut session = SpeakerSession::new(true, 0);
        session.in_flight = Some(1);
        let mut paused = poll(1, Ok(ours(4000)));
        paused.transport = Some(Ok(TransportState::Paused));
        apply_poll_result(&mut session, paused, &NoEvents, None);
        assert_eq!(session.sample_count, 0, "a paused poll is not a sample");
        assert!(
            session.last_valid_position.is_some(),
            "but it is a valid answer, so the session does not go stale"
        );

        session.in_flight = Some(2);
        apply_poll_result(&mut session, poll(2, Ok(ours(4000))), &NoEvents, None);
        assert_eq!(session.sample_count, 0, "the polled state still holds");

        let mut playing = poll(3, Ok(ours(4000)));
        playing.transport = Some(Ok(TransportState::Playing));
        session.in_flight = Some(3);
        apply_poll_result(&mut session, playing, &NoEvents, None);
        assert_eq!(session.sample_count, 1);
    }

    /// Audio drift correction inserted is played by the speaker but was
    /// never captured: without counting it, video sync would read the
    /// latency that much too low, drifting by about 70 ms an hour at the
    /// field's 20 ppm.
    #[test]
    fn video_sync_counts_the_audio_drift_correction_inserted() {
        let measure = |net_inserted_ms: f64| {
            let mut session = SpeakerSession::new(true, 0);
            session.in_flight = Some(1);
            let mut answered = poll(1, Ok(ours(4000)));
            answered.net_inserted_ms = net_inserted_ms;
            apply_poll_result(&mut session, answered, &NoEvents, None);
            assert_eq!(session.sample_count, 1);
            session.last_raw_ms
        };
        assert_eq!(measure(54.0) - measure(0.0), 54);
        assert_eq!(measure(-20.0) - measure(0.0), -20);
        assert_eq!(elapsed_with_inserted(10, -50.0), 0);
    }

    /// Keeps the latency events the monitor sends.
    #[derive(Default)]
    struct LatencyEvents(parking_lot::Mutex<Vec<LatencyEvent>>);

    impl EventEmitter for LatencyEvents {
        fn emit_stream(&self, _: StreamEvent) {}
        fn emit_sonos(&self, _: SonosEvent) {}
        fn emit_network(&self, _: NetworkEvent) {}
        fn emit_topology(&self, _: TopologyEvent) {}
        fn emit_latency(&self, event: LatencyEvent) {
            self.0.lock().push(event);
        }
    }

    /// The playout estimate rides on the video-sync latency event, which is
    /// sent whether or not there is one: not for a compressed connection,
    /// and not for a PCM one before its head start and cadence queue are
    /// known (the estimate itself is tested in `playout` and `sim`).
    #[test]
    fn video_sync_events_carry_a_playout_estimate_only_when_one_can_be_made() {
        for codec in [AudioCodec::Pcm, AudioCodec::Aac] {
            let tap = started_tap_with_codec("stream", HUNG_IP, false, codec);
            let mut session = SpeakerSession::new(true, 0);
            session.frame_duration_ms = Some(10);
            session.attach(&tap);
            let epoch_id = tap.epoch().expect("started").id;
            let events = LatencyEvents::default();
            for poll_id in 1..=6 {
                session.in_flight = Some(poll_id);
                let mut answered = poll(poll_id, Ok(ours(poll_id * 1000)));
                answered.epoch_id = epoch_id;
                apply_poll_result(&mut session, answered, &events, None);
            }
            let sent = events.0.lock();
            assert_eq!(sent.len(), 1, "{codec:?}: the first after five samples");
            let LatencyEvent::Updated { playout, .. } = &sent[0] else {
                panic!("{codec:?}: {:?}", sent[0]);
            };
            assert_eq!(*playout, None, "{codec:?}");
            drop(sent);
            assert!(session.playout_latency().is_none(), "{codec:?}");
        }
    }

    #[test]
    fn a_pcm_session_estimates_the_reserve_and_publishes_it() {
        use crate::services::speaker_monitor::test_support::PollGen;

        let tap = started_tap("stream", HUNG_IP, true);
        let mut session = SpeakerSession::new(false, 0);
        session.attach(&tap);
        let epoch_id = tap.epoch().expect("started").id;
        let origin = tap.connected_at;
        let at = |ms: f64| origin + Duration::from_secs_f64(ms / 1000.0);

        // Four minutes of polls of a speaker holding 600 ms, answered as
        // the real poll task would report them.
        let mut gen = PollGen::new(61);
        let mut poll_id = 0;
        gen.run_until(240_000.0, |p| {
            poll_id += 1;
            session.in_flight = Some(poll_id);
            let result = PollResult {
                key: ("stream".to_string(), HUNG_IP.parse().unwrap()),
                poll_id,
                epoch_id,
                stream_elapsed_ms: p.ts as u64,
                rtt_ms: (p.tr - p.ts) as u32,
                sent_at: at(p.ts),
                answered_at: at(p.tr),
                delivered_ms_at_send: Some(p.d_ts_ms as u64),
                delivered_ms_at_answer: Some(p.d_tr_ms as u64),
                net_inserted_ms: 0.0,
                outcome: Ok(ours(p.rel_ms)),
                transport: None,
                held: None,
            };
            apply_poll_result(&mut session, result, &NoEvents, None);
        });
        assert!(
            session.sample_count > 90,
            "video sync's latency is still measured alongside the reserve"
        );
        // Every measured poll's phase is kept for the report's phase gap.
        assert_eq!(
            session.phases_since_report.len(),
            session.polls_since_report as usize
        );

        let events = NetworkEvents::default();
        session.report(
            "stream",
            HUNG_IP.parse().unwrap(),
            &tap,
            at(240_000.0),
            &events,
        );
        assert!(
            session.phases_since_report.is_empty(),
            "each report measures its own window's phases"
        );
        let est = session.tracker.last_estimate().copied().expect("estimate");
        assert!((est.reserve_ms - 600.0).abs() <= 50.0, "{est:?}");
        let published = tap.speaker_snapshot().expect("published");
        assert_eq!(published.reserve_ms, Some(est.reserve_ms.round() as i32));
        // The report goes to clients with the same figures.
        let sent = events.0.lock();
        match sent.as_slice() {
            [NetworkEvent::SpeakerHealth {
                reserve_ms,
                reserve_precision_ms,
                epoch_id: sent_epoch,
                ..
            }] => {
                assert_eq!(*reserve_ms, Some(est.reserve_ms.round() as i32));
                assert_eq!(
                    *reserve_precision_ms,
                    Some(est.half_width_ms.round() as u32)
                );
                assert_eq!(*sent_epoch, epoch_id);
            }
            other => panic!("expected one speaker health event, got {other:?}"),
        }
    }

    /// Answers `count` polls of `session` on `tap`'s connection, a
    /// second apart, from a speaker holding 600 ms.
    fn answer_polls(session: &mut SpeakerSession, tap: &ConnectionTap, count: u64) {
        let epoch_id = tap.epoch().expect("started").id;
        for poll_id in 1..=count {
            let ts = poll_id * 1000;
            let at = tap.connected_at + Duration::from_millis(ts);
            let delivered = tap.delivered_ms().map(|_| ts);
            session.in_flight = Some(poll_id);
            let result = PollResult {
                epoch_id,
                stream_elapsed_ms: ts,
                sent_at: at,
                answered_at: at + Duration::from_millis(10),
                delivered_ms_at_send: delivered,
                delivered_ms_at_answer: delivered.map(|d| d + 10),
                ..poll(poll_id, Ok(ours(ts.saturating_sub(600) / 1000 * 1000)))
            };
            apply_poll_result(session, result, &NoEvents, None);
        }
    }

    #[test]
    fn the_wall_clock_cushion_is_logged_only_for_compressed_codecs() {
        let pcm = started_tap("stream", HUNG_IP, true);
        let mut session = SpeakerSession::new(false, 0);
        session.attach(&pcm);
        answer_polls(&mut session, &pcm, 10);
        assert!(session.sample_count >= 10);
        assert!(
            session.last_diag_log.is_none(),
            "a PCM connection's reserve is measured; the cushion line would mislead"
        );

        let aac = started_tap_with_codec("stream", HUNG_IP, true, AudioCodec::Aac);
        let mut session = SpeakerSession::new(false, 0);
        session.attach(&aac);
        answer_polls(&mut session, &aac, 10);
        assert!(
            session.last_diag_log.is_some(),
            "a compressed connection keeps the cushion line and its trend"
        );
    }

    #[test]
    fn a_forced_rate_counts_until_the_guard_pins_it() {
        use crate::stream::rate_adapter::RateControl;
        for mode in [DriftMode::Off, DriftMode::Observe, DriftMode::On] {
            let control = Arc::new(RateControl::forced(150.0));
            let tap = started_tap_with_drift(
                "stream",
                HUNG_IP,
                true,
                AudioCodec::Pcm,
                mode,
                Some(control.clone()),
            );
            let mut session = SpeakerSession::new(false, 0);
            session.attach(&tap);
            assert_eq!(session.tracker.command_ppm(), 150.0, "{mode}");
            // Once the net-insertion guard holds the adapter at 0 ppm,
            // the forced rate no longer reaches the audio.
            control.pin();
            assert_eq!(session.command_in_force(&tap), 0.0, "{mode}");
        }
    }

    #[test]
    fn the_reserve_is_reported_every_30s() {
        let tap = started_tap("stream", HUNG_IP, true);
        let mut session = SpeakerSession::new(false, 0);
        session.attach(&tap);
        let attached = session.last_report.expect("attaching starts the clock");
        assert!(!session.report_due(attached + Duration::from_secs(29)));
        let due = attached + SPEAKER_REPORT_INTERVAL;
        assert!(session.report_due(due));
        session.report("stream", HUNG_IP.parse().unwrap(), &tap, due, &NoEvents);
        assert!(!session.report_due(due + Duration::from_secs(29)));
        assert!(session.report_due(due + SPEAKER_REPORT_INTERVAL));
    }

    #[test]
    fn a_connection_is_summarised_once_when_it_ends_or_is_replaced() {
        let ip: IpAddr = HUNG_IP.parse().unwrap();
        let mut session = SpeakerSession::new(false, 0);
        let first = started_tap("stream", HUNG_IP, true);
        session.attach(&first);
        // Replaced before a tick noticed it closing: attaching the next
        // connection summarises the first.
        let second = started_tap("stream", HUNG_IP, true);
        session.attach(&second);
        assert!(
            session.reconnect_gap.is_some(),
            "the replaced connection was summarised, which starts the gap"
        );
        assert!(session.summary_owed, "and the new one is owed its own");
        // The tick that finds it closed, then StopSpeaker or StopStream:
        // only the first logs.
        assert!(session.end_connection("stream", ip, Instant::now()));
        assert!(!session.end_connection("stream", ip, Instant::now()));
    }

    #[test]
    fn no_summary_is_owed_while_the_speaker_is_not_polled() {
        let ip: IpAddr = HUNG_IP.parse().unwrap();
        // Monitoring off and no video sync: never polled, never summarised.
        let mut session = SpeakerSession::new(false, 0);
        session.attach(&started_tap("stream", HUNG_IP, false));
        assert!(!session.end_connection("stream", ip, Instant::now()));
        // Video sync polls whatever the setting, so it is summarised.
        let mut session = SpeakerSession::new(true, 0);
        session.attach(&started_tap("stream", HUNG_IP, false));
        assert!(session.end_connection("stream", ip, Instant::now()));
    }

    /// Body bytes a Playbar reads behind the default WAV header before
    /// it takes the item to be over: 44 + 4294967295, 6h12m50s at 48 kHz
    /// stereo.
    const FIELD_DECLARED_END: u64 = 44 + u32::MAX as u64;

    /// A speaker that stops reading at its declared end, reported on: it
    /// holds about 250 ms, is polled for four minutes, and its
    /// acknowledgements lag a steady 20 ms until, half a second before
    /// the report, a single 525 ms lag. Read as a stall that is a 505 ms
    /// one leaving -5 ms, so `head_start_ran_out`.
    ///
    /// A synthetic shape, not the 6h12m field end (see
    /// `the_field_end_reading_on_past_the_declared_end_gets_no_notice`):
    /// it is what a speaker might do at a segment end. `tap` is the
    /// connection, its body `past_end` bytes beyond the declared end
    /// (negative: short of it). Returns the notice the report left
    /// standing and the session.
    fn report_a_stall_at_the_end(
        tap: &Arc<ConnectionTap>,
        past_end: i64,
    ) -> (
        Option<crate::services::speaker_monitor::SpeakerNoticeKind>,
        SpeakerSession,
    ) {
        let mut lags = vec![20.0; 59];
        lags.push(525.0);
        report_an_end(tap, past_end, &lags)
    }

    /// A speaker holding about 250 ms, polled for four minutes and
    /// reported on every 30 s, whose last window's ticks and pipeline
    /// snapshots saw acknowledgements lag by `lags_ms`. `tap` is the
    /// connection, its body `past_end` bytes beyond the declared end
    /// (negative: short of it) at the last report. Returns the notice
    /// that report left standing and the session.
    fn report_an_end(
        tap: &Arc<ConnectionTap>,
        past_end: i64,
        lags_ms: &[f64],
    ) -> (
        Option<crate::services::speaker_monitor::SpeakerNoticeKind>,
        SpeakerSession,
    ) {
        use crate::services::speaker_monitor::test_support::PollGen;

        let mut session = SpeakerSession::new(false, 0);
        session.attach(tap);
        let epoch_id = tap.epoch().expect("started").id;
        let origin = tap.connected_at;
        let at = |ms: f64| origin + Duration::from_secs_f64(ms / 1000.0);
        let mut gen = PollGen::new(61);
        gen.start_ms = 250.0;
        let mut poll_id = 0;
        let ip: IpAddr = HUNG_IP.parse().unwrap();
        for window_end in (30_000..=240_000).step_by(30_000) {
            let window_end = f64::from(window_end);
            gen.run_until(window_end, |p| {
                poll_id += 1;
                session.in_flight = Some(poll_id);
                let result = PollResult {
                    key: ("stream".to_string(), HUNG_IP.parse().unwrap()),
                    poll_id,
                    epoch_id,
                    stream_elapsed_ms: p.ts as u64,
                    rtt_ms: (p.tr - p.ts) as u32,
                    sent_at: at(p.ts),
                    answered_at: at(p.tr),
                    delivered_ms_at_send: Some(p.d_ts_ms as u64),
                    delivered_ms_at_answer: Some(p.d_tr_ms as u64),
                    net_inserted_ms: 0.0,
                    outcome: Ok(ours(p.rel_ms)),
                    transport: None,
                    held: None,
                };
                apply_poll_result(&mut session, result, &NoEvents, None);
            });
            if window_end < 240_000.0 {
                session.report("stream", ip, tap, at(window_end), &NoEvents);
            }
        }
        let sent = FIELD_DECLARED_END.saturating_add_signed(past_end);
        tap.record_body_bytes(sent as usize);
        // What the window's ticks and pipeline snapshots saw of the
        // acknowledgements.
        session.tick_lags_ms.extend_from_slice(lags_ms);
        // The report's own tick.
        session.sample_ack_lag(tap);
        session.report("stream", ip, tap, at(240_000.0), &NoEvents);
        (session.notices.active().map(|n| n.kind), session)
    }

    /// The 6h12m field end as the log has it. The Playbar was read at
    /// 192 kB/s with acknowledgements a few kB behind throughout: the
    /// last report (nothing wrong in its lags here) came with the body
    /// about 8.2 s short of the 44 + 4294967295 bytes, the body passed
    /// them and went on being read and acknowledged for 1,793,025 bytes
    /// (9.3 s), and then the speaker hung up with the last delivery
    /// 585 ms old. None of that is a notice, and the end is logged as the
    /// item's.
    ///
    /// The field's `head_start_ran_out` ("Wi-Fi held back 505 ms") came
    /// from that last report, well short of the end, and has another
    /// cause: one 88 ms ack lag on a reserve drift had drained to 83 ms,
    /// on a link judged poor. The declared end does not cover it.
    #[test]
    fn the_field_end_reading_on_past_the_declared_end_gets_no_notice() {
        use crate::stream::delivery::end_suffix;
        use crate::stream::EndedBy;

        const RATE: i64 = 192_000;
        let tap = started_tap_with_declared_end("stream", HUNG_IP, FIELD_DECLARED_END);
        // Acknowledgements 1.5 to 3 kB (8 to 16 ms) behind, as sampled.
        let lags: Vec<f64> = (0..60).map(|i| 8.0 + f64::from(i % 3) * 4.0).collect();
        let short = -(RATE * 82 / 10);
        let (notice, mut session) = report_an_end(&tap, short, &lags);
        assert_eq!(notice, None);
        assert!(!tap.near_declared_end(), "8.2 s short is measured as usual");
        assert!(session.tracker.stall_ms().is_some());

        // Half-second ticks carry the body on past the end, still read.
        let origin = tap.connected_at;
        let mut sent = FIELD_DECLARED_END.saturating_add_signed(short);
        let close = FIELD_DECLARED_END + 1_793_025;
        while sent < close {
            let step = (RATE as u64 / 2).min(close - sent);
            tap.record_body_bytes(step as usize);
            sent += step;
            session.sample_ack_lag(&tap);
        }
        assert!(tap.near_declared_end() && tap.reached_declared_end());
        assert!(session.declared_end_in_window && session.declared_end_reached);
        // A report landing in those 9 s decides nothing either.
        let ip: IpAddr = HUNG_IP.parse().unwrap();
        session.tick_lags_ms.extend_from_slice(&lags);
        session.report(
            "stream",
            ip,
            &tap,
            origin + Duration::from_secs(270),
            &NoEvents,
        );
        assert_eq!(session.notices.active().map(|n| n.kind), None);
        assert_eq!(session.tracker.stall_ms(), None);

        // The speaker hangs up: the end line and the summary say so.
        assert_eq!(
            end_suffix(EndedBy::Client, tap.reached_declared_end(), 585),
            " at its declared end"
        );
        assert!(session.declared_end_reached, "for the summary");
        // Owed as it is for any speaker being polled.
        session.summary_owed = true;
        assert!(session.end_connection("stream", ip, Instant::now()));
        assert!(!session.declared_end_reached, "taken by the summary");
    }

    #[test]
    fn a_speaker_that_stops_reading_at_its_declared_end_gets_no_notice() {
        // Half a second of audio past the end.
        let tap = started_tap_with_declared_end("stream", HUNG_IP, FIELD_DECLARED_END);
        let (notice, session) = report_a_stall_at_the_end(&tap, 96_000);
        assert_eq!(notice, None, "the end of the item is not Wi-Fi trouble");
        assert_eq!(session.tracker.stall_ms(), None, "and no stall");
        assert!(session.tracker.last_estimate().is_some_and(|e| e.locked()));
        assert!(!session.declared_end_in_window, "consumed by the report");
        assert!(session.declared_end_reached, "for the summary");

        // Just short of the end the speaker still has audio to read, but
        // the window is already the end's.
        let tap = started_tap_with_declared_end("stream", HUNG_IP, FIELD_DECLARED_END);
        let (notice, session) = report_a_stall_at_the_end(&tap, -96_000);
        assert_eq!(notice, None);
        assert!(!session.declared_end_reached);
    }

    #[test]
    fn the_same_stall_short_of_the_declared_end_is_still_a_notice() {
        use crate::services::speaker_monitor::SpeakerNoticeKind;

        // A connection with no declared end, as before.
        let tap = started_tap("stream", HUNG_IP, true);
        let (notice, _) = report_a_stall_at_the_end(&tap, 96_000);
        assert_eq!(notice, Some(SpeakerNoticeKind::HeadStartRanOut));
        // Well before the end: a real stall. The field's notice sat
        // about as far short of its end, so the declared end is no guard
        // against it.
        let tap = started_tap_with_declared_end("stream", HUNG_IP, FIELD_DECLARED_END);
        let (notice, session) = report_a_stall_at_the_end(&tap, -10 * 192_000);
        assert_eq!(notice, Some(SpeakerNoticeKind::HeadStartRanOut));
        assert_eq!(session.tracker.stall_ms(), Some(505.0));
        // A speaker still reading a minute past the end is not honouring it.
        let tap = started_tap_with_declared_end("stream", HUNG_IP, FIELD_DECLARED_END);
        let (notice, _) = report_a_stall_at_the_end(&tap, 61 * 192_000);
        assert_eq!(notice, Some(SpeakerNoticeKind::HeadStartRanOut));
    }

    /// A low-delay speaker holds little on purpose, so what would be a
    /// warning and a notice on any other connection is neither on its own.
    #[test]
    fn low_delay_raises_no_thin_cushion_notice() {
        use crate::services::speaker_monitor::{MonitorState, SpeakerNoticeKind};

        let log = ReleasedLog::record();
        // The speaker is left with 10 ms, and once with nothing.
        let mut lags = [240.0; 60];
        lags[59] = 525.0;
        let report = |cast: &str, tap: &Arc<ConnectionTap>| {
            let (_, mut session) = report_an_end(tap, 96_000, &[20.0; 60]);
            session.tick_lags_ms.extend_from_slice(&lags);
            session.report(
                cast,
                HUNG_IP.parse().unwrap(),
                tap,
                tap.connected_at + Duration::from_secs(270),
                &NoEvents,
            );
            let warned = log.lines_with(&format!("stream={cast}: reserve low"));
            let state = session.tracker.state(false, false);
            (
                session.notices.active().map(|n| n.kind),
                warned.len(),
                state,
            )
        };
        assert_eq!(
            report("ordinary-cast", &started_tap("stream", HUNG_IP, true)),
            (
                Some(SpeakerNoticeKind::HeadStartRanOut),
                1,
                MonitorState::Low
            )
        );
        assert_eq!(
            report("low-delay-cast", &started_low_delay_tap("stream", HUNG_IP)),
            (None, 0, MonitorState::Ok)
        );
    }

    /// The clock fit compares the speaker with our clock, but low-delay
    /// audio is delivered at the source's, so there the fit is not what the
    /// integral has to learn.
    #[test]
    fn low_delay_ignores_the_clock_fit() {
        use crate::services::speaker_monitor::test_support::PollGen;
        use crate::stream::rate_adapter::RateControl;

        let drawn_by_the_fit = |tap: &Arc<ConnectionTap>, settles_at_ms: f64| {
            let mut session = SpeakerSession::new(false, 0);
            session.attach(tap);
            let mut gen = PollGen::new(61);
            gen.ppm = 20.0;
            gen.start_ms = settles_at_ms;
            // After an hour the fit is precise enough to draw the integral.
            let mut drawn = false;
            for report in 1..=120 {
                let at = f64::from(report) * 30_000.0;
                gen.run_until(at, |p| {
                    session.tracker.observe(p, "track", false);
                });
                let now = tap.connected_at + Duration::from_secs_f64(at / 1000.0);
                session.report("stream", tap.speaker_ip, tap, now, &NoEvents);
                drawn |= session.drift.pull_ppm().is_some();
            }
            assert!(session.tracker.clock().is_some_and(|c| c.se_ppm < 10.0));
            assert!(session.drift.integral_ppm() != 0.0, "the loop still learns");
            drawn
        };
        let ordinary = started_tap_with_drift(
            "stream",
            HUNG_IP,
            true,
            AudioCodec::Pcm,
            DriftMode::On,
            Some(Arc::new(RateControl::new())),
        );
        assert!(drawn_by_the_fit(&ordinary, 500.0));
        let low_delay = started_low_delay_tap("stream", HUNG_IP);
        assert!(!drawn_by_the_fit(&low_delay, 20.0));
    }

    /// A speaker cast to in the low-delay mode: it holds what it holds, says
    /// it is further than that on an item it was told to play, and moves on to
    /// the next after its first segment. Its body leaves out what it is asked to.
    struct Player {
        tap: Arc<ConnectionTap>,
        holds_ms: parking_lot::Mutex<f64>,
        /// The items sent: where each begins, in ms of audio, and how the
        /// speaker comes to it.
        items: parking_lot::Mutex<Vec<(u64, TimelineEntry)>>,
        /// Whether it no longer answers.
        gone: std::sync::atomic::AtomicBool,
    }

    impl Player {
        const FIRST_MS: u64 = FIRST_SEGMENT.as_millis() as u64;
        const AHEAD_MS: u64 = 210;

        /// One that plays what is sent over `tap`, once it holds `holds_ms`.
        fn on(tap: Arc<ConnectionTap>, holds_ms: f64, steered: bool) -> Self {
            tap.stats().playout.set_byte_rate(192_000);
            tap.record_body_bytes(crate::stream::tap::WAV_HEADER_BYTES as usize);
            if steered {
                tap.rate_control().expect("a rate control").mark_engaged();
            }
            let player = Self {
                tap,
                holds_ms: parking_lot::Mutex::new(holds_ms),
                items: parking_lot::Mutex::default(),
                gone: std::sync::atomic::AtomicBool::new(false),
            };
            player.next_item(TimelineEntry::Played);
            player
        }

        /// The healthy speaker of `harness`, with its connection registered.
        fn new(harness: &Harness, holds_ms: f64, steered: bool) -> Arc<Self> {
            let tap = started_low_delay_tap(&harness.stream_id, HEALTHY_IP);
            let player = Arc::new(Self::on(tap, holds_ms, steered));
            harness.monitor.registrar().register(&player.tap);
            *harness.speakers.player.lock() = Some(Arc::clone(&player));
            player
        }

        fn holds_ms(&self) -> f64 {
            *self.holds_ms.lock()
        }

        fn sent_ms(&self) -> u64 {
            self.tap.delivered_ms().expect("PCM")
        }

        fn low_delay(&self) -> &LowDelay {
            self.tap.low_delay().expect("a low-delay playout")
        }

        /// Another item begins with the audio to come.
        fn next_item(&self, entry: TimelineEntry) {
            let mut items = self.items.lock();
            let start = self.tap.audio_bytes_sent();
            let playout = &self.tap.stats().playout;
            playout.push_start(items.len() as u32, start, entry);
            items.push((self.sent_ms(), entry));
        }

        fn position(&self) -> PositionInfo {
            let played = (self.sent_ms() as f64 - self.holds_ms()).max(0.0) as u64;
            let items = self.items.lock();
            let (on, ms) = items
                .iter()
                .enumerate()
                .rev()
                .find_map(|(on, &(start, entry))| match entry {
                    TimelineEntry::Played => {
                        Some((on, played.saturating_sub(start) + Self::AHEAD_MS))
                    }
                    _ => Some((on, played.checked_sub(start)?)),
                })
                .expect("the first item");
            let item = match on {
                0 => "live.wav".to_string(),
                _ => format!("live/{on}.wav"),
            };
            PositionInfo {
                track_uri: format!("http://10.0.0.1:1400/stream/{}/{item}", self.tap.stream_id),
                rel_time_ms: ms / 1000 * 1000,
            }
        }

        /// Its body has left out `ms`.
        fn corrected(&self, ms: f64) {
            *self.holds_ms.lock() -= ms;
            self.low_delay().corrected(ms);
        }

        /// Sends it one frame.
        fn frame(&self) {
            self.tap.record_body_bytes(1920);
            self.tap.stats().set_position(self.tap.audio_bytes_sent());
            if self.sent_ms() == Self::FIRST_MS {
                self.next_item(TimelineEntry::Next);
            }
        }

        /// Sends it audio for `length`, frame by frame.
        async fn play(&self, length: Duration) {
            let end = tokio::time::Instant::now() + length;
            while tokio::time::Instant::now() < end {
                tokio::time::sleep(Duration::from_millis(10)).await;
                if let Some(ms) = self.low_delay().take_correction() {
                    tokio::time::sleep(Duration::from_secs_f64(ms / 1000.0)).await;
                    self.corrected(ms);
                }
                self.frame();
            }
        }
    }

    /// What a speaker holds is left alone until it has moved on to its second
    /// item. It is then measured, brought down to what it needs, and measured
    /// again, and that is the end of it. One with nothing to spare is measured
    /// once, and one that nothing would hold there afterwards not at all.
    #[tokio::test(start_paused = true)]
    async fn a_low_delay_speaker_is_measured_and_corrected() {
        for (held, steered, left_with, rounds) in [
            (300.0, true, 180.0, 2),
            (510.0, true, 180.0, 2),
            (170.0, true, 170.0, 1),
            (300.0, false, 300.0, 0),
        ] {
            let case = format!("{held} ms, steered: {steered}");
            let cancel = CancellationToken::new();
            let harness = Harness::start(&cancel).await;
            let player = Player::new(&harness, held, steered);

            player.play(FIRST_SEGMENT).await;
            assert_eq!(player.holds_ms(), held, "{case}");
            player.play(Duration::from_secs(60)).await;
            cancel.cancel();

            let holds = player.holds_ms();
            assert!((holds - left_with).abs() <= 20.0, "{case}: {holds:.0}");
            let calls = harness.speakers.calls_to(HEALTHY_IP);
            // Eight seconds of polls 21 ms apart each time, and the usual ones.
            let measured = calls.len().saturating_sub(120).div_ceil(381);
            assert_eq!(measured, rounds, "{case}: {} polls", calls.len());
        }
    }

    /// A speaker that stops answering while it is measured is reported as soon
    /// as any other: the rooms it leads are silent until that is acted on. If
    /// it answers again, it is measured after all, however often that happened.
    #[tokio::test(start_paused = true)]
    async fn a_speaker_lost_while_it_is_measured_is_reported_at_once() {
        use std::sync::atomic::Ordering;
        let cancel = CancellationToken::new();
        let mut harness = Harness::start(&cancel).await;
        let player = Player::new(&harness, 300.0, true);
        player.play(FIRST_SEGMENT + Duration::from_secs(4)).await;
        let calls = || harness.speakers.calls_to(HEALTHY_IP).len();
        let before = calls();
        player.play(Duration::from_millis(500)).await;
        let polls = calls() - before;
        assert!(polls > 10, "being measured: {polls} polls in half a second");
        assert!(harness.lost.try_recv().is_err());

        player.gone.store(true, Ordering::Relaxed);
        player.play(Duration::from_secs(2)).await;
        assert!(harness.lost.try_recv().is_ok());
        assert_eq!(player.holds_ms(), 300.0);

        for _ in 0..3 {
            player.gone.store(false, Ordering::Relaxed);
            player.play(Duration::from_secs(7)).await;
            assert_eq!(player.holds_ms(), 300.0, "not measured in full");
            player.gone.store(true, Ordering::Relaxed);
            player.play(Duration::from_secs(2)).await;
        }
        player.gone.store(false, Ordering::Relaxed);
        player.play(Duration::from_secs(40)).await;
        cancel.cancel();
        let holds = player.holds_ms();
        assert!((holds - 180.0).abs() <= 20.0, "{holds:.0}");
    }

    /// A speaker that misses a request now and then has every measurement
    /// broken off. The polls they follow were answered and count, so it is
    /// followed as ever, and after five minutes it is measured no more.
    #[test]
    fn a_measurement_that_keeps_breaking_off_is_given_up() {
        let tap = started_low_delay_tap("stream", HUNG_IP);
        tap.stats().playout.set_byte_rate(192_000);
        tap.stats().playout.push_start(1, 0, TimelineEntry::Next);
        tap.rate_control().expect("a rate control").mark_engaged();
        let mut session = SpeakerSession::new(false, 0);
        session.attach(&tap);
        for (poll_id, second) in (1..=320).step_by(8).enumerate() {
            session.in_flight = Some(poll_id as u64);
            let at = tap.connected_at + Duration::from_secs(second);
            let on = PositionInfo {
                track_uri: "http://10.0.0.1:1400/stream/stream/live/1.wav".to_string(),
                rel_time_ms: second * 1000,
            };
            let broken_off = PollResult {
                epoch_id: tap.epoch().expect("started").id,
                sent_at: at,
                answered_at: at,
                held: Some(Err("no answer".to_string())),
                ..poll(poll_id as u64, Ok(on))
            };
            apply_poll_result(&mut session, broken_off, &NoEvents, None);
            assert_eq!(session.consecutive_failures, 0);
            assert_eq!(session.measures_held(&tap), second <= 301, "at {second} s");
        }
        assert_eq!(session.polls_since_report, 40);
    }

    /// A low-delay cast with video sync on, in simulated time: a speaker, the
    /// session that follows it, and what its events tell the page.
    struct SyncedCast {
        player: Player,
        session: SpeakerSession,
        /// Time since the cast began, in ms.
        now: u64,
        /// The poll under way, and when it is over.
        poll: Option<(u64, PollResult)>,
        next_poll: u64,
        said: Vec<PlayoutLatency>,
    }

    impl SyncedCast {
        /// Of a speaker that starts to play once it holds `holds_ms`.
        fn new(holds_ms: f64) -> Self {
            let player = Player::on(started_low_delay_tap("stream", HUNG_IP), holds_ms, true);
            let mut session = SpeakerSession::new(true, holds_ms as u64);
            session.frame_duration_ms = Some(10);
            session.attach(&player.tap);
            Self {
                player,
                session,
                now: 0,
                poll: None,
                next_poll: 1_000,
                said: Vec::new(),
            }
        }

        /// The speaker is paused and played in the Sonos app: it starts afresh,
        /// once it holds `holds_ms` again.
        fn played_again(&mut self, holds_ms: f64) {
            self.player.low_delay().restarted();
            *self.player.holds_ms.lock() = holds_ms;
            self.player.next_item(TimelineEntry::Played);
        }

        /// Asks the speaker where it is, which takes it 10 ms to say, and if it
        /// is time for that, measures what it holds.
        fn ask(&mut self) {
            let tap = &self.player.tap;
            let at = |ms: u64| tap.connected_at + Duration::from_millis(ms);
            let sent_ms = self.player.sent_ms();
            let measures = self.session.measures_held(tap);
            let asked = PollResult {
                epoch_id: tap.epoch().expect("started").id,
                sent_at: at(self.now),
                answered_at: at(self.now + 10),
                delivered_ms_at_send: Some(sent_ms),
                delivered_ms_at_answer: Some(sent_ms + 10),
                held: measures.then(|| Ok(Some(self.player.holds_ms()))),
                ..poll(self.now, Ok(self.player.position()))
            };
            self.session.in_flight = Some(asked.poll_id);
            self.session.mark_polled(1);
            self.next_poll = self.now + self.session.next_poll_after.as_millis() as u64;
            let lasts = if measures {
                HELD_MEASURE
            } else {
                Duration::ZERO
            };
            self.poll = Some((self.now + lasts.as_millis() as u64, asked));
        }

        /// The cast goes on for `seconds`.
        fn play(&mut self, seconds: u64) {
            let tap = Arc::clone(&self.player.tap);
            let every = |ms: u64, from: u64, to: u64| from / ms != to / ms;
            let end = self.now + seconds * 1000;
            while self.now < end {
                let from = self.now;
                self.now += 10;
                if let Some(ms) = self.player.low_delay().take_correction() {
                    self.now += ms as u64;
                    self.player.corrected(ms);
                }
                self.player.frame();
                if every(500, from, self.now) {
                    tap.stats().sample_live_edge();
                    self.session.follow_low_delay(&tap);
                }
                if every(30_000, from, self.now) {
                    let now = tap.connected_at + Duration::from_millis(self.now);
                    self.session
                        .report("stream", tap.speaker_ip, &tap, now, &NoEvents);
                }
                if self.poll.is_none() && self.now >= self.next_poll {
                    self.ask();
                }
                let over = self.poll.as_ref().is_some_and(|(at, _)| self.now >= *at);
                if let Some((_, answered)) = over.then(|| self.poll.take()).flatten() {
                    apply_poll_result(&mut self.session, answered, &NoEvents, None);
                    self.said.extend(self.session.playout_latency());
                }
            }
        }
    }

    /// Each new lead cuts the page's sound, and one that is too long lets the
    /// speaker be heard before the picture. So the page of a low-delay cast is
    /// told from the start what the speaker is left with once corrected, however
    /// much it starts with, and when that has been measured only that it was.
    /// After a pause in the Sonos app nothing is measured any more, and it is
    /// told so.
    #[test]
    fn video_sync_has_one_lead_for_a_low_delay_cast() {
        use PlayoutSource::{Prior, Reserve};
        for holds_ms in [180.0, 280.0, 415.0, 510.0] {
            let mut cast = SyncedCast::new(holds_ms);
            cast.play(60);
            let measured = cast.said.last().map(|said| said.source);
            assert_eq!(measured, Some(Reserve), "{holds_ms}");
            cast.play(40);
            let mut steps: Vec<_> = cast.said.iter().map(|s| (s.epoch, s.source)).collect();
            steps.dedup();
            assert_eq!(steps, [(1, Prior), (2, Reserve)], "{holds_ms}");

            let before = cast.said.len();
            cast.played_again(holds_ms);
            // Long enough for an estimate to lock.
            cast.play(200);
            let after = &cast.said[before..];
            assert!(after.iter().all(|s| s.source == Prior), "{holds_ms}");

            // The speaker never holds less than 180 ms, so it is never heard
            // more than 30 ms early.
            let leads = || cast.said.iter().map(|s| s.companion_ms);
            let (least, most) = (leads().min(), leads().max());
            assert!(
                least >= Some(150) && most <= Some(210),
                "{holds_ms}: {least:?} {most:?}"
            );
        }
    }

    #[test]
    fn low_delay_polls_at_the_video_sync_pace() {
        let mut session = SpeakerSession::new(false, 0);
        let low_delay = started_low_delay_tap("stream", HUNG_IP);
        session.attach(&low_delay);
        let video_sync = POLL_INTERVAL_MS..POLL_INTERVAL_MS + POLL_DITHER_MS;
        for _ in 0..100 {
            // However many speakers share the ceiling on the slower pace.
            session.mark_polled(40);
            assert!(video_sync.contains(&(session.next_poll_after.as_millis() as u64)));
        }
        assert!(
            !session.polls_for_monitoring_only(),
            "nor is it one of them"
        );

        let ordinary = started_tap("stream", HUNG_IP, true);
        session.attach(&ordinary);
        session.mark_polled(1);
        assert!(session.next_poll_after >= Duration::from_millis(MONITOR_POLL_INTERVAL_MS));
        assert!(session.polls_for_monitoring_only());
    }

    #[test]
    fn a_window_that_came_near_the_declared_end_stays_the_ends() {
        let tap = started_tap_with_declared_end("stream", HUNG_IP, FIELD_DECLARED_END);
        let mut session = SpeakerSession::new(false, 0);
        session.attach(&tap);
        tap.record_body_bytes(FIELD_DECLARED_END as usize);
        session.sample_ack_lag(&tap);
        assert!(session.declared_end_in_window);
        assert!(session.declared_end_reached);
        // A new connection starts clean.
        session.attach(&started_tap("stream", HUNG_IP, true));
        assert!(!session.declared_end_in_window);
        assert!(!session.declared_end_reached);
    }

    #[test]
    fn a_poll_with_no_trustworthy_transport_state_is_still_measured() {
        let mut session = SpeakerSession::new(true, 0);
        session.in_flight = Some(1);
        apply_poll_result(&mut session, poll(1, Ok(ours(4000))), &NoEvents, None);
        assert_eq!(session.sample_count, 1);
    }
}

#[test]
fn process_poll_ceiling_stretches_intervals() {
    let mean_dither = MONITOR_POLL_DITHER_MS / 2;
    for sessions in 1..=5 {
        assert_eq!(
            monitor_poll_interval_ms(mean_dither, sessions),
            MONITOR_POLL_INTERVAL_MS + mean_dither,
            "up to five speakers poll at the base interval"
        );
    }
    for sessions in 1..=40usize {
        let interval = monitor_poll_interval_ms(mean_dither, sessions);
        let per_minute = sessions as u64 * 60_000 / interval;
        assert!(
            per_minute <= SPEAKER_MONITOR_MAX_POLLS_PER_MIN,
            "{sessions} speakers poll {per_minute} times a minute"
        );
    }
    assert_eq!(
        monitor_poll_interval_ms(mean_dither, 10),
        2 * (MONITOR_POLL_INTERVAL_MS + mean_dither),
        "ten speakers each poll half as often"
    );
    assert_eq!(MONITOR_POLLS_PER_MIN, 24);
}

#[test]
fn more_than_12_monitor_only_speakers_cannot_hold_a_lock() {
    for sessions in 1..=12 {
        assert!(!monitor_capacity_exceeded(sessions), "{sessions} speakers");
    }
    assert!(monitor_capacity_exceeded(13));
    assert_eq!(monitor_polls_per_window(5), 72.0);
}
