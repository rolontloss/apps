//! Ringtone: the owner's own call ringtone on the Watch 3 Pro (1.0.1.77). FMC Companion cuts it from a video or a
//! sound, converts it to the watch's sound format and writes it into this package before it sends it.
//!
//! The watch looks for all its sounds in one read-only folder, "/NAND:K/". When it opens, this app copies every
//! sound to the writable storage, with the ringtone in place of the first ring, reads each copy back, and only then
//! changes where the watch looks: one word in the sound manager's memory. Nothing in the firmware changes; a restart
//! of the watch goes back to its own sounds, and FMC Companion switches it again when it connects.
//!
//! The Watch 3 Pro loader has no file service, so the app calls the firmware's own file functions, by their
//! 1.0.1.77 addresses (cmf-watch-sdk wp2-core model.rs, WP3). Before any of that it checks the firmware's own
//! sound record and folder text at those addresses, and does nothing on any other build.
#![cfg_attr(any(target_os = "none", wp2_sim), no_main, cfg_attr(target_os = "none", no_std))]

#[cfg_attr(not(target_os = "none"), allow(dead_code))]
mod sound;

#[cfg(not(target_os = "none"))]
use cmf_wp2_app as _;
#[cfg(not(target_os = "none"))]
use cmf_wp2_ui as _;

#[cfg(not(target_os = "none"))]
fn main() {}

#[cfg(target_os = "none")]
mod device {
    use crate::sound::{self, DONE_FILE, OWN_FOLDER, PART_FILE, Path, RINGTONE_FILE, STOCK_FOLDER, STOCK_SOUNDS, checksum, path};
    use cmf_wp2_app::{Api, BUTTON, PAUSE, RESUME, TOUCH_DOWN};
    use cmf_wp2_ui::{C, SIZE, Surface, font};
    use core::mem::transmute;

    cmf_wp2_app::entry!(main);
    cmf_wp2_app::app_icon!();
    // the Watch 3 Pro only: the addresses below are its firmware's
    cmf_wp2_app::app_features!(0, cmf_wp2_app::MODEL_WP3);

    const WHITE: u16 = 0xFFFF;
    const ORANGE: u16 = 0xFCA5;
    const GREY: u16 = 0x8C71;

    #[used]
    #[unsafe(link_section = ".data.sound")]
    static mut SOUND: [u8; sound::AREA] = sound::empty_area();

    // Watch 3 Pro 1.0.1.77
    const FILE_OPEN: usize = 0x1011_5F19;
    const FILE_CLOSE: usize = 0x1011_60C9;
    const FILE_READ: usize = 0x1011_6121;
    const FILE_WRITE: usize = 0x1011_617D;
    const FILE_SYNC: usize = 0x1011_62D9;
    const FILE_UNLINK: usize = 0x1011_6639;
    const FILE_RENAME: usize = 0x1011_66F1;
    /// Plays a ring type (1 = a call) `count` times; the stop function takes the type.
    const PLAY_RING: usize = 0x101D_0E17;
    const STOP_RING: usize = 0x100B_5385;
    const CALL_RING: u32 = 1;
    /// The firmware keeps the sound manager's address here; the manager's first word is the folder record in use.
    const SOUND_MANAGER_POINTER: *const u32 = 0x3805_10E8 as *const u32;
    const SOUND_MANAGER: u32 = 0x3801_A578;
    /// The firmware's own record {2, 0x10215290, 0x23, folder text}; its text "/NAND:K/" is at 0x102385F7.
    const STOCK_RECORD: u32 = 0x1021_53A8;
    const STOCK_FOLDER_TEXT: u32 = 0x1023_85F7;
    /// The last 128 bytes of the stub's 4 KiB RAM on the Watch 3 Pro (0x3871ECC0, wp2-core model.rs); its StubRam
    /// takes at most the first 0xE00 (layout.rs). FMC Companion writes the same record here after a restart.
    const OWN_RECORD: u32 = 0x3871_ECC0 + 0xF80;
    const OWN_FOLDER_TEXT: u32 = OWN_RECORD + 0x10;

