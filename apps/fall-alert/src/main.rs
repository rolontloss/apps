#![cfg_attr(any(target_os = "none", wp2_sim), no_main, cfg_attr(target_os = "none", no_std))]

//! Fall alert: watches the accelerometer while the app is open, and with the background switch on also while it is
//! closed (the firmware's fall watch, stub 20, starts the app with a FALL event); after a hard fall the watch buzzes
//! and asks "Are you OK?" for 30 s, and if nobody taps, FMC Companion on the phone sends a web request to a service
//! the user picked (detect.rs, flow.rs, phone.rs, message.rs).

#[cfg_attr(not(any(target_os = "none", wp2_sim)), allow(dead_code))]
mod detect;
#[cfg_attr(not(any(target_os = "none", wp2_sim)), allow(dead_code))]
mod flow;
#[cfg_attr(not(any(target_os = "none", wp2_sim)), allow(dead_code))]
mod message;
#[cfg_attr(not(any(target_os = "none", wp2_sim)), allow(dead_code))]
mod phone;
#[cfg(test)]
mod schema;
#[cfg_attr(not(any(target_os = "none", wp2_sim)), allow(dead_code))]
mod view;

#[cfg(not(any(target_os = "none", wp2_sim)))]
fn main() {}

#[cfg(any(target_os = "none", wp2_sim))]
mod device {
    use crate::detect::Detector;
    use crate::flow::{BUZZ_MS, Do, Flow, Stage};
    use crate::message::{self, Message, Place};
    use crate::phone::{Kind, Phone};
    use crate::view::{self, Background};
    use cmf_wp2_app::{Api, BUTTON, FALL, GPS, MOTION, MSG_MAX, PAUSE, RESUME, TOUCH_DOWN};
    use cmf_wp2_ui::haptic::{ALERT, Motor};
    use cmf_wp2_ui::{C, font};

    cmf_wp2_app::entry!(main);
    cmf_wp2_app::app_icon!();

    /// Batches come every 200 ms; more than this between two = samples were lost.
    const GAP_MS: u32 = 400;

    static mut PHONE: Phone = Phone::new();

    fn draw(api: &'static Api, flow: &Flow, phone: &Phone, bg: Background) {
        let mut s = api;
        view::frame(&mut s, flow.stage, flow.left_s(api.now()), phone.note(), phone.alerting(), bg);
        api.show();
    }

    /// Unix seconds now, `None` while the watch clock was never set.
    fn unix_now(api: &'static Api) -> Option<u32> {
        let t = api.time()?;
        message::unix(t.year, t.month, t.day, t.hour, t.minute, t.second, t.utc_offset_min)
    }

    /// The body for `kind`: the place only with a fall.
    fn body(kind: Kind, time: Option<u32>, place: Option<Place>, buf: &mut [u8; message::MAX]) -> usize {
        let place = if kind == Kind::Fall { place } else { None };
        Message { event: kind, time, place }.write(buf)
    }

    /// What happens around a fall besides the flow: when it was, where (the GPS runs from the fall until the user is
    /// back on the watching screen).
    struct Around {
        time: Option<u32>,
        place: Option<Place>,
        gps: bool,
    }

    impl Around {
        fn fell(&mut self, api: &'static Api) {
            self.time = unix_now(api);
            self.place = None;
            // a watch without GPS for apps answers non-zero: the message goes without a place
            self.gps = api.gps(true) == 0;
        }

        fn fix(&mut self, api: &'static Api) -> bool {
            let Some(f) = api.gps_fix() else { return false };
            let p = message::place(f.fix, f.lat_e7, f.lon_e7);
            let new = p.is_some() && p != self.place;
            if new {
                self.place = p;
            }
            new
        }

        fn stop(&mut self, api: &'static Api) {
            if self.gps {
                api.gps(false);
                self.gps = false;
            }
        }
    }

    fn too_old(api: &'static Api) -> i32 {
        let mut s = api;
        cmf_wp2_ui::Surface::rect(&mut s, 0, 0, cmf_wp2_ui::SIZE, cmf_wp2_ui::SIZE, 0);
        font::centre(&mut s, C, 210, "App Loader too old", 0xFFFF);
        api.show();
        loop {
            if let Some(e) = api.event(u32::MAX) {
                if e.kind == BUTTON {
                    return 0;
                }
            }
        }
    }

    fn act(api: &'static Api, d: Do, phone: &mut Phone, around: &Around, now: u32) {
        let mut buf = [0u8; message::MAX];
        match d {
            Do::Alert { test } => {
                let kind = if test { Kind::Test } else { Kind::Fall };
                let time = if test { unix_now(api) } else { around.time };
                let n = body(kind, time, around.place, &mut buf);
                phone.post(kind, &buf[..n], now);
            }
            Do::Cancel => phone.cancel(now),
            Do::AllClear => {
                let n = body(Kind::Ok, unix_now(api), None, &mut buf);
                phone.post(Kind::Ok, &buf[..n], now);
            }
        }
    }

