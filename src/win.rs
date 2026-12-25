//! Everything we ask Windows for, apart from the window, which is in controls.rs. Only these two
//! files have `unsafe` code.
//!
//! None of it opens, reads or changes the game itself: for the game we only ask
//! Windows where its .exe is and which local ports it listens on. None of it
//! needs administrator rights.

#![allow(unsafe_code)]

use std::ffi::{c_void, OsString};
use std::net::Ipv4Addr;
use std::os::windows::ffi::OsStringExt;
use std::os::windows::io::AsRawHandle;
use std::path::PathBuf;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicU32, Ordering};

type Handle = *mut c_void;
const INVALID_HANDLE: Handle = -1isize as Handle;

#[repr(C)]
struct ProcessEntry {
    size: u32,
    usage: u32,
    pid: u32,
    heap: usize,
    module: u32,
    threads: u32,
    parent: u32,
    priority: i32,
    flags: u32,
    exe: [u16; 260],
}

#[repr(C)]
struct Blob {
    size: u32,
    data: *mut u8,
}

#[repr(C)]
#[derive(Default)]
struct SystemTime {
    year: u16,
    month: u16,
    weekday: u16,
    day: u16,
    hour: u16,
    minute: u16,
    second: u16,
    milliseconds: u16,
}

#[repr(C)]
#[derive(Default)]
struct ScreenInfo {
    size: [i16; 2],
    cursor: [i16; 2],
    attributes: u16,
    window: [i16; 4], // left, top, right, bottom
    largest: [i16; 2],
}

#[repr(C)]
struct Guid(u32, u16, u16, [u8; 8]);

#[link(name = "kernel32")]
extern "system" {
    fn CloseHandle(handle: Handle) -> i32;
    fn CreateToolhelp32Snapshot(flags: u32, pid: u32) -> Handle;
    fn Process32FirstW(snapshot: Handle, entry: *mut ProcessEntry) -> i32;
    fn Process32NextW(snapshot: Handle, entry: *mut ProcessEntry) -> i32;
    fn OpenProcess(access: u32, inherit: i32, pid: u32) -> Handle;
    fn QueryFullProcessImageNameW(process: Handle, flags: u32, name: *mut u16, size: *mut u32) -> i32;
    fn LocalFree(memory: *mut c_void) -> *mut c_void;
    fn GetLocalTime(time: *mut SystemTime);
    fn GetStdHandle(which: u32) -> Handle;
    fn SetStdHandle(which: u32, handle: Handle) -> i32;
    fn GetFileType(file: Handle) -> u32;
    fn AttachConsole(pid: u32) -> i32;
    fn AllocConsole() -> i32;
    fn GetConsoleMode(console: Handle, mode: *mut u32) -> i32;
    fn SetConsoleMode(console: Handle, mode: u32) -> i32;
    fn GetConsoleScreenBufferInfo(console: Handle, info: *mut ScreenInfo) -> i32;
    fn SetConsoleCtrlHandler(handler: extern "system" fn(u32) -> i32, add: i32) -> i32;
}

#[link(name = "iphlpapi")]
extern "system" {
    fn GetExtendedTcpTable(
        table: *mut c_void,
        size: *mut u32,
        order: i32,
        family: u32,
        class: i32,
        reserved: u32,
    ) -> u32;
}

#[link(name = "crypt32")]
extern "system" {
    fn CryptProtectData(
        input: *const Blob,
        description: *const u16,
        entropy: *const Blob,
        reserved: *const c_void,
        prompt: *const c_void,
        flags: u32,
        output: *mut Blob,
    ) -> i32;
    fn CryptUnprotectData(
        input: *const Blob,
        description: *mut *mut u16,
        entropy: *const Blob,
        reserved: *const c_void,
        prompt: *const c_void,
        flags: u32,
        output: *mut Blob,
    ) -> i32;
}

#[link(name = "winmm")]
extern "system" {
    fn PlaySoundW(sound: *const c_void, module: Handle, flags: u32) -> i32;
}

