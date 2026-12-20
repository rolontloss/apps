//! The screens, built from the watch's own parts (`cmf_wp2_app::stock`): the stock list page with its title and rows
//! for the moods and the teas, a ring, labels in the stock fonts and one pill button for the timer. The member card
//! is the same labels around a picture of the QR code.
//!
//! One screen at a time: [`Screen::show`] deletes the one before in the batch that starts the next. A batch holds
//! 2 KiB, so a list is sent a row at a time through `send`.
//!
//! The only colours that are not the stock ones are the brand's: a mood's own colour in its row's circle, on its ring
//! and its button, and the member card itself, which is sage, or gold for a gold card, with dark type as on the
//! phone's card.

use crate::card::Card;
use crate::line::Line;
use crate::qr::{self, Grid};
use crate::steep::Phase;
use crate::tea::{Blend, MOODS, MOST_IN_A_MOOD, Mood};
use cmf_wp2_app::lv::*;
use cmf_wp2_app::stock;
use cmf_wp2_ui::Rgb;

/// The countdown: the largest stock font.
pub const FONT_CLOCK: u8 = 1;
/// Second lines: a tea's minutes, the water, what is left to a free drink.
pub const FONT_SMALL: u8 = 2;
/// Each opens in a batch of its own: a missing font file stops the batch it is in.
pub const FONTS: [(u8, StockFont); 3] = [(stock::FONT, stock::SYSTEM_FONT), (FONT_CLOCK, StockFont::F48M), (FONT_SMALL, StockFont::F24M)];

/// LVGL 8.3 `LV_EVENT_CLICKED`.
pub const CLICKED: i16 = 7;
const CENTERED: i32 = 2; // LV_TEXT_ALIGN_CENTER

const SAGE: Rgb = Rgb(125, 152, 142);
/// The type on the sage card.
const SAGE_INK: Rgb = Rgb(33, 36, 35);
/// The gold card of the phone app and the Wallet pass, and its type.
const GOLD: Rgb = Rgb(189, 168, 122);
const GOLD_INK: Rgb = Rgb(42, 41, 39);
/// The dark track of a ring.
const TRACK: i32 = 0x2124;

/// A dark module of the code is this many pixels wide: 0.47 mm on this screen. The card of the first version had 8.
const MODULE: usize = 6;
/// The picture of the code, without its white margin: the paper behind it is the margin.
pub const CODE_SIDE: usize = qr::SIDE * MODULE;
pub const CODE_PIXELS: usize = CODE_SIDE * CODE_SIDE;
const PAPER: i32 = (qr::SIDE as i32 + 4) * MODULE as i32;

/// The member card from the top: the mark, the name, the tier, the code on its paper, the leaves, what is left.
pub const MARK_SIDE: i32 = 56;
const MARK_Y: i16 = 22;
const NAME_Y: i16 = 82;
const STATUS_Y: i16 = 120;
const PAPER_Y: i16 = 156;
const LEAVES_Y: i16 = 322;
const TO_GO_Y: i16 = 362;

const RING: i32 = 240;
const BUTTON_W: i32 = 190;
const BUTTON_H: i32 = 64;
/// A tea's row: its name over its minutes.
const TEA_H: i32 = 104;
const TEA_PAD: i32 = 30;

/// What the timer shows: a tea waiting to start, or a steep with its seconds left.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Timer {
    Waiting,
    Going(Phase, u32),
}

/// What is on the screen, with the parts a touch or a second changes.
#[derive(Clone, Copy)]
pub enum Shown {
    /// The member row, then a row a mood.
    Home([Obj; 1 + MOODS.len()]),
    Card,
    /// A row a tea of the mood.
    Blends([Obj; MOST_IN_A_MOOD], usize),
    Timer { ring: Obj, clock: Obj, button: Obj },
}

pub struct Screen {
    root: Obj,
    pub shown: Shown,
}

fn fill(color: Rgb) -> i32 {
    i32::from(color.rgb565())
}

/// Black or white, whichever reads better on `fill`.
fn on(fill: Rgb) -> i32 {
    let light = 299 * i32::from(fill.0) + 587 * i32::from(fill.1) + 114 * i32::from(fill.2);
    if light > 90_000 { stock::BLACK } else { stock::WHITE }
}

