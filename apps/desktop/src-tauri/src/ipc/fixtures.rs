//! Contract fixtures: a sample of every command, event and error, as the Rust side writes and
//! reads it, saved as TypeScript for the UI's type check.
//!
//! `contract.fixtures.ts` is checked in. The test below fails when it differs from what the
//! Rust DTOs produce; run the tests with `BALLACONME_UPDATE_IPC_FIXTURES=1` to rewrite it. The
//! TypeScript type check (`npm run typecheck`) then verifies every sample against the types in
//! `contract.ts`, and that every TypeScript command, event and error code has a sample. Since
//! the samples cover every Rust variant too (checked below), neither side can change alone.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::PathBuf;

use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value, json};

use super::{
    AnalysisOriginDto, BestMomentDto, BibColourDto, COMMAND_NAMES, CameraFormatDto, CameraInfo,
    CandidateDto, CandidatePoseDto, CandidateSnapshotDto, CandidatesChanged, CarriedOverDto,
    ChoreographyLibraryDto, ColleaguesServerDto, CommunityDanceDto, CommunityDancesDto,
    ConnectColleaguesServerRequest, DanceSegmentDto, DanceTrimRequest, DeleteChoreographyRequest,
    ErrorCode, IpcError, JoinCandidatesRequest, JudgementDto, KeypointDto, LibraryEntryDto,
    ListCommunityDancesRequest, LoadCandidateSnapshotRequest, LoadCommunityThumbnailRequest,
    LoadVideoThumbnailRequest, MirroringDto, MoveDto, PersonDto, PlaybackCacheEmptied,
    PlaybackReport, PreparationProgress, PrepareChoreographyRequest, PreparedChoreography,
    ReanalyseChoreographyRequest, ReferenceDancerSelected, ReferenceMirroringSelected,
    RoundEventDto, RoundSettingsRequest, RoundStarted, ScorecardDto, SelectReferenceDancerRequest,
    SelectReferenceMirroringRequest, SeparateCandidateRequest, ServerStatusDto,
    SetAnalysisSharingRequest, SnapshotHighlightDto, StartRoundRequest, TimedPoseDto, UpdateCheck,
    UpdateProgress, VideoThumbnailDto,
};

const UPDATE_VARIABLE: &str = "BALLACONME_UPDATE_IPC_FIXTURES";

fn fixtures_file() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../src/ipc/contract.fixtures.ts")
}

fn to_json(value: impl Serialize) -> Value {
    serde_json::to_value(value).unwrap()
}

/// The wire names of the variants of `T`, read from serde's error for an unknown variant, so
/// that a variant added in Rust without a sample fails the tests.
fn variant_names<T: DeserializeOwned + core::fmt::Debug>(probe: Value) -> BTreeSet<String> {
    let error = serde_json::from_value::<T>(probe).unwrap_err().to_string();
    let expected = error
        .split_once("expected one of ")
        .or_else(|| error.split_once("expected "))
        .unwrap_or_else(|| panic!("no variant list in: {error}"))
        .1;
    expected
        .split('`')
        .skip(1)
        .step_by(2)
        .map(ToOwned::to_owned)
        .collect()
}

fn unknown_tag() -> Value {
    json!({ "type": "\u{1}unknown" })
}

fn unknown_unit() -> Value {
    json!("\u{1}unknown")
}

fn person(player: Option<u8>, shift: f32) -> PersonDto {
    // A person standing with the arms down, in COCO order, in a 16:9 frame. The values are
    // exact in binary, so that the samples read the same in Rust and TypeScript.
    let points: [(f32, f32); 17] = [
        (0.875, 0.1875),
        (0.890_625, 0.171_875),
        (0.859_375, 0.171_875),
        (0.906_25, 0.1875),
        (0.843_75, 0.1875),
        (0.9375, 0.281_25),
        (0.8125, 0.281_25),
        (0.968_75, 0.375),
        (0.781_25, 0.375),
        (0.984_375, 0.468_75),
        (0.765_625, 0.468_75),
        (0.921_875, 0.5),
        (0.828_125, 0.5),
        (0.921_875, 0.656_25),
        (0.828_125, 0.656_25),
        (0.921_875, 0.8125),
        (0.828_125, 0.8125),
    ];
    PersonDto {
        player,
        keypoints: points
            .iter()
            .enumerate()
            .map(|(index, &(x, y))| KeypointDto {
                x: x + shift,
                y,
                // The ears are often hidden: show a low and a zero confidence.
                confidence: match index {
                    3 => 0.25,
                    4 => 0.0,
                    _ => 0.875,
                },
            })
            .collect(),
    }
}

/// The poses of `person` at each of `times`, in seconds, shifted to the right by `step` more
/// each time, for a best moment.
fn timed_poses(times: &[f64], step: f32) -> Vec<TimedPoseDto> {
    let mut shift = 0.0;
    times
        .iter()
        .map(|&timestamp_secs| {
            let keypoints = person(None, shift).keypoints;
            shift += step;
            TimedPoseDto {
                timestamp_secs,
                keypoints,
            }
        })
        .collect()
}

/// The best moment of the player of index `player` on the move from 7.5 s to 8.5 s.
fn best_moment(player: u8, judgement: JudgementDto, mirroring: MirroringDto) -> BestMomentDto {
    BestMomentDto {
        player,
        dance_move: MoveDto {
            index: 3,
            start_secs: 7.5,
            end_secs: 8.5,
        },
        judgement,
        mirroring,
        reference_poses: timed_poses(&[7.5, 7.75, 8.0, 8.25], 0.0625),
        player_poses: timed_poses(&[7.625, 7.875, 8.125, 8.375, 8.625], 0.0625),
    }
}

/// The scorecard of player 1 after `judged_moves` judged moves, none unseen.
fn scorecard(score: u32, streak: u32, best_streak: u32, judged_moves: u32) -> ScorecardDto {
    scorecard_of(0, score, streak, best_streak, judged_moves)
}

