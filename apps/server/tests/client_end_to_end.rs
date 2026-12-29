//! End to end: the app's HTTP adapter (`sharing::ColleaguesClient`) against the real server,
//! started in-process on `127.0.0.1`. Both sides follow ADR 0033, section 6; these tests keep
//! them in agreement: the access key's check symbol, the status codes, the headers and the JSON.

use core::time::Duration;

use body::{Keypoint, Pose};
use choreography::{
    AnalysisKey, AnalysisProfile, Cancellation, Cast, CommunityQuery, FrameRate, ModelIdentity,
    PersonTrack, Sha256Digest, Shared, SharedAnalyses, SharedAnalysesError, SharedAnalysis,
    Timestamp, TrackId, VideoInfo, VideoSourceId, VideoTitle, VideoUrl,
};
use server::ports::KeyLabel;
use server::{Invitation, LocalServer, PublicHost};
use sharing::{
    AccessKey, ColleaguesClient, ConnectError, ServerAddress, ServerHealth, ServerInvitation,
};

fn model(name: &str) -> ModelIdentity {
    ModelIdentity::new(name, Sha256Digest::of(name.as_bytes())).unwrap()
}

/// The analysis profile of the tests, sampled at `fps`.
fn profile_at(fps: f64) -> AnalysisProfile {
    AnalysisProfile::new(
        storage::FORMAT_VERSION,
        1,
        FrameRate::new(fps).unwrap(),
        model("rtmpose-s"),
        model("yolox-tiny"),
    )
    .unwrap()
}

fn profile() -> AnalysisProfile {
    profile_at(10.0)
}

fn pose(shift: f32) -> Pose {
    Pose::from_fn(|landmark| {
        let index = f32::from(u8::try_from(landmark.index()).unwrap());
        Keypoint::from_raw(0.1 + 0.03 * index + shift, 0.2 + 0.04 * index, 0.9).unwrap()
    })
}

/// A shared analysis of the youtube.com video `id`, titled `title`, of [`profile`].
fn analysis(id: &str, title: &str) -> SharedAnalysis {
    let timeline = vec![
        Timestamp::ZERO,
        Timestamp::from_millis(100),
        Timestamp::from_millis(200),
    ];
    let dancer = PersonTrack::new(
        TrackId::new(1),
        timeline
            .iter()
            .zip([0.0, 0.01, 0.02])
            .map(|(timestamp, shift)| (*timestamp, pose(shift)))
            .collect(),
    )
    .unwrap();
    let cast = Cast::new(
        VideoInfo::new(Duration::from_secs(2), FrameRate::new(25.0).unwrap()),
        FrameRate::new(10.0).unwrap(),
        timeline,
        vec![dancer],
    )
    .unwrap()
    .with_video_title(Some(VideoTitle::new(title).unwrap()));
    let url = VideoUrl::parse(&format!("https://www.youtube.com/watch?v={id}")).unwrap();
    SharedAnalysis::of_extraction(profile(), &VideoSourceId::from_url(&url), cast).unwrap()
}

/// A running server, an access key for it, and a client of the app in its own folder.
struct Setup {
    server: LocalServer,
    invitation: Invitation,
    client: ColleaguesClient,
    _server_folder: tempfile::TempDir,
    _client_folder: tempfile::TempDir,
}

impl Setup {
    /// The server with one key, labelled "MG – Liceo X", and a client connected with it.
    fn connected() -> Self {
        let setup = Self::unconnected();
        let connection = setup
            .client
            .connect(setup.local_invitation(&setup.invitation))
            .unwrap();
        assert_eq!(connection.label, "MG – Liceo X");
        setup
    }

    fn unconnected() -> Self {
        let server_folder = tempfile::tempdir().unwrap();
        let client_folder = tempfile::tempdir().unwrap();
        let server = LocalServer::start(server_folder.path()).unwrap();
        let invitation = server.invite("MG – Liceo X").unwrap();
        let (client, problem) = ColleaguesClient::open(client_folder.path());
        assert!(problem.is_none());
        Self {
            server,
            invitation,
            client,
            _server_folder: server_folder,
            _client_folder: client_folder,
        }
    }

    /// `invitation`, for this server's plain-HTTP loopback address: the app accepts `http://`
    /// for this computer only.
    fn local_invitation(&self, invitation: &Invitation) -> ServerInvitation {
        ServerInvitation::new(
            ServerAddress::parse(&self.server.base_url()).unwrap(),
            AccessKey::parse(&invitation.key.written()).unwrap(),
        )
    }
}

fn never() -> Cancellation {
    Cancellation::new()
}

#[test]
fn the_app_accepts_every_invitation_line_keys_create_prints() {
    let folder = tempfile::tempdir().unwrap();
    let server = LocalServer::start(folder.path()).unwrap();
    let host = PublicHost::new("ballaconme.192-0-2-1.sslip.io").unwrap();
    let label = KeyLabel::new("MG – Liceo X").unwrap();
    for _ in 0..200 {
        let invitation = server.admin().create_key(&label, &host).unwrap();
        let parsed = ServerInvitation::parse(&invitation.line).unwrap();
        assert_eq!(parsed.server().host(), "ballaconme.192-0-2-1.sslip.io");
        assert_eq!(parsed.key().header_value(), invitation.key.written());
    }
}

#[test]
fn the_server_and_the_app_agree_on_the_example_key_of_the_adr() {
    let example = "BCM1-7K3MQ-9XD2P-WHT4R-VN8BZ-6YC0F-Q";
    assert_eq!(
        AccessKey::parse(example).unwrap().header_value(),
        server::AccessKey::parse(example).unwrap().written()
    );
    let wrong = "BCM1-7K3MQ-9XD2P-WHT4R-VN8BZ-6YC0F-J";
    assert!(AccessKey::parse(wrong).is_err());
    assert!(server::AccessKey::parse(wrong).is_err());
}