/// A full screen that does not scroll.
fn plain(b: &mut Batch) -> Result<Obj, LvError> {
    let page = b.create(Class::Obj, ROOT)?;
    b.size(page, stock::SCREEN, stock::SCREEN)?;
    for p in [Prop::PadTop, Prop::PadBottom, Prop::PadLeft, Prop::PadRight, Prop::BorderWidth, Prop::BgOpa] {
        b.style(page, p, 0, 0)?;
    }
    b.flags(page, &[], &[Flag::Scrollable])?;
    Ok(page)
}

/// One centered line `wide` px at most, ending in dots when the text is longer.
fn line(b: &mut Batch, parent: Obj, at: (Align, i16), wide: i32, font: u8, color: i32, text: &str) -> Result<Obj, LvError> {
    let label = b.create(Class::Label, parent)?;
    let high = match font {
        FONT_SMALL => 30,
        _ => 40,
    };
    b.size(label, wide, high)?;
    b.align(label, at.0, 0, at.1)?;
    b.style(label, Prop::TextAlign, 0, CENTERED)?;
    b.style(label, Prop::TextFont, 0, i32::from(font))?;
    b.style(label, Prop::TextColor, 0, color)?;
    b.long_mode(label, LongMode::Dot)?;
    b.text(label, text)?;
    Ok(label)
}

/// A ring that shows and takes no touch: `color` over `track`, from the top.
fn ring(b: &mut Batch, parent: Obj, side: i32, width: i32, color: Rgb, track: i32, value: i32) -> Result<Obj, LvError> {
    let ring = b.create(Class::Arc, parent)?;
    b.size(ring, side, side)?;
    b.align(ring, Align::Center, 0, 0)?;
    b.flags(ring, &[], &[Flag::Clickable])?;
    b.angles(ring, 0, 360, 270)?;
    stock::arc(b, ring, width)?;
    b.style(ring, Prop::ArcColor, 0, track)?;
    b.style(ring, Prop::ArcColor, stock::INDICATOR, fill(color))?;
    b.value(ring, value.clamp(0, 100), false)?;
    Ok(ring)
}

/// A stock row with its circle in `color`.
fn row(b: &mut Batch, page: Obj, color: Rgb, letter: &str, name: &str, detail: &str) -> Result<Obj, LvError> {
    let row = stock::row(b, page, letter, name, detail)?;
    // the row's children follow it in handle order: circle, letter, name, detail
    let (circle, initial) = (Obj(row.0 + 1), Obj(row.0 + 2));
    b.style(circle, Prop::BgColor, 0, fill(color))?;
    b.style(initial, Prop::TextColor, 0, on(color))?;
    Ok(row)
}

fn minutes(blend: &Blend) -> Line {
    let (short, long) = blend.minutes;
    let line = Line::new().number(u32::from(short));
    if short == long { line.text(" min") } else { line.text(" to ").number(u32::from(long)).text(" min") }
}

// the stock fonts have no degree sign
fn water(blend: &Blend) -> Line {
    let (cool, hot) = blend.water;
    let line = Line::new().number(u32::from(cool));
    if cool == hot { line.text(" F water") } else { line.text(" to ").number(u32::from(hot)).text(" F") }
}

/// The ring of a steep: how much of its longest time has gone.
fn gone(blend: &Blend, timer: Timer) -> i32 {
    match timer {
        Timer::Waiting => 0,
        Timer::Going(Phase::Done, _) => 100,
        Timer::Going(_, left) => {
            let whole = blend.longest().max(1);
            (whole.saturating_sub(left) * 100 / whole) as i32
        }
    }
}

fn left(blend: &Blend, timer: Timer) -> u32 {
    match timer {
        Timer::Waiting => blend.longest(),
        Timer::Going(_, left) => left,
    }
}

/// Paints the code's modules into `pixels`, [`CODE_SIDE`] a side, black on white.
pub fn code(grid: &Grid, pixels: &mut [u16; CODE_PIXELS]) {
    for (i, pixel) in pixels.iter_mut().enumerate() {
        let (x, y) = (i % CODE_SIDE / MODULE, i / CODE_SIDE / MODULE);
        *pixel = if grid[y] >> x & 1 == 1 { 0x0000 } else { 0xFFFF };
    }
}