/// The scorecard of the player of index `player` after `judged_moves` judged moves, none
/// unseen.
fn scorecard_of(
    player: u8,
    score: u32,
    streak: u32,
    best_streak: u32,
    judged_moves: u32,
) -> ScorecardDto {
    ScorecardDto {
        player,
        score,
        streak,
        best_streak,
        judged_moves,
        unseen_moves: 0,
    }
}

fn dance_segments() -> Vec<DanceSegmentDto> {
    vec![
        DanceSegmentDto {
            start_secs: 4.5,
            end_secs: 92.0,
        },
        DanceSegmentDto {
            start_secs: 96.0,
            end_secs: 171.5,
        },
    ]
}

fn first_move() -> MoveDto {
    MoveDto {
        index: 0,
        start_secs: 4.5,
        end_secs: 5.5,
    }
}

fn prepare_choreography_requests() -> Vec<PrepareChoreographyRequest> {
    vec![PrepareChoreographyRequest {
        url: "https://www.youtube.com/watch?v=abcdefghijk".into(),
    }]
}

fn start_round_requests() -> Vec<StartRoundRequest> {
    vec![
        StartRoundRequest::default(),
        StartRoundRequest {
            camera_index: Some(1),
            players: Some(2),
            bibs: None,
            dancers: Some(vec![3, 0]),
            trim: Some(DanceTrimRequest {
                start_secs: Some(5.0),
                end_secs: Some(120.0),
            }),
            settings: Some(RoundSettingsRequest {
                countdown_secs: Some(5.0),
                move_length_secs: Some(1.0),
                lag_tolerance_secs: Some(0.5),
            }),
        },
        StartRoundRequest {
            camera_index: None,
            players: None,
            bibs: None,
            dancers: None,
            trim: Some(DanceTrimRequest {
                start_secs: None,
                end_secs: Some(90.0),
            }),
            settings: Some(RoundSettingsRequest {
                countdown_secs: Some(0.0),
                ..RoundSettingsRequest::default()
            }),
        },
        StartRoundRequest {
            players: Some(3),
            bibs: Some(vec![
                BibColourDto::Red,
                BibColourDto::Blue,
                BibColourDto::Yellow,
            ]),
            dancers: Some(vec![3, 3, 0]),
            ..StartRoundRequest::default()
        },
        StartRoundRequest {
            bibs: Some(vec![BibColourDto::Green, BibColourDto::Orange]),
            ..StartRoundRequest::default()
        },
    ]
}

fn playback_reports() -> Vec<PlaybackReport> {
    vec![
        PlaybackReport::Playing { position_secs: 0.0 },
        PlaybackReport::TimeUpdate {
            position_secs: 12.25,
        },
        PlaybackReport::Paused {
            position_secs: 30.5,
        },
        PlaybackReport::Seeked {
            position_secs: 10.0,
        },
        PlaybackReport::Ended {
            position_secs: 180.0,
        },
    ]
}

/// A candidate standing at their first pose's place: the candidate fixtures' poses are
/// `person(None, shift)`, whose body box is centred at 0.875 plus the shift.
fn candidate(
    track_id: u32,
    screen_time_secs: f64,
    proposed: bool,
    hidden: bool,
    shifts: &[f32],
) -> CandidateDto {
    CandidateDto {
        track_id,
        screen_time_secs,
        proposed,
        hidden,
        poses: shifts
            .iter()
            .map(|&shift| CandidatePoseDto {
                keypoints: person(None, shift).keypoints,
            })
            .collect(),
        parts: vec![],
        automatic_join: false,
        stage_position: shifts.first().map(|shift| 0.875 + shift),
        dance_segments: if proposed {
            dance_segments()
        } else {
            vec![DanceSegmentDto {
                start_secs: 30.0,
                end_secs: 60.0,
            }]
        },
    }
}

fn join_candidates_requests() -> Vec<JoinCandidatesRequest> {
    vec![
        JoinCandidatesRequest {
            video_source_id: "youtube:abcdefghijk".into(),
            track_ids: vec![3, 5],
        },
        JoinCandidatesRequest {
            video_source_id: "youtube:abcdefghijk".into(),
            track_ids: vec![0, 3, 6],
        },
    ]
}

fn separate_candidate_requests() -> Vec<SeparateCandidateRequest> {
    vec![SeparateCandidateRequest {
        video_source_id: "youtube:abcdefghijk".into(),
        track_id: 3,
    }]
}

fn candidates_changed() -> Vec<CandidatesChanged> {
    vec![
        CandidatesChanged {
            candidates: vec![
                CandidateDto {
                    parts: vec![3, 5],
                    ..candidate(3, 175.5, true, false, &[0.0, 0.125, 0.25])
                },
                candidate(0, 180.0, false, false, &[-0.5, -0.5]),
            ],
            reference_dancer: 3,
            dance_segments: dance_segments(),
            store_problems: vec![],
        },
        CandidatesChanged {
            candidates: vec![
                candidate(3, 171.5, true, false, &[0.0, 0.125, 0.25]),
                candidate(0, 180.0, false, false, &[-0.5, -0.5]),
                candidate(5, 4.0, false, true, &[0.5]),
            ],
            reference_dancer: 0,
            dance_segments: vec![],
            store_problems: vec!["the choreography storage is not available: disk full".into()],
        },
    ]
}

fn select_reference_dancer_requests() -> Vec<SelectReferenceDancerRequest> {
    vec![SelectReferenceDancerRequest { track_id: 3 }]
}

fn references_selected() -> Vec<ReferenceDancerSelected> {
    vec![
        ReferenceDancerSelected {
            reference_dancer: 3,
            dance_segments: dance_segments(),
            store_problems: vec![],
        },
        ReferenceDancerSelected {
            reference_dancer: 0,
            dance_segments: vec![],
            store_problems: vec!["the choreography storage is not available: disk full".into()],
        },
    ]
}