#[test]
fn connects_with_an_invitation_and_reads_the_keys_label() {
    let setup = Setup::unconnected();
    let connection = setup
        .client
        .connect(setup.local_invitation(&setup.invitation))
        .unwrap();
    assert_eq!(connection.label, "MG – Liceo X");
    assert_eq!(connection.health, ServerHealth::Ready);
    assert!(connection.sharing);
}

#[test]
fn shares_an_analysis_once_and_then_finds_it() {
    let setup = Setup::connected();
    let kids = analysis("cK-nxKOJUY8", "Kids group dance");
    assert_eq!(setup.client.share(&kids), Ok(Shared::Stored));
    // HEAD answers 200: already there, nothing sent again.
    assert_eq!(setup.client.share(&kids), Ok(Shared::AlreadyThere));
    let found = setup.client.find(&kids.key(), &never()).unwrap();
    assert_eq!(found, Some(kids.clone()));
    let stored = setup.server.admin().analyses(None, false).unwrap();
    assert_eq!(stored.len(), 1);
    assert_eq!(stored[0].downloads, 1);
}

#[test]
fn a_put_answered_412_is_already_there() {
    let setup = Setup::connected();
    let kids = analysis("cK-nxKOJUY8", "Kids group dance");
    setup.client.share(&kids).unwrap();
    // Hidden, HEAD answers 404, so the client sends a PUT, which the first upload wins.
    setup.server.admin().set_hidden(kids.key(), true).unwrap();
    assert_eq!(setup.client.share(&kids), Ok(Shared::AlreadyThere));
    assert_eq!(setup.client.find(&kids.key(), &never()), Ok(None));
}

#[test]
fn finds_nothing_for_an_analysis_nobody_shared() {
    let setup = Setup::connected();
    let missing = analysis("aEOgKkd-4mM", "Competition final").key();
    assert_eq!(setup.client.find(&missing, &never()), Ok(None));
}

#[test]
fn sends_the_sharing_queue() {
    let setup = Setup::connected();
    let kids = analysis("cK-nxKOJUY8", "Kids group dance");
    assert!(setup.client.queue_analysis(&kids).unwrap());
    let report = setup.client.send_queue();
    assert_eq!((report.sent, report.dropped, report.left), (1, 0, 0));
    assert!(setup.client.find(&kids.key(), &never()).unwrap().is_some());
}

#[test]
fn browses_the_community_library_by_page_search_and_profile() {
    let setup = Setup::connected();
    for (id, title) in [
        ("cK-nxKOJUY8", "Kids group dance"),
        ("aEOgKkd-4mM", "Competition final"),
        ("tF8CtVyh--w", "Ballo di gruppo"),
    ] {
        assert_eq!(setup.client.share(&analysis(id, title)), Ok(Shared::Stored));
    }
    let first = setup
        .client
        .browse(&profile(), &CommunityQuery::new(1, 2).unwrap())
        .unwrap();
    assert_eq!(first.total(), 3);
    assert_eq!(first.entries().len(), 2);
    assert!(first.has_next());
    let second = setup
        .client
        .browse(&profile(), &CommunityQuery::new(2, 2).unwrap())
        .unwrap();
    assert_eq!(second.entries().len(), 1);
    let mut keys: Vec<AnalysisKey> = first
        .entries()
        .iter()
        .chain(second.entries())
        .map(choreography::CommunityEntry::key)
        .collect();
    let in_order = keys.clone();
    keys.sort();
    keys.dedup();
    assert_eq!(keys.len(), 3);
    // All shared today: ties go to the key.
    assert_eq!(in_order, keys);

    let searched = setup
        .client
        .browse(
            &profile(),
            &CommunityQuery::first_page().with_search("BALLÒ"),
        )
        .unwrap();
    assert_eq!(searched.total(), 1);
    assert_eq!(searched.entries()[0].title().as_str(), "Ballo di gruppo");
    assert_eq!(searched.entries()[0].duration(), Duration::from_secs(2));
    assert_eq!(searched.entries()[0].downloads(), 0);

    let other = setup
        .client
        .browse(&profile_at(12.5), &CommunityQuery::first_page())
        .unwrap();
    assert_eq!(other.total(), 0);
}

#[test]
fn a_revoked_key_is_refused() {
    let setup = Setup::connected();
    let kids = analysis("cK-nxKOJUY8", "Kids group dance");
    setup.client.share(&kids).unwrap();
    setup
        .server
        .admin()
        .revoke_key(setup.invitation.id, false)
        .unwrap();
    assert_eq!(
        setup.client.find(&kids.key(), &never()),
        Err(SharedAnalysesError::KeyRefused)
    );
    assert_eq!(
        setup.client.connection().unwrap().health,
        ServerHealth::KeyRefused
    );
}

#[test]
fn an_unknown_key_cannot_connect() {
    let setup = Setup::unconnected();
    let stranger = server::AccessKey::from_random([7; server::RANDOM_SYMBOLS]);
    let invitation = ServerInvitation::new(
        ServerAddress::parse(&setup.server.base_url()).unwrap(),
        AccessKey::parse(&stranger.written()).unwrap(),
    );
    assert!(matches!(
        setup.client.connect(invitation),
        Err(ConnectError::KeyRefused)
    ));
    assert!(setup.client.connection().is_none());
}
