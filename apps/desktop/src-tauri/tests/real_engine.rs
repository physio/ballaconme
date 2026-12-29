//! End-to-end checks of the engine with the real tools, pose models and webcam.
//!
//! They are ignored by default and not run in CI. Run them by hand, in release mode for
//! realistic timings, with:
//!
//! ```sh
//! BALLACONME_LIVE_URL=<short video url> BALLACONME_MODELS_DIR=<models folder> \
//!   cargo test -p desktop --release --test real_engine -- --ignored --nocapture --test-threads=1
//! ```
//!
//! yt-dlp and ffmpeg are found as the app finds them (see `src/tools.rs`). The video and the
//! choreography go to a temporary folder, deleted at the end. The webcam may film people, who
//! may be minors: frames stay in the engine's memory, and the tests print only counts and
//! timings, never keypoints.

#![allow(missing_docs, clippy::cast_precision_loss)] // Timings are small.

use std::env;
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use desktop_lib::engine::{Engine, EngineSettings};
use desktop_lib::ipc::{
    EventSink, PlaybackReport, PreparationProgress, PrepareChoreographyRequest, RoundEventDto,
    RoundSettingsRequest, SelectReferenceDancerRequest, SinkClosed, StartRoundRequest,
};
use desktop_lib::system::{AppFolders, SystemPorts};
use desktop_lib::tools::ToolSearch;
use media::SystemMonotonicClock;

/// Keeps each event with the instant it was sent.
struct Recorder<E>(Mutex<Vec<(Instant, E)>>);

impl<E> Recorder<E> {
    fn new() -> Self {
        Self(Mutex::new(Vec::new()))
    }
}

impl<E: Clone> Recorder<E> {
    fn events(&self) -> Vec<(Instant, E)> {
        self.0.lock().unwrap().clone()
    }
}

impl<E: Send> EventSink<E> for Recorder<E> {
    fn send(&self, event: E) -> Result<(), SinkClosed> {
        self.0.lock().unwrap().push((Instant::now(), event));
        Ok(())
    }
}

/// An engine on the real ports, with its videos and choreographies in a temporary folder.
struct Real {
    engine: Engine<SystemPorts>,
    root: PathBuf,
    url: String,
}

impl Real {
    fn new(name: &str) -> Self {
        let url = env::var("BALLACONME_LIVE_URL").expect("set BALLACONME_LIVE_URL");
        let models = env::var_os("BALLACONME_MODELS_DIR").expect("set BALLACONME_MODELS_DIR");
        let root = env::temp_dir().join(format!("ballaconme-e2e-{name}-{}", std::process::id()));
        let folders = AppFolders {
            videos: root.join("videos"),
            models: models.into(),
            choreographies: root.join("choreographies"),
            tools: root.join("tools"),
            // No colleagues' server: the test never connects one.
            colleagues: root.join("local"),
        };
        let engine = Engine::new(
            SystemPorts::new(&folders, ToolSearch::of_this_process()),
            EngineSettings::new(media::confidence_threshold()),
            Arc::new(SystemMonotonicClock::new()),
        );
        Self { engine, root, url }
    }

    fn videos(&self) -> usize {
        fs::read_dir(self.root.join("videos")).map_or(0, Iterator::count)
    }
}

impl Drop for Real {
    fn drop(&mut self) {
        self.engine.shut_down();
        let _ = fs::remove_dir_all(&self.root);
    }
}

