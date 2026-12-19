//! Opens the game's telemetry stream: one gRPC call over plain HTTP/2 (RFC 9113)
//! to this PC. It can make only that one call, and connects only to 127.0.0.1.

use crate::hpack;
use std::io::{ErrorKind, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::thread::sleep;
use std::time::{Duration, Instant};

const PATH: &str = "/sc.game.telemetry.v1.GameTelemetryService/TelemetryStream";
const MAX_FRAME: usize = 16_384; // the HTTP/2 default, which we never raise
const MAX_HEADERS: usize = 65_536;
const MAX_MESSAGE: usize = 4 << 20;
const POLL: Duration = Duration::from_millis(15);

const DATA: u8 = 0;
const HEADERS: u8 = 1;
const RST_STREAM: u8 = 3;
const SETTINGS: u8 = 4;
const PING: u8 = 6;
const GOAWAY: u8 = 7;
const WINDOW_UPDATE: u8 = 8;
const CONTINUATION: u8 = 9;

const END_STREAM: u8 = 0x1; // on DATA and HEADERS
const ACK: u8 = 0x1; // on SETTINGS and PING
const END_HEADERS: u8 = 0x4;
const PADDED: u8 = 0x8;
const PRIORITY: u8 = 0x20;

/// How a call ended, as a gRPC status code.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Status(pub u32);

impl Status {
    pub const OK: Status = Status(0);
    pub const CANCELLED: Status = Status(1);
    pub const UNKNOWN: Status = Status(2);
    pub const INTERNAL: Status = Status(13);
    pub const UNAVAILABLE: Status = Status(14);
    pub const UNAUTHENTICATED: Status = Status(16);

    pub fn name(self) -> &'static str {
        const NAMES: [&str; 17] = [
            "OK",
            "CANCELLED",
            "UNKNOWN",
            "INVALID_ARGUMENT",
            "DEADLINE_EXCEEDED",
            "NOT_FOUND",
            "ALREADY_EXISTS",
            "PERMISSION_DENIED",
            "RESOURCE_EXHAUSTED",
            "FAILED_PRECONDITION",
            "ABORTED",
            "OUT_OF_RANGE",
            "UNIMPLEMENTED",
            "INTERNAL",
            "UNAVAILABLE",
            "DATA_LOSS",
            "UNAUTHENTICATED",
        ];
        NAMES.get(self.0 as usize).copied().unwrap_or("UNKNOWN")
    }
}

pub struct Stream {
    socket: TcpStream,
    incoming: Vec<u8>,                // bytes that do not make a complete HTTP/2 frame yet
    body: Vec<u8>,                    // bytes that do not make a complete message yet
    headers: Option<(Vec<u8>, bool)>, // an unfinished header block, and whether it ends the call
    decoder: hpack::Decoder,
    ended: Option<Status>,
}

impl Stream {
    /// Without a passphrase, the game answers UNAUTHENTICATED.
    pub fn open(port: u16, passphrase: Option<&str>) -> Result<Stream, Status> {
        let address = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
        let socket =
            TcpStream::connect_timeout(&address, Duration::from_secs(3)).map_err(|_| Status::UNAVAILABLE)?;
        // Non-blocking, so that the program can react to keys in between.
        socket.set_nodelay(true).and(socket.set_nonblocking(true)).map_err(|_| Status::UNAVAILABLE)?;
        let mut stream = Stream {
            socket,
            incoming: Vec::new(),
            body: Vec::new(),
            headers: None,
            decoder: hpack::Decoder::new(),
            ended: None,
        };
        stream.send(&request(port, passphrase))?;
        Ok(stream)
    }

