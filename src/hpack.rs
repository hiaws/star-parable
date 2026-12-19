//! Decodes HTTP/2 headers (HPACK, RFC 7541). The game answers "wrong
//! passphrase" in a header, so we have to be able to read them.

use std::collections::VecDeque;

pub type Header = (Vec<u8>, Vec<u8>);

const TABLE_SIZE: usize = 4096; // the HTTP/2 default, which we never change
const END_MARKER: usize = 256;

pub struct Decoder {
    recent: VecDeque<Header>, // newest first
    size: usize,
    limit: usize,
}

impl Decoder {
    pub fn new() -> Decoder {
        Decoder { recent: VecDeque::new(), size: 0, limit: TABLE_SIZE }
    }

    /// The headers in one complete block, or None if it is malformed.
    pub fn decode(&mut self, mut block: &[u8]) -> Option<Vec<Header>> {
        let mut headers = Vec::new();
        while let Some(&first) = block.first() {
            if first & 0x80 != 0 {
                let index = integer(&mut block, 7)?;
                headers.push(self.entry(index)?);
            } else if first & 0xe0 == 0x20 {
                let limit = integer(&mut block, 5)?;
                if limit > TABLE_SIZE {
                    return None;
                }
                self.limit = limit;
                self.shrink(limit);
            } else {
                let remember = first & 0x40 != 0;
                let index = integer(&mut block, if remember { 6 } else { 4 })?;
                let name = if index == 0 { string(&mut block)? } else { self.entry(index)?.0 };
                let value = string(&mut block)?;
                if remember {
                    self.remember((name.clone(), value.clone()));
                }
                headers.push((name, value));
            }
        }
        Some(headers)
    }

    fn entry(&self, index: usize) -> Option<Header> {
        let index = index.checked_sub(1)?;
        match STATIC_TABLE.get(index) {
            Some((name, value)) => Some((name.as_bytes().to_vec(), value.as_bytes().to_vec())),
            None => self.recent.get(index - STATIC_TABLE.len()).cloned(),
        }
    }

    fn remember(&mut self, header: Header) {
        let size = entry_size(&header);
        self.shrink(self.limit.saturating_sub(size));
        if size <= self.limit {
            self.size += size;
            self.recent.push_front(header);
        }
    }

    fn shrink(&mut self, target: usize) {
        while self.size > target {
            match self.recent.pop_back() {
                Some(oldest) => self.size -= entry_size(&oldest),
                None => break,
            }
        }
    }
}

fn entry_size(header: &Header) -> usize {
    header.0.len() + header.1.len() + 32
}

fn integer(block: &mut &[u8], prefix_bits: u32) -> Option<usize> {
    let mask = (1usize << prefix_bits) - 1;
    let mut value = take(block, 1)?[0] as usize & mask;
    if value < mask {
        return Some(value);
    }
    for shift in [0, 7, 14] {
        let byte = take(block, 1)?[0] as usize;
        value += (byte & 0x7f) << shift;
        if byte & 0x80 == 0 {
            return Some(value);
        }
    }
    None // far larger than any header we accept
}

fn string(block: &mut &[u8]) -> Option<Vec<u8>> {
    let huffman = block.first()? & 0x80 != 0;
    let length = integer(block, 7)?;
    let data = take(block, length)?;
    if huffman {
        unhuffman(data)
    } else {
        Some(data.to_vec())
    }
}

fn take<'a>(block: &mut &'a [u8], count: usize) -> Option<&'a [u8]> {
    if count > block.len() {
        return None;
    }
    let (taken, rest) = block.split_at(count);
    *block = rest;
    Some(taken)
}

