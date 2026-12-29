//! The adapter against a small colleagues' server in-process and a misbehaving listener: hits
//! and misses, uploads and analyses already there, a server down or stalling, a refused key,
//! incompatible, corrupted or oversized analyses, the cool-down and the sharing queue.

mod support;

use core::time::Duration;
use std::cell::RefCell;
use std::fs;
use std::time::Instant;

use choreography::{Cancellation, CommunityQuery, Shared, SharedAnalyses, SharedAnalysesError};
use sharing::{
    ACCESS_FILE, COOL_DOWN, Clock as _, ConnectError, ServerHealth, ServerInvitation, SwitchError,
};
use support::listener::{BadListener, Misbehaviour};
use support::server::{Faults, TestServer};
use support::{
    FakeClock, TempFolder, analysis, analysis_of, client_in, invitation, key, profile,
    profile_of_revision,
};

/// A client of `server` with key 1, connected, in a fresh folder.
fn connected(
    server: &TestServer,
) -> (
    TempFolder,
    std::sync::Arc<FakeClock>,
    sharing::ColleaguesClient,
) {
    let folder = TempFolder::new();
    let clock = FakeClock::new();
    let client = client_in(folder.path(), &clock);
    client.connect(invitation(server.base(), &key(1))).unwrap();
    (folder, clock, client)
}

/// A client connected to `base`, which is no real server, without asking it: the access file is
/// written by connecting to a real server first, then pointed at `base`.
fn pointed_at(
    base: &str,
) -> (
    TempFolder,
    std::sync::Arc<FakeClock>,
    sharing::ColleaguesClient,
) {
    let server = TestServer::start(&key(1), "Anna");
    let folder = TempFolder::new();
    {
        let clock = FakeClock::new();
        client_in(folder.path(), &clock)
            .connect(invitation(server.base(), &key(1)))
            .unwrap();
    }
    let file = folder.path().join(ACCESS_FILE);
    let text = fs::read_to_string(&file)
        .unwrap()
        .replace(server.base(), base);
    fs::write(&file, text).unwrap();
    let clock = FakeClock::new();
    let client = client_in(folder.path(), &clock);
    (folder, clock, client)
}

fn find(
    client: &sharing::ColleaguesClient,
    id: &str,
) -> Result<Option<choreography::SharedAnalysis>, SharedAnalysesError> {
    client.find(
        &profile().key_of(&support::youtube(id)).unwrap(),
        &Cancellation::new(),
    )
}

#[test]
fn connects_with_an_invitation_and_tells_the_label() {
    let server = TestServer::start(&key(1), "MG – Liceo X");
    let folder = TempFolder::new();
    let client = client_in(folder.path(), &FakeClock::new());
    assert_eq!(client.connection(), None);
    assert!(!client.available());
    let connection = client.connect(invitation(server.base(), &key(1))).unwrap();
    assert_eq!(connection.label, "MG – Liceo X");
    assert_eq!(connection.host, server.base().trim_start_matches("http://"));
    assert!(connection.sharing, "sharing is on by default");
    assert_eq!(connection.health, ServerHealth::Ready);
    assert!(client.available());
    assert_eq!(server.requests(), ["GET /v1/status"]);
    // Kept for the next start.
    let again = client_in(folder.path(), &FakeClock::new());
    assert_eq!(again.connection(), Some(connection));
}

#[test]
fn keeps_nothing_when_the_server_refuses_the_key() {
    let server = TestServer::start(&key(1), "Anna");
    let folder = TempFolder::new();
    let client = client_in(folder.path(), &FakeClock::new());
    let refused = client.connect(invitation(server.base(), &key(2)));
    assert!(
        matches!(refused, Err(ConnectError::KeyRefused)),
        "{refused:?}"
    );
    assert_eq!(client.connection(), None);
    assert!(!folder.path().join(ACCESS_FILE).exists());
}