    /// The next message, or None if none came in time.
    pub fn next(&mut self, wait: Duration) -> Result<Option<Vec<u8>>, Status> {
        let deadline = Instant::now() + wait;
        loop {
            if let Some(message) = self.message()? {
                return Ok(Some(message));
            }
            if let Some(status) = self.ended {
                return Err(status);
            }
            if self.frame()? {
                continue;
            }
            let mut buffer = [0; 16_384];
            match self.socket.read(&mut buffer) {
                Ok(0) => return Err(Status::UNAVAILABLE),
                Ok(count) => self.incoming.extend_from_slice(&buffer[..count]),
                Err(e) if e.kind() == ErrorKind::WouldBlock => {
                    if Instant::now() >= deadline {
                        return Ok(None);
                    }
                    sleep(POLL);
                }
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                Err(_) => return Err(Status::UNAVAILABLE),
            }
        }
    }

    /// Takes one message out of the body: a compression flag, a length, the data.
    fn message(&mut self) -> Result<Option<Vec<u8>>, Status> {
        if self.body.len() < 5 {
            return Ok(None);
        }
        let length = be32(&self.body[1..5]) as usize;
        if self.body[0] != 0 || length > MAX_MESSAGE {
            return Err(Status::INTERNAL); // we never offered compression
        }
        if self.body.len() < 5 + length {
            return Ok(None);
        }
        let message = self.body[5..5 + length].to_vec();
        self.body.drain(..5 + length);
        Ok(Some(message))
    }

    /// Handles one HTTP/2 frame. False if none is complete yet.
    fn frame(&mut self) -> Result<bool, Status> {
        if self.incoming.len() < 9 {
            return Ok(false);
        }
        let length = be32(&[0, self.incoming[0], self.incoming[1], self.incoming[2]]) as usize;
        if length > MAX_FRAME {
            return Err(Status::INTERNAL); // also what another kind of server looks like
        }
        if self.incoming.len() < 9 + length {
            return Ok(false);
        }
        let (kind, flags) = (self.incoming[3], self.incoming[4]);
        let id = be32(&self.incoming[5..9]) & 0x7fff_ffff;
        let payload = self.incoming[9..9 + length].to_vec();
        self.incoming.drain(..9 + length);
        if self.headers.is_some() && kind != CONTINUATION {
            return Err(Status::INTERNAL);
        }

        match (kind, id) {
            (DATA, 1) => {
                self.body.extend_from_slice(unpad(&payload, flags).ok_or(Status::INTERNAL)?);
                if length > 0 {
                    // Tell the game we have room for as much again.
                    let room = (length as u32).to_be_bytes();
                    let mut updates = frame(WINDOW_UPDATE, 0, 0, &room);
                    updates.extend(frame(WINDOW_UPDATE, 0, 1, &room));
                    self.send(&updates)?;
                }
                if flags & END_STREAM != 0 {
                    self.ended = Some(Status::UNKNOWN); // gRPC ends with headers instead
                }
            }
            (HEADERS, 1) => {
                let mut block = unpad(&payload, flags).ok_or(Status::INTERNAL)?;
                if flags & PRIORITY != 0 {
                    block = block.get(5..).ok_or(Status::INTERNAL)?;
                }
                self.headers = Some((block.to_vec(), flags & END_STREAM != 0));
                self.finish_headers(flags)?;
            }
            (CONTINUATION, 1) => {
                let (block, _) = self.headers.as_mut().ok_or(Status::INTERNAL)?;
                block.extend_from_slice(&payload);
                if block.len() > MAX_HEADERS {
                    return Err(Status::INTERNAL);
                }
                self.finish_headers(flags)?;
            }
            (RST_STREAM, 1) => {
                self.ended = Some(match payload.get(..4).map(be32) {
                    Some(7) => Status::UNAVAILABLE, // refused
                    Some(8) => Status::CANCELLED,
                    _ => Status::INTERNAL,
                });
            }
            (SETTINGS, 0) if flags & ACK == 0 => self.send(&frame(SETTINGS, ACK, 0, &[]))?,
            (PING, 0) if flags & ACK == 0 => self.send(&frame(PING, ACK, 0, &payload))?,
            (GOAWAY, 0) => {
                // The game is closing. Our call may still finish if it was accepted.
                let last_accepted = payload.get(..4).map(be32).ok_or(Status::INTERNAL)?;
                if last_accepted & 0x7fff_ffff < 1 {
                    self.ended = Some(Status::UNAVAILABLE);
                }
            }
            (DATA | HEADERS | CONTINUATION, _) => return Err(Status::INTERNAL),
            _ => {} // nothing that matters to a single small request
        }
        Ok(true)
    }

