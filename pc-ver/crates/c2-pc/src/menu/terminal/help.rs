//! The help line under the terminal's options: what the focused row does.

/// The help for the options row labelled `name` (`options.rs`'s labels).
pub(super) fn option_help(name: &str) -> &'static str {
    match name {
        "Controls" => "Keyboard: bind keys. Controller: choose which button does what.",
        "Aggressiveness" => "How readily the animals attack.",
        "Density" => "How many animals a hunt puts on the map.",
        "Sensitivity" => "How fast the view turns in a hunt.",
        "Measurement" => "Metric or US units for lengths and weights.",
        "Blood" => "Blood sprays and trails.",
        "Death animation" => "The camera around a dead hunter; off: a black screen.",
        "Allow all dinos to be trophies" => {
            "A kill of a land ambient with a trophy spot earns a trophy. Kept trophies stay."
        }
        "All dinos huntable" => "Lists roaming add-on animals in the hunt setup.",
        "Total number of secret dinos on map" => "Unpicked huntable animals on the map; 0: none.",
        "Dynamic time" => "A day and night cycle in the hunt, with night gear.",
        "Pitch black night" => "Without night vision the night is nearly black.",
        "Map puts the gun away" => "Opening the map holsters the weapon first.",
        "Multi ammo" => "With the tranquilizer, asks for half or full darts.",
        "Advanced observer mode" => "Observing: teleport, fly and stop time.",
        "Water animals on radar" => "Fish and Mosasaurus kinds show on the radar.",
        "Show secret dinosaurs on radar" => {
            "Off (default): the original's radar. On: huntable animals nothing marks show blue."
        }
        "Hardcore survival" => "On: the night-time survival this game offers. Off: hidden.",
        "Fire reloads when empty" => "Fire reloads an empty weapon that needs a reload.",
        "Rifle sway" => {
            "The aim drifts, as in the PC game; Ctrl or a stick click holds the breath."
        }
        "Ammo as count (6/6)" => "Off: bullet pictures; on: a count. Both are top left.",
        "Hide HUD (menu only)" => {
            "Hides the radar, ammunition, hints and messages over a hunt. Esc (or the menu tab) still opens the menu."
        }
        "Kill confirmation" => {
            "What a kill shows in a hunt: nothing, the kill notice (points and range, 6 seconds) or the trophy plaque (20 seconds). C or a tap clears it."
        }
        "Disable tranq notice" => {
            "Leaves the red Tranquilized stamp off the plaque of a tranquilized kill."
        }
        "Crosshair dot" => "A small dot at the middle of the view. Hidden with the HUD.",
        "Touch: lefty layout" => "Mirrors the touch controls for the left hand.",
        "Touch: fire button" => {
            "Left: the button replaces binoculars. Tap lower screen: a quick tap fires. On weapon: the button sits at the weapon."
        }
        "Touch: tap to jump" => "A quick tap on the look area jumps.",
        "Touch: look speed" => "How fast a finger drag turns the view; the middle is the default.",
        "Touch: invert look" => "Inverts the touch look, on top of Reverse mouse.",
        "Touch: button colour" => {
            "The drawn touch buttons' colour: DHC OS colour follows the terminal's, or pick their own. Applies from the next hunt."
        }
        "Pause weapon / call pickers" => "The hunt waits while a picker is open.",
        "DHC OS terminal" => "This terminal; off: the original menus.",
        "DHC OS CRT effects" => "Scanlines, vignette and noise over the terminal.",
        "DHC OS sounds" => "The terminal's beeps.",
        "DHC OS colour theme" => "The terminal's colour: green, orange, red, purple or blue.",
        "DHC OS 3D specimens" => "Field Guide files show a turning 3D model.",
        "DHC OS large menu text" => {
            "Larger text and buttons, for small screens (always on for a phone)."
        }
        crate::instance_rules::ADVANCED_DHC_UI => "The hunt setup as a carousel preparation.",
        "Remember last hunt" => "The hunt setup starts from the last hunt's picks.",
        "View range" => "How far the hunt's view reaches before fog.",
        "Render distance" => "Extends drawing past the original view range.",
        "Brightness" => "The hunt's brightness.",
        "Foliage distance" => "How far trees and rocks are drawn as models.",
        "Mobile radar" => "The map in the mobile game's style.",
        "Map: where you look" => "The map shows which way you face.",
        "Map zoom / pan" => "Zoom the map with the wheel, drag to pan.",
        "Teleport (map)" => "Travel to a marker on the map, with a cooldown.",
        "High-end view" | "High-end view (experimental)" => {
            "The whole map in view; for faster machines."
        }
        "Pretty underwater view" => "Fog and tint in the water's colour under water.",
        "Original underwater fog" => "Underwater fog thickens with depth, as the original.",
        "Classic texture filter" => "Sharp, unfiltered textures, as software rendering.",
        "3D shadows" => "Animals cast shadows on the ground.",
        "Bounded fleeing" => "Scared animals stay inside the map and stop in time.",
        "Resolution" => "Lower draws fewer pixels and runs faster.",
        "Modern graphics" => "Optional looks, each off by default.",
        "Animated waves" => "A swell on open water.",
        "Water depth tint" => "Under water, colours darken with depth.",
        "Sun and moon glow" => "Halos around the sun and moon.",
        "Water reflections" => "The water mirrors the world; costs frame rate.",
        "Sun through fog" => "Fog glows towards the sun.",
        "Desaturated night" => "A greyer, darker night without night vision.",
        "Underwater effects" => "A blue underwater view.",
        "Mouse sensitivity" => "How fast the mouse turns the view.",
        "Reverse mouse" => "Inverts the mouse's up and down.",
        "Button hints" => "Shows the buttons in the hunt and the preparation.",
        _ => "",
    }
}

/// The help for the trophies row.
pub(super) fn clear_help(unlocked: usize) -> String {
    match unlocked {
        0 => "No unlocked trophies in the room.".into(),
        1 => "Removes the 1 unlocked trophy, after asking.".into(),
        n => format!("Removes the {n} unlocked trophies, after asking."),
    }
}

/// The help for a benchmark row.
pub(super) fn benchmark_help(pass: crate::benchmark::Pass) -> &'static str {
    match pass {
        crate::benchmark::Pass::Fast => {
            "One map at day, dawn and night, about a minute. Press twice to start."
        }
        crate::benchmark::Pass::Full => {
            "Three maps at day, dawn and night, about five minutes. Press twice to start."
        }
    }
}

/// The help for a key binding row.
pub(super) fn key_help(action: &str, pad: bool) -> String {
    if pad {
        format!("{action}: select, then press the controller button to use.")
    } else {
        format!("{action}: select, then press the new key or mouse button.")
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::options::{
        Opt, CONTROLS_MODE, GAME_OPTS, LARGE_MENU, MOUSE_OPTS, VIDEO_OPTS,
    };
    use super::*;

    #[test]
    fn every_option_has_a_help_line() {
        let all = GAME_OPTS.iter().chain(&VIDEO_OPTS).chain(&MOUSE_OPTS);
        for o in all.chain([&LARGE_MENU, &CONTROLS_MODE]) {
            let name = match o {
                Opt::Slider(n, _)
                | Opt::Toggle(n, _, _)
                | Opt::PcSlider(n, _)
                | Opt::PcToggle(n, _) => n,
                Opt::Header(_) | Opt::ClearTrophies | Opt::GetFromPc | Opt::Benchmark(_) => {
                    continue
                }
            };
            assert!(!option_help(name).is_empty(), "{name}");
        }
    }
}