#[test]
fn tells_a_server_that_cannot_be_reached_quickly() {
    let base = {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        format!("http://{}", listener.local_addr().unwrap())
    };
    let folder = TempFolder::new();
    let client = client_in(folder.path(), &FakeClock::new());
    let started = Instant::now();
    let down = client.connect(invitation(&base, &key(1)));
    assert!(
        matches!(down, Err(ConnectError::Unreachable(_))),
        "{down:?}"
    );
    assert!(started.elapsed() < Duration::from_secs(5));
    assert_eq!(client.connection(), None);
}

#[test]
fn tells_an_address_that_is_no_colleagues_server() {
    for answer in [
        b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n".to_vec(),
        b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\n\r\nhello".to_vec(),
        b"HTTP/1.1 200 OK\r\nContent-Length: 12\r\n\r\n{\"label\":\"\"}".to_vec(),
    ] {
        let listener = BadListener::start(Misbehaviour::Answers(answer));
        let folder = TempFolder::new();
        let client = client_in(folder.path(), &FakeClock::new());
        let error = client.connect(invitation(listener.base(), &key(1)));
        assert!(
            matches!(error, Err(ConnectError::NotAServer(_))),
            "{error:?}"
        );
    }
    let garbage = BadListener::start(Misbehaviour::Answers(b"garbage\r\n\r\n".to_vec()));
    let folder = TempFolder::new();
    let client = client_in(folder.path(), &FakeClock::new());
    assert!(matches!(
        client.connect(invitation(garbage.base(), &key(1))),
        Err(ConnectError::Unreachable(_))
    ));
}

#[test]
fn never_puts_the_key_in_an_error() {
    let server = TestServer::start(&key(1), "Anna");
    let folder = TempFolder::new();
    let client = client_in(folder.path(), &FakeClock::new());
    let error = client
        .connect(invitation(server.base(), &key(2)))
        .unwrap_err();
    let text = format!("{error} {error:?} {client:?}");
    assert!(!text.contains(&key(2).header_value()[4..9]), "{text}");
}

#[test]
fn finds_nothing_for_a_video_nobody_shared() {
    let server = TestServer::start(&key(1), "Anna");
    let (_folder, _clock, client) = connected(&server);
    assert_eq!(find(&client, "cK-nxKOJUY8"), Ok(None));
    assert!(client.available(), "a miss is no failure");
}

#[test]
fn downloads_a_shared_analysis_telling_its_progress() {
    let server = TestServer::start(&key(1), "Anna");
    let (_folder, _clock, client) = connected(&server);
    let shared = analysis("cK-nxKOJUY8");
    assert_eq!(client.share(&shared), Ok(Shared::Stored));
    let heard = RefCell::new(Vec::new());
    let found = client
        .find_reporting(&shared.key(), &Cancellation::new(), &|bytes, total| {
            heard.borrow_mut().push((bytes, total));
        })
        .unwrap();
    assert_eq!(found, Some(shared.clone()));
    let size = server.stored(shared.key()).unwrap().len() as u64;
    let heard = heard.into_inner();
    assert_eq!(heard.first(), Some(&(0, Some(size))));
    assert_eq!(heard.last(), Some(&(size, Some(size))));
    assert_eq!(server.downloads(shared.key()), 1);
}

#[test]
fn shares_an_analysis_once_and_tells_when_it_is_already_there() {
    let server = TestServer::start(&key(1), "Anna");
    let (_folder, _clock, client) = connected(&server);
    let shared = analysis("cK-nxKOJUY8");
    assert_eq!(client.share(&shared), Ok(Shared::Stored));
    assert_eq!(client.share(&shared), Ok(Shared::AlreadyThere));
    let key = shared.key();
    assert_eq!(
        server.requests()[1..],
        [
            format!("HEAD /v1/analyses/{key}"),
            format!("PUT /v1/analyses/{key}"),
            format!("HEAD /v1/analyses/{key}"),
        ]
    );
}

