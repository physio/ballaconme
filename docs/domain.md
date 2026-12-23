# Domain model

This document defines the **ubiquitous language** and the **bounded contexts** of Ballaconme.
Code, issues and discussions use these terms. Add a term here before using it in code.

## Ubiquitous language

| Term | Meaning |
|---|---|
| **Landmark** | One of the 17 COCO body points: nose, eyes, ears, shoulders, elbows, wrists, hips, knees and ankles. Left and right are the person's own sides, not the image's. |
| **Keypoint** | A landmark's 2D position in normalized image coordinates, with a confidence in [0, 1]. Normalized image coordinates divide *both* axes by the frame height, with the origin at the top-left and y pointing down, so that angles are not distorted. A keypoint may lie slightly outside the frame. |
| **Confidence threshold** | The minimum confidence for a keypoint to be **reliable**. It belongs to the pose model (see ADR 0002). A keypoint with zero confidence is never reliable. |
| **Pose** | The keypoints of all 17 landmarks of one person at one instant. |
| **Joint angle** | The angle at a joint (shoulder, elbow, hip, knee) between the two body segments that meet there, in [0°, 180°]. 180° is a straight limb. |
| **Torso axis** | The direction from the midpoint of the shoulders to the midpoint of the hips. |
| **Limb orientation** | The signed angle of a limb segment (upper arm, forearm, thigh, shin) relative to the torso axis, in (−180°, 180°], positive clockwise as seen in the image. A limb hanging along the torso is at 0°. |
| **Joint angles** | All joint angles and limb orientations of a pose. They do not depend on body size, distance or position in the frame. |
| **Unknown angle** | A joint angle or limb orientation that cannot be measured, because a keypoint it needs is not reliable or a segment has zero length. It is never guessed. |
| **Mirroring** | Swapping left and right, and flipping horizontally about the pose's own vertical centre line, so that the mirrored pose stays where it was in the frame. Joint angles keep their values but change sides, and limb orientations change sides and sign. Mirroring twice gives back the original. It is applied to a reference when players are expected to copy it like a mirror. |
| **Reference video** | The video the teacher provides. It is identified by its source (URL or local recording). The app never keeps it once processing is done. |
| **Video URL** | The web address (http or https) the teacher pastes to identify a reference video. |
| **Video source** | Where the app gets a local, temporary copy of a reference video from a video URL. The copy is deleted once processing is done, or at the end of the round when the teacher keeps the video to play it. |
| **Download progress** | How many bytes of the current file a video source has received, and the total when it is known. A video may arrive as several files (picture and sound), so the progress can start again from zero. |
| **Frame** | One RGB image from a reference video or the camera, held in memory only. Camera frames show minors and are never written to disk or sent over the network. |
| **Pose estimator** | What finds the pose of every person visible in a frame. It serves both reference videos and the live camera, and never keeps the frame. |
| **Person detector** | The first step of the pose estimator: it finds the people in a frame as boxes, each with a score. A fast detector serves the live camera, a stronger one reference videos (see ADR 0002). |
| **Detection threshold** | The minimum score, in (0, 1], for the person detector to report a person. A lower threshold finds small and partly hidden people, but also more false ones. |
| **Pose model** | The second step of the pose estimator: it finds the pose of one person in a crop of the frame around their box. Reference videos and the live camera use the same pose model, so that their poses can be compared. |
| **Model store** | The folder where the person detectors and the pose model are kept. A missing model is downloaded from its publisher and checked against its published checksum on first use. Models are never committed. |
| **Timestamp** | A position on the timeline of a reference video, measured from its start. It is never negative. |
| **Frame rate** | How many frames per second a video has (its native frame rate), or how often frames are sampled from it (the sampling rate). Always finite and positive. |
| **Video info** | What is known about a reference video before decoding it: its duration and its native frame rate. |
| **Frame decoder** | What reads a local copy of a reference video and streams its frames at a sampling rate, in strictly increasing timestamp order. The consumer may stop it early. |
| **Video source id** | A stable key that identifies a reference video by where it comes from, whichever way its address was written. Two addresses of the same YouTube video (watch page, short link, Shorts, embed, with or without a start time) give the same id. Any other address gives an id made of the address itself, without its fragment and with the scheme and host in lower case. |
| **Reference dancer** | The person in the reference video whom the players copy: one of the candidates of its cast. The proposed candidate is the reference dancer until the teacher chooses another; the teacher's choice is kept with the cast. |
| **Body box** | The box spanned by a pose's reliable keypoints, in normalized image coordinates. A single reliable keypoint, or keypoints on one line, span a box without area. |
| **Most prominent person** | Among the people found in a frame, the one whose body box is the largest, by area. A person whose body box has no area is never picked. Ties go to the first person the pose estimator reported. |
| **Person tracking** | Following each person found in the sampled frames of a reference video from one frame to the next. A person is matched to the person track whose last pose, moved on at the track's own velocity, is nearest: the mean distance of the keypoints reliable in both poses (the distance of the body box centres when fewer than 3 are), in body sizes. A match lies within the **match distance** (0.5 body sizes, plus 1.5 body sizes per second since the track was last seen), between body sizes no more than three times apart; matches are made nearest first. The velocity lets two people who cross keep their tracks. A person not matched starts a new person track. |
| **Track memory** | How long a person track waits for its person to be found again (2 s by default). A person hidden for a moment keeps their track; one away longer starts a new one. |
| **Person track** | The poses of one person, followed across the sampled frames of a reference video by person tracking, under a stable **track id**. A sampled frame between its poses without one of them is a gap of that track. |
| **Screen time** | How long a person is on screen: one sampling interval per pose of their person track. |
| **Pose variety** | How much a person's pose changes along their person track, whatever their place in the frame and their size: for each landmark, the spread of its position relative to the centre of the body box, in body sizes, averaged over the landmarks. A static figure, such as a poster or a picture of a person, has almost none. |
| **Candidate** | A person track that could be the reference dancer: the person is on screen for at least the **minimum screen time** (2 s) and their median body size is at least the **minimum body size** (0.08 of the frame height). Shorter or tinier tracks are passers-by, the audience or false detections, and are dropped. At most the **maximum candidates** (6) best are kept. When no track qualifies, the best one is kept anyway. |
| **Candidate ranking** | Ordering the candidates by their **candidate score**: screen time in seconds, times median body size, times **activity** (the pose variety over 0.05 body sizes, between 0.05 and 1). Ties go to the person who appeared first. A static, poster-like figure ranks low however large it is. |
| **Proposed candidate** | The best ranked candidate: the reference dancer the app proposes to the teacher. |
| **Cast** | The candidates of a reference video, ranked best first, the timeline of every sampled timestamp, the reference dancer chosen among the candidates, and the reference mirroring. It is the persisted result of processing a reference video: the teacher can choose another reference dancer, or another reference mirroring, at once, without processing the video again. |
| **Pose sample** | One sampled timestamp of a choreography, with the reference dancer's pose at that instant, or a **gap** when the reference dancer was not found in that frame. |
| **Gap** | A pose sample without a pose: the frame was sampled, but the reference dancer was not found in it. A gap is recorded, never guessed or filled in, so that "not visible here" differs from "not sampled". |
| **Choreography** | The time-ordered sequence of pose samples of a reference dancer, taken at a sampling rate, with timestamps on the video timeline. It holds at least one pose. It is derived from the reference dancer's person track: a pose sample at every timestamp of the cast's timeline, a gap where the track has no pose. |
| **Choreography extraction** | Processing a reference video into its cast: decoding its frames at the sampling rate, estimating the poses of everyone in each frame, person tracking and candidate ranking. Pose estimation, the slow part, runs once. It can be cancelled. |
| **Extraction progress** | How far along the video timeline choreography extraction has got: the timestamp of the last processed frame, out of the video duration. |
| **Preparation** | Getting a reference video ready to dance: a local copy from its video URL, its cast from the choreography store or by choreography extraction, and the choreography and dance segments of its reference dancer. The local copy is kept for playback, for as many rounds as the teacher wants, until another video is prepared or the teacher discards it. |
| **Choreography store** | Where casts are kept between runs, keyed by video source id, so that a reference video is processed only once, with the reference dancer and the reference mirroring the teacher chose last. An entry made with another sampling rate, damaged, or written in another format version is processed again and replaced. |
| **Dance segment** | A time interval of the choreography in which the reference dancer is visible and dancing. It starts before it ends, includes its start and excludes its end. Intros, outros, title cards and long pauses fall outside dance segments and are never scored. |
| **Visible** | A pose sample shows the reference dancer when it has a pose with at least the **minimum reliable keypoints** (10 of 17 by default): a face alone, or a gap, is not enough. |
| **Body size** | The diagonal of a pose's body box. Motion measured in body sizes does not depend on how far the dancer stands from the camera. |
| **Motion energy** | How much the reference dancer moves around a pose sample: the mean distance travelled by the keypoints reliable in two consecutive visible samples, in body sizes per second, averaged over the **motion window** (1 s by default) centred on the sample. It is unknown where no such pair of samples falls in the window. |
| **Dancing** | A pose sample is dancing when it is visible and its motion energy reaches the **motion threshold** (0.2 body sizes per second by default). |
| **Dance pause** | A stretch of time between two dancing stretches. A pause no longer than the **maximum pause** (3 s by default) is filled in, so that a lost frame, a short pause or a frozen pose that belongs to the choreography does not split a dance segment. |
| **Dance segment detection** | Finding the dance segments of a choreography: its dancing stretches, with short dance pauses filled in, keeping only those that last at least the **minimum segment length** (3 s by default). |
| **Dance trim** | The start and end of dancing as the teacher sets them by hand, both optional. It overrides dance segment detection: nothing before the start or after the end is danced, the first dance segment begins exactly at the start and the last ends exactly at the end. Dance pauses detected between them are kept. |
| **Move** | A short scoring unit inside a dance segment, about one beat or 0.5–1 s long. Each move is judged once per player. It includes its start and excludes its end. |
| **Move length** | How long the moves are when a dance segment is split at a fixed pace (1 s by default, from 0.1 s to 5 s). The segment is cut into consecutive moves of the move length from its start. A remainder of at least half the move length becomes a shorter last move; a shorter one is added to the last move. A segment shorter than the move length is a single move. Splitting on the beat of the music comes later. |
| **Player** | A student taking part in a round. A round has 1 to 4 players, numbered from player 1. |
| **Player count** | How many players a round has: from 1 to 4, as the teacher chooses before the round. One webcam films at most four students side by side. |
| **Player slot** | How a player is identified in the camera frame: a zone or a bib colour. Each player has their own player slot, distinct from the others. |
| **Player identification** | How the players of a round are told apart, the same way for all of them: **by zone** (the default) or **by bib colour**, chosen by the teacher before the round. By bib colour, the teacher gives each player a different bib colour. |
| **Players' view** | The camera image mirrored left to right: what the players see of themselves on the projector. The camera faces the players, so a player's left is the left of the players' view and the right of the camera image. Positions in the players' view are measured as a share of the frame width from the players' left. |
| **Frame aspect** | The width of the camera frames over their height. Keypoint x runs from 0 to it. |
| **Zone** | The player slot of a player identified by where they stand: one of as many equal vertical columns of the players' view as there are players, numbered from the players' left. Player *n* dances in zone *n*: with two players the zones are left and right, with three left, centre and right, with four four columns. With one player the whole frame is the zone. The outer zones reach beyond the edges of the frame, so that everyone in view is in a zone. A zone includes its left edge and excludes its right edge. |
| **Body centre** | Where a person stands, for zones: the mean of their reliable shoulders and hips, which move less than the arms and legs while dancing, or the centre of their body box when none of them is reliable. |
| **Zone margin** | How far past the boundary between two zones a player's body centre may go before they change zone, as a share of the frame width (0.04 by default, at most 0.1). It keeps a player who dances on a boundary from flickering between two player slots. |
| **Bib colour** | The colour of the PE bib a player wears over their clothes, one of the **bib palette**: red, orange, yellow, green or blue. |
| **Hue** | Which colour a pixel shows, whatever its brightness: an angle in [0°, 360°), red at 0°, yellow at 60°, green at 120°, blue at 240°. Two hues are at most 180° apart, the short way round. Scaling a pixel's brightness, as gym lights and the camera's exposure do, keeps its hue. |
| **Bib palette** | The hue each bib colour shows on camera (red 355°, orange 25°, yellow 58°, green 135°, blue 220° by default), and the **hue tolerance** (30° by default, at most 90°): how far from it a torso colour may lie and still be that bib colour. |
| **Torso sample area** | The part of a person's torso whose pixels give their torso colour: the quadrilateral of their shoulders and hips, keeping its middle half across, away from the arms and the background, and from 15 % to 85 % of the way down, away from the neck and the belt. It needs all four keypoints reliable and a torso at least 6 pixels across and down. |
| **Colourful pixel** | A pixel whose hue can be trusted: not too dark (its brightest channel at least 32 of 255), not washed out (its darkest channel at most 235), with a **chroma** (brightest minus darkest channel) of at least 20 and a **saturation** (chroma over brightest channel) of at least 0.3. Grey, white and black clothes, shadows and glare have no colourful pixels. |
| **Torso colour** | The colour a person's torso shows on camera, sampled from a camera frame in memory on the pose estimation thread: the median hue (taken round the circle) and the median saturation of the colourful pixels of the torso sample area. A person has none when fewer than 12 of the pixels sampled, or fewer than 40 % of them, are colourful: no bib, a white shirt, a hidden torso. Only the torso colour leaves the pose estimation thread, never a pixel. |
| **Bib reading** | Which player's bib colour a torso colour shows in one frame, with a confidence in (0, 1]. With *d* the hue distance to the nearest bib colour of the round and *d′* the distance to the next nearest (none with one player), the confidence is the lower of 1 − *d* / tolerance and (*d′* − *d*) / tolerance, times the saturation over 0.5 (at most 1). There is no reading when it is not above 0: the hue is too far from every bib colour, halfway between two of them, or there is no torso colour. Only the bib colours of the round count. |
| **Live track** | A person followed from one camera frame to the next during a round with player identification by bib colour. A person is matched to the live track whose body centre, moved on at the track's own velocity, is nearest, within the match distance (0.5 body sizes, plus 2 body sizes per second since the track was last seen), nearest first; a bib reading of another player than the one the track recognised counts as one body size, times its confidence, farther, so that two players crossing keep their tracks. A person matched to no track starts one. A track not seen for the **live track memory** (1 s) is forgotten. |
| **Colour evidence** | How strongly a live track's bib readings point to each player, in [0, 1]. Each reading moves the evidence towards 1 for the player read and towards 0 for the others, by its confidence times the larger of 1 / *n*, for the track's *n*-th reading, and 1 − 2^(−Δt / 0.3 s), for Δt since the track was last seen. A frame without a reading leaves the evidence as it is: a turned or hidden torso keeps the track's player. |
| **Recognised bib** | The player a live track is sure of. A track recognises a player once their colour evidence reaches 0.5 and leads every other player's by 0.2, and keeps them until it falls below 0.25 or another player is recognised instead. A single misread frame never changes the player, and nor does a player whose bib is briefly hidden. |
| **Zone fallback** | By bib colour, a player whose bib no live track recognises is assigned by zone, as if players were identified by zone, among the people whose live track recognises no bib: a student without a bib, or whose bib the camera cannot read, still dances in their zone. |
| **Camera** | The webcam that films the players. It delivers frames one after another, as fast as it can, at its **capture format** (720p at 30 fps when it can, otherwise the closest it offers). A frame that is not taken in time is gone: the camera never waits for the app. |
| **Monotonic instant** | A point on a clock that never goes backwards, measured from that clock's start. It is not the time of day. Camera frames and the playback reports of the UI are stamped on the same monotonic clock, so that they can be compared. |
| **Capture instant** | The monotonic instant at which a camera frame reached the app. |
| **Camera stall** | The camera has delivered no frame for longer than the **stall timeout** (1 s by default). A stalled camera may recover; a disconnected one does not. |
| **Frame dropping** | While the pose estimator is busy, each new camera frame replaces the one waiting for it, which is dropped and never queued. The pose estimator always gets the newest frame: latency matters more than completeness. |
| **Playback clock** | Tells the timestamp of the reference video that was playing at a monotonic instant. The UI owns playback and reports its position when the video starts, pauses or seeks, and regularly while it plays; each report pairs a timestamp with the monotonic instant it reached the app. Between reports the video advances in real time. |
| **Playback span** | A stretch of uninterrupted playback, from a play or a seek to the next pause, seek or stop. The playback clock knows timestamps only inside the current span: a camera frame taken before a seek or after a pause has no timestamp, and is never scored. |
| **Live poses** | The poses the pose estimator found in one camera frame, with its capture instant and, when it falls inside the playback span, the timestamp at that instant, and, by bib colour, each person's torso colour. They are not yet assigned to players. |
| **Capture-to-pose latency** | How long after a camera frame's capture instant its live poses reach the round: the time to wait for the pose estimator, estimate and deliver them. About 20–50 ms on a school laptop; much more in an unoptimized build. Developers can show it on the round screen (the developer overlay). |
| **Pose watermark** | The timestamp of the latest camera frame whose live poses reached the round, whether anyone was in view or not. Live poses reach the round in capture order, so once the pose watermark passes a timestamp, no pose captured before it can still come. A seek starts it again. |
| **Judging delay** | How long a move waits to be judged after the playback passes the end of its lag-tolerance window, so that the poses captured inside the window that are still in the live pose pipeline count: until the pose watermark passes the end of the window too, at most the **maximum judging delay** (1 s) of playback, so that a stalled or failed camera never holds judging back. When the video ends, the round likewise waits for a frame captured after the end, at most the maximum judging delay. |
| **Player assignment** | Which person in the live poses is which player, frame by frame, as the player identification says. **By bib colour**, a player is the person of the live track that recognised their bib, when that track is seen in the frame (of two such tracks, the one with more colour evidence); a player whose recognised track is not seen has no pose in that frame, until the track is forgotten; the other players get a zone fallback. **By zone**: a person whose body box has an area is in the zone of their body centre. Within the zone margin of a boundary, a person goes to the zone, of the two, whose player was last seen nearest them, if that player was last seen within the zone margin of them: a player dancing on a boundary keeps their zone until they cross it by more than the margin, and someone near a boundary is not pulled in by a player last seen far away. Where a player was last seen is forgotten once another player is seen within the zone margin of it, since the player walked into the other zone. Among the people in a zone, the most prominent person is the player. Everyone else in view is no player: drawn, never scored. A player with nobody in their zone has no pose in that frame, so their moves are judged without it and end up as a MISS while they are away. With one player, the player is the most prominent person in view. |
| **Player pose** | A player's pose seen by the camera, with the timestamp of the reference video that was playing when the camera frame was taken. |
| **Lag tolerance** | The time window during which a player's pose may still match the reference, because imitating always comes slightly late. A reference pose at timestamp *r* may be matched by a player pose at any timestamp from *r* to *r* + lag tolerance, both included. It lasts 500 ms by default, and at most 2 s. |
| **Comparable angle** | A joint angle or limb orientation known in both the reference pose and the player's pose. Only comparable angles are compared. |
| **Mismatch angle** | The gap between a reference angle and a player's angle at which they no longer match at all, in (0°, 180°] (90° by default). Smaller gaps match linearly more: no gap is a full match, half the mismatch angle is a half match. The gap is always the short way round, so 179° and −179° are 2° apart. |
| **Similarity weights** | How much each joint angle and limb orientation counts in a pose similarity. Limb orientations count more than joint angles, and arms more than legs; the shoulder and hip joint angles, measured against the torso, count least. A weight may be zero, but not every weight. |
| **Angle confidence** | How far a measured angle can be trusted: the lowest confidence among the keypoints it needs, the torso's included for a limb orientation. When comparing two poses, a comparable angle uses the lower of its two angle confidences. |
| **Pose similarity** | A score in [0, 1] comparing a player's joint angles with the reference ones, mirrored when players copy the reference like a mirror: the mean match of the comparable angles, each weighted by its similarity weight and angle confidence. 1 is a perfect match. When no angle is comparable (or every comparable angle weighs zero), there is no pose similarity: "cannot tell" is never reported as a score. |
| **Move similarity** | How well a player performed a move, in [0, 1]: for each reference pose in the move, the best pose similarity with a player pose in its lag-tolerance window, averaged over the move's reference poses. A reference pose that no player pose can be compared with (none in the window, or no comparable joints) counts as 0, never as a match. A move without any reference pose (only gaps) has no move similarity and is not judged. |
| **Judgement** | The verdict on one move for one player: PERFECT, GOOD, OK or MISS. |
| **Judgement thresholds** | The minimum move similarity for PERFECT, GOOD and OK, in strictly decreasing order, the OK one above 0 (0.9, 0.75 and 0.5 by default). Below the OK threshold a move is a MISS. |
| **Points** | What a judgement adds to the score: 100 for PERFECT, 70 for GOOD, 40 for OK and 0 for MISS. |
| **Score** | The points a player has accumulated in a round. |
| **Streak** | The number of consecutive moves judged GOOD or better. An OK or a MISS breaks it; a move that is not judged leaves it as it is. |
| **Scorecard** | A player's score, current streak and best streak in a round. Moves are recorded on it in timeline order, each at most once. Each player of a round has their own. |
| **Round** | One play-through of a choreography by its players, from countdown to results. Each player has their own pose buffer and scorecard, and every move is judged for each player, from player 1 on. A round needs at least one dance segment: with nothing to dance, it refuses to start. |
| **Round settings** | How a round judges: the countdown duration, the move length, the lag tolerance and judgement thresholds, how poses are compared, and the reference mirroring, taken from the cast. |
| **Reference mirroring** | Whether players copy the reference dancer **as is** (the dancer's left is the players' left: "use the same arm as the dancer") or **like a mirror** (the dancer's left is the players' right: "move the arm you see on your side of the screen"). Mirrored, the reference is mirrored before comparing. It belongs to the cast: the teacher chooses it once per reference video, it holds for every round of that video and is kept in the choreography store. The UI calls it the mirror (*Specchio*), on or off. A new cast is mirrored: see *Default reference mirroring*. |
| **Default reference mirroring** | Like a mirror, for every reference video. Players facing a projected dancer who faces them copy what they see on their side of the screen, which is a mirror image; dance-game coaches are choreographed mirrored for that reason, and the target videos show the dancer from the front. Nothing in the poses tells a dancer who means to be mirrored from one who means to be copied as is (some tutorials): that is the choreographer's intent, so the teacher switches it. A dancer seen from the back fits neither (the reference would have to be flipped without swapping sides), so the facing direction would not pick between the two either. |
| **Countdown** | The seconds before playback starts, announced one by one, so that players can get into position. It lasts the **countdown duration** (3 s by default, from 0 to 10 s). |
| **Playback report** | What the UI tells the engine each time the reference video starts or resumes playing, pauses, is sought, reaches a new time while playing, or ends, with the playback time at that moment. The engine stamps it with the monotonic instant it arrived, and feeds it to the playback clock and the round. |
| **Playback time** | The timestamp of the reference video that the UI is playing, as it reports it. The UI owns playback; the round follows the playback time and never reads a clock. |
| **Round phase** | Where a round is in its lifecycle: countdown, playing, paused, finished or stopped. Only a playing round takes the playback time into account. A playing round takes player poses; a paused one still takes those captured before the pause, which come out of the live pose pipeline after it. |
| **Seek** | A jump of the playback time made by the teacher, backwards or forwards. Moves fully played before the seek are judged at once. Moves it jumps over or into are skipped. Moves already judged stay judged and are never judged again, even when played again. |
| **Skipped move** | A move that a seek jumped over or into before it was fully played. It is not judged for any player, so it leaves the scores and the streaks as they are. |
| **Results** | The final scorecards of a finished round, one per player, shown once every move has been judged or skipped. A stopped round has scorecards but no results. |
| **Ranking** | The players of the results ordered by score, best first. Equal scores share a place (1, 1, 3), player 1 first among them. |
| **Round event** | What a round tells the UI: countdown ticks, the end of the countdown, each move judged for each player with that player's updated scorecard, each skipped move, pause and resume, and the end of the round with every player's scorecard. |
| **Judgement emoji** | How the UI shows a judgement on the projector: a big emoji picked at random among those of its level, never the same one twice in a row for a player. A MISS is shown with gentle irony about the move, never about the player. The emoji of each level are listed in one module of the UI (`src/feedback/emoji.ts`). |
| **Miss run** | The moves a player missed in a row, counted by the UI. Any other judgement ends it; a skipped move leaves it as it is. When it reaches the **miss run length** (3 by default), the UI shows the miss run emoji 💩 instead of a miss emoji, and the miss run starts again from zero. |

