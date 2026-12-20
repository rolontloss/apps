#![cfg_attr(target_os = "none", no_std, no_main)]

#[cfg_attr(not(target_os = "none"), allow(dead_code))]
mod card;
#[cfg_attr(not(target_os = "none"), allow(dead_code))]
mod kept;
#[cfg_attr(not(target_os = "none"), allow(dead_code))]
mod line;
#[cfg_attr(not(target_os = "none"), allow(dead_code))]
mod qr;
#[cfg_attr(not(target_os = "none"), allow(dead_code))]
mod steep;
#[cfg_attr(not(target_os = "none"), allow(dead_code))]
mod tea;
#[cfg_attr(not(target_os = "none"), allow(dead_code))]
mod tile;
#[cfg_attr(not(target_os = "none"), allow(dead_code))]
mod screen;

#[cfg(not(target_os = "none"))]
fn main() {}

#[cfg(target_os = "none")]
mod device {
    use crate::card;
    use crate::kept::{BLOB, Kept};
    use crate::steep::{self, Phase, Steep};
    use crate::tea::{BLENDS, MOODS, Mood};
    use crate::tile::{self, Kind, TITLE, Tile};
    use crate::qr;
    use crate::screen::{self, CLICKED, CODE_PIXELS, Screen, Timer};
    use cmf_wp2_app::lv::{Batch, Lv, LvError};
    use cmf_wp2_app::{Api, BUTTON, Column, LV, MSG_MAX, PAGE, PAUSE, RESUME, WIDGET, stock};
    use cmf_wp2_ui::haptic::{ALERT, DOUBLE, Motor};

    cmf_wp2_app::entry!(main);
    cmf_wp2_app::app_icon!();
    cmf_wp2_app::bitmaps!();
    /// The widget is a card of its own, the full size, on a watch that has one (the SDK's `WIDGET_FULL`, newer than
    /// the SDK this repository pins).
    const WIDGET_FULL: u8 = 4;
    cmf_wp2_app::app_features!(WIDGET | PAGE | WIDGET_FULL);

    /// Time to find the scanner at the register, or to pick a tea.
    const AWAKE_MS: u32 = 30_000;
    /// Time to sign in on the phone.
    const WAITING_MS: u32 = 120_000;
    /// How often a going steep looks at the clock.
    const LOOK_MS: u32 = 200;
    /// A finished steep says so this many times, this far apart.
    const ALERTS: u8 = 3;
    const ALERT_EVERY_MS: u32 = 8_000;

    /// The picture of the member code that the card shows. The watch draws from these pixels in place.
    static mut CODE: [u16; CODE_PIXELS] = [0; CODE_PIXELS];

    #[derive(Clone, Copy, PartialEq, Eq)]
    enum At {
        /// The member card and the moods. Not on the page next to the face: that is the card alone.
        Home,
        Card,
        Blends(Mood),
        Timer(u8),
    }

    struct App {
        api: &'static Api,
        lv: Lv,
        batch: Batch,
        kept: Kept,
        /// Where the user is.
        screen: At,
        /// What the watch shows of it.
        built: Option<Screen>,
        motor: Motor,
        drawn: u32,
        awake: bool,
        /// The phase of the going steep that was last drawn and buzzed.
        said: Option<Phase>,
        /// The watch was asked this run whether it draws the member card left of the face.
        asked: bool,
        /// The seconds left that the timer last drew.
        shown: u32,
        alerts: u8,
        alerted: u32,
    }

    impl App {
        /// Seconds on the watch's clock; since the start when it has none.
        fn clock(&self) -> u32 {
            self.api.time().map_or(self.api.now() / 1000, |time| steep::seconds(&time))
        }

        fn save(&self) {
            self.api.save(self.kept.save(&mut [0; BLOB]));
        }

        /// The first screen, and where the page next to the face always is: a going steep, else the card.
        fn first(&self) -> At {
            match self.kept.steep {
                Some(steep) => At::Timer(steep.blend),
                None if self.api.on_page() => At::Card,
                None => At::Home,
            }
        }

        fn timer(&self, blend: u8) -> Timer {
            let now = self.clock();
            self.kept.steep.filter(|steep| steep.blend == blend).map_or(Timer::Waiting, |steep| Timer::Going(steep.phase(now), steep.left(now)))
        }

