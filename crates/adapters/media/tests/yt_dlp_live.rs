//! Live checks of the yt-dlp video source against the real executable and network.
//!
//! They are ignored by default. Run them by hand with:
//!
//! ```sh
//! BALLACONME_LIVE_URL=<video url> cargo test -p media --test yt_dlp_live -- --ignored
//! ```
//!
//! `yt-dlp` and `ffmpeg` must be on the `PATH`, or set `BALLACONME_YT_DLP` and
//! `BALLACONME_FFMPEG_LOCATION`. The video is downloaded into a temporary folder and deleted.

#![allow(missing_docs)]

use std::path::PathBuf;
use std::{env, fs};

use choreography::{Cancellation, VideoSource, VideoSourceError, VideoUrl};
use media::{PlaybackCache, YtDlpVideoSource};

struct Live {
    source: YtDlpVideoSource,
    root: PathBuf,
    url: VideoUrl,
}

impl Live {
    fn new(name: &str) -> Self {
        let url = env::var("BALLACONME_LIVE_URL").expect("set BALLACONME_LIVE_URL");
        let root = env::temp_dir().join(format!("ballaconme-live-{name}-{}", std::process::id()));
        let executable = env::var_os("BALLACONME_YT_DLP").unwrap_or_else(|| "yt-dlp".into());
        let mut source = YtDlpVideoSource::new(executable, PlaybackCache::new(&root));
        if let Some(location) = env::var_os("BALLACONME_FFMPEG_LOCATION") {
            source = source.with_ffmpeg_location(location);
        }
        Self {
            source,
            root,
            url: VideoUrl::parse(&url).expect("a valid URL"),
        }
    }

    fn leftovers(&self) -> usize {
        fs::read_dir(&self.root).map_or(0, Iterator::count)
    }
}

impl Drop for Live {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

#[test]
#[ignore = "needs yt-dlp, ffmpeg, the network and BALLACONME_LIVE_URL"]
fn downloads_a_real_video_and_deletes_it_when_dropped() {
    let live = Live::new("download");
    let mut reports = 0;
    let video = live
        .source
        .fetch(&live.url, &mut |_| reports += 1, &Cancellation::new())
        .expect("the download succeeds");
    assert!(video.path().is_file());
    assert!(fs::metadata(video.path()).unwrap().len() > 0);
    assert!(reports > 0);
    drop(video);
    assert_eq!(live.leftovers(), 0);
}

#[test]
#[ignore = "needs yt-dlp, ffmpeg, the network and BALLACONME_LIVE_URL"]
fn cancels_a_real_download_and_leaves_nothing_behind() {
    let live = Live::new("cancel");
    let cancellation = Cancellation::new();
    let result = live.source.fetch(
        &live.url,
        &mut |progress| {
            if progress.downloaded_bytes() > 0 {
                cancellation.cancel();
            }
        },
        &cancellation,
    );
    assert_eq!(result.unwrap_err(), VideoSourceError::Cancelled);
    assert_eq!(live.leftovers(), 0);
}
