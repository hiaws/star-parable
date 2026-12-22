//! Downloads only what is new in a .zip. Most of a version or a package are recordings, and hardly
//! any of them change, so an update takes less than a megabyte in place of eighty.
//!
//! The end of a .zip lists every file in it, with its size and a checksum. That comes first. Files
//! that are here already are copied, and only the others are downloaded, with their own small .zip
//! around them, which Windows unpacks like any other. At the end, every file has to match the list.
//!
//! Whoever calls this downloads all of it if anything goes wrong here, so it can afford to be picky.

use crate::install::{self, all_inside};
use crate::sha256::Sha256;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

const LISTED: u32 = 0x0201_4b50; // starts each file in the list
const END: u32 = 0x0605_4b50;
const END_SIZE: usize = 22;
const LONGEST: u64 = 4 << 20; // for the list
const FIRST: u64 = 1 << 17; // bytes from the end that most likely have all of the list
const GAP: u64 = 1 << 18; // what is not needed, but takes no longer than asking again
const PART: &str = "new-files.zip";

/// Takes what arrives.
pub type Take<'a> = &'a mut dyn FnMut(&[u8]) -> Result<(), String>;
/// Passes on the bytes of the .zip from the first number up to the second one, and returns how
/// large all of it is.
pub type Source<'a> = &'a dyn Fn(u64, u64, Take) -> Result<u64, String>;

/// What to put together, and where.
pub struct Patch<'a> {
    pub source: Source<'a>,
    pub top: &'a str,                   // the folder in the .zip
    pub here: &'a Path,                 // what that folder has now
    pub work: &'a Path,                 // gets the new one
    pub fits: &'a dyn Fn(&str) -> bool, // whether these can be the names in the .zip
    pub list: Option<&'a str>,          // the SHA-256 of the list of files, if somebody told us
    pub stop: &'a AtomicBool,
}

/// How many bytes are here, how many have to come, and how large the whole .zip is.
pub struct Progress {
    pub done: u64,
    pub new: u64,
    pub whole: u64,
}

/// A file in the .zip.
struct Entry {
    name: String,
    sum: u32,
    size: u64,
    from: u64, // where it is, with its header
    to: u64,
    record: Vec<u8>, // what the list says
}

