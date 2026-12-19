//! Two devices in one room on a real Melo Together server.
//!
//! Needs the server built from Melo for Android's `backend/` folder: set
//! `MELO_TOGETHER_BIN` to its path. Skipped otherwise.

use std::net::TcpListener;
use std::process::{Child, Command};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use melo_together::invite::RoomInvite;
use melo_together::{Control, EndReason, Event, Identity, RoomState, RoomTrack, Together};

struct Server(Child);

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn start_server() -> Option<(Server, String)> {
    let bin = std::env::var("MELO_TOGETHER_BIN").ok()?;
    let port = TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let child = Command::new(bin)
        .env("PORT", port.to_string())
        .spawn()
        .expect("the server starts");
    let url = format!("http://127.0.0.1:{port}");
    let deadline = Instant::now() + Duration::from_secs(10);
    while std::net::TcpStream::connect(("127.0.0.1", port)).is_err() {
        assert!(Instant::now() < deadline, "the server never listened");
        std::thread::sleep(Duration::from_millis(50));
    }
    Some((Server(child), url))
}

fn device(name: &str) -> (Together, mpsc::Receiver<Event>) {
    let (tx, rx) = mpsc::channel();
    let together = Together::new(
        Identity {
            device_id: format!("{name}-device"),
            display_name: name.into(),
            avatar_url: None,
        },
        move |e| {
            let _ = tx.send(e);
        },
    );
    (together, rx)
}

/// Waits for a state that passes `test`.
fn wait_for(rx: &mpsc::Receiver<Event>, test: impl Fn(&RoomState) -> bool) -> RoomState {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        match rx.recv_timeout(left) {
            Ok(Event::State(s)) if test(&s) => return *s,
            Ok(_) => {}
            Err(_) => panic!("timed out waiting for the room"),
        }
    }
}

#[test]
fn a_host_and_a_listener_share_a_room() {
    let Some((_server, url)) = start_server() else {
        eprintln!("MELO_TOGETHER_BIN not set; skipped");
        return;
    };
    let (host, host_rx) = device("Host");
    let code = host.create(&url, "Saturday", false, true, None).unwrap();
    assert_eq!(code.len(), 6);
    let state = wait_for(&host_rx, |s| s.clock_synced);
    assert!(state.is_host());

    let (listener, listener_rx) = device("Riya");
    let invite = RoomInvite {
        code: code.clone(),
        server: None,
    };
    let preview = listener.preview(&invite, &url).unwrap();
    assert_eq!(preview.host_name, "Host");
    listener.join(&invite, &url).unwrap();
    wait_for(&listener_rx, |s| s.clock_synced && s.members.len() == 2);

    let song = RoomTrack {
        video_id: "ytm:track:abc".into(),
        title: "Kesariya".into(),
        duration_ms: Some(268_000),
        ..Default::default()
    };
    host.send(&Control::SetQueue {
        queue: vec![song.clone()],
        index: 0,
    });
    host.send(&Control::SetTrack {
        track: song,
        position_ms: 30_000,
        is_playing: true,
        queue_index: Some(0),
        anchor_ms: host.server_now_ms(),
    });
    let heard = wait_for(&listener_rx, |s| {
        s.playback.track.is_some() && s.queue.items.len() == 1
    });
    assert!(heard.following());
    assert!(heard.playback.is_playing);
    wait_for(&host_rx, |s| s.playback.track.is_some());
    // Both devices read the same playhead within a few milliseconds.
    let (a, b) = (host.position_ms().unwrap(), listener.position_ms().unwrap());
    assert!((a - b).abs() < 100, "host {a} listener {b}");
    assert!(a >= 30_000);

    // A listener's control is refused by the server.
    listener.send(&Control::Pause { position_ms: 0 });
    std::thread::sleep(Duration::from_millis(300));
    assert!(host.state().playback.is_playing);

    // The host removes the listener, who is told so once.
    let riya = heard.you.unwrap().member_id;
    host.send(&Control::Kick { member_id: riya });
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        match listener_rx.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
            Ok(Event::Ended(reason)) => {
                assert_eq!(reason, EndReason::Removed);
                break;
            }
            Ok(_) => {}
            Err(_) => panic!("the listener was never told"),
        }
    }
    assert!(!listener.state().in_room());

    host.leave(None);
    assert!(!host.state().in_room());
}
