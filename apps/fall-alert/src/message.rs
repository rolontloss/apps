//! The request body the service gets, version 1 (`message.schema.json` next to this app, the Home Assistant
//! blueprint `blueprint.yaml` reads it):
//!
//! ```text
//! {"event":"fall","v":1,"time":1797000000,"lat":47.6062095,"lon":-122.3320708}
//! ```
//!
//! - `event`: `fall`, `ok` (the user answered after the alert went out) or `test`.
//! - `v`: the message version. New fields keep it; a change that breaks a reader (a field renamed, removed or with a
//!   new meaning) raises it, and the blueprint handles the old and the new one.
//! - `time`: Unix seconds (UTC) of the event (the fall the watch saw, the tap, the test). Left out while the watch's
//!   clock has never been set from the phone.
//! - `lat`, `lon`: degrees, 7 decimals, when the GPS has a fix; both or neither.

/// The version this app sends.
pub const VERSION: u8 = 1;
/// The longest body: `event` "fall", the largest `time` and two 7-decimal positions with signs.
pub const MAX: usize = 96;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Event {
    Fall,
    Ok,
    Test,
}

impl Event {
    pub fn name(self) -> &'static str {
        match self {
            Event::Fall => "fall",
            Event::Ok => "ok",
            Event::Test => "test",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Place {
    /// 1e-7 degrees, as `Api::gps_fix` gives them
    pub lat_e7: i32,
    pub lon_e7: i32,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Message {
    pub event: Event,
    pub time: Option<u32>,
    pub place: Option<Place>,
}

/// Fills a fixed buffer; no heap on the watch.
struct Out<'a> {
    buf: &'a mut [u8; MAX],
    len: usize,
}

impl Out<'_> {
    fn put(&mut self, s: &[u8]) {
        self.buf[self.len..self.len + s.len()].copy_from_slice(s);
        self.len += s.len();
    }

    fn uint(&mut self, mut v: u32) {
        let mut d = [0u8; 10];
        let mut n = 0;
        loop {
            d[n] = b'0' + (v % 10) as u8;
            n += 1;
            v /= 10;
            if v == 0 {
                break;
            }
        }
        for i in (0..n).rev() {
            self.put(&[d[i]]);
        }
    }

    /// 1e-7 degrees as a decimal with 7 places: -1223320708 -> -122.3320708
    fn degrees(&mut self, e7: i32) {
        if e7 < 0 {
            self.put(b"-");
        }
        let a = e7.unsigned_abs();
        self.uint(a / 10_000_000);
        self.put(b".");
        let frac = a % 10_000_000;
        let mut p = 1_000_000;
        while p > 0 {
            self.put(&[b'0' + (frac / p % 10) as u8]);
            p /= 10;
        }
    }
}

impl Message {
    /// The JSON body; returns its length in `buf`.
    pub fn write(&self, buf: &mut [u8; MAX]) -> usize {
        let mut o = Out { buf, len: 0 };
        o.put(b"{\"event\":\"");
        o.put(self.event.name().as_bytes());
        o.put(b"\",\"v\":");
        o.uint(u32::from(VERSION));
        if let Some(t) = self.time {
            o.put(b",\"time\":");
            o.uint(t);
        }
        if let Some(p) = self.place {
            o.put(b",\"lat\":");
            o.degrees(p.lat_e7);
            o.put(b",\"lon\":");
            o.degrees(p.lon_e7);
        }
        o.put(b"}");
        o.len
    }
}

/// A fix worth sending: one the receiver has (`fix` > 0) and a position on the globe.
pub fn place(fix: u8, lat_e7: i32, lon_e7: i32) -> Option<Place> {
    let ok = fix > 0 && lat_e7.unsigned_abs() <= 900_000_000 && lon_e7.unsigned_abs() <= 1_800_000_000;
    // 0, 0 is what the loader reports before the first fix
    (ok && (lat_e7, lon_e7) != (0, 0)).then_some(Place { lat_e7, lon_e7 })
}

/// Unix seconds from the watch's local calendar time and its offset from UTC; `None` while the clock was never set
/// (`utc_offset_min` = `i16::MIN`, docs/abi-1.1.md) or before 2020.
pub fn unix(year: u16, month: u8, day: u8, hour: u8, minute: u8, second: u8, utc_offset_min: i16) -> Option<u32> {
    if utc_offset_min == i16::MIN || year < 2020 || !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    // days from civil (proleptic Gregorian)
    let (y, m) = if month <= 2 { (i64::from(year) - 1, i64::from(month) + 9) } else { (i64::from(year), i64::from(month) - 3) };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * m + 2) / 5 + i64::from(day) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    let local = days * 86_400 + i64::from(hour) * 3600 + i64::from(minute) * 60 + i64::from(second);
    u32::try_from(local - i64::from(utc_offset_min) * 60).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema;