#[test]
#[ignore = "needs yt-dlp, ffmpeg, the pose models, the network and BALLACONME_LIVE_URL"]
fn prepares_a_real_video_then_takes_it_from_the_store() {
    let real = Real::new("prepare");
    let request = PrepareChoreographyRequest {
        url: real.url.clone(),
    };

    let progress = Recorder::new();
    let started = Instant::now();
    let prepared = real.engine.prepare(&request, &progress).unwrap();
    let total = started.elapsed();
    let events = progress.events();
    let downloaded = events
        .iter()
        .rfind(|(_, event)| matches!(event, PreparationProgress::Downloading { .. }))
        .map(|(at, _)| at.duration_since(started));
    let models = events
        .iter()
        .find(|(_, event)| *event == PreparationProgress::PreparingPoseModels)
        .map(|(at, _)| at.duration_since(started));
    let extracting = events
        .iter()
        .filter(|(_, event)| matches!(event, PreparationProgress::Extracting { .. }))
        .count();
    eprintln!(
        "prepared a {:.1} s video in {total:.2?}: downloaded by {downloaded:.2?}, models from \
         {models:.2?}, {extracting} frames extracted, {} dance segment(s), {} store problem(s)",
        prepared.duration_secs,
        prepared.dance_segments.len(),
        prepared.store_problems.len()
    );
    let screen_times: Vec<String> = prepared
        .candidates
        .iter()
        .map(|candidate| {
            format!(
                "#{} {:.1} s{}",
                candidate.track_id,
                candidate.screen_time_secs,
                if candidate.proposed {
                    " (proposed)"
                } else {
                    ""
                }
            )
        })
        .collect();
    eprintln!(
        "{} candidate(s), best first: {}",
        prepared.candidates.len(),
        screen_times.join(", ")
    );
    assert!(!prepared.from_store);
    assert!(extracting > 0);
    let proposed = prepared.candidates.first().expect("a proposed candidate");
    assert_eq!(prepared.reference_dancer, proposed.track_id);
    assert!(PathBuf::from(&prepared.video_path).is_file());
    assert!(PathBuf::from(&prepared.video_path).starts_with(real.root.join("videos")));
    assert_eq!(real.videos(), 1);

    let again = Instant::now();
    let stored = real.engine.prepare(&request, &Recorder::new()).unwrap();
    eprintln!("prepared again from the store in {:.2?}", again.elapsed());
    assert!(stored.from_store);
    assert_eq!(stored.dance_segments, prepared.dance_segments);
    assert_eq!(stored.candidates, prepared.candidates);
    assert!(!PathBuf::from(&prepared.video_path).exists());
    assert_eq!(real.videos(), 1);

    if let Some(other) = prepared.candidates.get(1) {
        let selecting = Instant::now();
        let selected = real
            .engine
            .select_reference_dancer(SelectReferenceDancerRequest {
                track_id: other.track_id,
            })
            .unwrap();
        eprintln!(
            "selected #{} in {:.2?}: {} dance segment(s), {} store problem(s)",
            selected.reference_dancer,
            selecting.elapsed(),
            selected.dance_segments.len(),
            selected.store_problems.len()
        );
        let remembered = real.engine.prepare(&request, &Recorder::new()).unwrap();
        assert_eq!(remembered.reference_dancer, other.track_id);
        assert_eq!(remembered.dance_segments, selected.dance_segments);
    }

    real.engine.discard().unwrap();
    assert_eq!(real.videos(), 0);
}

#[test]
#[ignore = "needs everything the preparation needs, and a webcam"]
fn runs_a_round_with_the_real_webcam_and_measures_the_latency() {
    let real = Real::new("round");
    let request = PrepareChoreographyRequest {
        url: real.url.clone(),
    };
    let prepared = real.engine.prepare(&request, &Recorder::new()).unwrap();

    let events = Arc::new(Recorder::new());
    let opening = Instant::now();
    let round = StartRoundRequest {
        settings: Some(RoundSettingsRequest {
            countdown_secs: Some(0.0),
            ..RoundSettingsRequest::default()
        }),
        trim: (prepared.dance_segments.is_empty()).then_some(desktop_lib::ipc::DanceTrimRequest {
            start_secs: Some(0.0),
            end_secs: Some(prepared.duration_secs.min(10.0)),
        }),
        ..StartRoundRequest::default()
    };
    let started = real.engine.start_round(&round, events.clone()).unwrap();
    eprintln!(
        "round started in {:.2?}: camera {}x{} at {} fps, {} moves",
        opening.elapsed(),
        started.camera.width,
        started.camera.height,
        started.camera.frames_per_second,
        started.moves.len()
    );

    // The UI plays the video from 0 and reports its time 4 times a second, for 8 s.
    let played = Instant::now();
    real.engine
        .report_playback(PlaybackReport::Playing { position_secs: 0.0 })
        .unwrap();
    while played.elapsed() < Duration::from_secs(8) {
        thread::sleep(Duration::from_millis(250));
        real.engine
            .report_playback(PlaybackReport::TimeUpdate {
                position_secs: played.elapsed().as_secs_f64(),
            })
            .unwrap();
    }
    real.engine
        .report_playback(PlaybackReport::Ended {
            position_secs: played.elapsed().as_secs_f64(),
        })
        .unwrap();

    // Latency: from the capture of a frame to its live poses leaving the engine. The capture
    // instant is the playback start plus the frame's timestamp.
    let latencies: Vec<f64> = events
        .events()
        .iter()
        .filter_map(|(at, event)| match event {
            RoundEventDto::LivePoses {
                timestamp_secs: Some(timestamp),
                ..
            } => Some(at.duration_since(played).as_secs_f64() - timestamp),
            _ => None,
        })
        .collect();
    let people = events
        .events()
        .iter()
        .filter(|(_, event)| {
            matches!(event, RoundEventDto::LivePoses { people, .. } if !people.is_empty())
        })
        .count();
    let judged = events
        .events()
        .iter()
        .filter(|(_, event)| matches!(event, RoundEventDto::MoveJudged { .. }))
        .count();
    let mean = latencies.iter().sum::<f64>() / latencies.len().max(1) as f64;
    let worst = latencies.iter().copied().fold(0.0, f64::max);
    eprintln!(
        "{} live poses sent while playing ({people} with somebody in view), latency mean \
         {:.0} ms, worst {:.0} ms; {judged} moves judged",
        latencies.len(),
        mean * 1000.0,
        worst * 1000.0
    );
    assert!(matches!(
        events.events().last(),
        Some((_, RoundEventDto::Finished { .. }))
    ));
    assert_ne!(latencies.len(), 0);
}
