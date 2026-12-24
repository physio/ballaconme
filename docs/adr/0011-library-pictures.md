# ADR 0011 — Library entries show the published thumbnail, or a skeleton of the signature pose

- **Status:** Accepted
- **Date:** 2026-12-24

## Context

The choreography library (ADR 0008) listed each prepared video by its title, its address and a
line of facts. Teachers recognise a video by its picture far sooner than by its title, and they
found the address meaningless. The library should show a picture of each video and drop the
address.

Constraints:

- The app keeps **pose data only**, never the video: no frame of the video may be stored.
- Once prepared, everything works **offline**: a picture must never be fetched at display time.
- The production CSP allows images from the app and `data:` URLs only (`img-src 'self' data:`);
  the asset protocol serves only the video cache, which must hold nothing but videos.
- Casts stored before this change have no picture, and a video site may publish none.
- `list_choreographies` reads every cast and must stay quick with many entries.

## Decision

1. **The picture is the thumbnail the video site publishes**, downloaded once by yt-dlp
   (`--write-thumbnail`, as `thumbnail.<ext>` in the download folder) with the video. yt-dlp only
   warns when it cannot download it, so the video still comes. No frame is taken from the video.
2. **It is made small and kept with the cast.** After a successful preparation, ffmpeg turns the
   picture into a JPEG fitted into 320×320 pixels (320×180 for a 16:9 video, about 10–20 KiB),
   piped to the app, never written by ffmpeg. The `VideoThumbnail` value object of the
   `choreography` crate checks it: a complete JPEG whose size its frame header gives, at most
   640 pixels a side and 64 KiB. `ChoreographyStore` gains `save_thumbnail` and `load_thumbnail`;
   the JSON store keeps it as `<cast file name>.jpg` next to the cast, replaced in one step, read
   back at most 64 KiB and checked again, and `delete` removes it first (so a failure leaves the
   entry whole). Listing ignores it.
3. **A picture never fails a preparation.** No published thumbnail, a picture ffmpeg cannot read,
   or a JPEG that fails the checks are skipped; a thumbnail that cannot be saved is reported among
   the store problems. Each preparation keeps the thumbnail it got, replacing the stored one, so
   preparing a library entry again fills in a missing thumbnail or follows a new one, and a
   preparation without one keeps the old.
4. **Without a thumbnail, the UI draws the signature pose.** The `choreography` crate chooses it
   (`signature_pose`): the pose of the reference dancer with the arms most open (both wrists'
   distance from the torso centre, in torso lengths) among the eligible poses inside a dance
   segment, or among all when none is inside one. A pose is eligible with at least 12 reliable
   keypoints including both shoulders and hips, a torso of non-zero length, and no wrist farther
   than 2.5 torso lengths (a pose model error). Open arms make a figure that reads as dancing; the
   dance segments keep out intros and title cards. The library entry carries it as keypoints, and
   the UI draws it as an SVG stick figure, so no picture is generated or stored for it. An entry
   with neither shows an empty frame.
5. **Thumbnails come through their own command.** `list_choreographies` carries the signature
   pose (17 keypoints) but no picture; `load_video_thumbnail` answers one entry's thumbnail as a
   `data:image/jpeg;base64,…` URL, or `null`. The UI loads the thumbnails of the listed entries
   together after the list, and shows an empty frame meanwhile. A `data:` URL needs no change to
   the CSP or the asset protocol's scope, and keeps the choreography store folder out of the
   web view's reach.
6. **The address leaves the card.** The card shows the picture, the title (the address only when
   there is no title), the facts and the buttons. A small "copy link" button puts the address on
   the clipboard; when the clipboard refuses, the address shows in a selected, read-only field to
   copy by hand.

## Consequences

- A thumbnail is a picture chosen and published by the video's owner; it is kept on the
  teacher's computer only, never committed or sent anywhere, and deleted with its cast.
- Preparing costs one more small download and an ffmpeg run of a few tens of milliseconds.
- Opening the home screen costs one IPC call per entry, each reading a file of at most 64 KiB.
- A video whose site publishes no thumbnail, and casts stored before this change until they are
  prepared again, show the skeleton instead.
- ffmpeg must read the published format (JPEG, PNG or WebP); a build without WebP support gives
  skeletons for videos that publish only WebP.