#[link(name = "ole32")]
extern "system" {
    fn CoInitializeEx(reserved: *const c_void, model: u32) -> i32;
    fn CoCreateInstance(
        class: *const Guid,
        outer: *const c_void,
        context: u32,
        interface: *const Guid,
        object: *mut *mut c_void,
    ) -> i32;
}

#[link(name = "winhttp")]
extern "system" {
    fn WinHttpOpen(
        agent: *const u16,
        access: u32,
        proxy: *const u16,
        bypass: *const u16,
        flags: u32,
    ) -> Handle;
    fn WinHttpSetTimeouts(session: Handle, resolve: i32, connect: i32, send: i32, receive: i32) -> i32;
    fn WinHttpConnect(session: Handle, host: *const u16, port: u16, reserved: u32) -> Handle;
    fn WinHttpOpenRequest(
        connection: Handle,
        verb: *const u16,
        path: *const u16,
        version: *const u16,
        referrer: *const u16,
        types: *const *const u16,
        flags: u32,
    ) -> Handle;
    fn WinHttpSetOption(handle: Handle, option: u32, value: *const c_void, size: u32) -> i32;
    fn WinHttpSendRequest(
        request: Handle,
        headers: *const u16,
        headers_size: u32,
        body: *const c_void,
        body_size: u32,
        total: u32,
        context: usize,
    ) -> i32;
    fn WinHttpReceiveResponse(request: Handle, reserved: *const c_void) -> i32;
    fn WinHttpQueryHeaders(
        request: Handle,
        what: u32,
        name: *const u16,
        value: *mut c_void,
        size: *mut u32,
        index: *mut u32,
    ) -> i32;
    fn WinHttpReadData(request: Handle, buffer: *mut c_void, size: u32, read: *mut u32) -> i32;
    fn WinHttpCloseHandle(handle: Handle) -> i32;
}

#[link(name = "shell32")]
extern "system" {
    fn ShellExecuteW(
        window: Handle,
        verb: *const u16,
        file: *const u16,
        parameters: *const u16,
        folder: *const u16,
        show: i32,
    ) -> Handle;
}

// From the C runtime, which is built in.
extern "C" {
    fn _kbhit() -> i32;
    fn _getwch() -> u16;
}

/// A text as Windows wants it.
fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

/// The time of day, as 23:59:59.
pub fn clock() -> String {
    let mut now = SystemTime::default();
    // SAFETY: `now` is a valid SYSTEMTIME to write to.
    unsafe { GetLocalTime(&mut now) };
    format!("{:02}:{:02}:{:02}", now.hour, now.minute, now.second)
}

/// The day, as 2026-12-22.
pub fn date() -> String {
    let mut now = SystemTime::default();
    // SAFETY: `now` is a valid SYSTEMTIME to write to.
    unsafe { GetLocalTime(&mut now) };
    format!("{}-{:02}-{:02}", now.year, now.month, now.day)
}

// ---------------------------------------------------------------- the game

const DEFAULT_PORT: u16 = 2942;

pub struct Game {
    pub pid: u32,
    /// None if Windows does not tell us the game's folder.
    pub log: Option<PathBuf>,
    /// Where the telemetry service may be, likeliest first.
    pub ports: Vec<u16>,
}

/// Every running copy of the game.
pub fn games(exe: &str) -> Vec<Game> {
    let pids = process_ids(exe);
    let listeners = if pids.is_empty() { Vec::new() } else { listeners() };
    let game = |pid: u32| {
        // The game has other open ports that are not local. Leave those alone, except
        // for the default port, which is open to the network with Local Services
        // Access set to External.
        let mut ports: Vec<u16> = listeners
            .iter()
            .filter(|(owner, address, port)| {
                *owner == pid
                    && (*address == Ipv4Addr::LOCALHOST
                        || (*address == Ipv4Addr::UNSPECIFIED && *port == DEFAULT_PORT))
            })
            .map(|listener| listener.2)
            .collect();
        ports.sort_by_key(|&port| (port != DEFAULT_PORT, port));
        ports.dedup();
        // ...\StarCitizen\LIVE\Bin64\StarCitizen.exe
        let log = exe_path(pid).and_then(|path| Some(path.parent()?.parent()?.join("Game.log")));
        Game { pid, log, ports }
    };
    pids.into_iter().map(game).collect()
}

