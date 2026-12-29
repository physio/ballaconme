/**
 * The IPC contract between the UI and the engine: the TypeScript side of the Rust DTOs in
 * `src-tauri/src/ipc`. See `docs/ipc.md` for when each command and event is sent.
 *
 * Wire conventions:
 * - command names are `snake_case`, everything inside a payload is `camelCase`;
 * - unions are objects tagged by a `type` field;
 * - times are seconds, as numbers, in fields whose names end in `Secs`;
 * - optional request fields may be left out; response and event fields are always present,
 *   with `null` when there is no value;
 * - only poses, judgements and scores cross the boundary, never a camera image.
 *
 * `contract.fixtures.ts` holds a sample of everything below, written by the Rust tests. The type
 * check verifies the samples against these types, so a change on one side only fails the build.
 */

// ---------------------------------------------------------------------------------------------
// Errors

/** Why a command failed. The UI chooses what to show from the code. */
export const ERROR_CODES = [
  "notImplemented",
  "invalidRequest",
  "invalidUrl",
  "invalidTrim",
  "invalidSettings",
  "busy",
  "cancelled",
  "videoUnsupported",
  "videoUnavailable",
  "network",
  "downloadRefused",
  "toolMissing",
  "downloadFailed",
  "videoUnreadable",
  "poseModelUnavailable",
  "poseEstimationFailed",
  "noDancerFound",
  "extractionFailed",
  "noChoreography",
  "storeUnavailable",
  "noDanceSegment",
  "cameraNotFound",
  "cameraUnavailable",
  "cameraFailed",
  "internal",
  "updateFailed",
  "invalidInvitation",
  "accessKeyRefused",
  "serverIncompatible",
] as const;

/** Why a command failed. See `docs/ipc.md` for the meaning of each code. */
export type ErrorCode = (typeof ERROR_CODES)[number];

/** What a command rejects with: a stable code and an English explanation for logs. */
export interface ErrorPayload {
  code: ErrorCode;
  message: string;
}

// ---------------------------------------------------------------------------------------------
// Requests (UI → engine)

/** `prepare_choreography`: the video URL the teacher pasted. */
export interface PrepareChoreographyRequest {
  url: string;
}

/**
 * `reanalyse_choreography`: the library entry the teacher wants analysed again, its video taken
 * from the playback cache or downloaded again, and its choreography extracted again.
 */
export interface ReanalyseChoreographyRequest {
  /** The `videoSourceId` of a `LibraryEntry`. */
  videoSourceId: string;
}

/**
 * `connect_colleagues_server`: the invitation the teacher pasted, a line `https://<server>/#<key>`.
 * Spaces, case and dashes in the key do not matter.
 */
export interface ConnectColleaguesServerRequest {
  invitation: string;
}

/** `set_analysis_sharing`: whether the analyses extracted here are offered to the server. */
export interface SetAnalysisSharingRequest {
  sharing: boolean;
}

/**
 * `list_community_dances`: one page of the community library (ADR 0033), 8 entries a page (the
 * 4 × 2 grid).
 */
export interface ListCommunityDancesRequest {
  /** The page, from 1; the first when left out. */
  page?: number;
  /** What to search the titles for, without case or accents; under 2 characters lists all. */
  search?: string;
  /** The teacher asked again ("Riprova"): the server is asked even if it failed a moment ago. */
  retry?: boolean;
}

/** `load_community_thumbnail`: the community dance whose published picture a tile shows. */
export interface LoadCommunityThumbnailRequest {
  /** The `videoSourceId` of a `CommunityDance`: a `youtube:` id. */
  videoSourceId: string;
}

/** `select_reference_dancer`: the candidate the teacher chose. */
export interface SelectReferenceDancerRequest {
  /** The `trackId` of one of `PreparedChoreography.candidates`. */
  trackId: number;
}

