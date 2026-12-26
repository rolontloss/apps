//! The screens, built from the native components (`cmf-look`, docs/components.md). Home stays built under everything
//! else, so the Ask card that is held while the mic listens keeps its press; Listening, Thinking, Answer and Error
//! cover it (a black layer, and a list on it), built when the stage changes and deleted with it.

use crate::history::History;
use crate::session::{Fault, Retry, Session, Stage};
use crate::text::{self, Buf};
use cmf_look::{self as look, Fill, Glyph};
use cmf_wp2_app::lv::*;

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
/// The ring that follows the voice while listening: its side and thickness.
const RING: i32 = 200;
const RING_W: i32 = 14;
/// Where the ring and the time sit, from the screen's middle.
const RING_DY: i16 = -20;
/// What a note or a paragraph takes (docs/components.md).
const NOTE_MAX: usize = 128;

/// A screen: its black layer (the clock is on it) and, on most, the list over it.
#[derive(Clone, Copy)]
struct Screen {
    layer: Obj,
    list: Option<Obj>,
}

impl Screen {
    fn del(self, b: &mut Batch) -> Result<(), LvError> {
        if let Some(l) = self.list {
            b.del(l)?;
        }
        b.del(self.layer)
    }
}

pub struct Ui {
    home: Option<Screen>,
    overlay: Option<Screen>,
    pub ask: Obj,
    binds: [(Obj, Action); BINDS],
    n: usize,
    ring: Option<Obj>,
    elapsed: Option<Obj>,
    busy: Option<Obj>,
    question: Option<Obj>,
    /// What the overlay shows now, so a change rebuilds it.
    pub on: Shown,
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
        Fault::AllowVoice => "Allow Speech Recognition for Ask in FMC Companion on your phone.",
        Fault::VoiceOff => "Turn on Speech Recognition for Ask in FMC Companion on your phone.",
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
            ring: None,
            elapsed: None,
            busy: None,
            question: None,
            on: Shown::Home,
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
            o.del(b)?;
        }
        self.n = 0;
        self.ring = None;
        self.elapsed = None;
        self.busy = None;
        self.question = None;
        Ok(())
    }

    /// A black layer over Home with the clock on it; it takes the taps its controls miss.
    fn cover(&mut self, b: &mut Batch, lv: &Lv, clock: &mut look::Clock) -> Result<Obj, LvError> {
        self.drop_overlay(b)?;
        b.submit(lv)?;
        let layer = look::layer(b)?;
        b.flags(layer, &[Flag::Clickable], &[])?;
        clock.add(b, layer)?;
        self.overlay = Some(Screen { layer, list: None });
        Ok(layer)
    }

    /// [`Ui::cover`] with a list on it, `title` above its cards when there is one.
    fn cover_list(&mut self, b: &mut Batch, lv: &Lv, clock: &mut look::Clock, title: Option<&str>) -> Result<Obj, LvError> {
        let layer = self.cover(b, lv, clock)?;
        let (list, _) = match title {
            Some(t) => look::titled_list(b, t, look::WHITE)?,
            None => look::list(b)?,
        };
        self.overlay = Some(Screen { layer, list: Some(list) });
        Ok(list)
    }

    /// Home: the Ask card, then the history or its empty state. Built again from scratch (the overlay goes too).
    #[inline(never)]
    pub fn home(&mut self, b: &mut Batch, lv: &Lv, clock: &mut look::Clock, h: &History, accent: i32) -> Result<(), LvError> {
        self.drop_overlay(b)?;
        if let Some(o) = self.home.take() {
            o.del(b)?;
        }
        b.submit(lv)?;
        let layer = look::layer(b)?;
        clock.add(b, layer)?;
        let (list, _) = look::list(b)?;
        self.home = Some(Screen { layer, list: Some(list) });
        let (card, _) = look::action_row(b, list, "Ask", accent)?;
        // a hold talks while it lasts
        b.events(card, &[Ev::LongPressed, Ev::Released])?;
        self.ask = card;
        b.submit(lv)?;
        look::note(b, list, if h.len == 0 { "No questions yet" } else { "History" })?;
        b.submit(lv)?;
        self.n = 0;
        for i in 0..h.len {
            let e = h.get(i).unwrap();
            let (c, _, _) = look::value_row(b, list, e.q.as_str(), text::first_sentence(e.a.as_str()))?;
            self.bind(c, Action::Open(i));
            b.submit(lv)?;
        }
        self.on = Shown::Home;
        Ok(())
    }

    #[inline(never)]
    pub fn listening(&mut self, b: &mut Batch, lv: &Lv, clock: &mut look::Clock, accent: i32) -> Result<(), LvError> {
        let layer = self.cover(b, lv, clock)?;
        look::caption(b, layer, "Listening")?;
        let ring = look::ring(b, layer, RING, RING_W, 0, accent)?;
        b.align(ring, Align::Center, 0, RING_DY)?;
        self.ring = Some(ring);
        let t = look::big_text(b, layer, "0:00", RING - 2 * RING_W)?;
        b.align(t, Align::Center, 0, RING_DY)?;
        self.elapsed = Some(t);
        b.submit(lv)?;
        let no = look::round(b, layer, look::ROUND_LEFT, Fill::Grey, Glyph::Cancel)?;
        let yes = look::round(b, layer, look::ROUND_RIGHT, Fill::Accent(accent), Glyph::Confirm)?;
        self.bind(no.obj, Action::Cancel);
        self.bind(yes.obj, Action::Send);
        self.on = Shown::Listening;
        b.submit(lv)
    }

    /// The ring follows the voice (`level` 0-100) once the mic is measured; the time counts up.
    #[inline(never)]
    pub fn listening_update(&mut self, b: &mut Batch, live: bool, level: i32, ms: u32, _accent: i32) -> Result<(), LvError> {
        if let Some(r) = self.ring {
            b.value(r, if live { level.clamp(0, 100) } else { 0 }, false)?;
        }
        if let Some(t) = self.elapsed {
            b.text(t, elapsed_text(ms).as_str())?;
        }
        Ok(())
    }

    #[inline(never)]
    pub fn thinking(&mut self, b: &mut Batch, lv: &Lv, clock: &mut look::Clock, question: &str, accent: i32) -> Result<(), LvError> {
        let list = self.cover_list(b, lv, clock, Some("Thinking"))?;
        let mut q = Buf::<{ NOTE_MAX }>::new();
        text::short(question, NOTE_MAX, &mut q);
        self.question = Some(look::paragraph(b, list, q.as_str())?);
        self.busy = Some(look::progress(b, list, look::CARD_W, 0, accent)?);
        b.submit(lv)?;
        let (no, _) = look::button_row(b, list, "Cancel")?;
        self.bind(no, Action::Cancel);
        self.on = Shown::Thinking;
        b.submit(lv)
    }

    /// The question once heard, and the bar filling while the phone works.
    #[inline(never)]
    pub fn thinking_update(&mut self, b: &mut Batch, question: &str, step: u32) -> Result<(), LvError> {
        if let Some(l) = self.question {
            let mut q = Buf::<{ NOTE_MAX }>::new();
            text::short(question, NOTE_MAX, &mut q);
            b.text(l, q.as_str())?;
        }
        if let (Shown::Thinking, Some(bar)) = (self.on, self.busy) {
            b.value(bar, (step % 6 * 20) as i32, true)?;
        }
        Ok(())
    }

    #[inline(never)]
    pub fn answer(&mut self, b: &mut Batch, lv: &Lv, clock: &mut look::Clock, s: &Session, accent: i32) -> Result<(), LvError> {
        let list = self.cover_list(b, lv, clock, None)?;
        let mut q = Buf::<{ NOTE_MAX }>::new();
        text::short(s.question.as_str(), NOTE_MAX, &mut q);
        look::note(b, list, q.as_str())?;
        b.submit(lv)?;
        let mut err = Ok(());
        text::labels(s.answer.as_str(), |piece| {
            if err.is_ok() {
                err = look::paragraph(b, list, piece).and_then(|_| b.submit(lv));
            }
        });
        err?;
        if s.cut {
            look::paragraph(b, list, "...")?;
        }
        if s.can_follow_up() {
            let (c, _) = look::action_row(b, list, "Follow up", accent)?;
            self.bind(c, Action::FollowUp);
        }
        let (d, _) = look::button_row(b, list, "Done")?;
        self.bind(d, Action::Done);
        self.on = Shown::Answer;
        b.submit(lv)
    }

    #[inline(never)]
    pub fn error(&mut self, b: &mut Batch, lv: &Lv, clock: &mut look::Clock, f: Fault, accent: i32) -> Result<(), LvError> {
        let list = self.cover_list(b, lv, clock, None)?;
        look::message(b, list, Glyph::Alert, fault_text(f))?;
        b.submit(lv)?;
        if f.retry() != Retry::None {
            let (c, _) = look::action_row(b, list, "Try again", accent)?;
            self.bind(c, Action::Retry);
        }
        let (c, _) = look::button_row(b, list, "Back")?;
        self.bind(c, Action::Back);
        self.on = Shown::Error;
        b.submit(lv)
    }
}