fn process_ids(exe: &str) -> Vec<u32> {
    let mut found = Vec::new();
    let size = std::mem::size_of::<ProcessEntry>() as u32;
    let mut entry = ProcessEntry {
        size,
        usage: 0,
        pid: 0,
        heap: 0,
        module: 0,
        threads: 0,
        parent: 0,
        priority: 0,
        flags: 0,
        exe: [0; 260],
    };
    // SAFETY: `entry` is a valid PROCESSENTRY32W with its size filled in, and the
    // snapshot is closed exactly once.
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(0x2, 0); // TH32CS_SNAPPROCESS
        if snapshot == INVALID_HANDLE {
            return found;
        }
        let mut more = Process32FirstW(snapshot, &mut entry);
        while more != 0 {
            let end = entry.exe.iter().position(|&c| c == 0).unwrap_or(entry.exe.len());
            if String::from_utf16_lossy(&entry.exe[..end]).eq_ignore_ascii_case(exe) {
                found.push(entry.pid);
            }
            more = Process32NextW(snapshot, &mut entry);
        }
        CloseHandle(snapshot);
    }
    found
}

fn exe_path(pid: u32) -> Option<PathBuf> {
    let mut name = vec![0u16; 32_768];
    let mut size = name.len() as u32;
    // SAFETY: `name` has room for `size` characters, and the handle is closed exactly once.
    let found = unsafe {
        let process = OpenProcess(0x1000, 0, pid); // PROCESS_QUERY_LIMITED_INFORMATION
        if process.is_null() {
            return None;
        }
        let found = QueryFullProcessImageNameW(process, 0, name.as_mut_ptr(), &mut size) != 0;
        CloseHandle(process);
        found
    };
    found.then(|| PathBuf::from(OsString::from_wide(&name[..size as usize])))
}

/// (process id, address, port) of every listening IPv4 port.
fn listeners() -> Vec<(u32, Ipv4Addr, u16)> {
    const ROW: usize = 6; // state, address, port, remote address, remote port, process id
    let mut table: Vec<u32> = Vec::new();
    for _ in 0..5 {
        // The table can grow between asking for its size and reading it.
        let mut size = (table.len() * 4) as u32;
        let target = if table.is_empty() { null_mut() } else { table.as_mut_ptr() as *mut c_void };
        // SAFETY: `target` is null or has room for `size` bytes.
        // 2 = AF_INET, 3 = TCP_TABLE_OWNER_PID_LISTENER
        let result = unsafe { GetExtendedTcpTable(target, &mut size, 0, 2, 3, 0) };
        if result == 0 && !table.is_empty() {
            let count = table[0] as usize;
            return table[1..]
                .chunks_exact(ROW)
                .take(count)
                .map(|row| (row[5], Ipv4Addr::from(row[1].to_ne_bytes()), u16::from_be(row[2] as u16)))
                .collect();
        }
        table = vec![0; (size as usize + 3) / 4 + ROW];
    }
    Vec::new()
}

// ---------------------------------------------------------------- encryption

/// Encrypts for this Windows account on this PC (DPAPI).
pub fn encrypt(data: &[u8]) -> Option<Vec<u8>> {
    let input = Blob { size: data.len() as u32, data: data.as_ptr() as *mut u8 };
    let mut output = Blob { size: 0, data: null_mut() };
    // SAFETY: `input` describes `data`, which Windows only reads. 1 = never show a prompt.
    unsafe {
        let ok = CryptProtectData(&input, null(), null(), null(), null(), 1, &mut output);
        take_blob(ok, output)
    }
}

