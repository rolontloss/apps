//! The screens, in the Watch 3 Pro's stock look (`cmf-look`). Home stays built under everything else, so the Ask
//! card that is held while the mic listens keeps its press; Listening, Thinking, Answer and Error are a black layer
//! over it, built when the stage changes and deleted with it.

use crate::history::History;
use crate::session::{Fault, Retry, Session, Stage};
use crate::text::{self, Buf};
use cmf_look::{self as look, Fill, Glyph};
use cmf_wp2_app::lv::*;
use cmf_wp2_app::stock;

/// What a tap does.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Action {
    None,
    /// The Ask card (a tap: listen until Send; a hold is handled by the loop).
    Ask,
    /// A history entry.
    Open(usize),
    Send,
    Cancel,
    FollowUp,
    Done,
    Retry,
    Back,
}

/// Which overlay is up.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Shown {
    Home,
    Listening,
    Thinking,
    Answer,
    Error,
}

pub fn shown(s: &Session) -> Shown {
    match s.stage {
        Stage::Idle => Shown::Home,
        Stage::Listening => Shown::Listening,
        Stage::Transcribing | Stage::Asking => Shown::Thinking,
        Stage::Answer => Shown::Answer,
        Stage::Error => Shown::Error,
    }
}

const BINDS: usize = 16;
/// The level disc while listening: its side at rest and its most.
const DISC: i32 = 150;
const DISC_GROW: i32 = 70;
/// Text on the list screens: centred in this width, inside the round edge.
const TEXT_W: i32 = 360;
/// One line of the system font (its line box is 40 px in the emulator).
const LINE_H: i32 = 40;

pub struct Ui {
    home: Option<Obj>,
    overlay: Option<Obj>,
    pub ask: Obj,
    binds: [(Obj, Action); BINDS],
    n: usize,
    disc: Option<Obj>,
    disc_icon: [Obj; 3],
    elapsed: Option<Obj>,
    dots: [Obj; 3],
    question: Option<Obj>,
    /// What the overlay shows now, so a change rebuilds it.
    pub on: Shown,
    disc_side: i32,
    listening_live: bool,
}

fn clear_pads(b: &mut Batch, o: Obj) -> Result<(), LvError> {
    for p in [Prop::PadTop, Prop::PadBottom, Prop::PadLeft, Prop::PadRight, Prop::BorderWidth] {
        b.style(o, p, 0, 0)?;
    }
    Ok(())
}

/// A rounded filled shape, not tappable, not scrollable.
fn shape(b: &mut Batch, parent: Obj, w: i32, h: i32, radius: i32, color: i32) -> Result<Obj, LvError> {
    let o = b.create(Class::Obj, parent)?;
    b.size(o, w, h)?;
    clear_pads(b, o)?;
    b.style(o, Prop::Radius, 0, radius)?;
    b.style(o, Prop::BgColor, 0, color)?;
    b.style(o, Prop::BgOpa, 0, 255)?;
    b.flags(o, &[], &[Flag::Clickable, Flag::Scrollable])?;
    Ok(o)
}

/// A microphone of three shapes (body, stem, foot), `scale` 1 = 44 px tall, centred on (`x`, `y`) from `parent`'s
/// centre.
fn mic(b: &mut Batch, parent: Obj, ink: i32, scale: i32, x: i16, y: i16) -> Result<[Obj; 3], LvError> {
    let k = |v: i32| v * scale / 2;
    let body = shape(b, parent, k(18), k(28), k(9), ink)?;
    b.align(body, Align::Center, x, y - k(8) as i16)?;
    let stem = shape(b, parent, k(4), k(8), 0, ink)?;
    b.align(stem, Align::Center, x, y + k(10) as i16)?;
    let foot = shape(b, parent, k(20), k(4), k(2), ink)?;
    b.align(foot, Align::Center, x, y + k(16) as i16)?;
    Ok([body, stem, foot])
}

fn label(b: &mut Batch, parent: Obj, s: &str, color: i32) -> Result<Obj, LvError> {
    let l = b.create(Class::Label, parent)?;
    b.text(l, s)?;
    if color != look::WHITE {
        b.style(l, Prop::TextColor, 0, color)?;
    }
    Ok(l)
}

/// A label `w` wide, its text centred, wrapping.
fn para(b: &mut Batch, parent: Obj, s: &str, color: i32, font: u8, w: i32) -> Result<Obj, LvError> {
    let l = label(b, parent, s, color)?;
    if font != stock::FONT {
        b.style(l, Prop::TextFont, 0, i32::from(font))?;
    }
    b.size(l, w, CONTENT)?;
    b.style(l, Prop::TextAlign, 0, 2)?;
    Ok(l)
}