fn select_reference_mirroring_requests() -> Vec<SelectReferenceMirroringRequest> {
    vec![
        SelectReferenceMirroringRequest {
            mirroring: MirroringDto::AsIs,
        },
        SelectReferenceMirroringRequest {
            mirroring: MirroringDto::Mirrored,
        },
    ]
}

fn reference_mirrorings_selected() -> Vec<ReferenceMirroringSelected> {
    vec![
        ReferenceMirroringSelected {
            mirroring: MirroringDto::AsIs,
            store_problems: vec![],
        },
        ReferenceMirroringSelected {
            mirroring: MirroringDto::Mirrored,
            store_problems: vec!["the choreography storage is not available: disk full".into()],
        },
    ]
}

fn prepared_choreographies() -> Vec<PreparedChoreography> {
    let first = first_prepared_choreography();
    let followed_by_line_up = PreparedChoreography {
        from_store: true,
        analysis_origin: AnalysisOriginDto::Store,
        dancer_lineup: Some(vec![3, 0]),
        ..first.clone()
    };
    let from_a_colleague = PreparedChoreography {
        analysis_origin: AnalysisOriginDto::Colleagues,
        ..first.clone()
    };
    vec![
        first,
        second_prepared_choreography(),
        followed_by_line_up,
        from_a_colleague,
    ]
}

fn first_prepared_choreography() -> PreparedChoreography {
    PreparedChoreography {
        video_source_id: "youtube:abcdefghijk".into(),
        video_path: "C:\\Users\\teacher\\AppData\\Local\\io.github.physio.ballaconme\\videos\\download-1-0\\video.mp4".into(),
        duration_secs: 180.0,
        from_store: false,
        analysis_origin: AnalysisOriginDto::Extracted,
        dance_segments: dance_segments(),
        candidates: vec![
            candidate(3, 171.5, true, false, &[0.0, 0.125, 0.25]),
            candidate(0, 180.0, false, false, &[-0.5, -0.5]),
            candidate(5, 4.0, false, true, &[0.5]),
        ],
        reference_dancer: 3,
        mirroring: MirroringDto::Mirrored,
        dancer_lineup: None,
        store_problems: vec![],
        carried_over: None,
    }
}

fn second_prepared_choreography() -> PreparedChoreography {
    PreparedChoreography {
        video_source_id: "https://example.org/dance.mp4".into(),
        video_path: "C:\\videos\\download-1-1\\dance.mp4".into(),
        duration_secs: 65.5,
        from_store: true,
        analysis_origin: AnalysisOriginDto::Store,
        dance_segments: vec![],
        candidates: vec![candidate(0, 60.5, true, false, &[0.0])],
        reference_dancer: 0,
        mirroring: MirroringDto::AsIs,
        dancer_lineup: None,
        store_problems: vec!["the choreography storage is not available: disk full".into()],
        carried_over: None,
    }
}

/// What `reanalyse_choreography` answers: every choice carried over, or some dropped.
fn reanalysed_choreographies() -> Vec<PreparedChoreography> {
    let mut all_kept = prepared_choreographies().remove(2);
    all_kept.from_store = false;
    all_kept.analysis_origin = AnalysisOriginDto::Extracted;
    all_kept.carried_over = Some(CarriedOverDto {
        reference_dancer: true,
        joins_kept: 1,
        joins_dropped: 0,
        player_dancers_dropped: 0,
    });
    let mut some_dropped = prepared_choreographies().remove(1);
    some_dropped.dancer_lineup = Some(vec![0, 0]);
    some_dropped.from_store = false;
    some_dropped.analysis_origin = AnalysisOriginDto::Extracted;
    some_dropped.carried_over = Some(CarriedOverDto {
        reference_dancer: false,
        joins_kept: 0,
        joins_dropped: 2,
        player_dancers_dropped: 1,
    });
    vec![all_kept, some_dropped]
}

fn reanalyse_choreography_requests() -> Vec<ReanalyseChoreographyRequest> {
    vec![ReanalyseChoreographyRequest {
        video_source_id: "youtube:abcdefghijk".into(),
    }]
}

fn choreography_libraries() -> Vec<ChoreographyLibraryDto> {
    vec![
        ChoreographyLibraryDto {
            entries: vec![
                LibraryEntryDto {
                    video_source_id: "youtube:abcdefghijk".into(),
                    video_url: "https://www.youtube.com/watch?v=abcdefghijk".into(),
                    title: Some("Kids group dance — Level 2".into()),
                    signature_pose: Some(CandidatePoseDto {
                        keypoints: person(None, 0.25).keypoints,
                    }),
                    duration_secs: 180.0,
                    candidate_count: 3,
                    reference_dancer: 3,
                    reference_dancer_rank: 1,
                    mirroring: MirroringDto::Mirrored,
                    dance_segment_count: 2,
                    extracted_at: Some(1_798_027_200_000),
                    last_danced_at: Some(1_798_113_600_000),
                    cached_bytes: Some(73_400_320),
                },
                LibraryEntryDto {
                    video_source_id: "url:https://example.org/dance.mp4".into(),
                    video_url: "https://example.org/dance.mp4".into(),
                    title: None,
                    signature_pose: None,
                    duration_secs: 65.5,
                    candidate_count: 1,
                    reference_dancer: 0,
                    reference_dancer_rank: 1,
                    mirroring: MirroringDto::AsIs,
                    dance_segment_count: 0,
                    extracted_at: None,
                    last_danced_at: None,
                    cached_bytes: None,
                },
            ],
            store_problems: vec![],
            // A cached video without a library entry counts too.
            playback_cache_bytes: 1_234_567_890,
        },
        ChoreographyLibraryDto {
            entries: vec![],
            store_problems: vec![
                "the stored choreography is damaged: unexpected end of file".into(),
            ],
            playback_cache_bytes: 0,
        },
    ]
}