/// None if this was not encrypted by this Windows account on this PC.
pub fn decrypt(data: &[u8]) -> Option<Vec<u8>> {
    let input = Blob { size: data.len() as u32, data: data.as_ptr() as *mut u8 };
    let mut output = Blob { size: 0, data: null_mut() };
    // SAFETY: as in `encrypt`.
    unsafe {
        let ok = CryptUnprotectData(&input, null_mut(), null(), null(), null(), 1, &mut output);
        take_blob(ok, output)
    }
}

/// SAFETY: if `ok` is not 0, `blob` must be the output of a DPAPI call.
unsafe fn take_blob(ok: i32, blob: Blob) -> Option<Vec<u8>> {
    if ok == 0 || blob.data.is_null() {
        return None;
    }
    let data = std::slice::from_raw_parts(blob.data, blob.size as usize).to_vec();
    LocalFree(blob.data as *mut c_void);
    Some(data)
}

// ---------------------------------------------------------------- the internet

/// A connection or request of WinHTTP, closed once it is no longer needed.
struct Http(Handle);

impl Http {
    fn new(handle: Handle) -> Option<Http> {
        (!handle.is_null()).then_some(Http(handle))
    }
}

impl Drop for Http {
    fn drop(&mut self) {
        // SAFETY: `new` made sure that it is a handle, and it is closed exactly once.
        unsafe { WinHttpCloseHandle(self.0) };
    }
}

/// What a web server answered. The order matters: the first is closed first.
struct Answer {
    request: Http,
    _connection: Http,
    _session: Http,
}

impl Answer {
    /// Asks over HTTPS and goes nowhere else. Windows checks the certificate. Sends no
    /// cookies, and only the program's name.
    fn new(verb: &str, host: &str, path: &str, headers: &str) -> Option<Answer> {
        const PATIENCE: i32 = 10_000; // milliseconds, for each step
        let (agent, host, verb, path) = (wide("StarParable"), wide(host), wide(verb), wide(path));
        let headers = wide(headers);
        let length = headers.len() as u32 - 1; // without the 0 at the end
        let start = if length == 0 { null() } else { headers.as_ptr() };
        let features: u32 = 1 | 2 | 4; // no cookies, no following of redirects, no logging in

        // SAFETY: all texts end with 0 and outlive the calls, and `features` has the size given.
        unsafe {
            let session = Http::new(WinHttpOpen(agent.as_ptr(), 4, null(), null(), 0))?; // 4 = the usual proxy
            WinHttpSetTimeouts(session.0, PATIENCE, PATIENCE, PATIENCE, PATIENCE);
            let connection = Http::new(WinHttpConnect(session.0, host.as_ptr(), 443, 0))?;
            let request = Http::new(WinHttpOpenRequest(
                connection.0,
                verb.as_ptr(),
                path.as_ptr(),
                null(),
                null(),
                null(),
                0x0080_0000, // WINHTTP_FLAG_SECURE
            ))?;
            let features = &features as *const u32 as *const c_void;
            let answered = WinHttpSetOption(request.0, 63, features, 4) != 0 // WINHTTP_OPTION_DISABLE_FEATURE
                && WinHttpSendRequest(request.0, start, length, null(), 0, 0, 0) != 0
                && WinHttpReceiveResponse(request.0, null()) != 0;
            answered.then_some(Answer { request, _connection: connection, _session: session })
        }
    }

    /// The address in the answer.
    fn location(&self) -> Option<String> {
        self.text(33) // WINHTTP_QUERY_LOCATION
    }

    fn text(&self, header: u32) -> Option<String> {
        let mut address = [0u16; 4096];
        let mut size = std::mem::size_of_val(&address) as u32; // in bytes
        let target = address.as_mut_ptr() as *mut c_void;
        // SAFETY: `address` has the size given.
        let found =
            unsafe { WinHttpQueryHeaders(self.request.0, header, null(), target, &mut size, null_mut()) };
        String::from_utf16(address.get(..size as usize / 2).filter(|_| found != 0)?).ok()
    }

