//! A TCP listener that misbehaves: it answers nothing, cuts the connection, answers garbage, or
//! stalls in the middle of a body, for the timeouts and the caps.

use core::time::Duration;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::thread;

/// How the listener misbehaves with each connection.
#[derive(Clone)]
pub enum Misbehaviour {
    /// Reads the request and never answers.
    Silent,
    /// Closes the connection as soon as the request is read.
    Hangs,
    /// Answers these bytes, then closes.
    Answers(Vec<u8>),
    /// Answers these headers and the first bytes of the body, then stalls.
    StallsInBody(Vec<u8>),
    /// Answers `200` with a chunked body of this many bytes, without a length.
    Floods(usize),
}

/// The listener on `127.0.0.1`, until dropped.
pub struct BadListener {
    base: String,
    stop: Arc<AtomicBool>,
    connections: Arc<AtomicUsize>,
}

impl BadListener {
    pub fn start(misbehaviour: Misbehaviour) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let stop = Arc::new(AtomicBool::new(false));
        let connections = Arc::new(AtomicUsize::new(0));
        {
            let (stop, connections) = (stop.clone(), connections.clone());
            thread::spawn(move || {
                for stream in listener.incoming() {
                    if stop.load(Ordering::SeqCst) {
                        break;
                    }
                    let Ok(stream) = stream else { continue };
                    connections.fetch_add(1, Ordering::SeqCst);
                    let (misbehaviour, stop) = (misbehaviour.clone(), stop.clone());
                    thread::spawn(move || misbehave(stream, &misbehaviour, &stop));
                }
            });
        }
        Self {
            base,
            stop,
            connections,
        }
    }

    /// `http://127.0.0.1:<port>`.
    pub fn base(&self) -> &str {
        &self.base
    }

    /// How many connections it accepted.
    pub fn connections(&self) -> usize {
        self.connections.load(Ordering::SeqCst)
    }
}

impl Drop for BadListener {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        let _ = TcpStream::connect(self.base.trim_start_matches("http://"));
    }
}

/// Reads what the client sends until the end of its headers.
fn read_headers(stream: &mut TcpStream) {
    let mut seen = Vec::new();
    let mut byte = [0];
    while !seen.ends_with(b"\r\n\r\n") {
        match stream.read(&mut byte) {
            Ok(1) => seen.push(byte[0]),
            _ => return,
        }
    }
}

/// Waits until the listener stops, holding the connection open.
fn hold(stop: &AtomicBool) {
    for _ in 0..600 {
        if stop.load(Ordering::SeqCst) {
            return;
        }
        thread::sleep(Duration::from_millis(50));
    }
}

fn misbehave(mut stream: TcpStream, misbehaviour: &Misbehaviour, stop: &AtomicBool) {
    read_headers(&mut stream);
    match misbehaviour {
        Misbehaviour::Silent => hold(stop),
        Misbehaviour::Hangs => {}
        Misbehaviour::Answers(bytes) => {
            let _ = stream.write_all(bytes);
        }
        Misbehaviour::StallsInBody(bytes) => {
            let _ = stream.write_all(bytes);
            let _ = stream.flush();
            hold(stop);
        }
        Misbehaviour::Floods(size) => {
            let _ = stream.write_all(
                b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nETag: \"sha256-00\"\r\n\r\n",
            );
            let chunk = vec![b'x'; 64 * 1024];
            let mut sent = 0;
            while sent < *size {
                let header = format!("{:x}\r\n", chunk.len());
                if stream.write_all(header.as_bytes()).is_err()
                    || stream.write_all(&chunk).is_err()
                    || stream.write_all(b"\r\n").is_err()
                {
                    return;
                }
                sent += chunk.len();
            }
            let _ = stream.write_all(b"0\r\n\r\n");
        }
    }
}