impl Patch<'_> {
    pub fn fetch(&self, say: &dyn Fn(Progress)) -> Result<(), String> {
        let (entries, whole) = self.list()?;
        let names: String = entries.iter().map(|entry| format!("{}\n", entry.name)).collect();
        if !all_inside(&names, self.top) || !(self.fits)(&names) || !names.is_ascii() {
            return Err("The .zip has other files than expected.".into());
        }
        let files = || entries.iter().filter(|entry| !entry.name.ends_with('/'));
        let mut missing = Vec::new();
        for entry in files() {
            self.check()?;
            let own =
                self.here.join(entry.name.strip_prefix(self.top).unwrap_or_default().trim_start_matches('/'));
            if entry.is(&own) {
                let copy = self.work.join(&entry.name);
                fs::create_dir_all(copy.parent().unwrap_or(self.work))
                    .and_then(|_| fs::copy(&own, &copy))
                    .map_err(|e| format!("A file cannot be copied: {e}"))?;
            } else {
                missing.push(entry);
            }
        }
        let new: u64 = missing.iter().map(|entry| entry.to - entry.from).sum();
        if new > whole / 2 {
            return Err("Most of it is new.".into());
        }
        if !missing.is_empty() {
            let part = self.work.join(PART);
            self.download(&missing, &part, &|done| say(Progress { done, new, whole }))?;
            install::unpack(&part, self.work, |_| true, "", self.stop)?;
            let _ = fs::remove_file(&part);
        }
        for entry in files() {
            self.check()?;
            if !entry.is(&self.work.join(&entry.name)) {
                return Err(format!("{} did not arrive as it should.", entry.name));
            }
        }
        Ok(())
    }

    fn check(&self) -> Result<(), String> {
        match self.stop.load(Ordering::Relaxed) {
            true => Err("Cancelled.".into()),
            false => Ok(()),
        }
    }

    fn read(&self, from: u64, to: u64) -> Result<(Vec<u8>, u64), String> {
        let mut data = Vec::new();
        let whole = (self.source)(from, to, &mut |bytes| {
            self.check()?;
            data.extend_from_slice(bytes);
            Ok(())
        })?;
        match data.len() as u64 == to - from {
            true => Ok((data, whole)),
            false => Err("A part of the .zip is missing.".into()),
        }
    }

    /// The files in the .zip, in the order they are in, and how large it is.
    fn list(&self) -> Result<(Vec<Entry>, u64), String> {
        const ODD: &str = "The list of files in the .zip cannot be read.";
        let (_, whole) = self.read(0, 1)?;
        let start = whole.saturating_sub(FIRST);
        let (tail, _) = self.read(start, whole)?;
        let end = tail.len().checked_sub(END_SIZE).ok_or(ODD)?;
        let (size, from) = (number(&tail, end + 12, 4).ok_or(ODD)?, number(&tail, end + 16, 4).ok_or(ODD)?);
        // Nothing may follow, and nothing may be too large for the simple kind of .zip.
        let fine = number(&tail, end, 4) == Some(END.into())
            && number(&tail, end + 20, 2) == Some(0)
            && from + size == start + end as u64
            && size <= LONGEST;
        if !fine {
            return Err(ODD.into());
        }
        let list = match from.checked_sub(start) {
            Some(at) => tail[at as usize..end].to_vec(),
            None => self.read(from, from + size)?.0,
        };
        if let Some(expected) = self.list {
            let mut sum = Sha256::new();
            sum.add(&list);
            if sum.hex() != expected {
                return Err("The .zip is not the one that was announced.".into());
            }
        }
        let mut entries = entries(&list).ok_or(ODD)?;
        entries.sort_by_key(|entry| entry.from);
        // Each file ends where the next one begins, and the last one where the list does.
        let ends: Vec<u64> = entries.iter().skip(1).map(|entry| entry.from).chain([from]).collect();
        for (entry, end) in entries.iter_mut().zip(ends) {
            entry.to = end;
        }
        let good = entries.iter().all(|entry| entry.from < entry.to);
        good.then_some((entries, whole)).ok_or_else(|| ODD.into())
    }

    /// Downloads these files into a .zip of their own.
    fn download(&self, entries: &[&Entry], part: &Path, say: &dyn Fn(u64)) -> Result<(), String> {
        let cannot = |e| format!("The download cannot be saved: {e}");
        let mut file = File::create(part).map_err(cannot)?;
        let mut done = 0;
        let mut rest = entries;
        while let Some(first) = rest.first() {
            let near = rest.windows(2).take_while(|pair| pair[1].from - pair[0].to <= GAP).count() + 1;
            let (wanted, others) = rest.split_at(near);
            rest = others;
            let mut at = first.from;
            let to = wanted[near - 1].to;
            (self.source)(first.from, to, &mut |bytes| {
                self.check()?;
                let end = at + bytes.len() as u64;
                for entry in wanted.iter().filter(|entry| entry.from < end && at < entry.to) {
                    let piece = entry.from.max(at) - at..entry.to.min(end) - at;
                    file.write_all(&bytes[piece.start as usize..piece.end as usize]).map_err(cannot)?;
                    done += piece.end - piece.start;
                }
                at = end;
                say(done);
                Ok(())
            })?;
            if at != to {
                return Err("A part of the .zip is missing.".into());
            }
        }
        let (mut list, mut at) = (Vec::new(), 0u32);
        for entry in entries {
            let start = list.len();
            list.extend_from_slice(&entry.record);
            list[start + 42..start + 46].copy_from_slice(&at.to_le_bytes()); // where it is now
            at += (entry.to - entry.from) as u32;
        }
        let (count, size) = (entries.len() as u16, list.len() as u32);
        list.extend(END.to_le_bytes());
        list.extend([0; 4]);
        list.extend([count.to_le_bytes(), count.to_le_bytes()].concat());
        list.extend([size.to_le_bytes(), at.to_le_bytes()].concat());
        list.extend([0; 2]);
        file.write_all(&list).and_then(|_| file.flush()).map_err(cannot)
    }
}

impl Entry {
    /// Whether this file has the same in it.
    fn is(&self, file: &Path) -> bool {
        let same_size = fs::metadata(file).map_or(false, |data| data.is_file() && data.len() == self.size);
        same_size && checksum(file).map_or(false, |sum| sum == self.sum)
    }
}

/// A number of up to 4 bytes, the smallest part first.
fn number(data: &[u8], at: usize, size: usize) -> Option<u64> {
    let bytes = data.get(at..at.checked_add(size)?)?;
    Some(bytes.iter().rev().fold(0, |number, byte| number << 8 | u64::from(*byte)))
}