#[test]
fn the_first_upload_wins_when_another_lands_meanwhile() {
    let server = TestServer::start(&key(1), "Anna");
    let (_folder, _clock, client) = connected(&server);
    let shared = analysis("cK-nxKOJUY8");
    client.share(&shared).unwrap();
    let first = server.stored(shared.key());
    server.set_faults(Faults {
        head_misses: true,
        ..Faults::default()
    });
    // HEAD says it is not there, PUT finds it is: 412, already there.
    assert_eq!(client.share(&shared), Ok(Shared::AlreadyThere));
    assert_eq!(server.stored(shared.key()), first);
}

#[test]
fn tells_an_analysis_the_server_refuses_for_good() {
    let server = TestServer::start(&key(1), "Anna");
    let (_folder, _clock, client) = connected(&server);
    server.set_faults(Faults {
        put_status: Some(422),
        ..Faults::default()
    });
    assert_eq!(
        client.share(&analysis("cK-nxKOJUY8")),
        Err(SharedAnalysesError::Refused("planted".into()))
    );
    assert!(
        client.available(),
        "a refused analysis is no failure of the server"
    );
}

#[test]
fn tells_a_refused_key_and_leaves_the_server_alone() {
    let server = TestServer::start(&key(1), "Anna");
    let (folder, clock, _client) = connected(&server);
    // Another teacher's computer with the key the product owner revoked: the access file of
    // this one, with another key.
    let file = folder.path().join(ACCESS_FILE);
    let text = fs::read_to_string(&file)
        .unwrap()
        .replace(&key(1).header_value(), &key(2).header_value());
    fs::write(&file, text).unwrap();
    let client = client_in(folder.path(), &clock);
    assert_eq!(
        find(&client, "cK-nxKOJUY8"),
        Err(SharedAnalysesError::KeyRefused)
    );
    assert_eq!(
        client.connection().unwrap().health,
        ServerHealth::KeyRefused
    );
    assert!(!client.available());
    let asked = server.requests().len();
    assert!(matches!(
        find(&client, "cK-nxKOJUY8"),
        Err(SharedAnalysesError::Unreachable(_))
    ));
    assert_eq!(
        server.requests().len(),
        asked,
        "not asked during the cool-down"
    );
    // A new invitation fixes it at once.
    client.connect(invitation(server.base(), &key(1))).unwrap();
    assert_eq!(client.connection().unwrap().health, ServerHealth::Ready);
    assert_eq!(find(&client, "cK-nxKOJUY8"), Ok(None));
}

#[test]
fn falls_back_on_a_server_error_and_cools_down_for_ten_minutes() {
    let server = TestServer::start(&key(1), "Anna");
    let (_folder, clock, client) = connected(&server);
    server.set_faults(Faults {
        status: Some(503),
        ..Faults::default()
    });
    assert!(matches!(
        find(&client, "cK-nxKOJUY8"),
        Err(SharedAnalysesError::Unreachable(_))
    ));
    assert_eq!(
        client.connection().unwrap().health,
        ServerHealth::Unreachable
    );
    assert!(!client.available());
    server.set_faults(Faults::default());
    let asked = server.requests().len();
    clock.advance(COOL_DOWN.checked_sub(Duration::from_secs(1)).unwrap());
    assert!(find(&client, "cK-nxKOJUY8").is_err());
    assert_eq!(server.requests().len(), asked);
    clock.advance(Duration::from_secs(1));
    assert!(client.available());
    assert_eq!(find(&client, "cK-nxKOJUY8"), Ok(None));
    assert_eq!(client.connection().unwrap().health, ServerHealth::Ready);
}

#[test]
fn falls_back_when_the_server_is_down() {
    let (_folder, _clock, client) = {
        let base = {
            let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            format!("http://{}", listener.local_addr().unwrap())
        };
        pointed_at(&base)
    };
    let started = Instant::now();
    assert!(matches!(
        find(&client, "cK-nxKOJUY8"),
        Err(SharedAnalysesError::Unreachable(_))
    ));
    assert!(started.elapsed() < Duration::from_secs(5));
    assert!(!client.available());
}