fn playback_caches_emptied() -> Vec<PlaybackCacheEmptied> {
    vec![
        PlaybackCacheEmptied::new(1_234_567_890),
        PlaybackCacheEmptied::new(0),
    ]
}

fn load_video_thumbnail_requests() -> Vec<LoadVideoThumbnailRequest> {
    vec![
        LoadVideoThumbnailRequest {
            video_source_id: "youtube:abcdefghijk".into(),
        },
        LoadVideoThumbnailRequest {
            video_source_id: "url:https://example.org/dance.mp4".into(),
        },
    ]
}

fn video_thumbnails() -> Vec<VideoThumbnailDto> {
    vec![
        // A 1×1 JPEG header, not a picture of any video.
        VideoThumbnailDto {
            data_url: Some("data:image/jpeg;base64,/9j/wAALCAABAAEBAREA/9k=".into()),
        },
        VideoThumbnailDto { data_url: None },
    ]
}

fn load_candidate_snapshot_requests() -> Vec<LoadCandidateSnapshotRequest> {
    vec![LoadCandidateSnapshotRequest {
        video_source_id: "youtube:abcdefghijk".into(),
        track_id: 4,
    }]
}

fn candidate_snapshots() -> Vec<CandidateSnapshotDto> {
    vec![
        // A 1×1 JPEG header, not a picture of any video.
        CandidateSnapshotDto {
            data_url: Some("data:image/jpeg;base64,/9j/wAALCAABAAEBAREA/9k=".into()),
            highlight: Some(SnapshotHighlightDto {
                left: 0.25,
                top: 0.125,
                width: 0.5,
                height: 0.75,
            }),
        },
        CandidateSnapshotDto {
            data_url: Some("data:image/jpeg;base64,/9j/wAALCAABAAEBAREA/9k=".into()),
            highlight: None,
        },
        CandidateSnapshotDto::none(),
    ]
}

fn delete_choreography_requests() -> Vec<DeleteChoreographyRequest> {
    vec![DeleteChoreographyRequest {
        video_source_id: "youtube:abcdefghijk".into(),
    }]
}

fn camera_lists() -> Vec<Vec<CameraInfo>> {
    vec![
        vec![
            CameraInfo {
                index: 0,
                name: "Integrated Camera".into(),
            },
            CameraInfo {
                index: 1,
                name: "USB Camera".into(),
            },
        ],
        vec![],
    ]
}

fn rounds_started() -> Vec<RoundStarted> {
    let one_player = RoundStarted {
        dance_segments: dance_segments(),
        moves: vec![
            first_move(),
            MoveDto {
                index: 1,
                start_secs: 5.5,
                end_secs: 6.5,
            },
        ],
        countdown_secs: 3.0,
        players: 1,
        bibs: None,
        camera: CameraFormatDto {
            width: 1280,
            height: 720,
            frames_per_second: 30,
        },
        store_problems: vec![],
        resting_players: vec![],
    };
    let two_players = RoundStarted {
        players: 2,
        ..one_player.clone()
    };
    let one_resting = RoundStarted {
        players: 2,
        resting_players: vec![1],
        ..one_player.clone()
    };
    let two_bibs = RoundStarted {
        players: 2,
        bibs: Some(vec![BibColourDto::Red, BibColourDto::Blue]),
        store_problems: vec!["the choreography storage is not available: disk full".into()],
        ..one_player.clone()
    };
    vec![one_player, two_players, two_bibs, one_resting]
}

/// What the dialog of the colleagues' server shows: no server, or one in each status.
fn colleagues_servers() -> Vec<ColleaguesServerDto> {
    let connected = |sharing: bool, status: ServerStatusDto| ColleaguesServerDto::Connected {
        host: "ballaconme.203-0-113-7.sslip.io".into(),
        label: "MG – Liceo Scientifico".into(),
        sharing,
        status,
    };
    vec![
        ColleaguesServerDto::NotConnected,
        connected(true, ServerStatusDto::Ready),
        connected(false, ServerStatusDto::Unreachable),
        connected(true, ServerStatusDto::KeyRefused),
    ]
}

/// What `connect_colleagues_server` answers: a server ready, sharing as before.
fn colleagues_servers_connected() -> Vec<ColleaguesServerDto> {
    colleagues_servers()
        .into_iter()
        .filter(|server| {
            matches!(
                server,
                ColleaguesServerDto::Connected {
                    status: ServerStatusDto::Ready,
                    ..
                }
            )
        })
        .collect()
}

/// What `set_analysis_sharing` answers.
fn colleagues_servers_switched() -> Vec<ColleaguesServerDto> {
    colleagues_servers()
        .into_iter()
        .filter(|server| matches!(server, ColleaguesServerDto::Connected { .. }))
        .collect()
}

fn connect_colleagues_server_requests() -> Vec<ConnectColleaguesServerRequest> {
    // A key of the right shape that no server knows.
    let key = sharing::AccessKey::from_values(core::array::from_fn(|index| {
        u8::try_from(index * 5 % 32).unwrap()
    }))
    .unwrap()
    .header_value();
    vec![
        ConnectColleaguesServerRequest {
            invitation: format!("https://ballaconme.203-0-113-7.sslip.io/#{key}"),
        },
        ConnectColleaguesServerRequest {
            invitation: format!(
                "  https://ballaconme.example.org:8443#{}  ",
                key.to_lowercase()
            ),
        },
    ]
}

fn set_analysis_sharing_requests() -> Vec<SetAnalysisSharingRequest> {
    vec![
        SetAnalysisSharingRequest { sharing: false },
        SetAnalysisSharingRequest { sharing: true },
    ]
}

fn list_community_dances_requests() -> Vec<ListCommunityDancesRequest> {
    vec![
        ListCommunityDancesRequest {
            page: 1,
            search: None,
            retry: false,
        },
        ListCommunityDancesRequest {
            page: 2,
            search: Some("kids".into()),
            retry: false,
        },
        ListCommunityDancesRequest {
            page: 1,
            search: None,
            retry: true,
        },
    ]
}

