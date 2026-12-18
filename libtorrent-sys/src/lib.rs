// SPDX-License-Identifier: AGPL-3.0-or-later

use libtorrent_src as _;

#[cxx::bridge(namespace = "cobia")]
pub mod ffi {

    #[derive(Debug, Clone, Default, PartialEq)]
    pub struct Settings {
        pub listen_interfaces: String,

        pub outgoing_interface: String,

        pub proxy_type: u8,
        pub proxy_host: String,
        pub proxy_port: u16,
        pub proxy_user: String,
        pub proxy_pass: String,

        pub download_rate_limit: i64,
        pub upload_rate_limit: i64,
        pub enable_upnp: bool,
        pub enable_natpmp: bool,
        pub enable_dht: bool,
        pub enable_lsd: bool,

        pub active_downloads: i32,
        pub active_seeds: i32,
        pub active_limit: i32,
        pub user_agent: String,
    }

    #[derive(Debug, Clone, Default)]
    pub struct AddParams {
        pub magnet: String,

        pub torrent: Vec<u8>,

        pub resume: Vec<u8>,
        pub save_path: String,
        pub paused: bool,
    }

    #[derive(Debug, Clone, Default)]
    pub struct Status {
        pub hash: String,
        pub name: String,

        pub state: u8,
        pub paused: bool,
        pub progress: f32,
        pub download_rate: i64,
        pub upload_rate: i64,
        pub total_done: i64,
        pub total_wanted: i64,
        pub all_time_upload: i64,
        pub all_time_download: i64,
        pub num_peers: i32,
        pub num_seeds: i32,
        pub seeding_seconds: i64,
        pub active_seconds: i64,

        pub last_upload_ago: i64,
        pub has_metadata: bool,
        pub error: String,
        pub save_path: String,
        pub need_save_resume: bool,

        pub pieces: Vec<u8>,
    }

    #[derive(Debug, Clone)]
    pub struct FileEntry {
        pub path: String,
        pub size: i64,
        pub done: i64,
    }

    #[derive(Debug, Clone)]
    pub struct Event {
        pub kind: u8,
        pub hash: String,
        pub message: String,
        pub data: Vec<u8>,
    }

    unsafe extern "C++" {
        include!("libtorrent-sys/src/shim.h");

        type Session;

        fn new_session(settings: &Settings) -> Result<UniquePtr<Session>>;
        fn apply_settings(self: &Session, settings: &Settings);

        fn set_paused(self: &Session, paused: bool);
        fn add(self: &Session, params: &AddParams) -> Result<String>;
        fn remove(self: &Session, hash: &str, delete_files: bool);
        fn pause_torrent(self: &Session, hash: &str);
        fn resume_torrent(self: &Session, hash: &str);
        fn recheck(self: &Session, hash: &str);
        fn statuses(self: &Session) -> Vec<Status>;
        fn files(self: &Session, hash: &str) -> Vec<FileEntry>;

        fn save_resume(self: &Session, hash: &str);
        fn poll(self: &Session) -> Vec<Event>;
        fn version() -> String;
    }
}

unsafe impl Send for ffi::Session {}
unsafe impl Sync for ffi::Session {}