/// What the list says. Where each file ends is not in there.
fn entries(list: &[u8]) -> Option<Vec<Entry>> {
    let mut entries = Vec::new();
    let mut at = 0;
    while at < list.len() {
        let field = |place: usize, size: usize| number(list, at + place, size);
        if field(0, 4)? != LISTED.into() {
            return None;
        }
        let (name, more) = (field(28, 2)? as usize, (field(30, 2)? + field(32, 2)?) as usize);
        let next = at + 46 + name + more;
        let text = String::from_utf8(list.get(at + 46..at + 46 + name)?.to_vec()).ok()?;
        entries.push(Entry {
            name: text.replace('\\', "/"),
            sum: field(16, 4)? as u32,
            size: field(24, 4)?,
            from: field(42, 4)?,
            to: 0,
            record: list.get(at..next)?.to_vec(),
        });
        at = next;
    }
    Some(entries)
}

/// The CRC-32 of a file, as a .zip has it.
fn checksum(file: &Path) -> std::io::Result<u32> {
    let mut table = [0u32; 256];
    for (number, slot) in table.iter_mut().enumerate() {
        *slot = (0..8).fold(number as u32, |sum, _| sum >> 1 ^ if sum & 1 == 1 { 0xedb8_8320 } else { 0 });
    }
    let mut file = File::open(file)?;
    let (mut buffer, mut sum) = (vec![0; 1 << 16], !0u32);
    loop {
        match file.read(&mut buffer)? {
            0 => return Ok(!sum),
            read => {
                for byte in &buffer[..read] {
                    sum = sum >> 8 ^ table[(sum as u8 ^ byte) as usize];
                }
            }
        }
    }
}

/// "0.7": megabytes, for people.
pub fn megabytes(bytes: u64) -> String {
    let tenths = (bytes + 50_000) / 100_000;
    match tenths {
        0..=99 => format!("{}.{}", tenths / 10, tenths % 10),
        _ => (tenths / 10).to_string(),
    }
}