/// The stock list (`cmf_look::list`) on `parent`: cards from the top, the crown and a drag scroll it.
fn list_on(b: &mut Batch, parent: Obj) -> Result<Obj, LvError> {
    let page = b.create(Class::Obj, parent)?;
    b.size(page, look::SCREEN, look::SCREEN)?;
    clear_pads(b, page)?;
    b.style(page, Prop::Radius, 0, 0)?;
    b.style(page, Prop::BgOpa, 0, 0)?;
    b.style(page, Prop::PadTop, 0, look::TOP)?;
    b.style(page, Prop::PadLeft, 0, (look::SCREEN - look::CARD_W) / 2)?;
    b.style(page, Prop::PadBottom, 0, look::SCREEN - look::TOP - look::CARD_H)?;
    b.style(page, Prop::PadRow, 0, look::CARD_GAP)?;
    b.flex(page, Flow::Column, FlexAlign::Start, FlexAlign::Start, FlexAlign::Start)?;
    b.scroll_bar(page)?;
    b.knob(page)?;
    Ok(page)
}

/// A block of text as wide as a card, centred in it, for a list.
fn text_block(b: &mut Batch, parent: Obj, s: &str, color: i32, font: u8) -> Result<Obj, LvError> {
    let l = para(b, parent, s, color, font, look::CARD_W)?;
    let pad = (look::CARD_W - TEXT_W) / 2;
    b.style(l, Prop::PadLeft, 0, pad)?;
    b.style(l, Prop::PadRight, 0, pad)?;
    // black behind the text, so it covers the time when it scrolls up, as the cards do
    b.style(l, Prop::BgColor, 0, look::BLACK)?;
    b.style(l, Prop::BgOpa, 0, 255)?;
    b.flags(l, &[], &[Flag::Clickable, Flag::Scrollable])?;
    Ok(l)
}

/// A plain card with its name centred: Done, Back.
fn plain_row(b: &mut Batch, parent: Obj, name: &str) -> Result<Obj, LvError> {
    let (c, n) = look::row(b, parent, name)?;
    b.align(n, Align::Center, 0, 0)?;
    Ok(c)
}

/// The words on an error screen.
pub fn fault_text(f: Fault) -> &'static str {
    match f {
        Fault::None => "",
        Fault::Mic => "The mic didn't start.",
        Fault::MicOld => "Update the App Loader in FMC Companion to use the mic.",
        Fault::TooShort => "That was too short to hear.",
        Fault::NoSpeech => "Didn't catch that.",
        Fault::NoPhone => "Can't reach your phone. Open FMC Companion.",
        Fault::AllowVoice => "Allow Groq Transcription for Ask in FMC Companion on your phone.",
        Fault::VoiceOff => "Turn on Groq Transcription for Ask in FMC Companion and add your Groq key.",
        Fault::UpdateCompanion => "Update FMC Companion to ask by voice.",
        Fault::Transcribe => "Couldn't turn your voice into text.",
        Fault::AllowWeb => "Allow api.anthropic.com for Ask in FMC Companion on your phone.",
        Fault::WebOff => "Turn on api.anthropic.com for Ask in FMC Companion.",
        Fault::Key => "Add your API key in Ask's settings in FMC Companion.",
        Fault::Busy => "Too many questions right now. Try again in a moment.",
        Fault::Network => "No answer. Check your phone's connection.",
        Fault::Refused => "No answer for that one.",
        Fault::Failed => "Something went wrong with the answer.",
    }
}

/// "0:07"
pub fn elapsed_text(ms: u32) -> Buf<8> {
    let s = ms / 1000;
    let mut out = Buf::new();
    let _ = core::fmt::Write::write_fmt(&mut out, format_args!("{}:{:02}", s / 60, s % 60));
    out
}

impl Ui {
    pub const fn new() -> Ui {
        Ui {
            home: None,
            overlay: None,
            ask: ROOT,
            binds: [(ROOT, Action::None); BINDS],
            n: 0,
            disc: None,
            disc_icon: [ROOT; 3],
            elapsed: None,
            dots: [ROOT; 3],
            question: None,
            on: Shown::Home,
            disc_side: DISC,
            listening_live: false,
        }
    }

    fn bind(&mut self, o: Obj, a: Action) {
        if self.n < BINDS {
            self.binds[self.n] = (o, a);
            self.n += 1;
        }
    }

    /// What a tap on `o` does.
    pub fn action(&self, o: Obj) -> Action {
        if o == self.ask {
            return Action::Ask;
        }
        self.binds[..self.n].iter().find(|(h, _)| *h == o).map_or(Action::None, |(_, a)| *a)
    }