/// A page of the community library, then every state without one. The keys are made up.
fn community_dances() -> Vec<CommunityDancesDto> {
    let dance =
        |id: &str, title: &str, digit: char, downloads: u64, in_library: bool| CommunityDanceDto {
            key: digit.to_string().repeat(64),
            video_source_id: format!("youtube:{id}"),
            video_url: format!("https://www.youtube.com/watch?v={id}"),
            title: title.into(),
            duration_secs: 180.0,
            shared_on: "2026-12-12".into(),
            downloads,
            in_library,
        };
    vec![
        CommunityDancesDto::Page {
            page: 1,
            per_page: 8,
            total: 9,
            page_count: 2,
            entries: vec![
                dance("abcdefghijk", "Kids group dance — Level 2", '3', 5, true),
                dance("bcdefghijkl", "Line dance for beginners", 'a', 0, false),
            ],
        },
        CommunityDancesDto::Page {
            page: 1,
            per_page: 8,
            total: 0,
            page_count: 1,
            entries: vec![],
        },
        CommunityDancesDto::NotConnected,
        CommunityDancesDto::Unreachable,
        CommunityDancesDto::KeyRefused,
    ]
}

fn load_community_thumbnail_requests() -> Vec<LoadCommunityThumbnailRequest> {
    vec![LoadCommunityThumbnailRequest {
        video_source_id: "youtube:bcdefghijkl".into(),
    }]
}

fn preparation_progress() -> Vec<PreparationProgress> {
    vec![
        PreparationProgress::Downloading {
            downloaded_bytes: 1_048_576,
            total_bytes: Some(20_971_520),
        },
        PreparationProgress::Downloading {
            downloaded_bytes: 0,
            total_bytes: None,
        },
        PreparationProgress::VideoFetched {
            title: Some("Kids group dance — Level 2".into()),
            thumbnail: Some("data:image/jpeg;base64,/9j/2wBDAAMCAgMCAgMDAwMEAwMEBQgFBQQEBQoHBwYIDAoMDAsKCwsNDhIQDQ4RDgsLEBYQERMUFRUVDA8XGBYUGBIUFRT/2Q==".into()),
        },
        PreparationProgress::VideoFetched {
            title: None,
            thumbnail: None,
        },
        PreparationProgress::LookingUpSharedAnalysis,
        PreparationProgress::DownloadingSharedAnalysis {
            downloaded_bytes: 65_536,
            total_bytes: Some(262_144),
        },
        PreparationProgress::DownloadingSharedAnalysis {
            downloaded_bytes: 0,
            total_bytes: None,
        },
        PreparationProgress::PreparingPoseModels,
        PreparationProgress::Extracting {
            reached_secs: 42.5,
            duration_secs: 180.0,
        },
    ]
}

/// Player 3, whom nobody played for, on the move of index 3.
fn move_unseen() -> RoundEventDto {
    RoundEventDto::MoveUnseen {
        dance_move: MoveDto {
            index: 3,
            start_secs: 7.5,
            end_secs: 8.5,
        },
        scorecard: ScorecardDto {
            player: 2,
            score: 0,
            streak: 0,
            best_streak: 0,
            judged_moves: 0,
            unseen_moves: 4,
        },
    }
}

fn round_events() -> Vec<RoundEventDto> {
    vec![
        RoundEventDto::CountdownTick { seconds_left: 3 },
        RoundEventDto::CountdownFinished,
        RoundEventDto::MoveJudged {
            dance_move: first_move(),
            judgement: JudgementDto::Perfect,
            points: 100,
            scorecard: scorecard(100, 1, 1, 1),
        },
        RoundEventDto::MoveJudged {
            dance_move: MoveDto {
                index: 1,
                start_secs: 5.5,
                end_secs: 6.5,
            },
            judgement: JudgementDto::Good,
            points: 70,
            scorecard: scorecard(170, 2, 2, 2),
        },
        RoundEventDto::MoveJudged {
            dance_move: MoveDto {
                index: 2,
                start_secs: 6.5,
                end_secs: 7.5,
            },
            judgement: JudgementDto::Ok,
            points: 40,
            scorecard: scorecard(210, 0, 2, 3),
        },
        RoundEventDto::MoveJudged {
            dance_move: MoveDto {
                index: 3,
                start_secs: 7.5,
                end_secs: 8.5,
            },
            judgement: JudgementDto::Miss,
            points: 0,
            scorecard: scorecard(210, 0, 2, 4),
        },
        RoundEventDto::MoveJudged {
            dance_move: MoveDto {
                index: 3,
                start_secs: 7.5,
                end_secs: 8.5,
            },
            judgement: JudgementDto::Perfect,
            points: 100,
            scorecard: scorecard_of(1, 340, 3, 3, 4),
        },
        move_unseen(),
        RoundEventDto::MoveSkipped {
            dance_move: MoveDto {
                index: 4,
                start_secs: 8.5,
                end_secs: 9.5,
            },
        },
        RoundEventDto::Paused,
        RoundEventDto::Resumed,
        RoundEventDto::Finished {
            scorecards: vec![scorecard(210, 0, 2, 4)],
            best_moments: vec![],
        },
        RoundEventDto::Finished {
            scorecards: vec![scorecard(210, 0, 2, 4), scorecard_of(1, 340, 3, 3, 4)],
            best_moments: vec![
                best_moment(0, JudgementDto::Good, MirroringDto::Mirrored),
                best_moment(1, JudgementDto::Perfect, MirroringDto::AsIs),
            ],
        },
        RoundEventDto::Stopped {
            scorecards: vec![scorecard(0, 0, 0, 0)],
        },
        RoundEventDto::LivePoses {
            timestamp_secs: Some(6.75),
            latency_secs: 0.021,
            people: vec![person(Some(0), 0.0), person(None, 0.5)],
        },
        RoundEventDto::LivePoses {
            timestamp_secs: None,
            latency_secs: 0.018,
            people: vec![],
        },
        // Two players in their zones, as the players see them: player 1 on their left, the
        // right of the camera image.
        RoundEventDto::LivePoses {
            timestamp_secs: Some(7.0),
            latency_secs: 0.034,
            people: vec![
                person(Some(1), -0.4375),
                person(Some(0), 0.4375),
                person(None, 0.75),
            ],
        },
        RoundEventDto::CameraStalled,
        RoundEventDto::CameraRecovered,
        RoundEventDto::CameraFailed {
            error: IpcError::new(ErrorCode::CameraFailed, "the camera was disconnected"),
        },
    ]
}

