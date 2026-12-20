use super::*;
use std::cell::RefCell;
use std::collections::HashMap;

struct Fake {
    pages: HashMap<String, Vec<u8>>,
    calls: RefCell<u32>,
}

impl Fetch for Fake {
    fn get(&self, url: &str, _: u64, _: u64) -> Result<Vec<u8>, String> {
        *self.calls.borrow_mut() += 1;
        self.pages.get(url).cloned().ok_or_else(|| "offline".into())
    }
    fn download(&self, url: &str, secs: u64, max: u64, dest: &Path) -> Result<(), String> {
        let data = self.get(url, secs, max)?;
        std::fs::write(dest, data).map_err(|e| e.to_string())
    }
}

fn hex(data: &[u8]) -> String {
    super::hex(&Sha256::digest(data))
}

fn dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("c2-update-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).expect("dir");
    d
}

fn tar_of(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut out = Vec::new();
    for (name, data) in files {
        let mut h = [0u8; 512];
        h[..name.len()].copy_from_slice(name.as_bytes());
        h[124..135].copy_from_slice(format!("{:011o}", data.len()).as_bytes());
        h[156] = b'0';
        out.extend_from_slice(&h);
        out.extend_from_slice(data);
        out.resize(out.len().div_ceil(512) * 512, 0);
    }
    out.resize(out.len() + 1024, 0);
    out
}

fn zip_of(files: &[(&str, &[u8])]) -> Vec<u8> {
    use std::io::Write;
    let mut w = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, data) in files {
        w.start_file(*name, zip::write::SimpleFileOptions::default())
            .expect("start");
        w.write_all(data).expect("write");
    }
    w.finish().expect("finish").into_inner()
}

fn release(names: &[&str]) -> Release {
    Release {
        tag: "v9.0.0".into(),
        page: "https://example.test/r".into(),
        assets: names
            .iter()
            .map(|n| Asset {
                name: n.to_string(),
                url: format!("https://example.test/{n}"),
            })
            .collect(),
    }
}

fn fake(pairs: &[(&str, Vec<u8>)]) -> Fake {
    Fake {
        pages: pairs
            .iter()
            .map(|(n, d)| (format!("https://example.test/{n}"), d.clone()))
            .collect(),
        calls: RefCell::new(0),
    }
}

#[test]
fn tags_parse_with_or_without_v() {
    assert_eq!(parse_version("v1.2.3"), Some(vec![1, 2, 3]));
    assert_eq!(parse_version("1.2"), Some(vec![1, 2]));
    assert_eq!(parse_version("v1.0.0-rc1"), None);
    assert_eq!(parse_version(""), None);
}

#[test]
fn versions_order_numerically() {
    assert!(is_newer("v1.10.0", "1.9.0"));
    assert!(!is_newer("1.9", "1.10"));
    assert!(!is_newer("v1.0.0", "1.0.0"));
    assert!(is_newer("1.0.1", "1.0"));
    assert!(!is_newer("garbage", "1.0.0"));
}

#[test]
fn a_release_is_read() {
    let json = br#"{"tag_name":"v1.2.0","html_url":"https://x/r","assets":[{"name":"linux.tar","browser_download_url":"https://x/l"}]}"#;
    let r = parse_release(json).expect("release");
    assert_eq!((r.version(), r.assets.len()), ("1.2.0", 1));
}

#[test]
fn a_mismatched_hash_is_refused() {
    let sums = format!("{}  linux.tar\n", hex(b"good"));
    assert!(verify_sha256(b"good", &sums, "linux.tar").is_ok());
    assert!(verify_sha256(b"bad", &sums, "linux.tar").is_err());
    assert!(verify_sha256(b"good", &sums, "windows.zip").is_err());
}

#[test]
fn the_bundle_is_chosen_per_platform() {
    assert_eq!(bundle_name(true), "windows.zip");
    assert_eq!(bundle_name(false), "linux.tar");
    assert_eq!(binary_name(true), "c2-launcher.exe");
    let r = release(&["linux.tar", "SHA256SUMS"]);
    assert!(r.asset("windows.zip").is_err());
    assert!(r.asset("linux.tar").is_ok());
}

#[test]
fn off_by_default_never_touches_the_network() {
    let f = fake(&[]);
    assert!(check(false, &f, "0.1.0").is_none());
    assert_eq!(*f.calls.borrow(), 0);
    assert!(spawn_check(false).is_none());
}