## Bounded contexts

```
                 ┌──────────────────────┐
                 │  body (shared kernel)│  Keypoint, Pose, JointAngles, Mirroring,
                 │                      │  BodyBox, Frame, PoseEstimator port
                 └──────────┬───────────┘
          ┌─────────────────┼──────────────────┐
          ▼                 ▼                  ▼
┌──────────────────┐ ┌──────────────┐ ┌──────────────────┐
│  choreography    │ │   scoring    │ │     session      │
│ ReferenceVideo   │ │ PoseSimilar. │ │ Round, Player,   │
│ PersonTrack, Cast│ │ LagTolerance │ │ Zone, BibColour  │
│ ReferenceDancer  │ │ Judgement    │ │ lifecycle        │
│ Choreography     │ │              │ │                  │
│ DanceSegment,Move│ │ Score,Streak │ │                  │
└────────┬─────────┘ └──────────────┘ └────────┬─────────┘
         │ ports                                │ ports
         ▼                                      ▼
┌─────────────────────────────────────────────────────────┐
│ media (infrastructure adapters)                         │
│ VideoSource (yt-dlp), FrameDecoder (ffmpeg),            │
│ Camera, PoseEstimator (ONNX Runtime, YOLOX + RTMPose)   │
├─────────────────────────────────────────────────────────┤
│ storage (infrastructure adapters)                       │
│ ChoreographyStore (versioned JSON files of casts)       │
└─────────────────────────────────────────────────────────┘
```