#[test]
fn gives_up_on_a_server_that_never_answers() {
    let listener = BadListener::start(Misbehaviour::Silent);
    let (_folder, _clock, client) = pointed_at(listener.base());
    let started = Instant::now();
    assert!(matches!(
        find(&client, "cK-nxKOJUY8"),
        Err(SharedAnalysesError::Unreachable(_))
    ));
    let waited = started.elapsed();
    assert!(waited < Duration::from_secs(3), "{waited:?}");
}

#[test]
fn gives_up_on_a_body_that_stalls() {
    let listener = BadListener::start(Misbehaviour::StallsInBody(
        b"HTTP/1.1 200 OK\r\nContent-Length: 1000\r\nETag: \"sha256-00\"\r\n\r\nabc".to_vec(),
    ));
    let (_folder, _clock, client) = pointed_at(listener.base());
    let started = Instant::now();
    let found = find(&client, "cK-nxKOJUY8");
    assert!(
        matches!(found, Err(SharedAnalysesError::Unreachable(_))),
        "{found:?}"
    );
    assert!(started.elapsed() < Duration::from_secs(3));
}

#[test]
fn falls_back_on_a_connection_cut_or_garbage() {
    for misbehaviour in [
        Misbehaviour::Hangs,
        Misbehaviour::Answers(b"\x16\x03\x01 not http at all\r\n\r\n".to_vec()),
    ] {
        let listener = BadListener::start(misbehaviour);
        let (_folder, _clock, client) = pointed_at(listener.base());
        assert!(matches!(
            find(&client, "cK-nxKOJUY8"),
            Err(SharedAnalysesError::Unreachable(_))
        ));
    }
}

#[test]
fn stops_waiting_at_once_when_the_teacher_cancels() {
    let listener = BadListener::start(Misbehaviour::Silent);
    let (_folder, _clock, client) = pointed_at(listener.base());
    let cancellation = Cancellation::new();
    let started = Instant::now();
    let found = std::thread::scope(|scope| {
        scope.spawn(|| {
            std::thread::sleep(Duration::from_millis(100));
            cancellation.cancel();
        });
        client.find(
            &profile().key_of(&support::youtube("cK-nxKOJUY8")).unwrap(),
            &cancellation,
        )
    });
    assert!(matches!(found, Err(SharedAnalysesError::Unreachable(_))));
    assert!(
        started.elapsed() < Duration::from_millis(350),
        "{:?}",
        started.elapsed()
    );
    assert!(
        client.available(),
        "a cancellation is no failure of the server"
    );
}

#[test]
fn refuses_an_analysis_that_does_not_match_its_etag() {
    let server = TestServer::start(&key(1), "Anna");
    let (_folder, _clock, client) = connected(&server);
    let shared = analysis("cK-nxKOJUY8");
    client.share(&shared).unwrap();
    server.set_faults(Faults {
        wrong_etag: true,
        ..Faults::default()
    });
    assert!(matches!(
        client.find(&shared.key(), &Cancellation::new()),
        Err(SharedAnalysesError::Invalid(_))
    ));
    assert!(
        !client.available(),
        "an invalid analysis cools the server down"
    );
}

#[test]
fn refuses_a_corrupted_analysis() {
    let server = TestServer::start(&key(1), "Anna");
    let (_folder, _clock, client) = connected(&server);
    let target = profile().key_of(&support::youtube("cK-nxKOJUY8")).unwrap();
    server.plant(target, b"\x1f\x8b not really gzip".to_vec());
    assert!(matches!(
        client.find(&target, &Cancellation::new()),
        Err(SharedAnalysesError::Invalid(_))
    ));
}

#[test]
fn refuses_an_analysis_of_another_profile_or_video_under_the_key() {
    let server = TestServer::start(&key(1), "Anna");
    let target = profile().key_of(&support::youtube("cK-nxKOJUY8")).unwrap();
    for foreign in [
        analysis_of(
            &profile_of_revision(choreography::ANALYSIS_REVISION + 1),
            "cK-nxKOJUY8",
            3,
        ),
        analysis("tF8CtVyh--w"),
    ] {
        let (_folder, _clock, client) = connected(&server);
        server.plant(target, storage::encode_analysis(&foreign).unwrap());
        let found = client.find(&target, &Cancellation::new());
        assert!(
            matches!(found, Err(SharedAnalysesError::Invalid(_))),
            "{found:?}"
        );
    }
}

