//! The question before building a 3DS or Wii U pack with an app older than
//! its source (the Android engine question's counterpart).
use super::*;
use crate::console_stale::{is_stale, source_root, Console};

impl Launcher {
    /// Whether the console app a pack would carry predates its source; if so
    /// the question is shown and the build waits for the answer. Skipped
    /// without a source tree (an installed launcher).
    pub(super) fn ask_if_console_stale(&mut self, console: Console) -> bool {
        let name = match console {
            Console::ThreeDs => "c2-3ds.3dsx",
            Console::WiiU => crate::wiiu::APP,
        };
        let Some(app) = find_tool(name, self.cfg.tools.as_deref()) else {
            return false;
        };
        let Some(root) = source_root(console, &app) else {
            return false;
        };
        if !is_stale(console, &root, &app) {
            return false;
        }
        self.ui.console_stale = Some((console, root));
        true
    }

    /// The 3DS rebuild: `cargo 3ds build` in `3ds-ver` with devkitARM on
    /// the path. Unix shells only. `RUSTUP_TOOLCHAIN` is cleared because a
    /// launcher started through `cargo run` inherits it, and it overrides the
    /// nightly pin in `3ds-ver/rust-toolchain.toml` that cargo-3ds requires.
    fn three_ds_rebuild_step(root: &Path) -> Option<Step> {
        cfg!(unix).then(|| Step::Run {
            program: "sh".into(),
            args: vec![
                "-c".into(),
                "cd \"$1/3ds-ver\" && unset RUSTUP_TOOLCHAIN && PATH=\"${DEVKITPRO:-/opt/devkitpro}/devkitARM/bin:$PATH\" \
                 cargo 3ds build --release -p c2-3ds"
                    .into(),
                "sh".into(),
                root.display().to_string(),
            ],
        })
    }

    pub(super) fn console_stale_confirm(&mut self, ctx: &egui::Context) {
        let Some((console, root)) = self.ui.console_stale.clone() else {
            return;
        };
        let rebuild = Self::three_ds_rebuild_step(&root).filter(|_| console == Console::ThreeDs);
        let mut answer = None;
        egui::Modal::new(egui::Id::unique("console-stale-modal")).show(ctx, |ui| {
            ui.set_width(440.0);
            ui.label(
                RichText::new(format!(
                    "The {} app is older than its source",
                    console.name()
                ))
                .color(theme::sand())
                .strong(),
            );
            help(
                ui,
                "Engine code changed after the app was built, so a pack made now would not have \
                 those changes.",
            );
            match console {
                Console::ThreeDs if rebuild.is_some() => help(
                    ui,
                    "Rebuilding runs cargo 3ds build (devkitARM from DEVKITPRO) and takes a few \
                     minutes.",
                ),
                Console::ThreeDs => help(
                    ui,
                    "Rebuild it in 3ds-ver (cargo 3ds build --release -p c2-3ds), then build \
                     the pack again.",
                ),
                Console::WiiU => help(
                    ui,
                    "The Wii U app needs the nightly Rust build and the devkitPPC image. Rebuild \
                     it as wiiu-ver/perf-probe/README.md describes (Build and install), then \
                     build the pack again.",
                ),
            }
            ui.horizontal(|ui| {
                if rebuild.is_some()
                    && ui
                        .button(RichText::new("Rebuild app, then build").color(theme::gold()))
                        .clicked()
                {
                    answer = Some(Some(true));
                }
                if ui.button("Build anyway").clicked() {
                    answer = Some(Some(false));
                }
                if ui.button("Cancel").clicked() {
                    answer = Some(None);
                }
            });
        });
        let Some(choice) = answer else {
            return;
        };
        self.ui.console_stale = None;
        match (console, choice) {
            (_, None) => {}
            (Console::ThreeDs, Some(rebuild_first)) => {
                self.build_3ds_now(rebuild.filter(|_| rebuild_first));
            }
            (Console::WiiU, Some(_)) => self.build_wiiu_now(),
        }
    }
}