    const READ: u8 = 1;
    const WRITE: u8 = 2;
    const CREATE: u8 = 0x10;

    type File = [u32; 11];

    /// How often FMC Companion is told, in milliseconds, while the app is open.
    const TELL_AGAIN: u32 = 5000;
    const PIECE: usize = 1024;
    static mut PIECE_BUFFER: [u8; PIECE] = [0; PIECE];

    fn open(file: &mut File, path: &Path, flags: u8) -> bool {
        *file = [0; 11];
        let call: extern "C" fn(*mut File, *const u8, u8) -> i32 = unsafe { transmute(FILE_OPEN) };
        call(file, path.as_ptr(), flags) >= 0
    }

    fn close(file: &mut File) -> bool {
        let call: extern "C" fn(*mut File) -> i32 = unsafe { transmute(FILE_CLOSE) };
        call(file) >= 0
    }

    fn sync(file: &mut File) -> bool {
        let call: extern "C" fn(*mut File) -> i32 = unsafe { transmute(FILE_SYNC) };
        call(file) >= 0
    }

    fn read(file: &mut File, into: &mut [u8]) -> i32 {
        let call: extern "C" fn(*mut File, *mut u8, usize) -> i32 = unsafe { transmute(FILE_READ) };
        call(file, into.as_mut_ptr(), into.len())
    }

    fn write(file: &mut File, from: &[u8]) -> bool {
        let call: extern "C" fn(*mut File, *const u8, usize) -> i32 = unsafe { transmute(FILE_WRITE) };
        call(file, from.as_ptr(), from.len()) == from.len() as i32
    }

    fn unlink(path: &Path) {
        let call: extern "C" fn(*const u8) -> i32 = unsafe { transmute(FILE_UNLINK) };
        call(path.as_ptr());
    }

    fn rename(from: &Path, to: &Path) -> bool {
        let call: extern "C" fn(*const u8, *const u8) -> i32 = unsafe { transmute(FILE_RENAME) };
        call(from.as_ptr(), to.as_ptr()) >= 0
    }

    /// Length and checksum of a stored file; None when it does not open or read.
    fn measure(path: &Path) -> Option<(usize, u32)> {
        let buffer = unsafe { &mut *&raw mut PIECE_BUFFER };
        let mut file = [0; 11];
        if !open(&mut file, path, READ) {
            return None;
        }
        let (mut length, mut sum) = (0, 0);
        let fine = loop {
            let count = read(&mut file, buffer);
            if count <= 0 {
                break count == 0;
            }
            sum = checksum(sum, &buffer[..count as usize]);
            length += count as usize;
        };
        close(&mut file);
        (fine && length > 0).then_some((length, sum))
    }

    /// Writes a file under a working name, reads it back, and only then gives it its real name.
    /// `next` fills the buffer and returns how much; 0 at the end, less than 0 for a failure.
    fn store(api: &Api, name: &[u8], mut next: impl FnMut(&mut [u8]) -> i32) -> bool {
        let buffer = unsafe { &mut *&raw mut PIECE_BUFFER };
        let part = path(OWN_FOLDER, PART_FILE);
        unlink(&part);
        let mut file = [0; 11];
        if !open(&mut file, &part, WRITE | CREATE) {
            return false;
        }
        let (mut length, mut sum, mut fine) = (0, 0, true);
        loop {
            let count = next(buffer);
            if count <= 0 {
                fine &= count == 0;
                break;
            }
            let piece = &buffer[..count as usize];
            sum = checksum(sum, piece);
            length += piece.len();
            if !write(&mut file, piece) {
                fine = false;
                break;
            }
            api.event(0); // the loader stops an app that has not asked for events for 5 seconds
        }
        fine &= sync(&mut file);
        fine &= close(&mut file);
        if !fine || measure(&part) != Some((length, sum)) {
            unlink(&part);
            return false;
        }
        let real = path(OWN_FOLDER, name);
        unlink(&real);
        rename(&part, &real)
    }

