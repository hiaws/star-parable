//! Puts icon/StarParable.ico into the program, so that Windows shows it for the file, in the
//! taskbar and on the window. Like the rest, this needs nothing but the standard library: it
//! writes the icon as a compiled resource file, which the linker of Microsoft takes as it is.

use std::path::PathBuf;

const ICON: &str = "icon/StarParable.ico";

fn main() {
    println!("cargo:rerun-if-changed={ICON}");
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() != Ok("msvc") {
        return; // other linkers want an object file instead, and the window does without
    }
    let icon = std::fs::read(ICON).expect("icon/StarParable.ico is missing");
    let out = PathBuf::from(std::env::var("OUT_DIR").expect("Cargo sets OUT_DIR"));
    let resources = out.join("StarParable.res");
    std::fs::write(&resources, compile(&icon)).expect("could not write the resource file");
    println!("cargo:rustc-link-arg-bins={}", resources.display());
}

/// The .res file: each picture of the .ico as an icon of its own, numbered from 1, and a group
/// that lists them, number 1, which the program loads.
fn compile(ico: &[u8]) -> Vec<u8> {
    let u16_at = |at: usize| u16::from_le_bytes([ico[at], ico[at + 1]]);
    let u32_at = |at: usize| u32::from_le_bytes([ico[at], ico[at + 1], ico[at + 2], ico[at + 3]]);
    assert!(u16_at(0) == 0 && u16_at(2) == 1, "{ICON} is not an icon");
    let count = u16_at(4);
    let mut res = resource(0, 0, &[]); // every .res file begins with an empty one
    let mut group = [&ico[0..6]].concat();
    for number in 0..count {
        let entry = 6 + 16 * number as usize;
        let (size, at) = (u32_at(entry + 8) as usize, u32_at(entry + 12) as usize);
        res.extend(resource(3, number + 1, &ico[at..at + size])); // RT_ICON
        group.extend_from_slice(&ico[entry..entry + 12]); // all but where it is in the file
        group.extend_from_slice(&(number + 1).to_le_bytes()); // which takes its number
    }
    res.extend(resource(14, 1, &group)); // RT_GROUP_ICON
    res
}

/// One resource, with its kind and number, in English, padded to whole words of four bytes.
fn resource(kind: u16, number: u16, data: &[u8]) -> Vec<u8> {
    let mut entry = Vec::new();
    entry.extend_from_slice(&(data.len() as u32).to_le_bytes());
    entry.extend_from_slice(&32u32.to_le_bytes()); // the size of this header
    for id in [kind, number] {
        entry.extend_from_slice(&[0xff, 0xff]);
        entry.extend_from_slice(&id.to_le_bytes());
    }
    entry.extend_from_slice(&0u32.to_le_bytes()); // data version
    let (flags, language) = if kind == 0 { (0u16, 0u16) } else { (0x1030, 0x0409) }; // movable, pure, discardable
    entry.extend_from_slice(&flags.to_le_bytes());
    entry.extend_from_slice(&language.to_le_bytes());
    entry.extend_from_slice(&[0; 8]); // version and characteristics
    entry.extend_from_slice(data);
    while entry.len() % 4 != 0 {
        entry.push(0);
    }
    entry
}