fn update_checks() -> Vec<UpdateCheck> {
    vec![
        UpdateCheck::available(
            "0.1.0-alpha.1",
            "0.1.0-alpha.2",
            Some(
                "- Il gioco ti chiede se aggiornarlo quando esce una nuova versione.\n\
                 - Il menu mostra la versione installata.",
            ),
        ),
        UpdateCheck::available("0.1.0-alpha.2", "0.1.0", None),
        UpdateCheck::UpToDate {
            current_version: "0.1.0".into(),
        },
    ]
}

fn update_progress() -> Vec<UpdateProgress> {
    vec![
        UpdateProgress::Downloading {
            downloaded_bytes: 1_342_177,
            total_bytes: Some(134_217_728),
        },
        UpdateProgress::Downloading {
            downloaded_bytes: 1_048_576,
            total_bytes: None,
        },
        UpdateProgress::Installing,
    ]
}

fn error_samples() -> Vec<IpcError> {
    ErrorCode::ALL
        .iter()
        .map(|&code| IpcError::new(code, format!("a sample {code:?} error")))
        .collect()
}

/// Groups tagged samples by their `type`.
fn by_type<T: Serialize>(samples: &[T]) -> Value {
    let mut groups: BTreeMap<String, Vec<Value>> = BTreeMap::new();
    for sample in samples {
        let value = to_json(sample);
        let tag = value["type"].as_str().unwrap().to_owned();
        groups.entry(tag).or_default().push(value);
    }
    to_json(groups)
}

fn args<T: Serialize>(name: &str, values: &[T]) -> Vec<Value> {
    values.iter().map(|value| json!({ name: value })).collect()
}

/// `values` as JSON, the results of a command.
fn results<T: Serialize>(values: &[T]) -> Vec<Value> {
    values.iter().map(to_json).collect()
}

fn command(args: &[Value], results: &[Value]) -> Value {
    json!({ "args": args, "results": results })
}

fn command_samples() -> Value {
    let none = || vec![json!({})];
    let void = || vec![Value::Null];
    let mut commands = Map::new();
    commands.insert(
        "prepare_choreography".into(),
        command(
            &args("request", &prepare_choreography_requests()),
            &results(&prepared_choreographies()),
        ),
    );
    commands.insert(
        "reanalyse_choreography".into(),
        command(
            &args("request", &reanalyse_choreography_requests()),
            &results(&reanalysed_choreographies()),
        ),
    );
    commands.insert("cancel_preparation".into(), command(&none(), &void()));
    commands.insert(
        "select_reference_dancer".into(),
        command(
            &args("request", &select_reference_dancer_requests()),
            &results(&references_selected()),
        ),
    );
    commands.insert(
        "select_reference_mirroring".into(),
        command(
            &args("request", &select_reference_mirroring_requests()),
            &results(&reference_mirrorings_selected()),
        ),
    );
    commands.insert(
        "join_candidates".into(),
        command(
            &args("request", &join_candidates_requests()),
            &results(&candidates_changed()),
        ),
    );
    commands.insert(
        "separate_candidate".into(),
        command(
            &args("request", &separate_candidate_requests()),
            &results(&candidates_changed().into_iter().rev().collect::<Vec<_>>()),
        ),
    );
    commands.insert("discard_choreography".into(), command(&none(), &void()));
    commands.insert(
        "list_choreographies".into(),
        command(&none(), &results(&choreography_libraries())),
    );
    commands.insert(
        "load_video_thumbnail".into(),
        command(
            &args("request", &load_video_thumbnail_requests()),
            &results(&video_thumbnails()),
        ),
    );
    commands.insert(
        "load_candidate_snapshot".into(),
        command(
            &args("request", &load_candidate_snapshot_requests()),
            &results(&candidate_snapshots()),
        ),
    );
    commands.insert(
        "delete_choreography".into(),
        command(&args("request", &delete_choreography_requests()), &void()),
    );
    commands.insert(
        "empty_playback_cache".into(),
        command(&none(), &results(&playback_caches_emptied())),
    );
    commands.insert(
        "list_cameras".into(),
        command(&none(), &results(&camera_lists())),
    );
    commands.insert(
        "start_round".into(),
        command(
            &args("request", &start_round_requests()),
            &results(&rounds_started()),
        ),
    );
    commands.insert(
        "report_playback".into(),
        command(&args("report", &playback_reports()), &void()),
    );
    commands.insert("stop_round".into(), command(&none(), &void()));
    commands.insert(
        "check_for_update".into(),
        command(&none(), &results(&update_checks())),
    );
    commands.insert("install_update".into(), command(&none(), &void()));
    commands.insert("cancel_update".into(), command(&none(), &void()));
    insert_colleagues_commands(&mut commands);
    Value::Object(commands)
}