    fn number(&self, header: u32) -> Option<u32> {
        let (mut number, mut size) = (0u32, 4);
        let target = &mut number as *mut u32 as *mut c_void;
        let what = header | 0x2000_0000;
        // SAFETY: with this WINHTTP_QUERY_FLAG_NUMBER, the answer takes 4 bytes.
        let found =
            unsafe { WinHttpQueryHeaders(self.request.0, what, null(), target, &mut size, null_mut()) };
        (found != 0).then_some(number)
    }

    /// How much of what follows went into `buffer`. 0 at the end.
    fn read(&self, buffer: &mut [u8]) -> Option<usize> {
        let mut read = 0;
        let target = buffer.as_mut_ptr() as *mut c_void;
        // SAFETY: `buffer` has the size given.
        let fine = unsafe { WinHttpReadData(self.request.0, target, buffer.len() as u32, &mut read) };
        (fine != 0).then_some(read as usize)
    }
}

const OFFLINE: &str = "There is no connection to the download.";

/// Where a web server sends those who ask for this page.
pub fn redirect(host: &str, path: &str) -> Option<String> {
    Answer::new("HEAD", host, path, "")?.location()
}

/// Passes on a file from the internet, piece by piece, with the size of the whole. Ends early
/// if `take` fails. It is only fine if all of it arrived.
pub fn download(
    host: &str,
    path: &str,
    mut take: impl FnMut(&[u8], u32) -> Result<(), String>,
) -> Result<(), String> {
    let answer = Answer::new("GET", host, path, "").ok_or(OFFLINE)?;
    let status = answer.number(19).unwrap_or(0); // WINHTTP_QUERY_STATUS_CODE
    if status != 200 {
        return Err(format!("The download is not there (error {status})."));
    }
    let size = answer.number(5).ok_or("The download does not say its size.")?; // WINHTTP_QUERY_CONTENT_LENGTH
    pass_on(&answer, size, |bytes| take(bytes, size))
}

/// The same for the bytes from the first number up to the second one. Returns the size of the whole.
pub fn download_part(
    host: &str,
    path: &str,
    (from, to): (u64, u64),
    take: impl FnMut(&[u8]) -> Result<(), String>,
) -> Result<u64, String> {
    let range = format!("Range: bytes={from}-{}", to.saturating_sub(1));
    // An update asks for many parts, and now and then one gets no answer. That must not cost all of it.
    let ask = |attempt: u64| {
        std::thread::sleep(std::time::Duration::from_millis(500 * attempt));
        Answer::new("GET", host, path, &range)
    };
    let answer = (0..3).find_map(ask).ok_or(OFFLINE)?;
    // "bytes 0-99/12345". 53 = WINHTTP_QUERY_CONTENT_RANGE
    let given = answer.text(53).filter(|_| answer.number(19) == Some(206)).unwrap_or_default();
    let whole = given.strip_prefix(&format!("bytes {from}-{}/", to.saturating_sub(1)));
    let whole = whole.and_then(|whole| whole.parse().ok()).ok_or("The download only comes as a whole.")?;
    let size = answer.number(5).filter(|size| u64::from(*size) == to - from);
    pass_on(&answer, size.ok_or("A part of the download has the wrong size.")?, take)?;
    Ok(whole)
}

fn pass_on(
    answer: &Answer,
    size: u32,
    mut take: impl FnMut(&[u8]) -> Result<(), String>,
) -> Result<(), String> {
    let (mut buffer, mut left) = (vec![0; 1 << 16], size as usize);
    loop {
        match answer.read(&mut buffer) {
            Some(0) if left == 0 => return Ok(()),
            Some(read) if (1..=left).contains(&read) => {
                take(&buffer[..read])?;
                left -= read;
            }
            _ => return Err("The connection broke off in the middle of the download.".into()),
        }
    }
}