#[test]
fn refuses_an_oversized_analysis_without_reading_it_all() {
    let announced = BadListener::start(Misbehaviour::StallsInBody(
        b"HTTP/1.1 200 OK\r\nContent-Length: 16777217\r\nETag: \"sha256-00\"\r\n\r\n".to_vec(),
    ));
    let (_folder, _clock, client) = pointed_at(announced.base());
    assert!(matches!(
        find(&client, "cK-nxKOJUY8"),
        Err(SharedAnalysesError::Invalid(_))
    ));
    let flood = BadListener::start(Misbehaviour::Floods(17 * 1024 * 1024));
    let (_folder, _clock, client) = pointed_at(flood.base());
    let found = find(&client, "cK-nxKOJUY8");
    assert!(
        matches!(
            found,
            Err(SharedAnalysesError::Invalid(_) | SharedAnalysesError::Unreachable(_))
        ),
        "{found:?}"
    );
}

#[test]
fn browses_the_community_library_of_its_profile() {
    let server = TestServer::start(&key(1), "Anna");
    let (_folder, _clock, client) = connected(&server);
    client.share(&analysis("cK-nxKOJUY8")).unwrap();
    client.share(&analysis("tF8CtVyh--w")).unwrap();
    client
        .share(&analysis_of(
            &profile_of_revision(choreography::ANALYSIS_REVISION + 1),
            "aEOgKkd-4mM",
            3,
        ))
        .unwrap();
    let page = client
        .browse(&profile(), &CommunityQuery::first_page())
        .unwrap();
    assert_eq!(page.total(), 2, "only this app's profile");
    let sources: Vec<&str> = page
        .entries()
        .iter()
        .map(|entry| entry.source().as_str())
        .collect();
    assert_eq!(
        sources,
        ["youtube:tF8CtVyh--w", "youtube:cK-nxKOJUY8"],
        "the most recent first"
    );
    assert_eq!(page.entries()[0].title().as_str(), "Kids group dance");
    assert_eq!(page.entries()[0].duration(), Duration::from_secs(3));
    let searched = client
        .browse(
            &profile(),
            &CommunityQuery::first_page().with_search("KIDS group"),
        )
        .unwrap();
    assert_eq!(searched.total(), 2);
    let none = client
        .browse(
            &profile(),
            &CommunityQuery::first_page().with_search("salsa"),
        )
        .unwrap();
    assert_eq!(none.total(), 0);
    assert_eq!(none.entries(), []);
    let second = client
        .browse(&profile(), &CommunityQuery::new(2, 1).unwrap())
        .unwrap();
    assert_eq!(second.entries()[0].source().as_str(), "youtube:cK-nxKOJUY8");
}

#[test]
fn refuses_a_page_of_the_community_library_that_makes_no_sense() {
    let body = r#"{"page":1,"per_page":8,"total":1,"entries":[{"key":"00","video_source":"youtube:cK-nxKOJUY8","title":"x","duration_secs":1,"shared_on":"2026-12-12","downloads":1}]}"#;
    let answer = format!(
        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    );
    let listener = BadListener::start(Misbehaviour::Answers(answer.into_bytes()));
    let (_folder, _clock, client) = pointed_at(listener.base());
    assert!(matches!(
        client.browse(&profile(), &CommunityQuery::first_page()),
        Err(SharedAnalysesError::Invalid(_))
    ));
}