/**
 * Whether players copy the reference dancer as they are (`asIs`: their right is your right) or
 * like a mirror (`mirrored`: you move the arm you see on your side of the screen).
 */
export type Mirroring = "asIs" | "mirrored";

/** `select_reference_mirroring`: how the teacher wants the players to copy the reference dancer. */
export interface SelectReferenceMirroringRequest {
  mirroring: Mirroring;
}

/** `join_candidates`: the candidates the teacher says are one person. */
export interface JoinCandidatesRequest {
  /** The `videoSourceId` of the prepared choreography: another video changes nothing. */
  videoSourceId: string;
  /** The `trackId`s of two candidates or more of the prepared choreography. */
  trackIds: number[];
}

/** `separate_candidate`: the joined candidate the teacher separates again into its parts. */
export interface SeparateCandidateRequest {
  /** The `videoSourceId` of the prepared choreography: another video changes nothing. */
  videoSourceId: string;
  /** The `trackId` of a joined candidate (one with `parts`). */
  trackId: number;
}

/** `delete_choreography`: the library entry the teacher deletes. */
export interface DeleteChoreographyRequest {
  /** The `videoSourceId` of a `LibraryEntry`. */
  videoSourceId: string;
}

/** `load_video_thumbnail`: the library entry whose video thumbnail the UI shows. */
export interface LoadVideoThumbnailRequest {
  /** The `videoSourceId` of a `LibraryEntry`. */
  videoSourceId: string;
}

/** `load_candidate_snapshot`: the candidate whose candidate snapshot the ready screen shows. */
export interface LoadCandidateSnapshotRequest {
  /** The `videoSourceId` of the prepared choreography: another video gets no snapshot. */
  videoSourceId: string;
  /** The `trackId` of one of its candidates. */
  trackId: number;
}

/** The start and end of dancing as the teacher sets them, in seconds. Both optional. */
export interface DanceTrim {
  startSecs?: number;
  endSecs?: number;
}

/** The round settings that differ from the engine's defaults. */
export interface RoundSettings {
  /** From 0 to 10 s; 3 s by default. */
  countdownSecs?: number;
  /** From 0.1 to 5 s; 1 s by default. */
  moveLengthSecs?: number;
  /** From 0 to 2 s; 0.5 s by default. The reference mirroring is the choreography's. */
  lagToleranceSecs?: number;
}

/** The most players a round can have. */
export const MAX_PLAYERS = 4;

/** The colour of a player's PE bib. */
export type BibColour = "red" | "orange" | "yellow" | "green" | "blue";

/** Every bib colour, in the order of the colour circle from red. */
export const BIB_COLOURS: readonly BibColour[] = ["red", "orange", "yellow", "green", "blue"];

/** `start_round`: everything is optional. */
export interface StartRoundRequest {
  /** The index of a camera from `list_cameras`; the first camera when left out. */
  cameraIndex?: number;
  /**
   * How many players dance, each in their own zone: 1 to `MAX_PLAYERS`; 1 when left out, or as
   * many as `bibs` when given.
   */
  players?: number;
  /**
   * The bib colour of each player, from player 1, all different: the players are then
   * identified by bib colour, with a zone fallback. By zone alone when left out.
   */
  bibs?: BibColour[];
  /**
   * The dancer line-up: the `trackId` of the candidate each player follows, from player 1, one
   * per player, the same one possibly more than once. Every player follows the reference dancer
   * when left out. The engine keeps it with the choreography once the round has started, even
   * when it gives everyone the same dancer (and forgets the one it kept when it is left out; a
   * round of one player leaves it as it is).
   */
  dancers?: number[];
  trim?: DanceTrim;
  settings?: RoundSettings;
}

/** `report_playback`: what the `<video>` element just did, with its `currentTime`. */
export type PlaybackReport =
  | { type: "playing"; positionSecs: number }
  | { type: "paused"; positionSecs: number }
  | { type: "seeked"; positionSecs: number }
  | { type: "timeUpdate"; positionSecs: number }
  | { type: "ended"; positionSecs: number };