fn unhuffman(data: &[u8]) -> Option<Vec<u8>> {
    const LONGEST: usize = 30;
    let mut per_length = [0u32; LONGEST + 1];
    for &length in &CODE_LENGTHS {
        per_length[length as usize] += 1;
    }
    let mut symbols: Vec<usize> = (0..CODE_LENGTHS.len()).collect();
    symbols.sort_by_key(|&symbol| (CODE_LENGTHS[symbol], symbol));

    let mut out = Vec::new();
    // The code read so far, its length, the first code of that length, and how
    // many symbols have shorter codes.
    let (mut code, mut length, mut first, mut shorter) = (0u32, 0usize, 0u32, 0usize);
    let mut only_ones = true;
    for byte in data {
        for bit in (0..8).rev() {
            let bit = (byte >> bit & 1) as u32;
            only_ones &= bit == 1;
            shorter += per_length[length] as usize;
            first = (first + per_length[length]) << 1;
            code = code << 1 | bit;
            length += 1;
            if code - first < per_length[length] {
                let symbol = symbols[shorter + (code - first) as usize];
                if symbol == END_MARKER {
                    return None;
                }
                out.push(symbol as u8);
                (code, length, first, shorter, only_ones) = (0, 0, 0, 0, true);
            } else if length == LONGEST {
                return None;
            }
        }
    }
    // What is left over must be padding: fewer than eight bits, all ones.
    (length < 8 && only_ones).then_some(out)
}

/// Length in bits of the Huffman code of each byte, then of the end marker (RFC 7541, appendix B).
/// The codes are canonical, so the lengths are enough to rebuild them.
#[rustfmt::skip]
const CODE_LENGTHS: [u8; 257] = [
    13, 23, 28, 28, 28, 28, 28, 28, 28, 24, 30, 28, 28, 30, 28, 28,
    28, 28, 28, 28, 28, 28, 30, 28, 28, 28, 28, 28, 28, 28, 28, 28,
    6, 10, 10, 12, 13, 6, 8, 11, 10, 10, 8, 11, 8, 6, 6, 6,
    5, 5, 5, 6, 6, 6, 6, 6, 6, 6, 7, 8, 15, 6, 12, 10,
    13, 6, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7,
    7, 7, 7, 7, 7, 7, 7, 7, 8, 7, 8, 13, 19, 13, 14, 6,
    15, 5, 6, 5, 6, 5, 6, 6, 6, 5, 7, 7, 6, 6, 6, 5,
    6, 7, 6, 5, 5, 6, 7, 7, 7, 7, 7, 15, 11, 14, 13, 28,
    20, 22, 20, 20, 22, 22, 22, 23, 22, 23, 23, 23, 23, 23, 24, 23,
    24, 24, 22, 23, 24, 23, 23, 23, 23, 21, 22, 23, 22, 23, 23, 24,
    22, 21, 20, 22, 22, 23, 23, 21, 23, 22, 22, 24, 21, 22, 23, 23,
    21, 21, 22, 21, 23, 22, 23, 23, 20, 22, 22, 22, 23, 22, 22, 23,
    26, 26, 20, 19, 22, 23, 22, 25, 26, 26, 26, 27, 27, 26, 24, 25,
    19, 21, 26, 27, 27, 26, 27, 24, 21, 21, 26, 26, 28, 27, 27, 27,
    20, 24, 20, 21, 22, 21, 21, 23, 22, 22, 25, 25, 24, 24, 26, 23,
    26, 27, 26, 26, 27, 27, 27, 27, 27, 28, 27, 27, 27, 27, 27, 26,
    30,
];

