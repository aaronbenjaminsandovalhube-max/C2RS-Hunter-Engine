//! Opening a web page from the launcher. On the desktop that is egui's own
//! link. The Android build leaves eframe's `links` feature out, so there
//! egui's links do nothing: the page is opened with a VIEW intent instead
//! (`phone::open_url`).

use eframe::egui;

/// Whether `url` is a web page the launcher may open (`http` or `https`).
/// Recipes give `none: ...` for entries with no download page.
pub fn is_web(url: &str) -> bool {
    let u = url.trim();
    u.starts_with("https://") || u.starts_with("http://")
}

/// Opens `url` in the player's browser. The error is for the player.
pub fn open(ctx: &egui::Context, url: &str) -> Result<(), String> {
    if !is_web(url) {
        return Err("This entry has no web page to open.".into());
    }
    open_platform(ctx, url)
}

#[cfg(target_os = "android")]
fn open_platform(_ctx: &egui::Context, url: &str) -> Result<(), String> {
    crate::phone::open_url(url)
}

#[cfg(not(target_os = "android"))]
fn open_platform(ctx: &egui::Context, url: &str) -> Result<(), String> {
    ctx.open_url(egui::OpenUrl::new_tab(url.trim()));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_web_pages_are_opened() {
        assert!(is_web("https://example.com/mod"));
        assert!(is_web("  http://example.com/mod "));
        assert!(!is_web("none: made from your own APK"));
        assert!(!is_web(""));
        assert!(!is_web("file:///storage/emulated/0/x"));
    }
}
