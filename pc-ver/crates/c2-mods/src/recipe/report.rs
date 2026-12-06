//! What `c2-pc` and `c2-vr` print about a recipe entry and its folder.

use super::{Located, OverlayCheck};

impl Located {
    /// The report on this entry, a `kind` of `"overlay"`, `"standalone"` or
    /// `"mod"`: its folder, what differs and where to get it. `accepted`:
    /// the ids given as `--accept-overlay`.
    pub fn report(&self, kind: &str, accepted: &[String]) -> Vec<String> {
        let status = if self.complete() && !matches!(self.overlay_check(), OverlayCheck::Differs(_))
        {
            "ok"
        } else {
            "NEEDS ATTENTION"
        };
        let at = self
            .root
            .as_ref()
            .map_or_else(|| "not found".to_string(), |p| p.display().to_string());
        let mut lines = vec![format!("  {kind} {}: {status} ({at})", self.id)];
        lines.extend(self.missing.iter().map(|p| format!("    missing {p}")));
        lines.extend(
            self.mismatched
                .iter()
                .map(|(p, _, _)| format!("    different {p}")),
        );
        // A UI-only overlay with files the recipe does not pin.
        if let (OverlayCheck::Differs(root), true) = (self.overlay_check(), self.complete()) {
            lines.extend(
                self.unlisted_files(root)
                    .iter()
                    .map(|p| format!("    not pinned {p}")),
            );
        }
        if !self.complete() && !self.url.is_empty() {
            lines.push(format!("    get it from {}", self.url));
        }
        if kind == "overlay"
            && accepted.contains(&self.id)
            && matches!(self.overlay_check(), OverlayCheck::Differs(_))
        {
            lines.push(format!("    used anyway (--accept-overlay {})", self.id));
        }
        lines
    }
}
