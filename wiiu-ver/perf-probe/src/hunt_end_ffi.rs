//! What main.c calls for the DHC OS hunt screens (`debrief.rs`) and the
//! hunter's files.
use super::{menu_ref, sd_disk::SdDisk, Simulation};
use crate::debrief::{self, MenuStore, Pad};
use crate::menu::{PROFILE_RECORD, PROFILE_SAVE};
use crate::ui;

/// Reads the hunter's save and record from the SD card, once as the app
/// starts. Returns a bit per file that is there but couldn't be read
/// (`PROFILE_*`).
#[no_mangle]
pub extern "C" fn c2_profile_load(ui: *mut core::ffi::c_void) -> u32 {
    let failed = menu_ref(ui).read_profiles(&mut SdDisk);
    u32::from(failed[0]) | u32::from(failed[1]) << 1
}

/// Writes the hunter's save and record as the menu holds them. Returns a bit
/// per file that couldn't be written (`PROFILE_*`).
#[no_mangle]
pub extern "C" fn c2_profile_save(ui: *mut core::ffi::c_void) -> u32 {
    let m = menu_ref(ui);
    [PROFILE_SAVE, PROFILE_RECORD]
        .into_iter()
        .filter(|&which| m.write_profile(&mut SdDisk, which).is_err())
        .fold(0, |bits, which| bits | 1 << which)
}

/// 1 if this hunt has the DHC OS screens.
#[no_mangle]
pub extern "C" fn c2_hunt_screens_on(ptr: *mut core::ffi::c_void) -> u32 {
    let sim = unsafe { &*ptr.cast::<Simulation>() };
    u32::from(sim.debrief.is_some())
}

/// One frame of the DHC OS screens, after its ticks: `buttons` newly pressed
/// (`menu.h` MENU_*), whether any is down, and the GamePad's touch (its
/// 854x480). Returns `hunt_screen.h` SCREEN_*; 0 always with the look off.
#[no_mangle]
pub extern "C" fn c2_hunt_screens(ptr: *mut core::ffi::c_void, ui_ptr: *mut core::ffi::c_void, buttons: u32, held: u32, touched: u32, x: f32, y: f32, ms: u32) -> u32 {
    let sim = unsafe { &mut *ptr.cast::<Simulation>() };
    let Some(screens) = &mut sim.debrief else { return debrief::NONE };
    let m = menu_ref(ui_ptr);
    let pad = Pad {
        ms,
        buttons,
        held: held != 0,
        touch: (touched != 0).then(|| (x * ui::WIDTH / 854.0, y * ui::HEIGHT / 480.0)),
    };
    let state = screens.frame(&mut sim.hunt, &mut MenuStore { menu: m, disk: &mut SdDisk }, &pad);
    match state {
        // The new hunt starts from the trophies as saved.
        debrief::RESTART => sim.saved_room = m.room.clone(),
        debrief::MAIN_MENU => m.notice = screens.note(&sim.hunt),
        _ => {}
    }
    state
}

/// One more try at anything that couldn't be written, before the simulation
/// is destroyed.
#[no_mangle]
pub extern "C" fn c2_hunt_screens_close(ptr: *mut core::ffi::c_void, ui: *mut core::ffi::c_void) {
    let sim = unsafe { &mut *ptr.cast::<Simulation>() };
    if let Some(screens) = &mut sim.debrief {
        screens.retry(&mut MenuStore { menu: menu_ref(ui), disk: &mut SdDisk });
    }
}