/// The samples of the colleagues' server's commands (ADR 0033).
fn insert_colleagues_commands(commands: &mut Map<String, Value>) {
    commands.insert(
        "get_colleagues_server".into(),
        command(&[json!({})], &results(&colleagues_servers())),
    );
    commands.insert(
        "connect_colleagues_server".into(),
        command(
            &args("request", &connect_colleagues_server_requests()),
            &results(&colleagues_servers_connected()),
        ),
    );
    commands.insert(
        "disconnect_colleagues_server".into(),
        command(&[json!({})], &[Value::Null]),
    );
    commands.insert(
        "set_analysis_sharing".into(),
        command(
            &args("request", &set_analysis_sharing_requests()),
            &results(&colleagues_servers_switched()),
        ),
    );
    commands.insert(
        "list_community_dances".into(),
        command(
            &args("request", &list_community_dances_requests()),
            &results(&community_dances()),
        ),
    );
    commands.insert(
        "load_community_thumbnail".into(),
        command(
            &args("request", &load_community_thumbnail_requests()),
            &results(&video_thumbnails()),
        ),
    );
}

fn every_bib_colour() -> Vec<BibColourDto> {
    session::BibColour::ALL
        .into_iter()
        .map(Into::into)
        .collect()
}

fn unit_samples<T: Serialize>(values: &[T]) -> Value {
    let map: BTreeMap<String, Value> = values
        .iter()
        .map(|value| {
            let wire = to_json(value);
            (wire.as_str().unwrap().to_owned(), wire)
        })
        .collect();
    to_json(map)
}

fn error_samples_by_code() -> Value {
    let map: BTreeMap<String, Value> = error_samples()
        .iter()
        .map(|error| {
            (
                to_json(error.code).as_str().unwrap().to_owned(),
                to_json(error),
            )
        })
        .collect();
    to_json(map)
}

fn pretty(value: &Value) -> String {
    serde_json::to_string_pretty(value).unwrap()
}

/// The TypeScript source of the fixtures.
fn fixtures_source() -> String {
    let constants = [
        ("commandSamples", "CommandSamples", command_samples()),
        (
            "preparationProgressSamples",
            "SamplesByType<PreparationProgress>",
            by_type(&preparation_progress()),
        ),
        (
            "roundEventSamples",
            "SamplesByType<RoundEvent>",
            by_type(&round_events()),
        ),
        (
            "updateProgressSamples",
            "SamplesByType<UpdateProgress>",
            by_type(&update_progress()),
        ),
        (
            "playbackReportSamples",
            "SamplesByType<PlaybackReport>",
            by_type(&playback_reports()),
        ),
        (
            "judgementSamples",
            "UnitSamples<Judgement>",
            unit_samples(&[
                JudgementDto::Perfect,
                JudgementDto::Good,
                JudgementDto::Ok,
                JudgementDto::Miss,
            ]),
        ),
        (
            "mirroringSamples",
            "UnitSamples<Mirroring>",
            unit_samples(&[MirroringDto::AsIs, MirroringDto::Mirrored]),
        ),
        (
            "bibColourSamples",
            "UnitSamples<BibColour>",
            unit_samples(&every_bib_colour()),
        ),
        (
            "analysisOriginSamples",
            "UnitSamples<AnalysisOrigin>",
            unit_samples(&[
                AnalysisOriginDto::Store,
                AnalysisOriginDto::Colleagues,
                AnalysisOriginDto::Extracted,
            ]),
        ),
        (
            "serverStatusSamples",
            "UnitSamples<ColleaguesServerStatus>",
            unit_samples(&[
                ServerStatusDto::Ready,
                ServerStatusDto::Unreachable,
                ServerStatusDto::KeyRefused,
            ]),
        ),
        ("errorSamples", "ErrorSamples", error_samples_by_code()),
    ];
    let mut source = String::from(
        "// Generated by the Rust tests of the desktop crate (src-tauri/src/ipc/fixtures.rs) from\n\
         // the Rust DTOs. Do not edit: run `cargo test -p desktop` with\n\
         // BALLACONME_UPDATE_IPC_FIXTURES=1 to regenerate it. `npm run typecheck` checks every\n\
         // sample against the types of contract.ts.\n\n\
         import type {\n  AnalysisOrigin,\n  BibColour,\n  ColleaguesServerStatus,\n  CommandSamples,\n  ErrorSamples,\n  Judgement,\n  Mirroring,\n  \
         PlaybackReport,\n  PreparationProgress,\n  RoundEvent,\n  SamplesByType,\n  \
         UnitSamples,\n  UpdateProgress,\n} from \"./contract\";\n",
    );
    for (name, type_name, value) in constants {
        let value = pretty(&value);
        writeln!(
            source,
            "\nexport const {name} = {value} satisfies {type_name};"
        )
        .unwrap();
    }
    source
}

#[test]
fn the_typescript_fixtures_match_the_rust_dtos() {
    let path = fixtures_file();
    let expected = fixtures_source();
    if std::env::var_os(UPDATE_VARIABLE).is_some() {
        std::fs::write(&path, &expected).unwrap();
    }
    let actual = std::fs::read_to_string(&path)
        .unwrap_or_default()
        .replace("\r\n", "\n");
    assert!(
        actual == expected,
        "{} is out of date: run the tests with {UPDATE_VARIABLE}=1, then update contract.ts \
         and docs/ipc.md to match",
        path.display()
    );
}

/// Every sample reads back as the value it was written from.
fn assert_round_trips<T>(samples: &[T])
where
    T: Serialize + DeserializeOwned + PartialEq + core::fmt::Debug,
{
    for sample in samples {
        let read: T = serde_json::from_value(to_json(sample)).unwrap();
        assert_eq!(&read, sample);
    }
}

