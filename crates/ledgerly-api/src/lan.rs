//! A company shared over the local network (round s30): the [`Keeper`] over a TCP connection, and
//! the computer that answers it.
//!
//! Network use is an explicit action of the user on both sides: [`share`] on the computer that
//! keeps the company, [`Line`] on the other. Opening a company does neither.
//!
//! # The connection
//!
//! Both sides know the [`Code`], which the sharing computer draws at random (100 bits) each time it
//! shares and the user types on the other one. Each side sends 16 random bytes; SHA-256 over a
//! label, the code and both gives one key for each direction, and every message is sealed in
//! frames with `ChaCha20Poly1305` under a counter. A computer with another code can read and say
//! nothing: its first frame does not open, and the connection is closed. All inputs of the hash
//! have fixed lengths, and the code is never sent.

use std::collections::BTreeMap;
use std::io::{self, Read, Write};
use std::net::{IpAddr, Shutdown, SocketAddr, TcpListener, TcpStream, ToSocketAddrs, UdpSocket};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use chacha20poly1305::aead::{Aead, KeyInit};
use chacha20poly1305::{ChaCha20Poly1305, Nonce};
use rand_core::{OsRng, RngCore};
use sha2::{Digest, Sha256};

use crate::shared::{Guest, Keeper, Reply, Request};

/// The port a company is shared on when it is free.
pub const PORT: u16 = 47115;

/// The code's letters: 32 of them, without 0, 1, I and O, which are misread.
const LETTERS: &[u8; 32] = b"23456789ABCDEFGHJKLMNPQRSTUVWXYZ";
/// How many letters a code has.
const CODE_LETTERS: usize = 20;
/// How many random bytes each side sends first.
const HELLO: usize = 16;
/// The most bytes sealed in one frame.
const FRAME: usize = 1 << 20;
/// How long a computer may take to accept a connection.
const CONNECT: Duration = Duration::from_secs(2);
/// How long the keeper may take to answer: it may be working out a report.
const ANSWER: Duration = Duration::from_secs(60);

/// What the user types on the other computer.
#[derive(Clone, PartialEq, Eq)]
pub struct Code([u8; CODE_LETTERS]);

impl std::fmt::Debug for Code {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Code(..)")
    }
}

impl Code {
    /// A new random code.
    #[must_use]
    pub fn new() -> Self {
        let mut letters = [0; CODE_LETTERS];
        OsRng.fill_bytes(&mut letters);
        Self(letters.map(letter))
    }

    /// The code in `text`, whatever its spaces, dashes and case. `None` when it is not one.
    #[must_use]
    pub fn read(text: &str) -> Option<Self> {
        let letters: Vec<u8> = text
            .bytes()
            .filter(|b| !matches!(b, b' ' | b'-'))
            .map(|b| b.to_ascii_uppercase())
            .collect();
        let known = letters.iter().all(|b| LETTERS.contains(b));
        letters.try_into().ok().filter(|_| known).map(Self)
    }

    /// As the user reads it: five groups of four.
    #[must_use]
    pub fn text(&self) -> String {
        self.0
            .chunks(4)
            .map(String::from_utf8_lossy)
            .collect::<Vec<_>>()
            .join("-")
    }
}

impl Default for Code {
    fn default() -> Self {
        Self::new()
    }
}

/// One of the 32 letters, each from 8 of the 256 values of a random byte.
fn letter(byte: u8) -> u8 {
    LETTERS.get(usize::from(byte % 32)).copied().unwrap_or(b'2')
}

fn key(way: &str, code: &Code, caller: &[u8; HELLO], keeper: &[u8; HELLO]) -> ChaCha20Poly1305 {
    let mut hash = Sha256::new();
    hash.update(b"ledgerly shared company 1 ");
    hash.update(way.as_bytes());
    hash.update(code.0);
    hash.update(caller);
    hash.update(keeper);
    let key: [u8; 32] = hash.finalize().into();
    ChaCha20Poly1305::new(&key.into())
}

fn bad(what: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, what)
}

/// One direction's key and how many frames it has sealed.
struct Seal {
    cipher: ChaCha20Poly1305,
    frames: u64,
}

impl Seal {
    fn nonce(&mut self) -> io::Result<Nonce> {
        let mut nonce = Nonce::default();
        if let Some(counter) = nonce.get_mut(4..) {
            counter.copy_from_slice(&self.frames.to_be_bytes());
        }
        self.frames = self
            .frames
            .checked_add(1)
            .ok_or_else(|| bad("too many frames"))?;
        Ok(nonce)
    }
}

/// A connection both sides proved the code on, once its first frame opened.
struct Sealed {
    stream: TcpStream,
    out: Seal,
    back: Seal,
}