        /// Builds the screen from the watch's own parts. Every drawing holds the screen on for a while.
        fn draw(&mut self) {
            let timer = match self.screen {
                At::Timer(blend) => self.timer(blend),
                _ => Timer::Waiting,
            };
            let (b, lv, before) = (&mut self.batch, self.lv, self.built.take());
            let send = &mut |b: &mut Batch| b.submit(&lv);
            let built = match self.screen {
                At::Home => Screen::home(b, before, self.kept.card.as_ref(), send),
                At::Card => match &self.kept.card {
                    None => Screen::nobody(b, before),
                    Some(card) => {
                        // SAFETY: one thread, and the watch reads the pixels only when it draws after the submit below
                        let pixels = qr::encode(&card.code).map(|grid| unsafe {
                            let pixels = &mut *core::ptr::addr_of_mut!(CODE);
                            screen::code(&grid, pixels);
                            &pixels[..]
                        });
                        Screen::card(b, before, card, pixels, Some((bitmaps::MARK.px, bitmaps::MARK.w)))
                    }
                },
                At::Blends(mood) => Screen::blends(b, before, mood, send),
                At::Timer(blend) => {
                    self.shown = match timer {
                        Timer::Going(_, left) => left,
                        Timer::Waiting => 0,
                    };
                    Screen::timer(b, before, &BLENDS[usize::from(blend) % BLENDS.len()], timer)
                }
            };
            // a part the watch refused leaves what it took; the next drawing starts over
            self.built = built.and_then(|built| self.batch.submit(&lv).map(|()| built)).ok();
            self.drawn = self.api.now();
            self.awake = true;
            self.api.keep_screen_on(true);
        }

        fn rest(&mut self) {
            self.awake = false;
            self.api.keep_screen_on(false);
        }

        fn hello(&self) {
            self.api.send(card::hello(self.kept.card.as_ref()));
        }

        /// The screen stays on through a steep, so its buzz is not missed.
        fn left(&self) -> u32 {
            if self.kept.steep.is_some_and(|steep| steep.phase(self.clock()) != Phase::Done) {
                return u32::MAX;
            }
            let most = if self.kept.card.is_some() || self.screen != At::Card { AWAKE_MS } else { WAITING_MS };
            most.saturating_sub(self.api.now().wrapping_sub(self.drawn))
        }

        /// Writes the card left of the face when what it says has changed.
        fn tile(&mut self) {
            let tile = Tile::new(self.kept.card.as_ref());
            let card = tile::code(self.kept.card.as_ref());
            let best = if card.is_some() { Kind::Code } else { Kind::Text };
            if tile.mark(best) == self.kept.tile {
                return;
            }
            // the same card, written before as this watch could draw it: a newer stub is asked once a run
            let same = [Kind::Columns, Kind::Text].iter().any(|&kind| tile.mark(kind) == self.kept.tile);
            if same && self.asked {
                return;
            }
            self.asked = true;
            if card.is_some_and(|record| self.api.widget_v2(&record) == 0) {
                self.kept.tile = tile.mark(Kind::Code);
                return self.save();
            }
            if same {
                return;
            }
            let mut columns = [Column { caption: "", icon: None, value: "" }; 3];
            let mut count = 0;
            for column in tile.columns() {
                columns[count] = Column { caption: column.caption, icon: Some(column.icon), value: column.value.as_str() };
                count += 1;
            }
            // no column, or a watch that draws text cards only; one without cards answers the same and is left alone
            let kind = if count > 0 && self.api.widget_columns(&columns[..count]) == 0 {
                Kind::Columns
            } else {
                self.api.widget(TITLE, tile.text.as_str());
                Kind::Text
            };
            self.kept.tile = tile.mark(kind);
            self.save();
        }

        fn message(&mut self, m: &[u8]) -> bool {
            let before = self.kept.card;
            if let Some(answer) = card::take(&mut self.kept.card, m) {
                self.api.send(answer);
            }
            let changed = self.kept.card != before;
            if changed {
                self.save();
                self.tile();
            }
            changed
        }

        fn start(&mut self, blend: u8) {
            self.kept.steep = Steep::start(blend, self.clock());
            self.said = Some(Phase::Steeping);
            self.alerts = 0;
            self.save();
        }

        fn stop(&mut self) {
            self.kept.steep = None;
            self.said = None;
            self.motor.off();
            self.save();
        }