impl Screen {
    /// The member card first, then the moods. `send` takes each finished part to the watch.
    pub fn home(b: &mut Batch, before: Option<Screen>, card: Option<&Card>, send: &mut impl FnMut(&mut Batch) -> Result<(), LvError>) -> Result<Screen, LvError> {
        Screen::leave(b, before)?;
        let (page, _) = stock::page(b)?;
        stock::title(b, page, "Moody Teas")?;
        let leaves = card.and_then(|card| card.leaves).map_or(Line::new(), |n| Line::new().number(n));
        let mut rows = [row(b, page, SAGE, "M", "Member card", leaves.as_str())?; 1 + MOODS.len()];
        send(b)?;
        for (index, mood) in MOODS.iter().enumerate() {
            rows[1 + index] = row(b, page, mood.fill(), &mood.name()[..1], mood.name(), "")?;
            send(b)?;
        }
        Ok(Screen { root: page, shown: Shown::Home(rows) })
    }

    /// The teas of a mood, each with its minutes.
    pub fn blends(b: &mut Batch, before: Option<Screen>, mood: Mood, send: &mut impl FnMut(&mut Batch) -> Result<(), LvError>) -> Result<Screen, LvError> {
        Screen::leave(b, before)?;
        let (page, _) = stock::page(b)?;
        stock::title(b, page, mood.name())?;
        send(b)?;
        let mut rows = [page; MOST_IN_A_MOOD];
        let mut count = 0;
        for (_, blend) in mood.blends().take(MOST_IN_A_MOOD) {
            let row = stock::card(b, page, TEA_H)?;
            for p in [Prop::PadTop, Prop::PadBottom, Prop::PadLeft, Prop::PadRight] {
                b.style(row, p, 0, 0)?;
            }
            b.style(row, Prop::BgColor, stock::PRESSED, stock::ROW_PRESSED)?;
            b.events(row, &[Ev::Clicked])?;
            let wide = stock::ROW_W - 2 * TEA_PAD;
            let name = line(b, row, (Align::TopMid, 14), wide, stock::FONT, stock::WHITE, blend.name)?;
            let time = line(b, row, (Align::BottomMid, -12), wide, FONT_SMALL, stock::GREY, minutes(blend).as_str())?;
            // a touch on the text is a touch on the row
            b.flags(name, &[], &[Flag::Clickable])?;
            b.flags(time, &[], &[Flag::Clickable])?;
            rows[count] = row;
            count += 1;
            send(b)?;
        }
        Ok(Screen { root: page, shown: Shown::Blends(rows, count) })
    }