/// RFC 7541, appendix A. Index 1 is the first entry.
#[rustfmt::skip]
const STATIC_TABLE: [(&str, &str); 61] = [
    (":authority", ""),
    (":method", "GET"),
    (":method", "POST"),
    (":path", "/"),
    (":path", "/index.html"),
    (":scheme", "http"),
    (":scheme", "https"),
    (":status", "200"),
    (":status", "204"),
    (":status", "206"),
    (":status", "304"),
    (":status", "400"),
    (":status", "404"),
    (":status", "500"),
    ("accept-charset", ""),
    ("accept-encoding", "gzip, deflate"),
    ("accept-language", ""),
    ("accept-ranges", ""),
    ("accept", ""),
    ("access-control-allow-origin", ""),
    ("age", ""),
    ("allow", ""),
    ("authorization", ""),
    ("cache-control", ""),
    ("content-disposition", ""),
    ("content-encoding", ""),
    ("content-language", ""),
    ("content-length", ""),
    ("content-location", ""),
    ("content-range", ""),
    ("content-type", ""),
    ("cookie", ""),
    ("date", ""),
    ("etag", ""),
    ("expect", ""),
    ("expires", ""),
    ("from", ""),
    ("host", ""),
    ("if-match", ""),
    ("if-modified-since", ""),
    ("if-none-match", ""),
    ("if-range", ""),
    ("if-unmodified-since", ""),
    ("last-modified", ""),
    ("link", ""),
    ("location", ""),
    ("max-forwards", ""),
    ("proxy-authenticate", ""),
    ("proxy-authorization", ""),
    ("range", ""),
    ("referer", ""),
    ("refresh", ""),
    ("retry-after", ""),
    ("server", ""),
    ("set-cookie", ""),
    ("strict-transport-security", ""),
    ("transfer-encoding", ""),
    ("user-agent", ""),
    ("vary", ""),
    ("via", ""),
    ("www-authenticate", ""),
];

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(text: &str) -> Vec<u8> {
        let digits: String = text.split_whitespace().collect();
        (0..digits.len()).step_by(2).map(|i| u8::from_str_radix(&digits[i..i + 2], 16).unwrap()).collect()
    }

    fn text(headers: Option<Vec<Header>>) -> Vec<String> {
        let show = |b: &[u8]| String::from_utf8(b.to_vec()).unwrap();
        headers.unwrap().iter().map(|(n, v)| format!("{}: {}", show(n), show(v))).collect()
    }

    /// RFC 7541, C.6: three responses on one connection, with Huffman coding and
    /// a table so small (256 bytes) that old entries are dropped.
    #[test]
    fn rfc_examples() {
        let mut decoder = Decoder { limit: 256, ..Decoder::new() };
        let first = hex("4882 6402 5885 aec3 771a 4b61 96d0 7abe 9410 54d4 44a8 2005 9504 0b81 66e0 82a6
                         2d1b ff6e 919d 29ad 1718 63c7 8f0b 97c8 e9ae 82ae 43d3");
        assert_eq!(
            text(decoder.decode(&first)),
            [
                ":status: 302",
                "cache-control: private",
                "date: Mon, 21 Oct 2013 20:13:21 GMT",
                "location: https://www.example.com"
            ]
        );
        assert_eq!(decoder.size, 222);
        assert_eq!(
            text(decoder.decode(&hex("4883 640e ffc1 c0bf"))),
            [
                ":status: 307",
                "cache-control: private",
                "date: Mon, 21 Oct 2013 20:13:21 GMT",
                "location: https://www.example.com"
            ]
        );
        let third = hex("88c1 6196 d07a be94 1054 d444 a820 0595 040b 8166 e084 a62d 1bff c05a 839b d9ab
                         77ad 94e7 821d d7f2 e6c7 b335 dfdf cd5b 3960 d5af 2708 7f36 72c1 ab27 0fb5 291f
                         9587 3160 65c0 03ed 4ee5 b106 3d50 07");
        assert_eq!(
            text(decoder.decode(&third)),
            [
                ":status: 200",
                "cache-control: private",
                "date: Mon, 21 Oct 2013 20:13:22 GMT",
                "location: https://www.example.com",
                "content-encoding: gzip",
                "set-cookie: foo=ASDJKHQKBZXOQWEOPIUAXQWEOIU; max-age=3600; version=1"
            ]
        );
        assert_eq!(decoder.size, 215);
    }

    #[test]
    fn malformed_blocks_are_refused() {
        for bad in ["80", "ff", "ffffffffff", "be", "40", "4005 6162", "3fe2 1f", "0081 00", "0084 ffff ffff"]
        {
            assert!(Decoder::new().decode(&hex(bad)).is_none(), "{bad}");
        }
    }
}