impl Sealed {
    /// Exchanges the random bytes. `calling` is the side that opened the connection.
    fn begin(mut stream: TcpStream, code: &Code, calling: bool) -> io::Result<Self> {
        let mut own = [0; HELLO];
        OsRng.fill_bytes(&mut own);
        stream.write_all(&own)?;
        let mut other = [0; HELLO];
        stream.read_exact(&mut other)?;
        let (caller, keeper) = if calling { (own, other) } else { (other, own) };
        let seal = |way| Seal {
            cipher: key(way, code, &caller, &keeper),
            frames: 0,
        };
        let (asks, answers) = (seal("asks    "), seal("answers "));
        let (out, back) = if calling {
            (asks, answers)
        } else {
            (answers, asks)
        };
        Ok(Self { stream, out, back })
    }

    /// Sends one message: frames of `FRAME` bytes, each with its length and whether more follow.
    fn send(&mut self, message: &[u8]) -> io::Result<()> {
        let mut rest = message;
        loop {
            let (now, later) = rest.split_at(rest.len().min(FRAME));
            let mut plain = Vec::with_capacity(now.len().saturating_add(1));
            plain.push(u8::from(!later.is_empty()));
            plain.extend_from_slice(now);
            let nonce = self.out.nonce()?;
            let sealed = self
                .out
                .cipher
                .encrypt(&nonce, plain.as_slice())
                .map_err(|_| bad("a frame was not sealed"))?;
            let len = u32::try_from(sealed.len()).map_err(|_| bad("a frame is too long"))?;
            self.stream.write_all(&len.to_be_bytes())?;
            self.stream.write_all(&sealed)?;
            if later.is_empty() {
                return self.stream.flush();
            }
            rest = later;
        }
    }

    fn receive(&mut self) -> io::Result<Vec<u8>> {
        let mut message = Vec::new();
        loop {
            let mut len = [0; 4];
            self.stream.read_exact(&mut len)?;
            let len = usize::try_from(u32::from_be_bytes(len)).map_err(|_| bad("a long frame"))?;
            // The flag and the 16 bytes of the seal.
            if len > FRAME.saturating_add(17) {
                return Err(bad("a frame is too long"));
            }
            let mut sealed = vec![0; len];
            self.stream.read_exact(&mut sealed)?;
            let nonce = self.back.nonce()?;
            let plain = self
                .back
                .cipher
                .decrypt(&nonce, sealed.as_slice())
                .map_err(|_| bad("a frame does not open"))?;
            let (more, part) = plain.split_first().ok_or_else(|| bad("an empty frame"))?;
            message.extend_from_slice(part);
            if *more == 0 {
                return Ok(message);
            }
        }
    }
}

/// An answer as bytes: a company goes as it is, the rest as JSON.
fn reply_bytes(reply: Reply) -> io::Result<Vec<u8>> {
    if let Reply::Company(mut image) = reply {
        image.push(b'C');
        return Ok(image);
    }
    let mut text = serde_json::to_vec(&reply)?;
    text.push(b'J');
    Ok(text)
}

fn read_reply(mut bytes: Vec<u8>) -> io::Result<Reply> {
    match bytes.pop() {
        Some(b'C') => Ok(Reply::Company(bytes)),
        Some(b'J') => Ok(serde_json::from_slice(&bytes)?),
        Some(_) | None => Err(bad("an unknown answer")),
    }
}

// ---------------------------------------------------------------------------------------------
// The computer that keeps the company
// ---------------------------------------------------------------------------------------------

/// Answers one request for a guest: the app runs it on the company's own thread. `None` when the
/// company is closed.
pub type Answer = dyn Fn(Guest, Request) -> Option<(Guest, Reply)> + Send + Sync;

/// A computer that is connected now.
#[derive(Debug)]
struct Connected {
    guest: Guest,
    stream: TcpStream,
}

#[derive(Debug, Default)]
struct Table {
    stopped: AtomicBool,
    next: AtomicU64,
    connected: Mutex<BTreeMap<u64, Connected>>,
}

impl Table {
    fn with<R>(&self, f: impl FnOnce(&mut BTreeMap<u64, Connected>) -> R) -> R {
        f(&mut self
            .connected
            .lock()
            .unwrap_or_else(PoisonError::into_inner))
    }
}

/// A company being shared. Dropping it stops sharing and closes every connection.
#[derive(Debug)]
pub struct Sharing {
    port: u16,
    code: Code,
    table: Arc<Table>,
}

impl Sharing {
    /// The code to type on the other computer.
    #[must_use]
    pub fn code(&self) -> &Code {
        &self.code
    }

    /// The port it is shared on.
    #[must_use]
    pub fn port(&self) -> u16 {
        self.port
    }