    fn body(m: Message) -> String {
        let mut buf = [0u8; MAX];
        let n = m.write(&mut buf);
        String::from_utf8(buf[..n].to_vec()).unwrap()
    }

    /// Every message the app can send: each event, with and without the time and the place, and the extremes.
    pub fn every_message() -> Vec<Message> {
        let places = [None, Some(Place { lat_e7: 476_062_095, lon_e7: -1_223_320_708 }),
                      Some(Place { lat_e7: -900_000_000, lon_e7: -1_800_000_000 }), Some(Place { lat_e7: 1, lon_e7: -1 })];
        let mut out = Vec::new();
        for event in [Event::Fall, Event::Ok, Event::Test] {
            for time in [None, Some(1_577_836_800), Some(u32::MAX)] {
                for place in places {
                    out.push(Message { event, time, place });
                }
            }
        }
        out
    }

    #[test]
    fn the_body() {
        let m = Message { event: Event::Fall, time: Some(1_797_000_000),
                          place: Some(Place { lat_e7: 476_062_095, lon_e7: -1_223_320_708 }) };
        assert_eq!(body(m), r#"{"event":"fall","v":1,"time":1797000000,"lat":47.6062095,"lon":-122.3320708}"#);
        assert_eq!(body(Message { event: Event::Ok, time: None, place: None }), r#"{"event":"ok","v":1}"#);
        let tiny = Message { event: Event::Test, time: Some(0), place: Some(Place { lat_e7: -5, lon_e7: 1 }) };
        assert_eq!(body(tiny), r#"{"event":"test","v":1,"time":0,"lat":-0.0000005,"lon":0.0000001}"#);
    }

    #[test]
    fn every_message_matches_the_schema() {
        let schema = schema::parse(include_str!("../message.schema.json")).expect("the schema is JSON");
        for m in every_message() {
            let b = body(m);
            assert!(b.len() <= MAX);
            let v = schema::parse(&b).unwrap_or_else(|| panic!("not JSON: {b}"));
            if let Err(e) = schema::check(&schema, &v) {
                panic!("{b}: {e}");
            }
        }
    }

    #[test]
    fn the_schema_catches_a_wrong_message() {
        let schema = schema::parse(include_str!("../message.schema.json")).unwrap();
        for bad in [r#"{"event":"fell","v":1}"#, r#"{"event":"fall"}"#, r#"{"event":"fall","v":0}"#,
                    r#"{"event":"fall","v":1,"lat":91.0,"lon":0.0}"#, r#"{"event":"fall","v":1,"lat":1.0}"#,
                    r#"{"event":"fall","v":1,"time":-1}"#, r#"{"event":"fall","v":"1"}"#] {
            assert!(schema::check(&schema, &schema::parse(bad).unwrap()).is_err(), "{bad} passed");
        }
    }

    #[test]
    fn the_version_is_the_schema_s() {
        let schema = schema::parse(include_str!("../message.schema.json")).unwrap();
        let v = schema.get("properties").and_then(|p| p.get("v")).and_then(|v| v.get("maximum"));
        assert_eq!(v.and_then(|v| v.num()), Some(f64::from(VERSION)), "raise the schema's v with VERSION");
    }

    #[test]
    fn places() {
        assert_eq!(place(0, 476_062_095, -1_223_320_708), None, "no fix");
        assert_eq!(place(1, 0, 0), None, "the loader's zero before a fix");
        assert_eq!(place(1, 900_000_001, 0), None);
        assert_eq!(place(2, 1, 2), Some(Place { lat_e7: 1, lon_e7: 2 }));
    }

    #[test]
    fn unix_time() {
        assert_eq!(unix(2020, 1, 1, 0, 0, 0, 0), Some(1_577_836_800));
        // 2026-12-18 09:30:15 at UTC-6 = 15:30:15 UTC
        assert_eq!(unix(2026, 12, 18, 9, 30, 15, -360), Some(1_797_607_815));
        assert_eq!(unix(2024, 2, 29, 12, 0, 0, 60), Some(1_709_204_400));
        assert_eq!(unix(2026, 12, 18, 9, 30, 15, i16::MIN), None, "clock never set");
        assert_eq!(unix(2019, 12, 31, 0, 0, 0, 0), None);
    }
}