/// Deletes what a failed attempt left.
pub fn clear(work: &Path, top: &str) {
    let _ = install::patiently(|| install::remove(&work.join(top)));
    let _ = fs::remove_file(PathBuf::from(work).join(PART));
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};
    use std::process::Command;

    struct Case {
        folder: PathBuf,
        zip: RefCell<Vec<u8>>,
        asked: Cell<u64>, // bytes
        list: Option<String>,
    }

    /// Hard to make smaller, and different for each number.
    fn sound(seed: u32, size: usize) -> Vec<u8> {
        let next = |now: &mut u32| {
            *now = now.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            Some((*now >> 24) as u8)
        };
        std::iter::repeat(()).scan(seed, |now, _| next(now)).take(size).collect()
    }

    impl Case {
        /// The new version has 40 sounds and a program, and the old one is here.
        fn new(name: &str) -> Case {
            let folder =
                std::env::temp_dir().join(format!("star-parable-patch-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&folder);
            for (place, version) in [("here", "old"), ("new/Top", "new")] {
                let place = folder.join(place);
                fs::create_dir_all(place.join("alerts/fuel")).unwrap();
                for number in 0..40 {
                    let file = place.join(format!("alerts/fuel/low_{number}.wav"));
                    fs::write(file, sound(number, 50_000)).unwrap();
                }
                fs::write(place.join("program.exe"), format!("the {version} program").repeat(50)).unwrap();
            }
            fs::write(folder.join("new/Top/alerts/fuel/low_7.wav"), sound(99, 50_000)).unwrap();
            fs::write(folder.join("new/Top/alerts/fuel/low_30.wav"), sound(98, 40_000)).unwrap();
            fs::write(folder.join("new/Top/alerts/fuel/more.txt"), "hello").unwrap();
            fs::write(folder.join("new/Top/empty.txt"), "").unwrap();
            fs::remove_file(folder.join("new/Top/alerts/fuel/low_3.wav")).unwrap();
            fs::create_dir(folder.join("work")).unwrap();
            // As build.ps1 does it
            let made = Command::new("powershell")
                .args(["-NoProfile", "-Command", "Compress-Archive new\\Top new.zip"])
                .current_dir(&folder)
                .status();
            assert!(made.unwrap().success());
            let zip = RefCell::new(fs::read(folder.join("new.zip")).unwrap());
            Case { folder, zip, asked: Cell::new(0), list: None }
        }

        fn fetch(&self) -> Result<(), String> {
            let source = |from: u64, to: u64, take: Take| {
                let zip = self.zip.borrow();
                self.asked.set(self.asked.get() + to - from);
                let part = zip.get(from as usize..to as usize).ok_or("There is no such part.")?;
                part.chunks(7_000).try_for_each(take)?;
                Ok(zip.len() as u64)
            };
            let patch = Patch {
                source: &source,
                top: "Top",
                here: &self.folder.join("here"),
                work: &self.folder.join("work"),
                fits: &|names| names.contains("Top/program.exe"),
                list: self.list.as_deref(),
                stop: &AtomicBool::new(false),
            };
            patch.fetch(&|progress| assert!(progress.done <= progress.new && progress.new < progress.whole))
        }

        fn files(folder: &Path) -> Vec<(String, Vec<u8>)> {
            let mut files = Vec::new();
            for path in crate::alerts::entries(folder) {
                match path.is_dir() {
                    true => files.extend(Case::files(&path)),
                    false => files
                        .push((path.file_name().unwrap().to_string_lossy().into(), fs::read(&path).unwrap())),
                }
            }
            files
        }

        fn end(self) {
            fs::remove_dir_all(&self.folder).unwrap();
        }
    }

    #[test]
    fn only_what_is_new_is_downloaded() {
        let case = Case::new("new");
        case.fetch().unwrap();
        let (made, wanted) = (case.folder.join("work/Top"), case.folder.join("new/Top"));
        assert!(Case::files(&made) == Case::files(&wanted));
        assert!(!case.folder.join("work").join(PART).exists());
        let whole = case.zip.borrow().len() as u64;
        // Two sounds, the program, and the list with what comes before it
        assert!(case.asked.get() < whole / 3, "{} of {whole}", case.asked.get());
        case.end();
    }

    #[test]
    fn nothing_new_is_fine_too() {
        let case = Case::new("same");
        fs::remove_dir_all(case.folder.join("here")).unwrap();
        fs::rename(case.folder.join("new/Top"), case.folder.join("here")).unwrap();
        case.fetch().unwrap();
        assert!(Case::files(&case.folder.join("work/Top")) == Case::files(&case.folder.join("here")));
        case.end();
    }

    #[test]
    fn whatever_is_odd_is_refused() {
        let mut case = Case::new("odd");
        let good = case.zip.borrow().clone();
        let refused = |case: &Case, why: &str| {
            assert!(case.fetch().is_err(), "{why}");
            clear(&case.folder.join("work"), "Top");
            assert!(crate::alerts::entries(&case.folder.join("work")).is_empty(), "{why}");
        };
        let sound = sound(99, 50_000);
        let at = good.windows(40).position(|part| part == &sound[1000..1040]);
        // Stored or packed: either way, it is somewhere in the file named low_7.
        let name = good.windows(9).position(|part| part == b"low_7.wav").unwrap();
        case.zip.borrow_mut()[at.unwrap_or(name + 20_000)] ^= 1;
        refused(&case, "a damaged sound");
        *case.zip.borrow_mut() = good[..good.len() - 1].to_vec();
        refused(&case, "cut off");
        *case.zip.borrow_mut() = [&good[..], b"more"].concat();
        refused(&case, "something behind it");
        *case.zip.borrow_mut() = b"Not found".to_vec();
        refused(&case, "no .zip");
        *case.zip.borrow_mut() = good.clone();
        let last = good.windows(3).rposition(|part| part == b"Top").unwrap();
        case.zip.borrow_mut()[last..last + 3].copy_from_slice(b"Out");
        refused(&case, "a file outside of its folder");
        *case.zip.borrow_mut() = good.clone();
        case.list = Some("0".repeat(64));
        refused(&case, "not the list that was announced");
        case.list = None;
        fs::remove_dir_all(case.folder.join("here")).unwrap();
        refused(&case, "all of it is new");
        case.end();
    }

    #[test]
    fn sizes_for_people() {
        for (bytes, text) in [(0, "0.0"), (716_000, "0.7"), (9_940_000, "9.9"), (78_827_156, "78")] {
            assert_eq!(megabytes(bytes), text);
        }
    }

    #[test]
    fn a_known_checksum() {
        let file = std::env::temp_dir().join(format!("star-parable-sum-{}", std::process::id()));
        fs::write(&file, "123456789").unwrap();
        assert_eq!(checksum(&file).unwrap(), 0xcbf4_3926);
        fs::remove_file(&file).unwrap();
    }
}