    /// The computers connected now, the first to come first, each with a number of its own.
    #[must_use]
    pub fn guests(&self) -> Vec<(u64, Guest)> {
        self.table
            .with(|all| all.iter().map(|(n, c)| (*n, c.guest.clone())).collect())
    }
}

impl Drop for Sharing {
    fn drop(&mut self) {
        self.table.stopped.store(true, Ordering::SeqCst);
        self.table.with(|all| {
            for guest in all.values() {
                // An error means the connection is already gone.
                let _gone = guest.stream.shutdown(Shutdown::Both);
            }
        });
        // The listener waits for a caller: this one lets it see that sharing stopped.
        let own = SocketAddr::from(([127, 0, 0, 1], self.port));
        let _woken = TcpStream::connect_timeout(&own, CONNECT);
    }
}

/// Shares a company on `listener` under `code`. `answer` gets every request of a computer that
/// knows the code.
///
/// # Errors
/// The operating system's, when the listener or its thread cannot be used.
pub fn share(listener: TcpListener, code: Code, answer: Arc<Answer>) -> io::Result<Sharing> {
    let table = Arc::new(Table::default());
    let port = listener.local_addr()?.port();
    let (shared, own_code) = (Arc::clone(&table), code.clone());
    std::thread::Builder::new()
        .name("ledgerly-share".to_owned())
        .spawn(move || {
            while let Ok((stream, _)) = listener.accept() {
                if shared.stopped.load(Ordering::SeqCst) {
                    break;
                }
                let (table, code, answer) =
                    (Arc::clone(&shared), own_code.clone(), Arc::clone(&answer));
                let started = std::thread::Builder::new()
                    .name("ledgerly-guest".to_owned())
                    .spawn(move || {
                        if let Err(e) = serve(stream, &code, &table, &*answer) {
                            tracing::debug!(error = %e, "a shared connection ended");
                        }
                    });
                if let Err(e) = started {
                    tracing::warn!(error = %e, "a computer could not be answered");
                }
            }
        })?;
    Ok(Sharing { port, code, table })
}

/// Answers one computer until it leaves or sharing stops.
fn serve(stream: TcpStream, code: &Code, table: &Table, answer: &Answer) -> io::Result<()> {
    stream.set_nodelay(true)?;
    // A caller that says nothing is let go; one that proved the code may be quiet for hours.
    stream.set_read_timeout(Some(CONNECT))?;
    let handle = stream.try_clone()?;
    let mut guest = Guest {
        address: stream.peer_addr().ok().map(|a| a.ip()),
        ..Guest::default()
    };
    let mut line = Sealed::begin(stream, code, false)?;
    let mut message = line.receive()?;
    line.stream.set_read_timeout(None)?;
    let number = table.next.fetch_add(1, Ordering::SeqCst);
    table.with(|all| {
        all.insert(
            number,
            Connected {
                guest: guest.clone(),
                stream: handle,
            },
        )
    });
    let ended = loop {
        if table.stopped.load(Ordering::SeqCst) {
            break Ok(());
        }
        let step = serde_json::from_slice(&message)
            .map_err(io::Error::from)
            .and_then(|request| {
                let (now, reply) =
                    answer(guest.clone(), request).ok_or_else(|| bad("the company was closed"))?;
                table.with(|all| {
                    if let Some(c) = all.get_mut(&number) {
                        c.guest = now.clone();
                    }
                });
                guest = now;
                line.send(&reply_bytes(reply)?)?;
                line.receive()
            });
        match step {
            Ok(next) => message = next,
            Err(e) => break Err(e),
        }
    };
    table.with(|all| all.remove(&number));
    ended
}

/// The addresses other computers of the network reach this one at. Nothing is sent.
#[must_use]
pub fn own_address() -> Option<IpAddr> {
    // Choosing a route gives the address it starts from; 192.0.2.1 is set aside for examples
    // (RFC 5737) and a datagram socket that is only connected sends nothing.
    let socket = UdpSocket::bind(("0.0.0.0", 0)).ok()?;
    socket.connect(("192.0.2.1", PORT)).ok()?;
    let ip = socket.local_addr().ok()?.ip();
    (!ip.is_unspecified()).then_some(ip)
}

// ---------------------------------------------------------------------------------------------
// The other computer
// ---------------------------------------------------------------------------------------------

/// Why the first contact with a keeper failed.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum JoinError {
    /// Nothing answers at the address.
    #[error("nothing answers at this address")]
    NoAnswer,
    /// The other computer did not accept the code.
    #[error("the other computer did not accept this code")]
    WrongCode,
    /// The other computer does not share with this one, and says why.
    #[error("{0}")]
    Refused(String),
}