#[test]
fn browses_again_during_the_cool_down_when_the_teacher_asks() {
    let server = TestServer::start(&key(1), "Anna");
    let (_folder, _clock, client) = connected(&server);
    client.share(&analysis("cK-nxKOJUY8")).unwrap();
    server.set_faults(Faults {
        status: Some(503),
        ..Faults::default()
    });
    assert!(matches!(
        client.browse(&profile(), &CommunityQuery::first_page()),
        Err(SharedAnalysesError::Unreachable(_))
    ));
    server.set_faults(Faults::default());
    let asked = server.requests().len();
    assert!(matches!(
        client.browse(&profile(), &CommunityQuery::first_page()),
        Err(SharedAnalysesError::Unreachable(_))
    ));
    assert_eq!(server.requests().len(), asked, "left alone meanwhile");
    let page = client
        .browse_now(&profile(), &CommunityQuery::first_page())
        .unwrap();
    assert_eq!(page.total(), 1);
    assert_eq!(server.requests().len(), asked + 1);
    assert_eq!(client.connection().unwrap().health, ServerHealth::Ready);
    assert!(client.available(), "a success ends the cool-down");
}

#[test]
fn browses_now_with_the_failures_of_a_browse() {
    let server = TestServer::start(&key(1), "Anna");
    let (_folder, _clock, client) = connected(&server);
    server.set_faults(Faults {
        status: Some(401),
        ..Faults::default()
    });
    assert_eq!(
        client.browse_now(&profile(), &CommunityQuery::first_page()),
        Err(SharedAnalysesError::KeyRefused)
    );
    assert_eq!(
        client.connection().unwrap().health,
        ServerHealth::KeyRefused
    );
    let folder = TempFolder::new();
    let clock = FakeClock::new();
    let alone = client_in(folder.path(), &clock);
    assert!(matches!(
        alone.browse_now(&profile(), &CommunityQuery::first_page()),
        Err(SharedAnalysesError::Unreachable(_))
    ));
}

#[test]
fn sends_the_queue_and_empties_it() {
    let server = TestServer::start(&key(1), "Anna");
    let (_folder, clock, client) = connected(&server);
    let first = analysis("cK-nxKOJUY8");
    let second = analysis("tF8CtVyh--w");
    assert!(client.queue_analysis(&first).unwrap());
    assert!(client.queue_analysis(&second).unwrap());
    // Another computer shared the second meanwhile.
    server.plant(second.key(), storage::encode_analysis(&second).unwrap());
    let report = client.send_queue();
    assert_eq!(
        report,
        sharing::QueueReport {
            sent: 2,
            dropped: 0,
            left: 0
        }
    );
    assert_eq!(client.queue().entries(clock.wall()), []);
    assert!(server.stored(first.key()).is_some());
    assert_eq!(client.send_queue(), sharing::QueueReport::default());
}

#[test]
fn keeps_the_queue_for_later_when_the_server_fails() {
    let server = TestServer::start(&key(1), "Anna");
    let (folder, clock, client) = connected(&server);
    client.queue_analysis(&analysis("cK-nxKOJUY8")).unwrap();
    client.queue_analysis(&analysis("tF8CtVyh--w")).unwrap();
    server.set_faults(Faults {
        status: Some(500),
        ..Faults::default()
    });
    assert_eq!(
        client.send_queue(),
        sharing::QueueReport {
            sent: 0,
            dropped: 0,
            left: 2
        }
    );
    server.set_faults(Faults::default());
    let asked = server.requests().len();
    assert_eq!(
        client.send_queue().left,
        2,
        "nothing sent during the cool-down"
    );
    assert_eq!(server.requests().len(), asked);
    // The app starts again later: the queue is still there.
    clock.advance(COOL_DOWN);
    let restarted = client_in(folder.path(), &clock);
    assert_eq!(
        restarted.send_queue(),
        sharing::QueueReport {
            sent: 2,
            dropped: 0,
            left: 0
        }
    );
}

#[test]
fn drops_from_the_queue_what_the_server_refuses_for_good() {
    let server = TestServer::start(&key(1), "Anna");
    let (_folder, _clock, client) = connected(&server);
    client.queue_analysis(&analysis("cK-nxKOJUY8")).unwrap();
    server.set_faults(Faults {
        put_status: Some(415),
        ..Faults::default()
    });
    assert_eq!(
        client.send_queue(),
        sharing::QueueReport {
            sent: 0,
            dropped: 1,
            left: 0
        }
    );
    assert!(client.available());
}