    fn finish_headers(&mut self, flags: u8) -> Result<(), Status> {
        if flags & END_HEADERS == 0 {
            return Ok(());
        }
        let (block, last) = self.headers.take().ok_or(Status::INTERNAL)?;
        let headers = self.decoder.decode(&block).ok_or(Status::INTERNAL)?;
        let find = |name: &str| {
            headers.iter().find(|h| h.0 == name.as_bytes()).map(|h| String::from_utf8_lossy(&h.1))
        };
        if let Some(status) = find("grpc-status") {
            self.ended = Some(status.parse().map_or(Status::UNKNOWN, Status));
        } else if last || find(":status").map_or(false, |status| status != "200") {
            self.ended = Some(Status::UNKNOWN);
        }
        Ok(())
    }

    fn send(&mut self, mut data: &[u8]) -> Result<(), Status> {
        let deadline = Instant::now() + Duration::from_secs(3);
        while !data.is_empty() {
            match self.socket.write(data) {
                Ok(count) if count > 0 => data = &data[count..],
                Err(e) if e.kind() == ErrorKind::WouldBlock && Instant::now() < deadline => sleep(POLL),
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                _ => return Err(Status::UNAVAILABLE),
            }
        }
        Ok(())
    }
}

/// Everything we ever ask: the connection preface, the call and its empty request.
fn request(port: u16, passphrase: Option<&str>) -> Vec<u8> {
    let authority = format!("127.0.0.1:{port}");
    let mut headers = Vec::new();
    for (name, value) in [
        (":method", "POST"),
        (":scheme", "http"),
        (":path", PATH),
        (":authority", authority.as_str()),
        ("te", "trailers"),
        ("content-type", "application/grpc"),
    ] {
        add_header(&mut headers, 0x00, name, value);
    }
    if let Some(passphrase) = passphrase {
        // 0x10 marks a value that must never be kept in a header table.
        add_header(&mut headers, 0x10, "authorization", &format!("Bearer {passphrase}"));
    }
    let mut out = b"PRI * HTTP/2.0\r\n\r\nSM\r\n\r\n".to_vec();
    out.extend(frame(SETTINGS, 0, 0, &[0, 2, 0, 0, 0, 0])); // no server push
    out.extend(frame(HEADERS, END_HEADERS, 1, &headers));
    out.extend(frame(DATA, END_STREAM, 1, &[0; 5])); // TelemetryStreamRequest has no fields
    out
}

fn add_header(out: &mut Vec<u8>, kind: u8, name: &str, value: &str) {
    out.push(kind);
    for text in [name, value] {
        let mut length = text.len();
        if length < 127 {
            out.push(length as u8);
        } else {
            out.push(127);
            length -= 127;
            while length >= 128 {
                out.push((length % 128) as u8 | 0x80);
                length /= 128;
            }
            out.push(length as u8);
        }
        out.extend_from_slice(text.as_bytes());
    }
}

fn frame(kind: u8, flags: u8, stream: u32, payload: &[u8]) -> Vec<u8> {
    let mut out = (payload.len() as u32).to_be_bytes()[1..].to_vec();
    out.extend([kind, flags]);
    out.extend(stream.to_be_bytes());
    out.extend(payload);
    out
}

fn unpad(payload: &[u8], flags: u8) -> Option<&[u8]> {
    if flags & PADDED == 0 {
        return Some(payload);
    }
    let (&padding, rest) = payload.split_first()?;
    rest.get(..rest.len().checked_sub(padding as usize)?)
}