// ---------------------------------------------------------------------------------------------
// Responses (engine → UI)

/** A dance segment on the video timeline. It includes its start and excludes its end. */
export interface DanceSegment {
  startSecs: number;
  endSecs: number;
}

/** A move of the round, with its index among the round's moves (from 0, in timeline order). */
export interface Move {
  index: number;
  startSecs: number;
  endSecs: number;
}

/** A pose of a candidate, for a skeleton thumbnail: keypoints only, never a video frame. */
export interface CandidatePose {
  /** Always 17 keypoints, indexed like `LANDMARKS`, in normalized image coordinates of the video. */
  keypoints: Keypoint[];
}

/** A person found in the reference video who could be the reference dancer. */
export interface Candidate {
  /** What `select_reference_dancer` takes. */
  trackId: number;
  /** How long the person is on screen. */
  screenTimeSecs: number;
  /** Whether this is the candidate the engine proposes: the best ranked, always the first. */
  proposed: boolean;
  /**
   * Whether this is a brief candidate, on screen too little for the video: the picker hides it
   * until the teacher asks to show everyone. Never the proposed candidate nor the reference dancer.
   */
  hidden: boolean;
  /** A few poses spread over the video, in order, for an animated thumbnail. */
  poses: CandidatePose[];
  /**
   * The `trackId`s of the parts joined into this candidate, by the teacher or by re-linking, in
   * increasing order, its own among them: what `separate_candidate` gives back. Empty for a
   * candidate that joins nothing.
   */
  parts: number[];
  /**
   * Whether re-linking joined the parts, across camera cuts, rather than the teacher. False for a
   * candidate that joins nothing.
   */
  automaticJoin: boolean;
  /**
   * Where the candidate stands across the video, from left to right as the video shows it: the
   * median x of the centre of their body box, in normalized image coordinates of the video. For
   * the line-up proposal. `null` when their body boxes never have an area.
   */
  stagePosition: number | null;
  /**
   * The candidate's own detected dance segments, before any dance trim, as they would be if the
   * candidate were the reference dancer or a player's dancer. Empty when nothing was detected.
   * The ready screen tells from them which players would rest for the whole round.
   */
  danceSegments: DanceSegment[];
}

/**
 * Where the choreography of a prepared video came from: the choreography store of this computer,
 * a colleague's shared analysis from the colleagues' server, or an extraction on this computer.
 */
export type AnalysisOrigin = "store" | "colleagues" | "extracted";

/** `prepare_choreography`: the reference video is ready to be played and danced. */
export interface PreparedChoreography {
  videoSourceId: string;
  /** The absolute path of the local copy; turn it into a URL with `videoSource`. */
  videoPath: string;
  durationSecs: number;
  /** Whether the choreography came from the choreography store instead of being extracted. */
  fromStore: boolean;
  /** Where the choreography came from; `colleagues`: the teacher should check the reference dancer. */
  analysisOrigin: AnalysisOrigin;
  /** Detected for the reference dancer, before any dance trim. Empty: the teacher must set a dance trim. */
  danceSegments: DanceSegment[];
  /** The candidates for the reference dancer, best first. Never empty. */
  candidates: Candidate[];
  /** The `trackId` of the reference dancer: the proposed one, or the teacher's last choice. */
  referenceDancer: number;
  /** How players copy the reference dancer: `mirrored`, unless the teacher chose otherwise before. */
  mirroring: Mirroring;
  /**
   * The dancer line-up of the last round of two players or more started of this video: the
   * `trackId` each player followed, from player 1, possibly one and the same for everyone (the
   * teacher chose that everyone follows the same dancer); `null` when there is none (never chosen).
   */
  dancerLineup: number[] | null;
  /** Choreography store failures that were worked around, in English. Informational. */
  storeProblems: string[];
  /**
   * After `reanalyse_choreography`, which of the teacher's choices were carried over to the
   * fresh choreography; `null` after `prepare_choreography`.
   */
  carriedOver: CarriedOver | null;
}