    fn drop_overlay(&mut self, b: &mut Batch) -> Result<(), LvError> {
        if let Some(o) = self.overlay.take() {
            b.del(o)?;
        }
        self.n = 0;
        self.disc = None;
        self.elapsed = None;
        self.question = None;
        self.listening_live = false;
        Ok(())
    }

    /// Home: the Ask card, then the history or its empty state. Built again from scratch (the overlay goes too).
    #[inline(never)]
    pub fn home(&mut self, b: &mut Batch, lv: &Lv, clock: &mut look::Clock, h: &History, accent: i32) -> Result<(), LvError> {
        self.drop_overlay(b)?;
        if let Some(o) = self.home.take() {
            b.del(o)?;
        }
        b.submit(lv)?;
        let base = look::layer(b)?;
        self.home = Some(base);
        clock.add(b, base)?;
        let page = list_on(b, base)?;
        let card = look::card(b, page)?;
        b.style(card, Prop::BgColor, 0, accent)?;
        b.style(card, Prop::BgColor, stock::PRESSED, look::pressed(accent))?;
        b.events(card, &[Ev::Pressed, Ev::Clicked, Ev::LongPressed, Ev::Released])?;
        let ink = look::on_accent(accent);
        mic(b, card, ink, 2, -38, 0)?;
        let name = label(b, card, "Ask", ink)?;
        b.align(name, Align::Center, 22, 0)?;
        self.ask = card;
        b.submit(lv)?;
        if h.len == 0 {
            let l = text_block(b, page, "No questions yet", look::GREY, stock::FONT)?;
            b.style(l, Prop::PadTop, 0, 24)?;
        } else {
            let l = text_block(b, page, "History", look::GREY, look::SMALL_FONT)?;
            b.style(l, Prop::PadTop, 0, 12)?;
        }
        b.submit(lv)?;
        self.n = 0;
        for i in 0..h.len {
            let e = h.get(i).unwrap();
            let (c, n, v) = look::value_row(b, page, e.q.as_str(), text::first_sentence(e.a.as_str()))?;
            for l in [n, v] {
                // one line each: a dotted label needs its height fixed
                b.size(l, look::CARD_W - 2 * look::TEXT_X - 8, LINE_H)?;
                b.long_mode(l, LongMode::Dot)?;
            }
            self.bind(c, Action::Open(i));
            b.submit(lv)?;
        }
        self.on = Shown::Home;
        Ok(())
    }

    fn cover(&mut self, b: &mut Batch, lv: &Lv, api_clock: &mut look::Clock) -> Result<Obj, LvError> {
        self.drop_overlay(b)?;
        b.submit(lv)?;
        let base = look::layer(b)?;
        // takes the taps that miss its controls, so Home under it gets none
        b.flags(base, &[Flag::Clickable], &[])?;
        self.overlay = Some(base);
        api_clock.add(b, base)?;
        Ok(base)
    }

    #[inline(never)]
    pub fn listening(&mut self, b: &mut Batch, lv: &Lv, clock: &mut look::Clock, accent: i32) -> Result<(), LvError> {
        let base = self.cover(b, lv, clock)?;
        look::caption(b, base, "Listening")?;
        let disc = shape(b, base, DISC, DISC, stock::CIRCLE, look::RAISED)?;
        b.align(disc, Align::Center, 0, -26)?;
        self.disc_icon = mic(b, disc, look::ICON, 3, 0, 0)?;
        self.disc = Some(disc);
        self.disc_side = DISC;
        let t = label(b, base, "0:00", look::GREY)?;
        b.style(t, Prop::TextFont, 0, i32::from(look::SMALL_FONT))?;
        b.align(t, Align::Center, 0, 82)?;
        self.elapsed = Some(t);
        b.submit(lv)?;
        let no = look::round(b, base, look::ROUND_LEFT, Fill::Grey, Glyph::Cancel)?;
        let yes = look::round(b, base, look::ROUND_RIGHT, Fill::Accent(accent), Glyph::Confirm)?;
        self.bind(no.obj, Action::Cancel);
        self.bind(yes.obj, Action::Send);
        self.on = Shown::Listening;
        b.submit(lv)
    }

    /// The level disc and the time: grey until the mic is measured, then the accent, its size from `level`
    /// (0-100).
    #[inline(never)]
    pub fn listening_update(&mut self, b: &mut Batch, live: bool, level: i32, ms: u32, accent: i32) -> Result<(), LvError> {
        let Some(disc) = self.disc else { return Ok(()) };
        if live != self.listening_live {
            self.listening_live = live;
            let (fill, ink) = if live { (accent, look::on_accent(accent)) } else { (look::RAISED, look::ICON) };
            b.style(disc, Prop::BgColor, 0, fill)?;
            for o in self.disc_icon {
                b.style(o, Prop::BgColor, 0, ink)?;
            }
        }
        let side = DISC + DISC_GROW * level.clamp(0, 100) / 100;
        // ease towards the level: no jumps between reads
        let side = (self.disc_side * 2 + side) / 3;
        if side != self.disc_side {
            self.disc_side = side;
            b.size(disc, side, side)?;
        }
        if let Some(t) = self.elapsed {
            b.text(t, elapsed_text(ms).as_str())?;
        }
        Ok(())
    }