    fn copy_stock(api: &Api, name: &[u8]) -> bool {
        let from = path(STOCK_FOLDER, name);
        let Some(stock) = measure(&from) else { return false };
        if measure(&path(OWN_FOLDER, name)) == Some(stock) {
            return true;
        }
        let mut source = [0; 11];
        if !open(&mut source, &from, READ) {
            return false;
        }
        let fine = store(api, name, |buffer| read(&mut source, buffer));
        close(&mut source);
        fine && measure(&path(OWN_FOLDER, name)) == Some(stock)
    }

    /// The ringtone that came with the app, with its checksum.
    fn ringtone() -> Option<(&'static [u8], u32)> {
        // black_box: the area is written into the package after the build, so it must be read, not folded
        let area = unsafe { core::slice::from_raw_parts(core::hint::black_box(&raw const SOUND).cast::<u8>(), sound::AREA) };
        sound::ringtone(area)
    }

    /// Everything this app relies on is where this firmware keeps it.
    fn known_firmware() -> bool {
        unsafe {
            let text = ((STOCK_RECORD + 12) as *const u32).read_volatile();
            if SOUND_MANAGER_POINTER.read_volatile() != SOUND_MANAGER || text != STOCK_FOLDER_TEXT {
                return false;
            }
            let folder = core::slice::from_raw_parts(core::hint::black_box(text as *const u8), STOCK_FOLDER.len());
            let record = (SOUND_MANAGER as *const u32).read_volatile();
            folder == STOCK_FOLDER && (record == STOCK_RECORD || record == OWN_RECORD)
        }
    }

    fn saved_checksum() -> Option<u32> {
        let mut file = [0; 11];
        if !open(&mut file, &path(OWN_FOLDER, DONE_FILE), READ) {
            return None;
        }
        let mut bytes = [0; 4];
        let count = read(&mut file, &mut bytes);
        close(&mut file);
        (count == 4).then(|| u32::from_le_bytes(bytes))
    }

    fn all_there(sound: &[u8], sum: u32) -> bool {
        measure(&path(OWN_FOLDER, RINGTONE_FILE)) == Some((sound.len(), sum))
            && STOCK_SOUNDS.iter().all(|name| {
                let stock = measure(&path(STOCK_FOLDER, name));
                stock.is_some() && stock == measure(&path(OWN_FOLDER, name))
            })
    }

    fn save_all(api: &Api, sound: &[u8], sum: u32) -> bool {
        unlink(&path(OWN_FOLDER, DONE_FILE));
        for name in STOCK_SOUNDS {
            if !copy_stock(api, name) {
                return false;
            }
        }
        let mut rest = sound;
        if !store(api, RINGTONE_FILE, |buffer| {
            let count = rest.len().min(buffer.len());
            buffer[..count].copy_from_slice(&rest[..count]);
            rest = &rest[count..];
            count as i32
        }) {
            return false;
        }
        if !all_there(sound, sum) {
            return false;
        }
        let mut mark = Some(sum.to_le_bytes());
        store(api, DONE_FILE, |buffer| {
            mark.take().map_or(0, |bytes| {
                buffer[..4].copy_from_slice(&bytes);
                4
            })
        })
    }

    /// Points the watch at the saved sounds. The record is complete before the one word that makes it count.
    fn switch_on() {
        unsafe {
            for (index, &byte) in OWN_FOLDER.iter().enumerate() {
                ((OWN_FOLDER_TEXT as usize + index) as *mut u8).write_volatile(byte);
            }
            for word in 0..3 {
                let value = ((STOCK_RECORD + 4 * word) as *const u32).read_volatile();
                ((OWN_RECORD + 4 * word) as *mut u32).write_volatile(value);
            }
            ((OWN_RECORD + 12) as *mut u32).write_volatile(OWN_FOLDER_TEXT);
            core::sync::atomic::fence(core::sync::atomic::Ordering::SeqCst);
            (SOUND_MANAGER as *mut u32).write_volatile(OWN_RECORD);
        }
    }