/**
 * `reanalyse_choreography`: which of the teacher's choices were carried over to the fresh
 * choreography. The reference mirroring always is.
 */
export interface CarriedOver {
  /** Whether the reference dancer was found again; if not, the proposed candidate is. */
  referenceDancer: boolean;
  /** How many of the teacher's candidate joins hold for the fresh candidates. */
  joinsKept: number;
  /** How many of the teacher's candidate joins were dropped, their parts not found again. */
  joinsDropped: number;
  /**
   * How many players of the dancer line-up had their dancer dropped, not found again: they follow
   * the reference dancer instead.
   */
  playerDancersDropped: number;
}

/** `select_reference_dancer`: the chosen candidate is the reference dancer. */
export interface ReferenceDancerSelected {
  referenceDancer: number;
  /** Detected for the new reference dancer, before any dance trim. May be empty. */
  danceSegments: DanceSegment[];
  /** Choreography store failures met while remembering the choice, in English. Informational. */
  storeProblems: string[];
}

/**
 * `join_candidates` and `separate_candidate`: the candidates of the prepared choreography after the
 * teacher joined some of them or separated a joined one.
 */
export interface CandidatesChanged {
  /** Every candidate, ranked again, best first, as `PreparedChoreography.candidates`. */
  candidates: Candidate[];
  /** The `trackId` of the reference dancer: the joined candidate when it was one of those joined. */
  referenceDancer: number;
  /** Detected for the reference dancer, before any dance trim. May be empty. */
  danceSegments: DanceSegment[];
  /** Choreography store failures met while remembering the change, in English. Informational. */
  storeProblems: string[];
}

/** `select_reference_mirroring`: every round of the prepared choreography uses this mirroring. */
export interface ReferenceMirroringSelected {
  mirroring: Mirroring;
  /** Choreography store failures met while remembering the choice, in English. Informational. */
  storeProblems: string[];
}

/**
 * An entry of the choreography library: what the teacher needs to recognise a choreography
 * prepared before and pick it again. The poses stay in the engine, but for the signature pose;
 * the video thumbnail comes on its own, from `load_video_thumbnail`.
 */
export interface LibraryEntry {
  /** What `delete_choreography` takes. */
  videoSourceId: string;
  /** Where the video can be downloaded again: what `prepare_choreography` takes. */
  videoUrl: string;
  /** The video's title, or `null` for choreographies stored before titles were kept. */
  title: string | null;
  /**
   * A characteristic pose of the reference dancer (arms open, inside a dance segment), drawn as a
   * skeleton when the video has no thumbnail, or `null` when the dancer is never seen clearly.
   */
  signaturePose: CandidatePose | null;
  durationSecs: number;
  /** How many people could be the reference dancer. At least 1. */
  candidateCount: number;
  /** The `trackId` of the reference dancer. */
  referenceDancer: number;
  /** The reference dancer's place among the candidates, from 1: the ready screen's numbering. */
  referenceDancerRank: number;
  mirroring: Mirroring;
  /** How many dance segments were detected for the reference dancer. */
  danceSegmentCount: number;
  /**
   * When the choreography was extracted, in milliseconds since 1970-01-01 UTC (as `Date.now()`),
   * or `null` for choreographies stored before it was kept.
   */
  extractedAt: number | null;
  /**
   * When the last round of the video started, in milliseconds since 1970-01-01 UTC, or `null` when
   * it was never danced (or not since this date was kept). A date per video only: nothing about
   * the players.
   */
  lastDancedAt: number | null;
  /**
   * How many bytes the video takes in the playback cache, or `null` when it is not there. A cached
   * video is ready: dancing it needs no download.
   */
  cachedBytes: number | null;
}

