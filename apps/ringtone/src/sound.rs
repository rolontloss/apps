//! What runs the same on the watch and in the host tests: the ringtone FMC Companion writes into the package, the
//! names of the copied sounds, the checksum, and the message back to the phone.

/// FMC Companion writes the ringtone here before it sends the app: mark, length, checksum, then the sound.
pub const CAPACITY: usize = 48 * 1024;
pub const MARK: &[u8; 8] = b"RINGTONE";
pub const HEADER: usize = 16;
pub const AREA: usize = HEADER + CAPACITY;

/// The area as it is built: the mark and no sound.
pub const fn empty_area() -> [u8; AREA] {
    let mut area = [0u8; AREA];
    let mut index = 0;
    while index < MARK.len() {
        area[index] = MARK[index];
        index += 1;
    }
    area
}

/// The sound in the area, with its checksum; None when there is none or it is damaged.
pub fn ringtone(area: &[u8]) -> Option<(&[u8], u32)> {
    if area.len() < HEADER || &area[..8] != MARK {
        return None;
    }
    let word = |at: usize| u32::from_le_bytes([area[at], area[at + 1], area[at + 2], area[at + 3]]);
    let length = word(8) as usize;
    if length == 0 || length > CAPACITY || HEADER + length > area.len() {
        return None;
    }
    let sound = &area[HEADER..HEADER + length];
    (checksum(0, sound) == word(12)).then_some((sound, word(12)))
}

/// The watch's own sounds: read only, in the folder the firmware looks in.
pub const STOCK_FOLDER: &[u8] = b"/NAND:K/\0";
/// The copies, in the writable storage. The first ring is the owner's.
pub const OWN_FOLDER: &[u8] = b"/NAND:/tone_\0";
pub const RINGTONE_FILE: &[u8] = b"ring1.act";
pub const STOCK_SOUNDS: [&[u8]; 10] = [
    b"alarm.act", b"find.act", b"di.act", b"poweroff.act", b"welcome.act", b"aging.act", b"ring2.act", b"ring3.act",
    b"ring4.act", b"ring5.act",
];
/// Holds the checksum of the ringtone once every file is in place.
pub const DONE_FILE: &[u8] = b"done";
/// The working name of a file until it reads back right.
pub const PART_FILE: &[u8] = b"part";

pub type Path = [u8; 32];

/// `folder` (NUL-terminated) and `name`, NUL-terminated.
pub fn path(folder: &[u8], name: &[u8]) -> Path {
    let folder = &folder[..folder.len() - 1];
    let mut out = [0; 32];
    out[..folder.len()].copy_from_slice(folder);
    out[folder.len()..folder.len() + name.len()].copy_from_slice(name);
    out
}

/// CRC-32 as zlib computes it, continued from `sum`.
pub fn checksum(sum: u32, bytes: &[u8]) -> u32 {
    let mut value = !sum;
    for &byte in bytes {
        value ^= u32::from(byte);
        for _ in 0..8 {
            value = if value & 1 != 0 { value >> 1 ^ 0xEDB8_8320 } else { value >> 1 };
        }
    }
    !value
}

/// To FMC Companion: "r1", 1 when the watch plays the ringtone or 0, and the ringtone's checksum.
pub fn report(on: bool, sum: u32) -> [u8; 7] {
    let sum = sum.to_le_bytes();
    [b'r', b'1', on as u8, sum[0], sum[1], sum[2], sum[3]]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area_with(sound: &[u8]) -> [u8; AREA] {
        let mut area = empty_area();
        area[8..12].copy_from_slice(&(sound.len() as u32).to_le_bytes());
        area[12..16].copy_from_slice(&checksum(0, sound).to_le_bytes());
        area[HEADER..HEADER + sound.len()].copy_from_slice(sound);
        area
    }

    #[test]
    fn checksum_is_zlibs() {
        assert_eq!(checksum(0, b""), 0);
        assert_eq!(checksum(0, b"123456789"), 0xCBF4_3926);
        assert_eq!(checksum(checksum(0, b"12345"), b"6789"), 0xCBF4_3926);
    }

    #[test]
    fn empty_area_has_only_the_mark() {
        let area = empty_area();
        assert_eq!(&area[..8], MARK);
        assert!(area[8..].iter().all(|&b| b == 0));
        assert_eq!(ringtone(&area), None);
    }

    #[test]
    fn reads_the_sound_the_phone_wrote() {
        let sound = [0xB6, 0xF9, 1, 2, 3, 4];
        let area = area_with(&sound);
        assert_eq!(ringtone(&area), Some((&sound[..], checksum(0, &sound))));
    }

    #[test]
    fn refuses_a_damaged_or_oversized_sound() {
        let mut area = area_with(&[1, 2, 3, 4]);
        area[HEADER] ^= 1;
        assert_eq!(ringtone(&area), None);
        let mut area = area_with(&[1, 2, 3, 4]);
        area[8..12].copy_from_slice(&(CAPACITY as u32 + 1).to_le_bytes());
        assert_eq!(ringtone(&area), None);
        let mut area = area_with(&[1, 2, 3, 4]);
        area[0] = b'X';
        assert_eq!(ringtone(&area), None);
    }

    #[test]
    fn paths_are_nul_terminated() {
        assert_eq!(&path(OWN_FOLDER, RINGTONE_FILE)[..22], b"/NAND:/tone_ring1.act\0");
        assert_eq!(&path(STOCK_FOLDER, b"alarm.act")[..18], b"/NAND:K/alarm.act\0");
        for name in STOCK_SOUNDS.iter().chain([&RINGTONE_FILE, &DONE_FILE, &PART_FILE]) {
            assert!(OWN_FOLDER.len() - 1 + name.len() < 32);
        }
    }

    #[test]
    fn report_for_the_phone() {
        assert_eq!(report(true, 0x0403_0201), [b'r', b'1', 1, 1, 2, 3, 4]);
        assert_eq!(report(false, 0)[2], 0);
    }
}
