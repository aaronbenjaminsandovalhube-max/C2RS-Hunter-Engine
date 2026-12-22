//! c2rs PC frontend: the game (`play`) plus model, area and hunt viewers.
//! A library so the Android build (`android-ver/`) can host the same game.

mod advisory;
mod app;
#[cfg(target_os = "android")]
mod app_android;
#[cfg(not(target_os = "android"))]
mod app_desktop;
mod area_layers;
mod area_view;
mod audio;
mod bench;
mod benchmark;
mod camera;
mod classic;
#[cfg(test)]
mod classic_build_tests;
pub mod cli;
mod dinos;
mod effects_view;
#[cfg(test)]
mod fingerprint_tests;
mod from_pc;
mod gpu;
mod hands_edit;
pub mod headless_hunt;
mod hud;
mod hunt_kit;
mod hunt_view;
mod input;
mod instance_rules;
mod keys;
mod logging;
mod look;
mod made_sounds;
mod menu;
mod mips;
mod model_file;
mod model_view;
mod mods_cli;
#[cfg(feature = "multiplayer")]
pub mod net;
mod notice;
#[cfg(test)]
mod overlay_accept_tests;
mod pad_cursor;
mod png;
pub mod portable;
mod preview_cli;
mod regress;
mod render;
mod rt;
mod rt_weather;
mod save;
mod save_notice;
mod scene;
mod scene_review;
mod screenshot_key;
#[cfg(feature = "lua")]
pub mod scripts;
mod settings;
mod settings_instance;
mod settings_touch;
mod sounds;
mod species_cli;
mod species_estimate;
#[cfg(test)]
mod species_guard_tests;
#[cfg(test)]
mod species_identity_tests;
#[cfg(test)]
mod species_menu_tests;
mod species_play;
mod stamp;
mod survival_setup;
pub mod synthetic;
#[cfg(test)]
mod test_support;
mod texture_review;
#[cfg(test)]
mod texture_review_tests;
mod touch_geom;
mod touch_theme;
#[cfg(test)]
mod verify_refusals_tests;
mod water_tint;
mod weapons;

#[cfg(target_os = "android")]
pub use app::set_android_app;
pub use benchmark::set_share_hook;
pub use from_pc::{finish_download, get_from_pc, set_from_pc_host};
pub use logging::init_logging;
pub use notice::show as notice;
pub use save::recovery::use_places as use_recovery_places;