    #[inline(never)]
    pub fn thinking(&mut self, b: &mut Batch, lv: &Lv, clock: &mut look::Clock, question: &str) -> Result<(), LvError> {
        let base = self.cover(b, lv, clock)?;
        look::caption(b, base, "Thinking")?;
        let q = para(b, base, question, look::WHITE, stock::FONT, look::ASK_W)?;
        b.size(q, look::ASK_W, 3 * look::ASK_PITCH - 7)?;
        b.long_mode(q, LongMode::Dot)?;
        b.align(q, Align::Center, 0, -40)?;
        self.question = Some(q);
        for i in 0..3 {
            let d = shape(b, base, 16, 16, stock::CIRCLE, look::RAISED)?;
            b.align(d, Align::Center, (i as i16 - 1) * 32, 62)?;
            self.dots[i] = d;
        }
        b.submit(lv)?;
        let no = look::round(b, base, 0, Fill::Grey, Glyph::Cancel)?;
        self.bind(no.obj, Action::Cancel);
        self.on = Shown::Thinking;
        b.submit(lv)
    }

    /// The question once heard, and the dots stepping.
    #[inline(never)]
    pub fn thinking_update(&mut self, b: &mut Batch, question: &str, step: u32) -> Result<(), LvError> {
        if let Some(q) = self.question {
            b.text(q, question)?;
        }
        if self.on == Shown::Thinking {
            for (i, d) in self.dots.iter().enumerate() {
                let on = step % 3 == i as u32;
                b.style(*d, Prop::BgColor, 0, if on { look::ICON } else { look::RAISED })?;
            }
        }
        Ok(())
    }

    #[inline(never)]
    pub fn answer(&mut self, b: &mut Batch, lv: &Lv, clock: &mut look::Clock, s: &Session, accent: i32) -> Result<(), LvError> {
        let base = self.cover(b, lv, clock)?;
        let page = list_on(b, base)?;
        text_block(b, page, s.question.as_str(), look::GREY, look::SMALL_FONT)?;
        b.submit(lv)?;
        let mut last = ROOT;
        let mut err = Ok(());
        text::labels(s.answer.as_str(), |piece| {
            if err.is_ok() {
                err = text_block(b, page, piece, look::WHITE, stock::FONT).map(|l| last = l).and_then(|_| b.submit(lv));
            }
        });
        err?;
        if s.cut && last != ROOT {
            text_block(b, page, "...", look::WHITE, stock::FONT)?;
        }
        if s.can_follow_up() {
            let (c, _) = look::action_row(b, page, "Follow up", accent)?;
            self.bind(c, Action::FollowUp);
        }
        let d = plain_row(b, page, "Done")?;
        self.bind(d, Action::Done);
        self.on = Shown::Answer;
        b.submit(lv)
    }

    #[inline(never)]
    pub fn error(&mut self, b: &mut Batch, lv: &Lv, clock: &mut look::Clock, f: Fault, accent: i32) -> Result<(), LvError> {
        let base = self.cover(b, lv, clock)?;
        let page = list_on(b, base)?;
        let top = b.create(Class::Obj, page)?;
        b.size(top, look::CARD_W, CONTENT)?;
        clear_pads(b, top)?;
        b.style(top, Prop::BgOpa, 0, 0)?;
        b.style(top, Prop::PadRow, 0, 16)?;
        b.flex(top, Flow::Column, FlexAlign::Start, FlexAlign::Center, FlexAlign::Center)?;
        b.flags(top, &[], &[Flag::Clickable, Flag::Scrollable])?;
        let circle = shape(b, top, 96, 96, stock::CIRCLE, look::RAISED)?;
        look::icon(b, circle, Glyph::Alert, look::RAISED, look::ICON)?;
        let l = para(b, top, fault_text(f), look::WHITE, stock::FONT, TEXT_W)?;
        b.flags(l, &[], &[Flag::Clickable, Flag::Scrollable])?;
        b.submit(lv)?;
        if f.retry() != Retry::None {
            let (c, _) = look::action_row(b, page, "Try again", accent)?;
            self.bind(c, Action::Retry);
        }
        let c = plain_row(b, page, "Back")?;
        self.bind(c, Action::Back);
        self.on = Shown::Error;
        b.submit(lv)
    }
}
