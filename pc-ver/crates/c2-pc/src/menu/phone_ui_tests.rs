//! The phone's menus over a PC game with the UI-only overlay
//! (`c2-pc mobile-ui`): the kit's art with no per-item sprites. Synthetic
//! kit; draws nothing to a window. Needs a graphics adapter (and, for the
//! whole-menu one, `C2_ORIGINAL_DIR` and symlinks).

use super::*;
use crate::gpu::Gpu;

fn white(w: u32, h: u32) -> Vec<u8> {
    crate::png::encode_rgba(w, h, &vec![255u8; (w * h * 4) as usize])
}

/// A `MOBILE` folder as the overlay makes it: shared sprites on one atlas,
/// no per-item ones, the marker.
fn overlay_kit(huntdat: &Path) {
    let mobile = huntdat.join("MOBILE");
    std::fs::create_dir_all(&mobile).expect("kit folder");
    let mut cfg = String::new();
    for (name, x) in [("menu_hunt_cell_button", 0), ("button_small_01", 32)] {
        cfg += &format!(
            "sprite {name} {{\n texture = \"gui\"\n tc_x = {x}\n tc_y = 0\n tc_width = 32\n tc_height = 32\n}}\n"
        );
    }
    std::fs::write(mobile.join("SPRITES.CFG"), cfg).expect("sprites");
    std::fs::write(mobile.join("GUI.PNG"), white(64, 64)).expect("atlas");
    std::fs::write(
        mobile.join("phone-ui.txt"),
        "c2rs-phone-ui 1\nkind = ui-overlay\nsource-apk = sha256:0\n",
    )
    .expect("marker");
}

fn scratch(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("c2-phone-ui-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).expect("scratch");
    d
}

/// With no `MENU/PICS` pictures to cut from, an item's cell stays blank: no
/// colour picture, no silhouette, and no failure.
#[test]
#[ignore = "needs a graphics adapter"]
fn items_with_no_picture_and_no_sprite_get_blank_cells() {
    let game = scratch("blank");
    let huntdat = game.join("HUNTDAT");
    overlay_kit(&huntdat);
    let (gpu, _target) = Gpu::offscreen((64, 64)).expect("a graphics adapter");
    let mut hud = Hud::new(&gpu);
    let kit = kit::Kit::load(&huntdat, &mut hud, &gpu).expect("the kit loads");
    // Three pages of items, none with a menu picture.
    let none = [None; 3];
    let art = kit.art(&mut hud, &gpu, [&none[..], &none[..2], &none[..]]);
    assert_eq!(
        art.items.each_ref().map(Vec::len),
        [3, 2, 3],
        "a cell for every item"
    );
    for page in &art.items {
        assert!(
            page.iter().all(|&(c, s)| c.is_none() && s.is_none()),
            "{page:?}"
        );
    }
    // The shared art is still there.
    assert!(art.cell.is_some() && art.button.is_some());

    // A picture of the base's own (`MENU/PICS`) fills its cell through the
    // hex cut, with no per-item sprite.
    hud.keep_pixels = true;
    let pic = hud.add_image_filtered(&gpu, 32, 32, &[255u8; 32 * 32 * 4], true);
    let art = kit.art(&mut hud, &gpu, [&[Some(pic)][..], &[None], &[None]]);
    assert!(
        art.items[0][0].0.is_some(),
        "the base's picture is cut to a cell"
    );
    assert!(art.items[1][0].0.is_none());
    let _ = std::fs::remove_dir_all(&game);
}

/// The whole menu over the original game with the overlay laid over it.
#[cfg(unix)]
#[test]
#[ignore = "needs a graphics adapter and C2_ORIGINAL_DIR"]
fn a_pc_game_with_the_overlay_has_the_phone_menus_when_asked_and_not_otherwise() {
    let Some(original) = std::env::var_os("C2_ORIGINAL_DIR").map(PathBuf::from) else {
        return;
    };
    let game = scratch("menu");
    let huntdat = game.join("HUNTDAT");
    std::fs::create_dir_all(&huntdat).expect("huntdat");
    for e in std::fs::read_dir(original.join("HUNTDAT")).expect("the game") {
        let e = e.expect("an entry");
        std::os::unix::fs::symlink(e.path(), huntdat.join(e.file_name())).expect("a link");
    }
    overlay_kit(&huntdat);
    crate::save::isolate(game.join("data"));
    std::fs::create_dir_all(crate::save::data_dir()).expect("data folder");
    let (gpu, _target) = Gpu::offscreen((64, 64)).expect("a graphics adapter");

    let menu = |asked: bool| Menu::build(&gpu, &game, None, None, asked).expect("the menu");
    // Not asked: the PC's own menus, as before the overlay.
    let pc = menu(false);
    assert!(pc.kit.is_none() && pc.mobile.is_none());
    // Asked (the Android app): the phone's.
    let phone = menu(true);
    assert!(phone.kit.is_some() && phone.mobile.is_some());
    // The overlay does not offer Survival; the game's own rule decides.
    assert!(!phone.survival_offered);
    // A game built from the APK does offer it.
    std::fs::write(game.join("from-apk.txt"), "sha256:0\n").expect("marker");
    assert!(menu(true).survival_offered);
    let _ = std::fs::remove_dir_all(&game);
}