/// Opens a web page in the player's browser, or our log in the editor. Only for addresses that are
/// part of the program.
pub fn open_page(address: &str) -> bool {
    let (verb, address) = (wide("open"), wide(address));
    // SAFETY: both texts end with 0 and outlive the call. 1 = SW_SHOWNORMAL
    let result = unsafe { ShellExecuteW(null_mut(), verb.as_ptr(), address.as_ptr(), null(), null(), 1) };
    result as usize > 32
}

// ---------------------------------------------------------------- sound

const SND_ASYNC: u32 = 0x1;
const SND_NODEFAULT: u32 = 0x2;
const SND_MEMORY: u32 = 0x4;

pub struct Speaker {
    playing: Vec<u8>, // Windows reads from this while it plays
    voice: Option<*mut c_void>,
}

impl Speaker {
    pub fn new() -> Speaker {
        Speaker { playing: Vec::new(), voice: None }
    }

    /// Plays a .wav file from memory and stops the one before. Its header must be right:
    /// Windows believes it. False if it cannot be played.
    pub fn play(&mut self, wav: Vec<u8>, until_done: bool) -> bool {
        self.silence(); // the Windows voice must not talk over the recording
        self.playing = wav;
        let mode = if until_done { 0 } else { SND_ASYNC };
        let sound = self.playing.as_ptr() as *const c_void;
        // SAFETY: `playing` stays in place until `stop`, which comes before every change to it.
        unsafe { PlaySoundW(sound, null_mut(), SND_MEMORY | SND_NODEFAULT | mode) != 0 }
    }

    /// Stops the recording and the Windows voice.
    pub fn silence(&mut self) {
        if self.voice.is_some() {
            self.say("", 0);
        }
        self.stop();
    }

    fn stop(&mut self) {
        // SAFETY: no sound means: stop. It returns once Windows is done with the memory.
        unsafe { PlaySoundW(null(), null_mut(), 0) };
    }

    /// Says a text with the Windows voice, at a volume from 0 to 100, and returns at once.
    /// False if there is none: the warning is still on the screen.
    pub fn say(&mut self, text: &str, volume: u8) -> bool {
        type SetVolume = unsafe extern "system" fn(*mut c_void, u16) -> i32;
        type Speak = unsafe extern "system" fn(*mut c_void, *const u16, u32, *mut u32) -> i32;
        let voice = match self.voice.or_else(new_voice) {
            Some(voice) => voice,
            None => return false,
        };
        self.voice = Some(voice);
        self.stop();
        let text = wide(text);
        // SAFETY: `voice` is an ISpVoice that is never released. In sapi51.h, Speak is
        // entry 20 of its function table and SetVolume is entry 30. Windows copies the text.
        unsafe {
            let table = *(voice as *const *const *const c_void);
            let speak: Speak = std::mem::transmute(*table.add(20));
            let set_volume: SetVolume = std::mem::transmute(*table.add(30));
            // 1 = in the background, 2 = now, instead of what it was saying, 16 = plain text
            set_volume(voice, volume.min(100) as u16) >= 0
                && speak(voice, text.as_ptr(), 1 | 2 | 16, null_mut()) >= 0
        }
    }
}

impl Drop for Speaker {
    fn drop(&mut self) {
        self.stop();
    }
}

fn new_voice() -> Option<*mut c_void> {
    const SP_VOICE: Guid = Guid(0x96749377, 0x3391, 0x11d2, [0x9e, 0xe3, 0x00, 0xc0, 0x4f, 0x79, 0x73, 0x96]);
    const ISP_VOICE: Guid =
        Guid(0x6c44df74, 0x72b9, 0x4992, [0xa1, 0xec, 0xef, 0x99, 0x6e, 0x04, 0x22, 0xd4]);
    let mut voice = null_mut();
    // SAFETY: the two ids belong together, and `voice` is valid to write to.
    let result = unsafe {
        CoInitializeEx(null(), 0);
        CoCreateInstance(&SP_VOICE, null(), 0x17, &ISP_VOICE, &mut voice) // any kind of server
    };
    (result >= 0 && !voice.is_null()).then_some(voice)
}