        /// A going steep: buzzes when it turns ready and when it is done, and moves the timer's digits. True when
        /// the whole screen has to be drawn again.
        fn steeping(&mut self) -> bool {
            let Some(steep) = self.kept.steep else { return false };
            let now = self.clock();
            if !steep.current(now) {
                self.stop();
                self.screen = self.first();
                return true;
            }
            let phase = steep.phase(now);
            if self.said != Some(phase) {
                if self.said.is_some_and(|said| said < phase) || phase == Phase::Done {
                    self.motor.play(if phase == Phase::Done { ALERT } else { DOUBLE });
                    self.alerts = 1;
                    self.alerted = self.api.now();
                }
                self.said = Some(phase);
                self.screen = At::Timer(steep.blend);
                return true;
            }
            if phase == Phase::Done && self.alerts < ALERTS && self.api.now().wrapping_sub(self.alerted) >= ALERT_EVERY_MS {
                self.motor.play(ALERT);
                self.alerts += 1;
                self.alerted = self.api.now();
            }
            if self.screen == At::Timer(steep.blend) && steep.left(now) != self.shown {
                self.shown = steep.left(now);
                if let Some(built) = &self.built {
                    let second: Result<(), LvError> = built.second(&mut self.batch, steep.tea(), Timer::Going(phase, self.shown));
                    let _ = second.and_then(|()| self.batch.submit(&self.lv));
                }
            }
            false
        }

        /// A click on the part with this handle; true when the screen changed.
        fn click(&mut self, handle: i16) -> bool {
            let Some(built) = &self.built else { return false };
            match (self.screen, built.row(handle)) {
                (At::Home, Some(0)) => self.screen = At::Card,
                (At::Home, Some(row)) => self.screen = At::Blends(MOODS[(row - 1) % MOODS.len()]),
                (At::Blends(mood), Some(row)) => {
                    let Some((blend, _)) = mood.blends().nth(row) else { return false };
                    self.screen = At::Timer(blend);
                }
                (At::Timer(blend), None) if built.button(handle) => {
                    if self.kept.steep.is_some_and(|steep| steep.blend == blend) {
                        self.stop();
                        // on the page there is no way back from a tea but this
                        if self.api.on_page() {
                            self.screen = At::Card;
                        }
                    } else {
                        self.start(blend);
                    }
                }
                _ => return false,
            }
            true
        }

        /// Back; false at the first screen, where back leaves the app.
        fn back(&mut self) -> bool {
            self.screen = match self.screen {
                At::Home => return false,
                At::Card | At::Blends(_) => At::Home,
                At::Timer(blend) => At::Blends(BLENDS[usize::from(blend) % BLENDS.len()].mood),
            };
            true
        }
    }

    fn main(api: &'static Api) -> i32 {
        let mut blob = [0u8; BLOB];
        let n = api.load(&mut blob);
        let kept = usize::try_from(n).ok().and_then(|n| blob.get(..n)).map_or(Kept::default(), Kept::load);
        let Some(lv) = api.lv() else { return -95 }; // a loader older than ABI 1.2
        let Some(mut batch) = Batch::new() else { return -1 };
        for (slot, font) in screen::FONTS {
            if batch.font(slot, font).and_then(|()| batch.submit(&lv)).is_err() {
                return 1;
            }
        }
        if stock::theme(&mut batch).and_then(|()| batch.submit(&lv)).is_err() {
            return 2;
        }
        let mut app = App { api, lv, batch, kept, built: None, screen: At::Home, motor: Motor::new(api), drawn: 0, awake: false, said: None, asked: false, shown: 0, alerts: 0, alerted: 0 };
        // a steep that finished while the app was away is shown, not buzzed again
        app.said = app.kept.steep.map(|steep| steep.phase(app.clock()));
        app.alerts = ALERTS;
        app.screen = app.first();
        api.own_back(true);
        let mut message = [0u8; MSG_MAX];
        app.steeping();
        app.draw();
        app.tile();
        app.hello();
        let mut paused = false;
        loop {
            let mut wait = u32::MAX;
            if app.awake {
                wait = app.left();
                if wait == 0 {
                    app.rest();
                    wait = u32::MAX;
                }
            }
            if app.kept.steep.is_some() && !paused {
                wait = wait.min(LOOK_MS);
            }
            if let Some(motor) = app.motor.wait() {
                wait = wait.min(motor);
            }
            let event = api.event(wait);
            app.motor.update();
            let mut redraw = false;
            while let Some(m) = api.recv(&mut message) {
                redraw |= app.message(m);
            }
            match event.map(|e| (e.kind, e.x, e.y)) {
                Some((BUTTON, ..)) => {
                    if paused || !app.back() {
                        app.motor.off();
                        app.rest();
                        return 0;
                    }
                    redraw = true;
                }
                Some((PAUSE, ..)) => {
                    app.motor.off();
                    app.rest();
                    paused = true;
                }
                Some((RESUME, ..)) => {
                    paused = false;
                    if app.kept.steep.is_none() {
                        app.screen = app.first();
                    }
                    app.hello();
                    redraw = true;
                }
                Some((LV, handle, CLICKED)) if !paused => redraw |= app.click(handle),
                _ => {}
            }
            if !paused {
                redraw |= app.steeping();
                if redraw {
                    app.draw();
                }
            }
        }
    }
}