    fn main(api: &'static Api) -> i32 {
        if api.accelerometer(true) != 0 {
            return too_old(api);
        }
        let phone = unsafe { &mut *core::ptr::addr_of_mut!(PHONE) };
        let mut det = Detector::new();
        let mut flow = Flow::default();
        let mut motor = Motor::new(api);
        let mut last_batch: Option<u32> = None;
        let mut buzzed = 0u32;
        let mut paused = false;
        let mut dirty = true;
        let mut shown = phone.note();
        let mut bg = Background::from_code(api.fall_watch());
        let mut around = Around { time: None, place: None, gps: false };
        phone.start(api.now());
        let mut buf = [0u8; MSG_MAX];
        loop {
            let now = api.now();
            while let Some(m) = api.recv(&mut buf) {
                phone.take(m, now);
            }
            phone.due(now, |m| api.send(m) != -11);
            if let Some(d) = flow.tick(now) {
                act(api, d, phone, &around, now);
                dirty = true;
            }
            let asking = matches!(flow.stage, Stage::Ask { .. });
            if asking && !paused && now.wrapping_sub(buzzed) >= BUZZ_MS && !motor.player.busy() {
                motor.play(ALERT);
                buzzed = now;
                dirty = true; // the countdown's next second
            }
            motor.update();
            if phone.note() != shown {
                shown = phone.note();
                dirty = true;
            }
            if flow.stage == Stage::Watch {
                around.stop(api);
            }
            if dirty && !paused {
                api.keep_screen_on(flow.stage != Stage::Watch);
                draw(api, &flow, phone, bg);
                dirty = false;
            }
            let wait = phone.wait(now).min(flow.wait(now)).min(motor.wait().unwrap_or(u32::MAX));
            let Some(e) = api.event(wait) else { continue };
            let now = api.now();
            match e.kind {
                MOTION => {
                    let Some(m) = api.motion() else { continue };
                    if last_batch == Some(m.ms) {
                        continue;
                    }
                    if last_batch.is_some_and(|t| m.ms.wrapping_sub(t) > GAP_MS) {
                        det.gap();
                    }
                    last_batch = Some(m.ms);
                    let mut fell = false;
                    for s in m.samples() {
                        fell |= det.feed(s.accel);
                    }
                    if fell && flow.fall(now) {
                        phone.cancel(now); // a test in progress
                        around.fell(api);
                        buzzed = now.wrapping_sub(BUZZ_MS);
                        dirty = true;
                    }
                }
                // the firmware's background watch saw it (the loader started this app for it, or it was open)
                FALL => {
                    if flow.fall(now) {
                        phone.cancel(now);
                        around.fell(api);
                        buzzed = now.wrapping_sub(BUZZ_MS);
                        dirty = true;
                    }
                }
                GPS if around.gps => {
                    if around.fix(api) && phone.alerting() {
                        let mut buf = [0u8; message::MAX];
                        let n = body(Kind::Fall, around.time, around.place, &mut buf);
                        phone.update(Kind::Fall, &buf[..n]);
                    }
                }
                TOUCH_DOWN if !paused => {
                    let on = view::on_button(i32::from(e.x), i32::from(e.y));
                    match flow.stage {
                        Stage::Watch if on => flow.test(now),
                        Stage::Watch if bg != Background::Missing && view::on_switch(i32::from(e.x), i32::from(e.y)) => {
                            api.set_fall_watch(bg == Background::Off);
                            bg = Background::from_code(api.fall_watch());
                        }
                        // anywhere on the question counts
                        Stage::Ask { .. } => {
                            if let Some(d) = flow.ok() {
                                act(api, d, phone, &around, now);
                            }
                            motor.off();
                        }
                        Stage::Alerted { .. } if on => {
                            if let Some(d) = flow.ok() {
                                act(api, d, phone, &around, now);
                            }
                        }
                        _ => {}
                    }
                    if flow.stage == Stage::Watch {
                        buzzed = 0;
                    }
                    dirty = true;
                }
                BUTTON => {
                    if flow.stage == Stage::Watch {
                        motor.off();
                        around.stop(api);
                        api.keep_screen_on(false);
                        return 0;
                    }
                    // the crown while asking or alerted is "I'm OK", never a silent exit
                    if let Some(d) = flow.ok() {
                        act(api, d, phone, &around, now);
                    }
                    motor.off();
                    dirty = true;
                }
                PAUSE => {
                    paused = true;
                    motor.off();
                    det.gap();
                }
                RESUME => {
                    paused = false;
                    bg = Background::from_code(api.fall_watch());
                    last_batch = None;
                    if flow.stage == Stage::Watch && !phone.alerting() {
                        phone.start(now);
                    }
                    dirty = true;
                }
                _ => {}
            }
        }
    }
}
