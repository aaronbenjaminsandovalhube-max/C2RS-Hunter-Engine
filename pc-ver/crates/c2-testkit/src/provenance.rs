//! What a capture's own record says about the code, files and renderer
//! behind it, copied into the result: used for runs made here and for
//! imported ones alike.

use serde_json::Value;

use crate::record::TestResult;

fn text(v: &Value) -> Option<String> {
    v.as_str().map(str::to_string)
}

fn resolution(v: &Value) -> Option<[u32; 2]> {
    let [w, h] = v.as_array().map(Vec::as_slice)? else {
        return None;
    };
    let side = |v: &Value| v.as_u64().and_then(|n| u32::try_from(n).ok());
    Some([side(w)?, side(h)?])
}

fn hash(result: &mut TestResult, name: &str, value: &Value) {
    if let Some(sha) = text(value) {
        result.build.sha256.insert(name.into(), sha);
    }
}

/// From a `c2-regress` run's `manifest.json`.
pub fn scenario(manifest: &Value, result: &mut TestResult) {
    // The binary's commit, which need not be the checkout's.
    if let Some(commit) = text(&manifest["build"]["commit"]) {
        result.build.commit = Some(commit);
        result.build.dirty = manifest["build"]["dirty"].as_bool();
    }
    hash(result, "c2-regress", &manifest["build"]["binary_sha256"]);
    hash(result, "c2-pc", &manifest["render_build"]["binary_sha256"]);
    // The original engine's run: the executable and the hook that drove it.
    let original = &manifest["original"];
    hash(
        result,
        "original-hunt-executable",
        &original["hunt_executable_sha256"],
    );
    hash(result, "c2hook", &original["hook_build"]["c2hook_sha256"]);
    hash(
        result,
        "c2hook-source",
        &original["hook_build"]["source_sha256"],
    );
    if let Some(wine) = text(&original["wine"]) {
        result.tool_versions.insert("wine".into(), wine);
    }
    if let Some(version) = manifest["scenario"]["version"].as_u64() {
        result
            .settings
            .insert("scenario_version".into(), version.to_string());
    }
    if let Some(content) = text(&manifest["content"]["sha256"]) {
        result.content_sha256 = Some(content);
    }
    result.seed = manifest["seed"].as_u64();
    let renderer = &manifest["renderer"];
    result.renderer = text(&renderer["adapter"]).or_else(|| text(&renderer["backend"]));
    result.resolution = resolution(&renderer["resolution"]);
}

/// From a texture review's `review.json`.
pub fn review(review: &Value, result: &mut TestResult) {
    if let Some(commit) = text(&review["engine_commit"]) {
        result.build.commit = Some(commit);
        result.build.dirty = review["engine_dirty"].as_bool();
    }
    hash(result, "c2-pc", &review["engine_binary_sha256"]);
    hash(
        result,
        "original-hunt-executable",
        &review["original_executable_sha256"],
    );
    hash(result, "c2hook", &review["original_hook_sha256"]);
    hash(result, "c2hook-source", &review["hook_source_sha256"]);
    hash(result, "texture-runner", &review["runner_sha256"]);
    result.renderer = text(&review["adapter"]);
    result.resolution = resolution(&review["resolution"]);
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::platform::Platform;
    use crate::store::import::empty_result;

    #[test]
    fn an_originals_run_names_the_executable_hook_and_wine() {
        let mut r = empty_result("t".into(), Platform::OriginalWine, "20261128T000000Z");
        scenario(
            &json!({"scenario": {"version": 3},
                "original": {"hunt_executable_sha256": "aa", "wine": "wine-11",
                    "hook_build": {"c2hook_sha256": "bb", "source_sha256": "cc"}},
                "renderer": {"backend": "software", "resolution": [800, 600]}}),
            &mut r,
        );
        assert_eq!(r.build.sha256["original-hunt-executable"], "aa");
        assert_eq!(r.build.sha256["c2hook"], "bb");
        assert_eq!(r.build.sha256["c2hook-source"], "cc");
        assert_eq!(r.tool_versions["wine"], "wine-11");
        assert_eq!(r.settings["scenario_version"], "3");
        assert_eq!(r.renderer.as_deref(), Some("software"));
        assert_eq!(r.resolution, Some([800, 600]));
    }

    #[test]
    fn what_a_record_does_not_say_is_left_as_it_was() {
        let mut r = empty_result("t".into(), Platform::PcLinux, "20261128T000000Z");
        r.build.commit = Some("checkout".into());
        r.content_sha256 = Some("game".into());
        review(&json!({"resolution": [960]}), &mut r);
        scenario(&json!({}), &mut r);
        assert_eq!(r.build.commit.as_deref(), Some("checkout"));
        assert_eq!(r.content_sha256.as_deref(), Some("game"));
        assert_eq!(r.resolution, None);
        assert!(r.build.sha256.is_empty());
    }
}