    /// The member card, in the brand's sage or in gold for a gold card: the mark, the name (a gold member's picked
    /// title), the tier, the code to scan as small as it stays easy to read, the leaves, and a ring that fills
    /// toward the next free drink once the phone has said how many leaves one takes. `pixels` holds the code's
    /// picture (see [`code`]), `mark` the brand's mark with its side.
    pub fn card(b: &mut Batch, before: Option<Screen>, card: &Card, pixels: Option<&'static [u16]>, mark: Option<(&'static [u16], u16)>) -> Result<Screen, LvError> {
        Screen::leave(b, before)?;
        let page = plain(b)?;
        let (paint, ink) = if card.gold { (GOLD, GOLD_INK) } else { (SAGE, SAGE_INK) };
        b.style(page, Prop::BgColor, 0, fill(paint))?;
        b.style(page, Prop::BgOpa, 0, 255)?;
        let way = match (card.leaves_to_go(), card.goal) {
            (Some(to_go), Some(goal)) if goal > 0 => (u64::from(goal - to_go.min(goal)) * 100 / u64::from(goal)) as i32,
            _ => 0,
        };
        ring(b, page, stock::SCREEN - 8, 8, ink, fill(paint.scale(800)), way)?;
        if let Some((pixels, side)) = mark {
            let picture = b.image(page)?;
            b.set_image(picture, pixels, side, side)?;
            b.align(picture, Align::TopMid, 0, MARK_Y)?;
        }
        let name = card.name.as_str();
        line(b, page, (Align::TopMid, NAME_Y), 270, stock::FONT, fill(ink), if name.is_empty() { "Moody Teas" } else { name })?;
        let status = card.status.as_str();
        if !status.is_empty() {
            line(b, page, (Align::TopMid, STATUS_Y), 300, FONT_SMALL, fill(ink), status)?;
        }
        let paper = b.create(Class::Obj, page)?;
        b.size(paper, PAPER, PAPER)?;
        b.align(paper, Align::TopMid, 0, PAPER_Y)?;
        for p in [Prop::PadTop, Prop::PadBottom, Prop::PadLeft, Prop::PadRight, Prop::BorderWidth] {
            b.style(paper, p, 0, 0)?;
        }
        b.style(paper, Prop::Radius, 0, 14)?;
        b.style(paper, Prop::BgColor, 0, stock::WHITE)?;
        b.style(paper, Prop::BgOpa, 0, 255)?;
        b.flags(paper, &[], &[Flag::Scrollable, Flag::Clickable])?;
        if let Some(pixels) = pixels {
            let picture = b.image(paper)?;
            b.set_image(picture, pixels, CODE_SIDE as u16, CODE_SIDE as u16)?;
            b.align(picture, Align::Center, 0, 0)?;
        }
        if let Some(n) = card.leaves {
            let leaves = Line::new().number(n).text(if n == 1 { " leaf" } else { " leaves" });
            line(b, page, (Align::TopMid, LEAVES_Y), 270, stock::FONT, fill(ink), leaves.as_str())?;
        }
        if let Some(to_go) = card.leaves_to_go() {
            line(b, page, (Align::TopMid, TO_GO_Y), 230, FONT_SMALL, fill(ink), Line::new().number(to_go).text(" to a free drink").as_str())?;
        }
        Ok(Screen { root: page, shown: Shown::Card })
    }

    /// Nobody is signed in on the phone yet.
    pub fn nobody(b: &mut Batch, before: Option<Screen>) -> Result<Screen, LvError> {
        Screen::leave(b, before)?;
        let page = plain(b)?;
        line(b, page, (Align::Center, -34), 360, stock::FONT, stock::WHITE, "Moody Teas")?;
        line(b, page, (Align::Center, 22), 360, FONT_SMALL, stock::GREY, "Sign in on your phone")?;
        Ok(Screen { root: page, shown: Shown::Card })
    }

    /// A tea and its steep: the ring and the button in the mood's colour.
    pub fn timer(b: &mut Batch, before: Option<Screen>, blend: &Blend, timer: Timer) -> Result<Screen, LvError> {
        Screen::leave(b, before)?;
        let page = plain(b)?;
        let color = blend.mood.fill();
        let (word, action) = match timer {
            Timer::Waiting => (minutes(blend), "Start"),
            Timer::Going(Phase::Steeping, _) => (Line::new().text("Steeping"), "Stop"),
            Timer::Going(Phase::Ready, _) => (Line::new().text("Ready"), "Stop"),
            Timer::Going(Phase::Done, _) => (Line::new().text("Done"), "Again"),
        };
        line(b, page, (Align::TopMid, 44), 250, FONT_SMALL, stock::WHITE, blend.name)?;
        line(b, page, (Align::TopMid, 76), 300, FONT_SMALL, stock::GREY, water(blend).as_str())?;
        let ring = ring(b, page, RING, 12, color, TRACK, gone(blend, timer))?;
        b.align(ring, Align::Center, 0, 6)?;
        let clock = b.create(Class::Label, ring)?;
        b.align(clock, Align::Center, 0, -12)?;
        b.style(clock, Prop::TextFont, 0, i32::from(FONT_CLOCK))?;
        b.text(clock, Line::new().clock(left(blend, timer)).as_str())?;
        let said = line(b, ring, (Align::Center, 38), 170, FONT_SMALL, stock::WHITE, word.as_str())?;
        b.flags(said, &[], &[Flag::Clickable])?;
        let button = b.create(Class::Obj, page)?;
        b.size(button, BUTTON_W, BUTTON_H)?;
        b.align(button, Align::BottomMid, 0, -30)?;
        b.style(button, Prop::Radius, 0, BUTTON_H / 2)?;
        b.style(button, Prop::BgColor, 0, fill(color))?;
        b.style(button, Prop::BgOpa, 0, 255)?;
        b.style(button, Prop::BgColor, stock::PRESSED, fill(color.scale(820)))?;
        b.style(button, Prop::BorderWidth, 0, 0)?;
        b.flags(button, &[Flag::Clickable], &[Flag::Scrollable])?;
        b.events(button, &[Ev::Clicked])?;
        let label = b.create(Class::Label, button)?;
        b.align(label, Align::Center, 0, 0)?;
        b.style(label, Prop::TextColor, 0, on(color))?;
        b.text(label, action)?;
        Ok(Screen { root: page, shown: Shown::Timer { ring, clock, button } })
    }

    /// A second of a steep went by: the clock and the ring.
    pub fn second(&self, b: &mut Batch, blend: &Blend, timer: Timer) -> Result<(), LvError> {
        let Shown::Timer { ring, clock, .. } = self.shown else { return Ok(()) };
        b.text(clock, Line::new().clock(left(blend, timer)).as_str())?;
        b.value(ring, gone(blend, timer), false)
    }

    fn leave(b: &mut Batch, before: Option<Screen>) -> Result<(), LvError> {
        before.map_or(Ok(()), |screen| b.del(screen.root))
    }

    /// The row a click on `handle` means.
    pub fn row(&self, handle: i16) -> Option<usize> {
        let rows: &[Obj] = match &self.shown {
            Shown::Home(rows) => rows,
            Shown::Blends(rows, count) => &rows[..*count],
            _ => return None,
        };
        rows.iter().position(|row| i32::from(row.0) == i32::from(handle))
    }

    pub fn button(&self, handle: i16) -> bool {
        matches!(self.shown, Shown::Timer { button, .. } if i32::from(button.0) == i32::from(handle))
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use crate::card::tests::test;
    use crate::tea::BLENDS;
    use std::boxed::Box;
    use wp2_core::lvcmd::{self, Table};

    /// The watch's side of the batches: every one is checked as the loader checks it, then taken.
    struct Watch {
        table: Table,
        fonts: u8,
        most: usize,
    }

    impl Watch {
        /// As the app starts: the three fonts, each in its own batch, then the theme.
        fn started() -> (Batch, Watch) {
            let mut b = Batch::with_buf(Box::leak(Box::new([0; BUF])));
            let mut watch = Watch { table: Table::new(), fonts: 0, most: 0 };
            for (slot, font) in FONTS {
                b.font(slot, font).unwrap();
                watch.take(&mut b).unwrap();
                watch.fonts |= 1 << slot;
            }
            stock::theme(&mut b).unwrap();
            watch.take(&mut b).unwrap();
            (b, watch)
        }

        fn take(&mut self, b: &mut Batch) -> Result<(), LvError> {
            assert_eq!(lvcmd::validate(b.bytes(), &self.table, self.fonts), Ok(()));
            for record in lvcmd::records(b.bytes()) {
                lvcmd::apply(&mut self.table, &record.unwrap());
            }
            self.most = self.most.max(b.bytes().len());
            b.clear();
            Ok(())
        }
    }

    #[test]
    fn every_screen_is_one_the_loader_takes_and_each_follows_any_other() {
        let (mut b, mut watch) = Watch::started();
        let jordan = test(Some(245), Some(100), "Jordan");
        static PIXELS: [u16; CODE_PIXELS] = [0; CODE_PIXELS];
        let mut screen = None;
        for round in 0..3 {
            let send = &mut |b: &mut Batch| watch.take(b);
            let home = Screen::home(&mut b, screen.take(), (round > 0).then_some(&jordan), send).unwrap();
            assert_eq!(home.row(match home.shown { Shown::Home(rows) => rows[3].0 as i16, _ => 0 }), Some(3));
            let mut shown = Some(home);
            for mood in MOODS {
                let blends = Screen::blends(&mut b, shown.take(), mood, send).unwrap();
                assert!(matches!(blends.shown, Shown::Blends(_, count) if count == mood.blends().count().min(MOST_IN_A_MOOD)));
                shown = Some(blends);
            }
            for timer in [Timer::Waiting, Timer::Going(Phase::Steeping, 100), Timer::Going(Phase::Ready, 40), Timer::Going(Phase::Done, 0)] {
                let steep = Screen::timer(&mut b, shown.take(), &BLENDS[0], timer).unwrap();
                send(&mut b).unwrap();
                steep.second(&mut b, &BLENDS[0], timer).unwrap();
                send(&mut b).unwrap();
                shown = Some(steep);
            }
            static MARK: [u16; (MARK_SIDE * MARK_SIDE) as usize] = [0; (MARK_SIDE * MARK_SIDE) as usize];
            let gold = crate::card::tests::member(245, 100, "Tea Princess", "Legend", round == 1);
            let card = Screen::card(&mut b, shown.take(), &gold, Some(&PIXELS), Some((&MARK, MARK_SIDE as u16))).unwrap();
            send(&mut b).unwrap();
            let card = Screen::card(&mut b, Some(card), &jordan, None, None).unwrap();
            send(&mut b).unwrap();
            let nobody = Screen::nobody(&mut b, Some(card)).unwrap();
            send(&mut b).unwrap();
            screen = Some(nobody);
        }
        std::println!("largest batch {} B of {BUF}", watch.most);
    }

    #[test]
    fn the_ring_fills_as_the_steep_goes() {
        let tea = &BLENDS[0];
        let whole = tea.longest();
        assert_eq!(gone(tea, Timer::Waiting), 0);
        assert_eq!(gone(tea, Timer::Going(Phase::Steeping, whole)), 0);
        assert_eq!(gone(tea, Timer::Going(Phase::Steeping, whole / 2)), 50);
        assert_eq!(gone(tea, Timer::Going(Phase::Done, 0)), 100);
        assert_eq!(left(tea, Timer::Waiting), whole);
    }

    #[test]
    fn the_code_is_painted_module_by_module() {
        let grid = qr::encode(crate::card::tests::TEST).unwrap();
        let mut pixels = Box::new([0u16; CODE_PIXELS]);
        code(&grid, &mut pixels);
        for (y, row) in grid.iter().enumerate() {
            for x in 0..qr::SIDE {
                let dark = row >> x & 1 == 1;
                for (dx, dy) in [(0, 0), (MODULE - 1, MODULE - 1)] {
                    assert_eq!(pixels[(y * MODULE + dy) * CODE_SIDE + x * MODULE + dx] == 0, dark, "module {x},{y}");
                }
            }
        }
    }

    #[test]
    fn what_is_written_fits_where_it_goes() {
        // widths in the stock fonts are the watch's to say; these keep the longest words inside the lines' room
        assert!(BLENDS.iter().all(|blend| blend.name.len() <= 24), "a tea's name on its row");
        assert!(MOODS.iter().all(|mood| mood.name().len() <= 10), "a mood beside its circle");
        // the round screen at the lines' heights: half its width there, less a margin
        fn half(top: i32, bottom: i32) -> i32 {
            let far = (top - 233).abs().max((bottom - 233).abs());
            ((233 * 233 - far * far).max(0) as f64).sqrt() as i32 - 6
        }
        assert!(250 / 2 <= half(44, 74) && 300 / 2 <= half(76, 106), "the timer's tea and water");
        let line = |y: i16, high: i32| half(i32::from(y), i32::from(y) + high);
        assert!(MARK_SIDE / 2 <= line(MARK_Y, MARK_SIDE) && 270 / 2 <= line(NAME_Y, 40) && 300 / 2 <= line(STATUS_Y, 30), "the card's top");
        assert!(270 / 2 <= line(LEAVES_Y, 40) && 230 / 2 <= line(TO_GO_Y, 30), "the card's leaves");
        let paper = i32::from(PAPER_Y);
        assert!(i32::from(STATUS_Y) + 30 <= paper && paper + PAPER <= i32::from(LEAVES_Y), "the code between the tier and the leaves");
        assert!(i32::from(MARK_Y) + MARK_SIDE <= i32::from(NAME_Y) + 4 && i32::from(LEAVES_Y) + 40 <= i32::from(TO_GO_Y) + 2, "nothing over another");
        assert!(BUTTON_W / 2 <= half(466 - 30 - BUTTON_H, 466 - 30), "the button");
        assert!(233 + 6 + RING / 2 < 466 - 30 - BUTTON_H, "the button under the ring");
    }
}