#[test]
fn the_check_offers_only_a_newer_release() {
    let json = br#"{"tag_name":"v1.0.0","html_url":"u","assets":[]}"#.to_vec();
    let f = Fake {
        pages: HashMap::from([(
            "https://api.github.com/repos/isaiahboland-dotcom/C2RS-Hunter-Engine/releases/latest"
                .into(),
            json,
        )]),
        calls: RefCell::new(0),
    };
    assert!(check(true, &f, "0.11.0").is_some());
    assert!(check(true, &f, "1.0.0").is_none());
    assert!(
        check(true, &fake(&[]), "0.1.0").is_none(),
        "offline does nothing"
    );
}

#[test]
fn the_tar_and_zip_members_are_read() {
    let tar = tar_of(&[("README.md", b"doc"), ("c2-launcher", b"binary")]);
    assert_eq!(tar_member(&tar[..], "c2-launcher").expect("tar"), b"binary");
    assert!(tar_member(&tar[..], "missing").is_err());
    let zip = zip_of(&[("c2-launcher.exe", b"exe")]);
    assert_eq!(
        zip_member(std::io::Cursor::new(zip), "c2-launcher.exe").expect("zip"),
        b"exe"
    );
}

#[test]
fn linux_replace_is_in_place_and_keeps_siblings() {
    let d = dir("linux");
    let exe = d.join("c2-launcher");
    std::fs::write(&exe, b"old").expect("old");
    std::fs::write(d.join("recipe.toml"), b"mine").expect("sibling");
    replace_binary(b"new", &exe, false).expect("replace");
    assert_eq!(std::fs::read(&exe).expect("read"), b"new");
    assert_eq!(std::fs::read(d.join("recipe.toml")).expect("read"), b"mine");
    assert!(!exe.with_extension("new").exists());
    std::fs::remove_dir_all(d).expect("clean");
}

#[test]
fn windows_replace_moves_the_old_exe_aside_and_cleans_it_next_start() {
    let d = dir("windows");
    let exe = d.join("c2-launcher.exe");
    std::fs::write(&exe, b"old").expect("old");
    replace_binary(b"new", &exe, true).expect("replace");
    assert_eq!(std::fs::read(&exe).expect("read"), b"new");
    assert_eq!(
        std::fs::read(d.join("c2-launcher.old.exe")).expect("old"),
        b"old"
    );
    remove_old_copy(&exe);
    assert!(!d.join("c2-launcher.old.exe").exists());
    assert_eq!(std::fs::read(&exe).expect("read"), b"new");
    std::fs::remove_dir_all(d).expect("clean");
}

#[test]
fn a_failed_replace_keeps_the_old_launcher() {
    let d = dir("fail");
    let exe = d.join("missing-dir").join("c2-launcher");
    assert!(replace_binary(b"new", &exe, false).is_err());
    assert!(!exe.exists());
    std::fs::remove_dir_all(d).expect("clean");
}

#[test]
fn install_verifies_then_replaces() {
    let d = dir("install");
    let exe = d.join("c2-launcher");
    std::fs::write(&exe, b"old").expect("old");
    let tar = tar_of(&[("c2-launcher", b"new"), ("c2-pc", b"game")]);
    let sums = format!("{}  linux.tar\n", hex(&tar)).into_bytes();
    let r = release(&["linux.tar", "SHA256SUMS"]);
    let f = fake(&[("linux.tar", tar.clone()), ("SHA256SUMS", sums)]);
    install(&f, &r, false, &d.join("scratch"), &exe).expect("install");
    assert_eq!(std::fs::read(&exe).expect("read"), b"new");
    assert!(!d.join("scratch").exists());
    // A tampered bundle is refused and the old launcher stays.
    std::fs::write(&exe, b"old").expect("old");
    let f = fake(&[
        ("linux.tar", tar_of(&[("c2-launcher", b"evil")])),
        (
            "SHA256SUMS",
            format!("{}  linux.tar\n", hex(&tar)).into_bytes(),
        ),
    ]);
    assert!(install(&f, &r, false, &d.join("scratch"), &exe).is_err());
    assert_eq!(std::fs::read(&exe).expect("read"), b"old");
    std::fs::remove_dir_all(d).expect("clean");
}

#[test]
fn the_setting_is_off_in_a_new_or_old_config() {
    assert!(!crate::config::Config::default().check_updates);
    let old: crate::config::Config = toml::from_str("show_advanced = true").expect("parse");
    assert!(!old.check_updates);
}

#[test]
fn only_https_urls_are_allowed() {
    assert!(http::require_https("https://example.test/a").is_ok());
    assert!(http::require_https("HTTPS://example.test/a").is_ok());
    assert!(http::require_https("http://example.test/a").is_err());
    assert!(http::require_https("ftp://example.test/a").is_err());
    assert!(http::require_https("").is_err());
}