/** `list_choreographies`: the choreography library. */
export interface ChoreographyLibrary {
  /**
   * In the library order: the most recently danced first; then those never danced, the most
   * recently extracted first, and those without a date last.
   */
  entries: LibraryEntry[];
  /** Entries that could not be read and are left out, in English. Informational. */
  storeProblems: string[];
  /** How many bytes the playback cache takes, every cached video counted: what emptying it frees. */
  playbackCacheBytes: number;
}

/** `empty_playback_cache`: what emptying the playback cache freed. */
export interface PlaybackCacheEmptied {
  /** The bytes the deleted videos took. */
  freedBytes: number;
}

/**
 * `check_for_update`: whether a newer version of the app is published (ADR 0031). `notes` are the
 * release notes, trimmed and at most 2000 characters long, or `null` when there are none.
 */
export type UpdateCheck =
  | { type: "upToDate"; currentVersion: string }
  | { type: "available"; currentVersion: string; version: string; notes: string | null };

/** How the colleagues' server fared lately. */
export type ColleaguesServerStatus = "ready" | "unreachable" | "keyRefused";

/**
 * The colleagues' server of this computer (ADR 0033), as the game menu's dialog shows it. Never the
 * access key: it only goes from the UI to the engine, pasted with the invitation.
 */
export type ColleaguesServer =
  | { type: "notConnected" }
  | {
      type: "connected";
      /** The server's host name, with its port when it has one. */
      host: string;
      /** The label of the access key: who the product owner gave it to. */
      label: string;
      /** Whether the analyses extracted on this computer are offered to the server. */
      sharing: boolean;
      /**
       * `unreachable`: it failed in the last 10 minutes and is left alone until then;
       * `keyRefused`: a new invitation is needed.
       */
      status: ColleaguesServerStatus;
    };

/** One dance of the community library: what its tile and the facts band show, never who shared it. */
export interface CommunityDance {
  /** The analysis key, 64 hexadecimal digits. */
  key: string;
  /** A `youtube:` video source id. */
  videoSourceId: string;
  /** An address to prepare the video from (`prepare_choreography`). */
  videoUrl: string;
  title: string;
  durationSecs: number;
  /** The day it was first shared, `YYYY-MM-DD` (UTC). */
  sharedOn: string;
  /** How many times it was downloaded. */
  downloads: number;
  /** Whether the video is already in this computer's library ("Già tuo"). */
  inLibrary: boolean;
}

/**
 * `list_community_dances`: a page of the community library, or why there is none: no colleagues'
 * server (the library shows no tabs), the server unreachable, or the key refused.
 */
export type CommunityDances =
  | {
      type: "page";
      /** The page, from 1. */
      page: number;
      perPage: number;
      /** How many entries there are on every page together. */
      total: number;
      /** How many pages the entries fill, at least 1. */
      pageCount: number;
      /** The most recently shared first. */
      entries: CommunityDance[];
    }
  | { type: "notConnected" }
  | { type: "unreachable" }
  | { type: "keyRefused" };

/** `load_video_thumbnail`: the picture the video site published for a library entry's video. */
export interface VideoThumbnail {
  /**
   * A small JPEG as a `data:image/jpeg;base64,…` URL for an `<img>`, or `null` when the entry has
   * none (or it cannot be read): draw `LibraryEntry.signaturePose` instead.
   */
  dataUrl: string | null;
}

/** Where the candidate is in their candidate snapshot, as shares of its width and height, in [0, 1]. */
export interface SnapshotHighlight {
  left: number;
  top: number;
  width: number;
  height: number;
}

/**
 * `load_candidate_snapshot`: a small picture of a candidate, cut from the prepared video when it
 * is asked for and kept by the engine no longer. The UI holds it in memory only, while it shows it.
 */
