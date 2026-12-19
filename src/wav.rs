//! Checks .wav files and changes their volume.

use std::time::Duration;

/// A checked .wav file.
pub struct Wav<'a> {
    format: &'a [u8],
    data: &'a [u8],
    sample: Sample,
    bytes_per_second: u32,
}

#[derive(Clone, Copy)]
enum Sample {
    Int8,
    Int16,
    Int24,
    Int32,
    Float32,
}

impl Wav<'_> {
    /// None if it is not a .wav file, or of a kind whose volume we cannot change.
    pub fn parse(file: &[u8]) -> Option<Wav> {
        if file.get(..4)? != b"RIFF" || file.get(8..12)? != b"WAVE" {
            return None;
        }
        let mut rest = &file[12..];
        let mut format: Option<&[u8]> = None;
        loop {
            let size = u32_at(rest, 4)? as usize;
            let name = &rest[..4];
            let body = &rest[8..];
            // A file can be cut short, or claim to be longer than it is.
            let content = &body[..size.min(body.len())];
            if name == b"fmt " {
                format = Some(content);
            } else if name == b"data" {
                return Wav::check(format?, content);
            }
            rest = body.get(size.checked_add(size % 2)?..)?;
        }
    }

    fn check<'a>(format: &'a [u8], data: &'a [u8]) -> Option<Wav<'a>> {
        let channels = u16_at(format, 2)? as u32;
        let rate = u32_at(format, 4)?;
        let frame = u16_at(format, 12)? as u32;
        let bits = u16_at(format, 14)? as u32;
        let kind = match u16_at(format, 0)? {
            0xfffe => u16_at(format, 24)?, // the kind is further back
            kind => kind,
        };
        let sample = match (kind, bits) {
            (1, 8) => Sample::Int8,
            (1, 16) => Sample::Int16,
            (1, 24) => Sample::Int24,
            (1, 32) => Sample::Int32,
            (3, 32) => Sample::Float32,
            _ => return None,
        };
        let bytes_per_second = rate.checked_mul(frame)?;
        if bytes_per_second == 0 || frame != channels * bits / 8 {
            return None;
        }
        let data = &data[..data.len() - data.len() % frame as usize];
        Some(Wav { format, data, sample, bytes_per_second })
    }

    pub fn length(&self) -> Duration {
        Duration::from_secs_f64(self.data.len() as f64 / self.bytes_per_second as f64)
    }

    /// The file again, at a volume from 0 to 100 percent of the recording.
    pub fn at(&self, volume: u8) -> Vec<u8> {
        let mut data = self.data.to_vec();
        if volume < 100 {
            let share = volume as f64 / 100.0;
            let scale = |sample: i32| (sample as f64 * share).round() as i32;
            match self.sample {
                Sample::Int8 => {
                    data.iter_mut().for_each(|b| *b = (scale(*b as i32 - 128) + 128) as u8);
                }
                Sample::Int16 => data.chunks_exact_mut(2).for_each(|b| {
                    let sample = scale(i16::from_le_bytes([b[0], b[1]]) as i32) as i16;
                    b.copy_from_slice(&sample.to_le_bytes());
                }),
                Sample::Int24 => data.chunks_exact_mut(3).for_each(|b| {
                    let sample = scale(i32::from_le_bytes([0, b[0], b[1], b[2]]) >> 8);
                    b.copy_from_slice(&sample.to_le_bytes()[..3]);
                }),
                Sample::Int32 => data.chunks_exact_mut(4).for_each(|b| {
                    let sample = scale(i32::from_le_bytes([b[0], b[1], b[2], b[3]]));
                    b.copy_from_slice(&sample.to_le_bytes());
                }),
                Sample::Float32 => data.chunks_exact_mut(4).for_each(|b| {
                    let sample = f32::from_le_bytes([b[0], b[1], b[2], b[3]]) * share as f32;
                    b.copy_from_slice(&sample.to_le_bytes());
                }),
            }
        }
        // A new header, because Windows trusts the sizes in it.
        let mut body = b"WAVE".to_vec();
        for (name, content) in [(b"fmt ", self.format), (b"data", &data)] {
            body.extend(name);
            body.extend((content.len() as u32).to_le_bytes());
            body.extend(content);
            body.extend(&[0][..content.len() % 2]);
        }
        [b"RIFF", &(body.len() as u32).to_le_bytes()[..], &body].concat()
    }
}

fn u16_at(data: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(data.get(at..at + 2)?.try_into().ok()?))
}

fn u32_at(data: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(data.get(at..at + 4)?.try_into().ok()?))
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub fn wav(kind: u16, bits: u16, data: &[u8]) -> Vec<u8> {
        let frame = bits / 8;
        let mut out = b"RIFF\0\0\0\0WAVELIST\x03\0\0\0abc\0fmt \x10\0\0\0".to_vec();
        out.extend([kind.to_le_bytes(), 1u16.to_le_bytes()].concat());
        out.extend([1000u32.to_le_bytes(), (1000 * frame as u32).to_le_bytes()].concat());
        out.extend([frame.to_le_bytes(), bits.to_le_bytes()].concat());
        out.extend(b"data");
        out.extend((data.len() as u32).to_le_bytes());
        out.extend(data);
        out
    }

    fn at(kind: u16, bits: u16, data: &[u8], volume: u8) -> Vec<u8> {
        let louder = Wav::parse(&wav(kind, bits, data)).unwrap().at(volume);
        Wav::parse(&louder).unwrap().data.to_vec()
    }

    #[test]
    fn volume_changes_every_kind_of_sample() {
        let ints = |values: [i16; 4]| values.map(i16::to_le_bytes).concat();
        assert_eq!(at(1, 16, &ints([1000, -1000, i16::MAX, i16::MIN]), 75), ints([750, -750, 24575, -24576]));
        assert_eq!(at(1, 16, &ints([1000, -1000, i16::MAX, i16::MIN]), 0), ints([0; 4]));
        assert_eq!(
            at(1, 16, &ints([1000, -1, i16::MAX, i16::MIN]), 100),
            ints([1000, -1, i16::MAX, i16::MIN])
        );
        assert_eq!(at(1, 8, &[128, 228, 28, 0], 50), [128, 178, 78, 64]);
        assert_eq!(at(1, 24, &[0, 0, 0x80, 0, 0, 0x40], 50), [0, 0, 0xc0, 0, 0, 0x20]);
        assert_eq!(at(1, 32, &i32::MIN.to_le_bytes(), 50), (i32::MIN / 2).to_le_bytes());
        assert_eq!(at(3, 32, &0.5f32.to_le_bytes(), 50), 0.25f32.to_le_bytes());
    }

    #[test]
    fn sizes_are_never_trusted() {
        let mut file = wav(1, 16, &[1; 2000]);
        assert_eq!(Wav::parse(&file).unwrap().length(), Duration::from_secs(1));
        let size = file.len() - 2004;
        file[size..size + 4].copy_from_slice(&u32::MAX.to_le_bytes());
        assert_eq!(Wav::parse(&file).unwrap().at(100).len(), 12 + 8 + 16 + 8 + 2000);
        file.truncate(file.len() - 3);
        assert_eq!(Wav::parse(&file).unwrap().data.len(), 1996);
        for end in 0..size {
            assert!(Wav::parse(&file[..end]).is_none(), "cut at {end}");
        }
        assert!(Wav::parse(&wav(85, 16, &[0; 4])).is_none()); // MP3 inside a .wav
        assert!(Wav::parse(&wav(1, 0, &[0; 4])).is_none());
    }
}
