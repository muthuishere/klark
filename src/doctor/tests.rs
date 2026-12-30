use std::cell::RefCell;
use std::net::SocketAddr;

use super::*;

const NONE: PrivacyGrants = PrivacyGrants {
    screen_recording: false,
    accessibility: false,
    full_disk_access: false,
};
const ALL: PrivacyGrants = PrivacyGrants {
    screen_recording: true,
    accessibility: true,
    full_disk_access: true,
};
const QUICK: Timing = Timing {
    recheck: Duration::from_millis(20),
    idle: Duration::from_secs(20),
    farewell: Duration::from_secs(5),
};

/// Runs the server on this thread and `client` on another; the client gets the address.
fn serve(
    timing: Timing,
    check: impl FnMut() -> io::Result<PrivacyGrants>,
    open: impl FnMut(PrivacyPermission) -> io::Result<()>,
    client: impl FnOnce(SocketAddr) + Send,
) -> (Outcome, PrivacyGrants) {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let address = listener.local_addr().unwrap();
    std::thread::scope(|scope| {
        scope.spawn(move || client(address));
        let served = FixServer {
            token: "secret".into(),
            binary: Path::new("/x/<klark>"),
            grants: NONE,
            timing,
            check,
            open,
        }
        .serve(&listener);
        // A client still asking must see a closed port, not wait for an answer.
        drop(listener);
        served
    })
}

fn request_as(address: SocketAddr, host: &str, method: &str, path: &str) -> String {
    let mut stream = TcpStream::connect(address).unwrap();
    write!(stream, "{method} {path} HTTP/1.1\r\nHost: {host}\r\n\r\n").unwrap();
    let mut answer = String::new();
    stream.read_to_string(&mut answer).unwrap();
    answer
}

fn request(address: SocketAddr, method: &str, path: &str) -> String {
    request_as(address, &address.to_string(), method, path)
}

#[test]
fn page_button_and_grants_then_the_server_ends() {
    let opened = RefCell::new(Vec::new());
    let (outcome, grants) = serve(
        QUICK,
        || {
            Ok(match opened.borrow().len() {
                0 => NONE,
                1 => PrivacyGrants {
                    screen_recording: true,
                    ..NONE
                },
                2 => PrivacyGrants {
                    full_disk_access: false,
                    ..ALL
                },
                _ => ALL,
            })
        },
        |permission| {
            opened.borrow_mut().push(permission);
            Ok(())
        },
        |address| {
            let page = request(address, "GET", "/secret/");
            assert!(page.starts_with("HTTP/1.1 200"), "{page}");
            assert!(page.contains("/x/&lt;klark&gt;"));
            assert!(page.contains("data-id=\"screen-recording\""));
            assert!(page.contains("data-id=\"accessibility\""));
            assert!(page.contains("data-id=\"full-disk-access\""));
            let state = request(address, "GET", "/secret/state");
            assert!(state.contains("\"all_granted\":false"), "{state}");
            for permission in ["screen-recording", "accessibility", "full-disk-access"] {
                let path = format!("/secret/open/{permission}");
                assert!(request(address, "POST", &path).starts_with("HTTP/1.1 200"));
            }
            // The page hears "all good" before the server ends.
            loop {
                let state = request(address, "GET", "/secret/state");
                if state.contains("\"all_granted\":true") {
                    break;
                }
                std::thread::sleep(Duration::from_millis(5));
            }
        },
    );
    assert_eq!((outcome, grants), (Outcome::AllGranted, ALL));
    assert_eq!(
        *opened.borrow(),
        [
            PrivacyPermission::ScreenRecording,
            PrivacyPermission::Accessibility,
            PrivacyPermission::FullDiskAccess
        ]
    );
}

#[test]
fn polling_alone_does_not_keep_the_server_alive() {
    let timing = Timing {
        idle: Duration::from_millis(300),
        ..QUICK
    };
    let started = Instant::now();
    let (outcome, _) = serve(
        timing,
        || Ok(NONE),
        |_| Ok(()),
        |address| {
            // The server may end between two polls, so errors end the loop.
            while let Ok(mut stream) = TcpStream::connect(address) {
                stream
                    .set_read_timeout(Some(Duration::from_secs(1)))
                    .unwrap();
                let _ = write!(
                    stream,
                    "GET /secret/state HTTP/1.1\r\nHost: {address}\r\n\r\n"
                );
                let mut answer = String::new();
                if stream.read_to_string(&mut answer).is_err() || answer.is_empty() {
                    break;
                }
                if started.elapsed() > Duration::from_secs(10) {
                    break;
                }
                std::thread::sleep(Duration::from_millis(20));
            }
        },
    );
    assert_eq!(outcome, Outcome::Idle);
    assert!(started.elapsed() < Duration::from_secs(10));
}

#[test]
fn a_check_that_keeps_failing_ends_the_server() {
    let mut checks = 0;
    let (outcome, _) = serve(
        QUICK,
        || {
            checks += 1;
            Err(io::Error::other("no answer"))
        },
        |_| Ok(()),
        |_| {},
    );
    assert_eq!(outcome, Outcome::Broken("no answer".into()));
    assert_eq!(checks, Timing::MAX_FAILED_CHECKS);
}

#[test]
fn only_the_page_itself_reaches_the_buttons() {
    // Refused requests are no activity, so the client says when it is done.
    let timing = Timing {
        farewell: Duration::ZERO,
        ..QUICK
    };
    let done = std::sync::atomic::AtomicBool::new(false);
    let mut opened = 0;
    serve(
        timing,
        || {
            Ok(if done.load(std::sync::atomic::Ordering::Relaxed) {
                ALL
            } else {
                NONE
            })
        },
        |_| {
            opened += 1;
            Ok(())
        },
        |address| {
            let path = "/secret/open/accessibility";
            for answer in [
                request(address, "POST", "/wrong/open/accessibility"),
                request(address, "POST", "/secret/open/everything"),
                request(address, "GET", path),
                request_as(address, "evil.example", "POST", path),
                request(address, "GET", "/"),
            ] {
                assert!(answer.starts_with("HTTP/1.1 404"), "{answer}");
            }
            done.store(true, std::sync::atomic::Ordering::Relaxed);
        },
    );
    assert_eq!(opened, 0);
}

#[test]
fn messages_name_what_is_missing() {
    assert_eq!(
        missing_names(NONE),
        "Screen Recording, Accessibility, Full Disk Access"
    );
    assert_eq!(
        missing_names(PrivacyGrants {
            accessibility: false,
            ..ALL
        }),
        "Accessibility"
    );
    assert_eq!(
        all_good(),
        "klark doctor: all good (Screen Recording, Accessibility, Full Disk Access)"
    );
    assert_eq!(Timing::DEFAULT.idle, Duration::from_secs(240));
}

#[test]
fn unknown_options_are_refused() {
    assert_eq!(run(&["--bogus".into()]).unwrap(), 2);
    assert_eq!(run(&[REQUEST_FLAG.into(), "bogus".into()]).unwrap(), 2);
}