export interface CandidateSnapshot {
  /**
   * A small portrait JPEG as a `data:image/jpeg;base64,…` URL for an `<img>`, or `null` when there
   * is none (the video is gone, the candidate is never seen clearly, or taking it failed): draw the
   * candidate's skeleton instead.
   */
  dataUrl: string | null;
  /** Where the candidate is in the picture when another candidate is close by, or `null`. */
  highlight: SnapshotHighlight | null;
}

/** A camera the players can be filmed with. */
export interface CameraInfo {
  index: number;
  name: string;
}

/** The format the camera films at. */
export interface CameraFormat {
  width: number;
  height: number;
  framesPerSecond: number;
}

/** `start_round`: the round is set up and counting down. */
export interface RoundStarted {
  /** With the dance trim applied. Never empty. */
  danceSegments: DanceSegment[];
  /** Never empty. */
  moves: Move[];
  countdownSecs: number;
  /**
   * How many players dance, from 1 to `MAX_PLAYERS`. Player `n` dances in the `n`-th of as many
   * equal columns, from the left of the players' view (the camera image mirrored).
   */
  players: number;
  /** The bib colour of each player, from player 1, or `null` when they are identified by zone. */
  bibs: BibColour[] | null;
  /** Keypoints run from 0 to `width / height` in x and from 0 to 1 in y. */
  camera: CameraFormat;
  /**
   * Choreography store failures met while remembering the round's dancer line-up, in English.
   * Informational.
   */
  storeProblems: string[];
  /**
   * The resting players, by player index from 0, in increasing order: those whose dancer does not
   * dance in the round (not inside the dance trim, or never), who rest for the whole round with no
   * move outcome. Empty when every player dances.
   */
  restingPlayers: number[];
}

// ---------------------------------------------------------------------------------------------
// Events (engine → UI, through the channel of a command)

/** `prepare_choreography`: how far the preparation has got. */
export type PreparationProgress =
  | {
      type: "downloading";
      /** Bytes of the current file; the video may come as several files, so it can restart. */
      downloadedBytes: number;
      totalBytes: number | null;
    }
  | {
      /** Once, right after the download (or at once without one): what the loading screen shows. */
      type: "videoFetched";
      title: string | null;
      /** The video thumbnail as a `data:image/jpeg;base64,…` URL; never a frame of the video. */
      thumbnail: string | null;
    }
  /** At most once, after `videoFetched`: a colleague's shared analysis is looked for. */
  | { type: "lookingUpSharedAnalysis" }
  | {
      /** A colleague shared the analysis: it downloads instead of being extracted. */
      type: "downloadingSharedAnalysis";
      downloadedBytes: number;
      totalBytes: number | null;
    }
  | { type: "preparingPoseModels" }
  | { type: "extracting"; reachedSecs: number; durationSecs: number };

/** `install_update`: how far the installation of the update has got. */
export type UpdateProgress =
  | {
      type: "downloading";
      downloadedBytes: number;
      /** The size of the installer, when the server tells it. */
      totalBytes: number | null;
    }
  /** Downloaded and its signature verified: the installer runs, and the app starts again. */
  | { type: "installing" };

/** The verdict on one move. */
export type Judgement = "perfect" | "good" | "ok" | "miss";

/** A player's scorecard. `player` is the index in the round, from 0 (player 1). */
export interface Scorecard {
  player: number;
  score: number;
  streak: number;
  bestStreak: number;
  /** The moves the camera saw the player in, and judged. */
  judgedMoves: number;
  /** The moves the camera did not see the player in at all: not judged, no points. */
  unseenMoves: number;
}

/**
 * A keypoint in normalized image coordinates of the camera frame (or, for a candidate, of the
 * reference video): both axes divided by the frame height, origin at the top-left, y pointing
 * down. Not mirrored.
 */
export interface Keypoint {
  x: number;
  y: number;
  /** In [0, 1]. Low-confidence keypoints are best not drawn. */
  confidence: number;
}