#[test]
fn every_sample_reads_back_on_the_rust_side() {
    assert_round_trips(&prepare_choreography_requests());
    assert_round_trips(&start_round_requests());
    assert_round_trips(&playback_reports());
    assert_round_trips(&prepared_choreographies());
    assert_round_trips(&reanalyse_choreography_requests());
    assert_round_trips(&reanalysed_choreographies());
    assert_round_trips(&select_reference_dancer_requests());
    assert_round_trips(&references_selected());
    assert_round_trips(&select_reference_mirroring_requests());
    assert_round_trips(&reference_mirrorings_selected());
    assert_round_trips(&join_candidates_requests());
    assert_round_trips(&separate_candidate_requests());
    assert_round_trips(&candidates_changed());
    assert_round_trips(&choreography_libraries());
    assert_round_trips(&load_video_thumbnail_requests());
    assert_round_trips(&video_thumbnails());
    assert_round_trips(&delete_choreography_requests());
    assert_round_trips(&playback_caches_emptied());
    for cameras in camera_lists() {
        assert_round_trips(&cameras);
    }
    assert_round_trips(&rounds_started());
    assert_round_trips(&preparation_progress());
    assert_round_trips(&round_events());
    assert_round_trips(&update_checks());
    assert_round_trips(&update_progress());
    assert_round_trips(&error_samples());
    assert_round_trips(&colleagues_servers());
    assert_round_trips(&connect_colleagues_server_requests());
    assert_round_trips(&set_analysis_sharing_requests());
    assert_round_trips(&list_community_dances_requests());
    assert_round_trips(&community_dances());
    assert_round_trips(&load_community_thumbnail_requests());
}

#[test]
fn there_is_a_sample_of_every_command() {
    let samples = command_samples();
    let names: Vec<&str> = samples
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    let mut expected = COMMAND_NAMES.to_vec();
    expected.sort_unstable();
    let mut names = names;
    names.sort_unstable();
    assert_eq!(names, expected);
}

fn tags<T: Serialize>(samples: &[T]) -> BTreeSet<String> {
    samples
        .iter()
        .map(|sample| to_json(sample)["type"].as_str().unwrap().to_owned())
        .collect()
}

#[test]
fn there_is_a_sample_of_every_variant() {
    assert_eq!(
        tags(&preparation_progress()),
        variant_names::<PreparationProgress>(unknown_tag())
    );
    assert_eq!(
        tags(&round_events()),
        variant_names::<RoundEventDto>(unknown_tag())
    );
    assert_eq!(
        tags(&playback_reports()),
        variant_names::<PlaybackReport>(unknown_tag())
    );
    assert_eq!(
        tags(&update_checks()),
        variant_names::<UpdateCheck>(unknown_tag())
    );
    assert_eq!(
        tags(&update_progress()),
        variant_names::<UpdateProgress>(unknown_tag())
    );
    let judgements: BTreeSet<String> = round_events()
        .iter()
        .filter_map(|event| match event {
            RoundEventDto::MoveJudged { judgement, .. } => {
                Some(to_json(judgement).as_str().unwrap().to_owned())
            }
            _ => None,
        })
        .collect();
    assert_eq!(judgements, variant_names::<JudgementDto>(unknown_unit()));
    let wire = |mirroring: MirroringDto| to_json(mirroring).as_str().unwrap().to_owned();
    let mirrorings =
        |found: Vec<MirroringDto>| -> BTreeSet<String> { found.into_iter().map(wire).collect() };
    let every_mirroring = variant_names::<MirroringDto>(unknown_unit());
    assert_eq!(
        mirrorings(
            prepared_choreographies()
                .iter()
                .map(|prepared| prepared.mirroring)
                .collect()
        ),
        every_mirroring
    );
    assert_eq!(
        mirrorings(
            select_reference_mirroring_requests()
                .iter()
                .map(|request| request.mirroring)
                .collect()
        ),
        every_mirroring
    );
    assert_eq!(
        mirrorings(
            choreography_libraries()
                .iter()
                .flat_map(|library| library.entries.iter().map(|entry| entry.mirroring))
                .collect()
        ),
        every_mirroring
    );
    assert_eq!(
        mirrorings(
            reference_mirrorings_selected()
                .iter()
                .map(|selected| selected.mirroring)
                .collect()
        ),
        every_mirroring
    );
    let bib_colours: BTreeSet<String> = every_bib_colour()
        .into_iter()
        .map(|colour| to_json(colour).as_str().unwrap().to_owned())
        .collect();
    assert_eq!(bib_colours, variant_names::<BibColourDto>(unknown_unit()));
    let codes: BTreeSet<String> = error_samples()
        .iter()
        .map(|error| to_json(error.code).as_str().unwrap().to_owned())
        .collect();
    assert_eq!(codes, variant_names::<ErrorCode>(unknown_unit()));
}

#[test]
fn there_is_a_sample_of_every_colleagues_server_and_analysis_origin() {
    assert_eq!(
        tags(&colleagues_servers()),
        variant_names::<ColleaguesServerDto>(unknown_tag())
    );
    let statuses: BTreeSet<String> = colleagues_servers()
        .iter()
        .filter_map(|server| match server {
            ColleaguesServerDto::Connected { status, .. } => {
                Some(to_json(status).as_str().unwrap().to_owned())
            }
            ColleaguesServerDto::NotConnected => None,
        })
        .collect();
    assert_eq!(statuses, variant_names::<ServerStatusDto>(unknown_unit()));
    let origins: BTreeSet<String> = prepared_choreographies()
        .iter()
        .map(|prepared| {
            to_json(prepared.analysis_origin)
                .as_str()
                .unwrap()
                .to_owned()
        })
        .collect();
    assert_eq!(origins, variant_names::<AnalysisOriginDto>(unknown_unit()));
}

#[test]
fn there_is_a_sample_of_every_state_of_the_community_library() {
    assert_eq!(
        tags(&community_dances()),
        variant_names::<CommunityDancesDto>(unknown_tag())
    );
    let marks: BTreeSet<bool> = community_dances()
        .iter()
        .flat_map(|dances| match dances {
            CommunityDancesDto::Page { entries, .. } => {
                entries.iter().map(|entry| entry.in_library).collect()
            }
            _ => Vec::new(),
        })
        .collect();
    assert_eq!(marks, BTreeSet::from([false, true]));
}

#[test]
fn reads_the_variant_names_of_an_enum() {
    let names = variant_names::<MirroringDto>(unknown_unit());
    assert_eq!(
        names,
        BTreeSet::from(["asIs".to_owned(), "mirrored".to_owned()])
    );
}