#[test]
fn a_redirect_to_http_is_refused() {
    assert_eq!(http::next_hop(200, None), Ok(None));
    assert_eq!(
        http::next_hop(302, Some("https://cdn.test/f")),
        Ok(Some("https://cdn.test/f".into()))
    );
    assert!(http::next_hop(302, Some("http://cdn.test/f")).is_err());
    assert!(http::next_hop(301, None).is_err());
    assert!(http::next_hop(404, None).is_err());
}

#[test]
fn a_plain_http_request_is_refused_before_connecting() {
    let err = Https.get("http://127.0.0.1:9/x", 1, 10).expect_err("http");
    assert!(err.contains("non-https"), "{err}");
}

#[test]
fn a_stream_over_the_cap_is_stopped() {
    let data = [7u8; 100];
    let mut out = Vec::new();
    assert_eq!(http::copy_capped(&mut &data[..], &mut out, 100), Ok(100));
    let mut out = Vec::new();
    assert!(http::copy_capped(&mut &data[..], &mut out, 99).is_err());
    assert!(out.len() <= 100, "stopped after the cap");
}

#[test]
fn a_bundle_failing_its_hash_is_not_installed() {
    let d = dir("badhash");
    let exe = d.join("c2-launcher");
    std::fs::write(&exe, b"old").expect("old");
    let tar = tar_of(&[("c2-launcher", b"new")]);
    let r = release(&["linux.tar", "SHA256SUMS"]);
    let f = fake(&[
        ("linux.tar", tar),
        (
            "SHA256SUMS",
            format!("{}  linux.tar\n", hex(b"other")).into_bytes(),
        ),
    ]);
    let err = install(&f, &r, false, &d.join("scratch"), &exe).expect_err("hash");
    assert!(err.contains("does not match"), "{err}");
    assert_eq!(std::fs::read(&exe).expect("read"), b"old");
    assert!(!d.join("scratch").exists());
    std::fs::remove_dir_all(d).expect("clean");
}

#[test]
fn automatic_checks_are_off_on_android() {
    assert_eq!(auto_check_allowed(), cfg!(not(target_os = "android")));
    if !auto_check_allowed() {
        let f = fake(&[]);
        assert!(check(true, &f, "0.1.0").is_none());
        assert_eq!(*f.calls.borrow(), 0);
        assert!(spawn_check(true).is_none());
    }
}

#[test]
fn a_manual_check_reports_up_to_date_and_errors() {
    let json = br#"{"tag_name":"v1.0.0","html_url":"u","assets":[]}"#.to_vec();
    let url = "https://api.github.com/repos/isaiahboland-dotcom/C2RS-Hunter-Engine/releases/latest";
    let f = Fake {
        pages: HashMap::from([(url.into(), json)]),
        calls: RefCell::new(0),
    };
    assert!(check_now(&f, "0.9.0").expect("ok").is_some());
    assert_eq!(check_now(&f, "1.0.0"), Ok(None));
    assert!(check_now(&fake(&[]), "1.0.0").is_err());
}

#[test]
fn the_apk_is_downloaded_only_when_it_matches_its_hash() {
    let d = dir("apk");
    let apk = b"apk bytes".to_vec();
    let r = release(&["c2rs-v9.0.0-arm64.apk", "SHA256SUMS"]);
    let good = format!("{}  c2rs-v9.0.0-arm64.apk\n", hex(&apk)).into_bytes();
    let f = fake(&[("c2rs-v9.0.0-arm64.apk", apk.clone()), ("SHA256SUMS", good)]);
    let path = download_apk(&f, &r, &d.join("apk")).expect("apk");
    assert_eq!(std::fs::read(path).expect("read"), apk);
    let bad = format!("{}  c2rs-v9.0.0-arm64.apk\n", hex(b"x")).into_bytes();
    let f = fake(&[("c2rs-v9.0.0-arm64.apk", apk), ("SHA256SUMS", bad)]);
    assert!(download_apk(&f, &r, &d.join("apk")).is_err());
    assert!(!d.join("apk/c2rs-v9.0.0-arm64.apk").exists());
    assert!(download_apk(&f, &release(&["SHA256SUMS"]), &d.join("apk")).is_err());
    std::fs::remove_dir_all(d).expect("clean");
}

#[test]
fn an_apk_name_with_a_path_in_it_is_not_taken() {
    for name in ["c2rs-/../../x.apk", "c2rs-..apk", "c2rs-a b.apk"] {
        assert!(apk_name(&release(&[name])).is_err(), "{name}");
    }
    let r = release(&["c2rs-v9.0.0-arm64.apk"]);
    assert_eq!(apk_name(&r), Ok("c2rs-v9.0.0-arm64.apk"));
}