/// A connection to the computer that keeps a company. When it breaks, the next question makes a
/// new one.
pub struct Line {
    address: String,
    code: Code,
    open: Option<Sealed>,
    /// What is said first on every connection: which computer this is, then who signed in on it,
    /// so a lost connection does not ask them again. Kept in memory only.
    first: Vec<Vec<u8>>,
    /// The keeper said a user signs in before the company is given.
    sign_in: bool,
}

impl std::fmt::Debug for Line {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Line")
            .field("address", &self.address)
            .field("connected", &self.open.is_some())
            .finish_non_exhaustive()
    }
}

impl Line {
    /// Connects to the computer at `address` (`192.168.1.20:47115`; the port may be left out) and
    /// says which computer this is.
    ///
    /// # Errors
    /// [`JoinError`].
    pub fn connect(address: &str, code: Code, computer: &str) -> Result<Self, JoinError> {
        let address = address.trim();
        let address = if address.contains(':') {
            address.to_owned()
        } else {
            format!("{address}:{PORT}")
        };
        let mut line = Self {
            address,
            code,
            open: None,
            first: Vec::new(),
            sign_in: false,
        };
        let stream = line.reach().map_err(|_| JoinError::NoAnswer)?;
        let mut sealed =
            Sealed::begin(stream, &line.code, true).map_err(|_| JoinError::NoAnswer)?;
        let hello = serde_json::to_vec(&Request::Hello {
            version: env!("CARGO_PKG_VERSION").to_owned(),
            computer: computer.to_owned(),
        })
        .map_err(|_| JoinError::NoAnswer)?;
        // The keeper closes the connection when this does not open with its code.
        let answer = sealed
            .send(&hello)
            .and_then(|()| sealed.receive())
            .and_then(read_reply)
            .map_err(|e| {
                // Silence is no answer; a connection closed on us is a code it did not accept.
                let silent = [io::ErrorKind::TimedOut, io::ErrorKind::WouldBlock];
                if silent.contains(&e.kind()) {
                    JoinError::NoAnswer
                } else {
                    JoinError::WrongCode
                }
            })?;
        line.sign_in = match answer {
            Reply::Welcome { sign_in } => sign_in,
            Reply::Refused(why) => return Err(JoinError::Refused(why)),
            Reply::Company(_)
            | Reply::SignedIn(_)
            | Reply::Records(_)
            | Reply::Moved
            | Reply::SignInFirst
            | Reply::Replaced => {
                return Err(JoinError::Refused(
                    "the other computer gave an answer this one does not know".to_owned(),
                ));
            }
        };
        line.first = vec![hello];
        line.open = Some(sealed);
        Ok(line)
    }

    /// Whether a user must sign in before the company is given
    /// ([`crate::Api::open_shared_signed_in`]): the company uses security control.
    #[must_use]
    pub fn sign_in_needed(&self) -> bool {
        self.sign_in
    }

    fn reach(&self) -> io::Result<TcpStream> {
        let mut last = bad("no such address");
        for address in self.address.to_socket_addrs()? {
            match TcpStream::connect_timeout(&address, CONNECT) {
                Ok(stream) => {
                    stream.set_nodelay(true)?;
                    stream.set_read_timeout(Some(ANSWER))?;
                    stream.set_write_timeout(Some(ANSWER))?;
                    return Ok(stream);
                }
                Err(e) => last = e,
            }
        }
        Err(last)
    }

    fn exchange(&mut self, message: &[u8]) -> io::Result<Vec<u8>> {
        let mut sealed = if let Some(open) = self.open.take() {
            open
        } else {
            let mut open = Sealed::begin(self.reach()?, &self.code, true)?;
            for message in &self.first {
                open.send(message)?;
                open.receive()?;
            }
            open
        };
        sealed.send(message)?;
        let answer = sealed.receive()?;
        self.open = Some(sealed);
        Ok(answer)
    }
}

impl Keeper for Line {
    fn ask(&mut self, request: &Request) -> Result<Reply, String> {
        let asked = serde_json::to_vec(request)
            .map_err(io::Error::from)
            .and_then(|message| self.exchange(&message))
            .and_then(read_reply);
        match (request, &asked) {
            (Request::SignIn { .. }, Ok(Reply::SignedIn(_))) => {
                self.first.truncate(1);
                self.first.extend(serde_json::to_vec(request));
            }
            (Request::SignOut, _) => self.first.truncate(1),
            (
                Request::SignIn { .. }
                | Request::Hello { .. }
                | Request::Open
                | Request::Since(_)
                | Request::Save { .. },
                _,
            ) => {}
        }
        asked.map_err(|e| {
            tracing::debug!(error = %e, "the computer that keeps the company did not answer");
            "The computer that keeps this company does not answer. Nothing more is saved until it \
             is back; check the last change then."
                .to_owned()
        })
    }
}
