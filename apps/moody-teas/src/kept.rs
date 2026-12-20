//! What the app keeps between runs: the card, a steep that is going, and what the face card last said.
//!
//! `MTC4` `blend:u8` `ends:u32` `tile:u32` and then the card as `Card::write` gives it, or nothing. `blend` is 255
//! when no tea is steeping. `MTC3` is the same with a card without the status; the first version kept `MTC2` and a
//! card without the goal.

use crate::card::{Card, WRITTEN};
use crate::steep::Steep;

const MAGIC: [u8; 4] = *b"MTC4";
const WITHOUT_STATUS: [u8; 4] = *b"MTC3";
const FIRST_VERSION: [u8; 4] = *b"MTC2";
const NO_BLEND: u8 = u8::MAX;
const HEAD: usize = 4 + 1 + 4 + 4;
pub const BLOB: usize = HEAD + WRITTEN;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Kept {
    pub card: Option<Card>,
    pub steep: Option<Steep>,
    /// `tile::Tile::mark` of the record on the face card, 0 before the first.
    pub tile: u32,
}

impl Kept {
    /// Fills `out` and gives the part to keep.
    pub fn save<'a>(&self, out: &'a mut [u8; BLOB]) -> &'a [u8] {
        out[..4].copy_from_slice(&MAGIC);
        out[4] = self.steep.map_or(NO_BLEND, |steep| steep.blend);
        out[5..9].copy_from_slice(&self.steep.map_or(0, |steep| steep.ends).to_le_bytes());
        out[9..HEAD].copy_from_slice(&self.tile.to_le_bytes());
        let mut written = [0; WRITTEN];
        let card = self.card.as_ref().map_or(&[][..], |card| card.write(&mut written));
        out[HEAD..HEAD + card.len()].copy_from_slice(card);
        &out[..HEAD + card.len()]
    }

    /// Anything it cannot read is an empty start.
    pub fn load(blob: &[u8]) -> Kept {
        if let Some(card) = blob.strip_prefix(&FIRST_VERSION) {
            return Kept { card: Card::read_without_goal(card), ..Kept::default() };
        }
        let (rest, read): (_, fn(&[u8]) -> Option<Card>) = match (blob.strip_prefix(&MAGIC), blob.strip_prefix(&WITHOUT_STATUS)) {
            (Some(rest), _) => (rest, Card::read_with_status),
            (_, Some(rest)) => (rest, Card::read),
            _ => return Kept::default(),
        };
        let Some((head, card)) = rest.split_at_checked(HEAD - 4) else { return Kept::default() };
        let number = |at: usize| u32::from_le_bytes([head[at], head[at + 1], head[at + 2], head[at + 3]]);
        let steep = (head[0] != NO_BLEND).then_some(Steep { blend: head[0], ends: number(1) });
        Kept { card: read(card), steep, tile: number(5) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::card::tests::{member, test};

    #[test]
    fn saved_and_loaded() {
        let mut blob = [0; BLOB];
        let full = Kept { card: Some(test(Some(12), Some(100), &"a".repeat(48))), steep: Some(Steep { blend: 3, ends: 9 }), tile: 77 };
        let plain = Kept { card: Some(test(None, None, "")), steep: None, tile: 0 };
        let gold = Kept { card: Some(member(245, 100, "Tea Princess", "Legend", true)), steep: None, tile: 3 };
        for kept in [full, plain, gold, Kept { tile: 5, ..Kept::default() }, Kept::default()] {
            assert_eq!(Kept::load(kept.save(&mut blob)), kept);
        }
    }

    #[test]
    fn a_blob_without_the_status_still_loads() {
        let old = [&b"MTC3"[..], &[3], &9u32.to_le_bytes(), &77u32.to_le_bytes(), b"0420123456789AB", &245u32.to_le_bytes(), &100u32.to_le_bytes(), b"Jordan"].concat();
        let kept = Kept { card: Some(test(Some(245), Some(100), "Jordan")), steep: Some(Steep { blend: 3, ends: 9 }), tile: 77 };
        assert_eq!(Kept::load(&old), kept);
    }

    #[test]
    fn the_first_version_still_loads() {
        let old = [&b"MTC2"[..], b"0420123456789AB", &245u32.to_le_bytes(), b"Jordan"].concat();
        assert_eq!(Kept::load(&old), Kept { card: Some(test(Some(245), None, "Jordan")), ..Kept::default() });
    }

    #[test]
    fn nonsense_is_an_empty_start() {
        for blob in [&b""[..], b"MTC3", b"MTC3\xFF\0\0\0\0\0\0\0\0junk", b"MTC2042", b"XXXX"] {
            assert_eq!(Kept::load(blob).card, None, "{blob:?}");
        }
    }
}