// ---------------------------------------------------------------- the console

const OUTPUT: u32 = -11i32 as u32;
const ERRORS: u32 = -12i32 as u32;

/// Whether the output goes to a file or another program.
fn has_output() -> bool {
    // SAFETY: plain questions. 1 is a file, and 3 is another program.
    unsafe { matches!(GetFileType(GetStdHandle(OUTPUT)), 1 | 3) }
}

/// Sends the output to the console that we have by now.
fn use_console() {
    use std::os::windows::io::IntoRawHandle;
    for which in [OUTPUT, ERRORS] {
        let console = std::fs::OpenOptions::new().read(true).write(true).open("CONOUT$");
        // SAFETY: the handle is open, and stays open until the program ends.
        console.into_iter().for_each(|file| unsafe {
            SetStdHandle(which, file.into_raw_handle() as Handle);
        });
    }
}

/// Finds somewhere to print to: where the output already goes, or the console that the program
/// was started from. False if there is none, as after a double-click.
pub fn find_output() -> bool {
    if has_output() {
        return true;
    }
    // SAFETY: a plain call. -1 is the program that started this one.
    let found = unsafe { AttachConsole(u32::MAX) } != 0;
    if found {
        use_console();
    }
    found
}

/// Opens a console of our own. If the output already goes somewhere, that is enough, and the one
/// that the program was started from is only there for its keyboard.
pub fn open_console() {
    // SAFETY: plain calls.
    unsafe {
        if has_output() {
            AttachConsole(u32::MAX);
        } else {
            AllocConsole();
            use_console();
        }
    }
}

const QUICK_EDIT: u32 = 0x40;
const EXTENDED: u32 = 0x80;
const COLORS: u32 = 0x4; // and other escape codes
const UNKNOWN: u32 = u32::MAX;
static ORIGINAL_MODE: AtomicU32 = AtomicU32::new(UNKNOWN);
static ORIGINAL_OUTPUT: AtomicU32 = AtomicU32::new(UNKNOWN);

/// The keyboard side of our window, even if standard input is something else.
/// None without a window.
fn console() -> Option<std::fs::File> {
    std::fs::OpenOptions::new().read(true).write(true).open("CONIN$").ok()
}

/// Whether there is a keyboard to read from.
pub fn has_keyboard() -> bool {
    console().is_some()
}

/// In the classic Windows console, a click starts a selection and freezes the
/// program. Switch that off, except while a right-click has to paste. It is put
/// back the way it was when the program closes.
pub fn select_with_mouse(allowed: bool) {
    if let Some(console) = console() {
        let mut mode = 0;
        // SAFETY: `console` is open, and `mode` is valid to write to.
        unsafe {
            if GetConsoleMode(console.as_raw_handle() as Handle, &mut mode) == 0 {
                return;
            }
            if ORIGINAL_MODE.load(Ordering::Relaxed) == UNKNOWN {
                ORIGINAL_MODE.store(mode, Ordering::Relaxed);
                SetConsoleCtrlHandler(on_close, 1);
            }
            let mode = if allowed { mode | QUICK_EDIT } else { mode & !QUICK_EDIT };
            SetConsoleMode(console.as_raw_handle() as Handle, mode | EXTENDED);
        }
    }
}

/// Lets our window show colors and move the cursor. False if it cannot, or if the output
/// goes somewhere else. Also put back when the program closes.
pub fn show_colors() -> bool {
    let output = std::io::stdout().as_raw_handle() as Handle;
    let mut mode = 0;
    // SAFETY: `mode` is valid to write to. Windows refuses a handle that is not a console.
    unsafe {
        if GetConsoleMode(output, &mut mode) == 0 || SetConsoleMode(output, mode | COLORS) == 0 {
            return false;
        }
        ORIGINAL_OUTPUT.store(mode, Ordering::Relaxed);
    }
    true
}