/** The 17 landmarks, in the order of `Person.keypoints` (COCO order). */
export const LANDMARKS = [
  "nose",
  "leftEye",
  "rightEye",
  "leftEar",
  "rightEar",
  "leftShoulder",
  "rightShoulder",
  "leftElbow",
  "rightElbow",
  "leftWrist",
  "rightWrist",
  "leftHip",
  "rightHip",
  "leftKnee",
  "rightKnee",
  "leftAnkle",
  "rightAnkle",
] as const;

/** One of the 17 landmarks. Left and right are the person's own sides. */
export type Landmark = (typeof LANDMARKS)[number];

/** A person the camera sees: keypoints only, never the image. */
export interface Person {
  /** The index of the player this person was assigned to, from 0, or `null` for anyone else. */
  player: number | null;
  /** Always 17 keypoints, indexed like `LANDMARKS`. */
  keypoints: Keypoint[];
}

/** A pose at a timestamp of the reference video: keypoints only, never an image. */
export interface TimedPose {
  /** Seconds on the reference video's timeline. */
  timestampSecs: number;
  /** Always 17 keypoints, indexed like `LANDMARKS`. */
  keypoints: Keypoint[];
}

/**
 * A player's best moment, for the replay on the results: the judged move they danced best (the
 * highest move similarity; the earliest of equals), with only the poses the replay shows. Kept
 * in memory for the results screen only, never stored, logged or sent anywhere.
 */
export interface BestMoment {
  /** The player's index, from 0. */
  player: number;
  move: Move;
  judgement: Judgement;
  /**
   * How the player was compared with the dancer: shown like a mirror when `mirrored`, as the
   * camera saw them when `asIs`, so that a well danced move looks like the dancer's.
   */
  mirroring: Mirroring;
  /** The dancer's poses in the move, in time order, in coordinates of the video. Never empty. */
  referencePoses: TimedPose[];
  /**
   * The player's poses in the move window, in time order, in coordinates of the camera frame,
   * not mirrored. Never empty.
   */
  playerPoses: TimedPose[];
}

/** `start_round`: what happens in the round, in order. `finished` or `stopped` comes last. */
export type RoundEvent =
  | { type: "countdownTick"; secondsLeft: number }
  | { type: "countdownFinished" }
  | {
      type: "moveJudged";
      move: Move;
      judgement: Judgement;
      points: number;
      scorecard: Scorecard;
    }
  /** Nobody was seen in the player's slot during the move: not judged, the streak kept. */
  | { type: "moveUnseen"; move: Move; scorecard: Scorecard }
  | { type: "moveSkipped"; move: Move }
  | { type: "paused" }
  | { type: "resumed" }
  /** `bestMoments`: one per player who has one, in player order, for the replay. */
  | { type: "finished"; scorecards: Scorecard[]; bestMoments: BestMoment[] }
  | { type: "stopped"; scorecards: Scorecard[] }
  | {
      type: "livePoses";
      timestampSecs: number | null;
      /** How long after its capture the frame's poses reached the round: for developers. */
      latencySecs: number;
      people: Person[];
    }
  | { type: "cameraStalled" }
  | { type: "cameraRecovered" }
  | { type: "cameraFailed"; error: ErrorPayload };

// ---------------------------------------------------------------------------------------------
// Commands