#[test]
fn keeps_the_queue_when_the_key_is_refused() {
    let server = TestServer::start(&key(1), "Anna");
    let (_folder, _clock, client) = connected(&server);
    client.queue_analysis(&analysis("cK-nxKOJUY8")).unwrap();
    server.set_faults(Faults {
        status: Some(401),
        ..Faults::default()
    });
    assert_eq!(client.send_queue().left, 1);
    assert_eq!(
        client.connection().unwrap().health,
        ServerHealth::KeyRefused
    );
}

#[test]
fn forgets_queued_analyses_after_fourteen_days() {
    let server = TestServer::start(&key(1), "Anna");
    let (_folder, clock, client) = connected(&server);
    client.queue_analysis(&analysis("cK-nxKOJUY8")).unwrap();
    clock.advance(sharing::MAX_AGE + Duration::from_secs(1));
    assert_eq!(client.send_queue(), sharing::QueueReport::default());
    assert_eq!(server.requests().len(), 1, "only the status of connecting");
}

#[test]
fn queues_nothing_and_empties_the_queue_with_sharing_off() {
    let server = TestServer::start(&key(1), "Anna");
    let (folder, clock, client) = connected(&server);
    client.queue_analysis(&analysis("cK-nxKOJUY8")).unwrap();
    let connection = client.set_sharing(false).unwrap();
    assert!(!connection.sharing);
    assert!(!client.shares());
    assert_eq!(client.queue().entries(clock.wall()), []);
    assert!(!client.queue_analysis(&analysis("tF8CtVyh--w")).unwrap());
    assert_eq!(client.send_queue(), sharing::QueueReport::default());
    // Still downloads with sharing off.
    assert_eq!(find(&client, "cK-nxKOJUY8"), Ok(None));
    // Remembered, and kept when connecting again.
    let again = client_in(folder.path(), &FakeClock::new());
    assert!(!again.connection().unwrap().sharing);
    assert!(
        !again
            .connect(invitation(server.base(), &key(1)))
            .unwrap()
            .sharing
    );
    assert!(again.set_sharing(true).unwrap().sharing);
}

#[test]
fn disconnects_forgetting_the_key_and_the_queue() {
    let server = TestServer::start(&key(1), "Anna");
    let (folder, _clock, client) = connected(&server);
    client.queue_analysis(&analysis("cK-nxKOJUY8")).unwrap();
    client.disconnect().unwrap();
    assert_eq!(client.connection(), None);
    assert!(!folder.path().join(ACCESS_FILE).exists());
    assert!(!client.queue().folder().exists());
    assert!(matches!(
        find(&client, "cK-nxKOJUY8"),
        Err(SharedAnalysesError::Unreachable(_))
    ));
    assert!(matches!(
        client.set_sharing(true),
        Err(SwitchError::NotConnected)
    ));
    client.disconnect().unwrap();
}

#[test]
fn sends_the_queue_in_the_background() {
    let server = TestServer::start(&key(1), "Anna");
    let (_folder, _clock, client) = connected(&server);
    let shared = analysis("cK-nxKOJUY8");
    client.offer_in_background(shared.clone());
    let deadline = Instant::now() + Duration::from_secs(10);
    while server.stored(shared.key()).is_none() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(server.stored(shared.key()).is_some());
}

#[test]
fn reads_a_damaged_access_file_as_no_server() {
    let folder = TempFolder::new();
    fs::write(folder.path().join(ACCESS_FILE), "{").unwrap();
    let (client, problem) = sharing::ColleaguesClient::open(folder.path());
    assert!(matches!(
        problem,
        Some(sharing::AccessFileError::Damaged(_))
    ));
    assert_eq!(client.connection(), None);
}

#[test]
fn reads_an_invitation_with_the_server_s_page_address() {
    let line = format!(
        "https://ballaconme.203-0-113-7.sslip.io/#{}",
        key(4).header_value()
    );
    assert!(ServerInvitation::parse(&line).is_ok());
}