/// How many columns and rows of our window are in sight. None without a window.
pub fn window_size() -> Option<(usize, usize)> {
    let mut info = ScreenInfo::default();
    // SAFETY: `info` is valid to write to. Windows refuses a handle that is not a console.
    if unsafe { GetConsoleScreenBufferInfo(std::io::stdout().as_raw_handle() as Handle, &mut info) } == 0 {
        return None;
    }
    let [left, top, right, bottom] = info.window.map(i32::from);
    Some((usize::try_from(right - left + 1).ok()?, usize::try_from(bottom - top + 1).ok()?))
}

/// Windows calls this on Ctrl+C and when the window closes.
extern "system" fn on_close(_: u32) -> i32 {
    let mode = ORIGINAL_MODE.load(Ordering::Relaxed);
    if let (Some(console), true) = (console(), mode != UNKNOWN) {
        // SAFETY: `console` is open.
        unsafe { SetConsoleMode(console.as_raw_handle() as Handle, mode | EXTENDED) };
    }
    let mode = ORIGINAL_OUTPUT.load(Ordering::Relaxed);
    if mode != UNKNOWN {
        // The cursor was hidden, and what comes next must not stick to the panel.
        println!("\x1b[?25h");
        // SAFETY: as in `show_colors`.
        unsafe { SetConsoleMode(std::io::stdout().as_raw_handle() as Handle, mode) };
    }
    0 // carry on closing
}

/// Closes the program as Ctrl+C would.
pub fn quit() -> ! {
    on_close(0);
    std::process::exit(0)
}

/// A key that was typed and not read yet. Does not wait.
pub fn key_pressed() -> Option<char> {
    // SAFETY: plain C functions without arguments.
    if unsafe { _kbhit() } == 0 {
        return None;
    }
    read_key()
}

/// Waits for a key and does not show it. None for keys without a character, or
/// when there is no keyboard to read.
pub fn read_key() -> Option<char> {
    // SAFETY: as in `key_pressed`.
    let key = unsafe { _getwch() };
    match key {
        0x00 | 0xe0 => {
            // An arrow or function key: the second half says which. (It also stands for
            // a typed "à", which no passphrase can have.)
            unsafe { _getwch() };
            None
        }
        0xffff => None,
        _ => char::from_u32(key as u32),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layouts_match_windows() {
        assert_eq!(std::mem::size_of::<ProcessEntry>(), 568); // on 64-bit Windows
        assert_eq!(std::mem::size_of::<Blob>(), 16);
        assert_eq!(std::mem::size_of::<SystemTime>(), 16);
        assert_eq!(std::mem::size_of::<Guid>(), 16);
    }

    #[test]
    fn encryption_round_trip() {
        let secret = encrypt(b"a passphrase").unwrap();
        assert!(!secret.windows(12).any(|part| part == b"a passphrase"));
        assert_eq!(decrypt(&secret).unwrap(), b"a passphrase");
        assert_eq!(decrypt(b"something else"), None);
        assert_eq!(decrypt(b""), None);
    }

    #[test]
    fn finds_a_program_and_its_ports() {
        let local = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let open = std::net::TcpListener::bind("127.0.0.2:0").unwrap();
        let (local, other) = (local.local_addr().unwrap().port(), open.local_addr().unwrap().port());
        let me = std::env::current_exe().unwrap();
        let name = me.file_name().unwrap().to_str().unwrap().to_uppercase();
        let found = games(&name);
        // Another copy of these tests may be running too.
        let this = found.iter().find(|game| game.ports.contains(&local)).unwrap();
        assert!(!found.iter().any(|game| game.ports.contains(&other)));
        let log = me.parent().unwrap().parent().unwrap().join("Game.log");
        assert_eq!(this.log.as_deref(), Some(log.as_path()));
        assert!(games("no-such-program.exe").is_empty());
    }

    #[test]
    fn the_windows_voice_exists() {
        if std::env::var_os("CI").is_some() {
            return; // build servers have no sound
        }
        let mut speaker = Speaker::new();
        assert!(speaker.say("Silence.", 0));
        assert!(speaker.say("More silence.", 0));
    }
}