fn be32(bytes: &[u8]) -> u32 {
    bytes[..4].iter().fold(0, |value, &byte| value << 8 | byte as u32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::{Shutdown, TcpListener};

    const WAIT: Duration = Duration::from_secs(5);

    /// A server that sends these bytes, whatever it is asked, in pieces of this size.
    fn serve(answer: Vec<u8>, piece: usize) -> u16 {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            let (mut socket, _) = listener.accept().unwrap();
            for part in answer.chunks(piece) {
                socket.write_all(part).unwrap();
            }
            // Read until the client hangs up, so that closing does not cut off the answer.
            let _ = socket.shutdown(Shutdown::Write);
            let _ = std::io::copy(&mut socket, &mut std::io::sink());
        });
        port
    }

    #[test]
    fn messages_and_status() {
        let mut trailer = Vec::new();
        add_header(&mut trailer, 0, "grpc-status", "16");
        let answer = [
            frame(SETTINGS, 0, 0, &[]),
            frame(HEADERS, END_HEADERS, 1, &[0x88]), // :status 200
            frame(PING, 0, 0, &[7; 8]),
            // Two messages, cut in the middle of the second, one part padded.
            frame(DATA, 0, 1, &[0, 0, 0, 0, 2, 10, 11, 0, 0, 0]),
            frame(DATA, PADDED, 1, &[2, 0, 1, 12, 0, 0]),
            frame(HEADERS, END_STREAM, 1, &trailer[..4]),
            frame(CONTINUATION, END_HEADERS, 1, &trailer[4..]),
        ]
        .concat();
        for piece in [1, 7, 10_000] {
            let mut stream = Stream::open(serve(answer.clone(), piece), Some("x")).unwrap();
            assert_eq!(stream.next(WAIT), Ok(Some(vec![10, 11])));
            assert_eq!(stream.next(WAIT), Ok(Some(vec![12])));
            assert_eq!(stream.next(WAIT), Err(Status::UNAUTHENTICATED));
        }
    }

    #[test]
    fn broken_answers_end_the_call() {
        for (answer, status) in [
            (Vec::new(), Status::UNAVAILABLE),
            (b"HTTP/1.1 400 Bad Request\r\n\r\n".to_vec(), Status::INTERNAL),
            (frame(GOAWAY, 0, 0, &[0; 8]), Status::UNAVAILABLE),
            (frame(GOAWAY, 0, 0, &[0; 2]), Status::INTERNAL),
            (frame(RST_STREAM, 0, 1, &[0, 0, 0, 8]), Status::CANCELLED),
            (frame(RST_STREAM, 0, 1, &[]), Status::INTERNAL),
            (frame(DATA, PADDED, 1, &[9, 0]), Status::INTERNAL),
            (frame(DATA, 0, 1, &[1, 0, 0, 0, 0]), Status::INTERNAL), // compressed
            (frame(DATA, 0, 1, &[0, 255, 255, 255, 255]), Status::INTERNAL), // 4 GB
            (frame(DATA, 0, 3, &[]), Status::INTERNAL),
            (frame(CONTINUATION, END_HEADERS, 1, &[]), Status::INTERNAL),
            (frame(HEADERS, END_HEADERS, 1, &[0x80]), Status::INTERNAL),
            (frame(HEADERS, END_HEADERS, 1, &[0x8d]), Status::UNKNOWN), // :status 404
        ] {
            let shown = format!("{answer:?}");
            let mut stream = Stream::open(serve(answer, 10_000), None).unwrap();
            assert_eq!(stream.next(WAIT), Err(status), "{shown}");
        }
    }

    #[test]
    fn long_passphrases_survive() {
        let passphrase = "p".repeat(128);
        let sent = request(2942, Some(&passphrase));
        let headers = &sent[24 + 9 + 6..];
        let length = be32(&[0, headers[0], headers[1], headers[2]]) as usize;
        let decoded = hpack::Decoder::new().decode(&headers[9..9 + length]).unwrap();
        assert_eq!(decoded.last().unwrap().1, format!("Bearer {passphrase}").into_bytes());
    }
}