pub use cxx::UniquePtr;
pub use ffi::*;

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};
    use std::net::{TcpListener, UdpSocket};
    use std::sync::Barrier;
    use std::thread;
    use std::time::{Duration, Instant};

    use super::*;

    fn make_torrent(tracker: &str) -> Vec<u8> {
        let piece_hash = [0u8; 20];
        let mut out = Vec::new();
        out.extend_from_slice(b"d8:announce");
        out.extend_from_slice(format!("{}:{tracker}", tracker.len()).as_bytes());
        out.extend_from_slice(b"4:infod6:lengthi16384e4:name10:sample.bin12:piece lengthi16384e6:pieces20:");
        out.extend_from_slice(&piece_hash);
        out.extend_from_slice(b"ee");
        out
    }

    #[test]
    fn concurrent_remove_and_readd_keeps_torrent_handles_usable() {
        let session = new_session(&Settings { listen_interfaces: "127.0.0.1:0".into(), ..Default::default() }).unwrap();
        let session = session.as_ref().unwrap();
        let torrent = b"d4:infod6:lengthi1e4:name10:sample.bin12:piece lengthi16384e6:pieces20:00000000000000000000ee";
        let params = AddParams {
            torrent: torrent.to_vec(),
            save_path: std::env::temp_dir().to_string_lossy().into_owned(),
            paused: true,
            ..Default::default()
        };
        let hash = session.add(&params).unwrap();
        for _ in 0..1000 {
            let start = Barrier::new(3);
            thread::scope(|scope| {
                scope.spawn(|| {
                    start.wait();
                    session.remove(&hash, false);
                });
                scope.spawn(|| {
                    start.wait();
                    for _ in 0..4 {
                        session.files(&hash);
                        session.save_resume(&hash);
                    }
                });
                start.wait();
                assert_eq!(session.add(&params).unwrap(), hash);
            });

            // A concurrent remove may win. If the torrent remains, the shim must still find it.
            if session.statuses().iter().any(|status| status.hash == hash) {
                assert!(!session.files(&hash).is_empty(), "an active torrent disappeared from the shim's handle map");
            }
            session.poll();
            session.add(&params).unwrap();
        }
    }

    #[test]
    fn session_drop_does_not_wait_on_utp_timeouts() {
        let blackhole = UdpSocket::bind("127.0.0.1:0").unwrap();
        blackhole.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let peer_port = blackhole.local_addr().unwrap().port();

        let tracker = TcpListener::bind("127.0.0.1:0").unwrap();
        let tracker_port = tracker.local_addr().unwrap().port();
        tracker.set_nonblocking(false).unwrap();

        let tracker_thread = thread::spawn(move || {
            let mut peer = [127u8, 0, 0, 1, 0, 0];
            peer[4..6].copy_from_slice(&peer_port.to_be_bytes());
            let mut body = Vec::new();
            body.extend_from_slice(b"d8:intervali60e5:peers6:");
            body.extend_from_slice(&peer);
            body.push(b'e');

            // Serve initial announce and any stopped announce immediately.
            for _ in 0..4 {
                let Ok((mut stream, _)) = tracker.accept() else { break };
                let _ = stream.set_read_timeout(Some(Duration::from_millis(500)));
                let mut req = [0u8; 2048];
                let n = stream.read(&mut req).unwrap_or(0);
                let is_stopped = std::str::from_utf8(&req[..n]).is_ok_and(|s| s.contains("event=stopped"));
                let resp = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
                let _ = stream.write_all(resp.as_bytes());
                let _ = stream.write_all(&body);
                if is_stopped {
                    break;
                }
            }
        });

        let dir = std::env::temp_dir().join(format!("ts-utp-test-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);

        let session = new_session(&Settings {
            listen_interfaces: "127.0.0.1:0".into(),
            enable_upnp: false,
            enable_natpmp: false,
            enable_dht: false,
            enable_lsd: false,
            active_downloads: 4,
            active_seeds: 4,
            active_limit: 8,
            ..Default::default()
        })
        .unwrap();

        let torrent = make_torrent(&format!("http://127.0.0.1:{tracker_port}/announce"));
        session
            .add(&AddParams { torrent, save_path: dir.to_string_lossy().into_owned(), ..Default::default() })
            .unwrap();

        // Wait until libtorrent actually sends a uTP SYN to the blackhole UDP socket.
        let mut buf = [0u8; 256];
        let (n, _) = blackhole.recv_from(&mut buf).expect("expected outgoing uTP SYN packet");
        assert!(n > 0);

        let started = Instant::now();
        drop(session);
        let elapsed = started.elapsed();

        let _ = std::fs::remove_dir_all(&dir);
        let _ = tracker_thread.join();

        assert!(
            elapsed < Duration::from_millis(500),
            "libtorrent Session drop took {elapsed:?} with an in-flight uTP socket"
        );
    }
}