- **body** is a shared kernel: small, stable and pure. Changing it affects every context. It also holds frames and the `PoseEstimator` port, because reference videos (choreography) and the live camera (session) both need them, and the body box and the most prominent person, which choreography (body size, person tracking) and session (player assignment) both use.
- **choreography** turns a reference video into a cast, and the cast's reference dancer into a choreography. It defines the `VideoSource`, `FrameDecoder` and `ChoreographyStore` ports and uses the `PoseEstimator` port of the shared kernel.
- **scoring** is pure domain logic. It knows nothing about cameras or videos. It reads the choreography and its moves (the timeline of what must be danced) and judges player poses against them. The similarity of two poses is passed in, so that judging does not depend on how it is computed.
- **session** coordinates a round: it feeds live poses and the playback time into scoring and emits events to the UI. It defines the `Camera` and `MonotonicClock` ports, and the playback clock that gives live poses their timestamps.
- **media** holds the adapters that implement the ports. Only this layer talks to ONNX Runtime, ffmpeg, yt-dlp and the camera.
- **storage** holds the adapter of the choreography store. Only this layer reads and writes cast files.

## Invariants (initial list)

- Keypoint coordinates are finite, and confidence lies in [0, 1].
- A pose has exactly one keypoint per landmark.
- Angles are finite and lie in (−180°, 180°].
- A choreography's timestamps strictly increase and lie within the video duration.
- A choreography holds at least one pose.
- A person track holds at least one pose, in strictly increasing timestamp order.
- A cast has at least one candidate, with distinct track ids; every pose of its person tracks lies on its timeline; its reference dancer is one of its candidates; it always has a reference mirroring.
- A round compares poses with the reference mirroring of the cast it was started from.
- Dance segments are in timeline order, do not overlap or touch, and lie inside the video duration.
- A dance trim's start comes before its end.
- A move belongs to exactly one dance segment.
- A player is judged at most once per move.
- A round has at least one dance segment of its own choreography's video.
- A round finishes or is stopped at most once, and then takes no more input.
- A round has 1 to 4 players, and their player slots are distinct: by zone, player *n* has zone *n*; by bib colour, every player has a bib colour of their own.
- A player assignment gives each player at most one person, and each person at most one player.