/** Every command: its arguments (without the channel) and its result. */
export interface Commands {
  prepare_choreography: {
    args: { request: PrepareChoreographyRequest };
    result: PreparedChoreography;
  };
  reanalyse_choreography: {
    args: { request: ReanalyseChoreographyRequest };
    result: PreparedChoreography;
  };
  cancel_preparation: { args: Record<string, never>; result: null };
  select_reference_dancer: {
    args: { request: SelectReferenceDancerRequest };
    result: ReferenceDancerSelected;
  };
  select_reference_mirroring: {
    args: { request: SelectReferenceMirroringRequest };
    result: ReferenceMirroringSelected;
  };
  join_candidates: { args: { request: JoinCandidatesRequest }; result: CandidatesChanged };
  separate_candidate: { args: { request: SeparateCandidateRequest }; result: CandidatesChanged };
  discard_choreography: { args: Record<string, never>; result: null };
  list_choreographies: { args: Record<string, never>; result: ChoreographyLibrary };
  load_video_thumbnail: { args: { request: LoadVideoThumbnailRequest }; result: VideoThumbnail };
  load_candidate_snapshot: {
    args: { request: LoadCandidateSnapshotRequest };
    result: CandidateSnapshot;
  };
  delete_choreography: { args: { request: DeleteChoreographyRequest }; result: null };
  empty_playback_cache: { args: Record<string, never>; result: PlaybackCacheEmptied };
  list_cameras: { args: Record<string, never>; result: CameraInfo[] };
  start_round: { args: { request: StartRoundRequest }; result: RoundStarted };
  report_playback: { args: { report: PlaybackReport }; result: null };
  stop_round: { args: Record<string, never>; result: null };
  check_for_update: { args: Record<string, never>; result: UpdateCheck };
  install_update: { args: Record<string, never>; result: null };
  cancel_update: { args: Record<string, never>; result: null };
  get_colleagues_server: { args: Record<string, never>; result: ColleaguesServer };
  connect_colleagues_server: {
    args: { request: ConnectColleaguesServerRequest };
    result: ColleaguesServer;
  };
  disconnect_colleagues_server: { args: Record<string, never>; result: null };
  set_analysis_sharing: { args: { request: SetAnalysisSharingRequest }; result: ColleaguesServer };
  list_community_dances: { args: { request: ListCommunityDancesRequest }; result: CommunityDances };
  load_community_thumbnail: {
    args: { request: LoadCommunityThumbnailRequest };
    result: VideoThumbnail;
  };
}

/** The name of a command, as `invoke` takes it. */
export type CommandName = keyof Commands;

/** The commands that stream events, the name of their channel argument and its events. */
export interface CommandChannels {
  prepare_choreography: { onProgress: PreparationProgress };
  reanalyse_choreography: { onProgress: PreparationProgress };
  start_round: { onEvent: RoundEvent };
  install_update: { onProgress: UpdateProgress };
}

/** Every command name, in the order of `docs/ipc.md`. */
export const COMMAND_NAMES = [
  "prepare_choreography",
  "reanalyse_choreography",
  "cancel_preparation",
  "select_reference_dancer",
  "select_reference_mirroring",
  "join_candidates",
  "separate_candidate",
  "discard_choreography",
  "list_choreographies",
  "load_video_thumbnail",
  "load_candidate_snapshot",
  "delete_choreography",
  "empty_playback_cache",
  "list_cameras",
  "start_round",
  "report_playback",
  "stop_round",
  "check_for_update",
  "install_update",
  "cancel_update",
  "get_colleagues_server",
  "connect_colleagues_server",
  "disconnect_colleagues_server",
  "set_analysis_sharing",
  "list_community_dances",
  "load_community_thumbnail",
] as const satisfies readonly CommandName[];

// ---------------------------------------------------------------------------------------------
// The shape of the fixtures: a sample of every variant, so that the type check sees them all.

/** Samples of a tagged union, grouped by `type`: every variant must have at least one key. */
export type SamplesByType<U extends { type: string }> = {
  [K in U["type"]]: Extract<U, { type: K }>[];
};

/** Every member of a string union, as its own key. */
export type UnitSamples<U extends string> = { [K in U]: K };

/** One error sample per code. */
export type ErrorSamples = { [K in ErrorCode]: { code: K; message: string } };

/** Samples of the arguments and results of every command. */
export type CommandSamples = {
  [K in CommandName]: { args: Commands[K]["args"][]; results: Commands[K]["result"][] };
};