    /// The phone can switch back while this app is open.
    fn is_on() -> bool {
        unsafe { (SOUND_MANAGER as *const u32).read_volatile() == OWN_RECORD }
    }

    fn switch_off() {
        unsafe { (SOUND_MANAGER as *mut u32).write_volatile(STOCK_RECORD) };
    }

    fn play_once() {
        let play: extern "C" fn(u32, u32) -> i32 = unsafe { transmute(PLAY_RING) };
        play(CALL_RING, 1);
    }

    fn stop() {
        let stop: extern "C" fn(u32) -> i32 = unsafe { transmute(STOP_RING) };
        stop(CALL_RING);
    }

    /// Draws through it at twice the size: the kit's 20 pixel letters at 40.
    struct Doubled<'a, S: Surface> {
        surface: &'a mut S,
        left: i32,
        top: i32,
    }

    impl<S: Surface> Surface for Doubled<'_, S> {
        fn rect(&mut self, x: i32, y: i32, width: i32, height: i32, color: u16) {
            self.surface.rect(self.left + 2 * x, self.top + 2 * y, 2 * width, 2 * height, color);
        }

        fn text(&mut self, _: i32, _: i32, _: &str, _: u16) {}
    }

    fn screen(api: &'static Api, title: &[&str], color: u16, lines: &[&str]) {
        let mut surface = api;
        Surface::rect(&mut surface, 0, 0, SIZE, SIZE, 0);
        let title_height = 2 * font::HEIGHT;
        let line_height = font::HEIGHT + 8;
        let mut top = C - (title.len() as i32 * title_height + 16 + lines.len() as i32 * line_height) / 2;
        for line in title {
            let mut doubled = Doubled { left: C - font::width(line), top, surface: &mut surface };
            font::draw(&mut doubled, 0, 0, line, color);
            top += title_height;
        }
        top += 16;
        for line in lines {
            font::centre(&mut surface, C, top, line, GREY);
            top += line_height;
        }
        api.show();
    }

    /// Tells FMC Companion how it went (`sound::report`).
    fn tell_phone(api: &Api, on: bool, sum: u32) {
        api.send(&sound::report(on, sum));
    }

    fn set_up(api: &'static Api) -> Option<u32> {
        if !known_firmware() {
            screen(api, &["Not set up"], WHITE, &["This ringtone app needs", "another watch software version."]);
            return None;
        }
        let Some((sound, sum)) = ringtone() else {
            screen(api, &["No ringtone", "yet"], WHITE, &["Choose one in FMC Companion:", "Watch, then Ringtone."]);
            return None;
        };
        screen(api, &["Saving your", "ringtone"], WHITE, &["Keep this open."]);
        if saved_checksum() != Some(sum) || !all_there(sound, sum) {
            // the watch must not look at files that are being replaced
            switch_off();
            if !save_all(api, sound, sum) {
                screen(api, &["Not saved"], WHITE, &["The watch kept its own ring.", "Close this and open it again."]);
                tell_phone(api, false, sum);
                return None;
            }
        }
        switch_on();
        screen(api, &["Your ringtone", "is on"], ORANGE, &["Tap to hear it.", "After a restart, open this", "or FMC Companion again."]);
        tell_phone(api, true, sum);
        Some(sum)
    }

    fn main(api: &'static Api) -> i32 {
        api.own_back(true); // the loader must not stop the app while it writes
        let ready = set_up(api);
        if ready.is_some() {
            play_once();
        }
        loop {
            match api.event(TELL_AGAIN).map(|event| event.kind) {
                Some(BUTTON) => break,
                Some(TOUCH_DOWN) if ready.is_some() => play_once(),
                Some(PAUSE) => while !matches!(api.event(u32::MAX).map(|event| event.kind), Some(RESUME | BUTTON)) {},
                Some(_) => {}
                // the phone may have connected only now
                None => if let Some(sum) = ready { tell_phone(api, is_on(), sum) },
            }
        }
        if ready.is_some() {
            stop();
        }
        0
    }
}
