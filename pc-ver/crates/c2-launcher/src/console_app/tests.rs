//! Reading versions out of apps, and what the user is told.

#![allow(clippy::expect_used)]

use std::io::Write;

use super::*;

struct Temp(PathBuf);

impl Temp {
    fn new(name: &str) -> Self {
        let d = std::env::temp_dir().join(format!("c2-console-app-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).expect("temp");
        Self(d)
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A big-endian ELF with one compressed section, as `.rpx` files are.
fn rpx(content: &[u8]) -> Vec<u8> {
    let mut packed = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    packed.write_all(content).expect("pack");
    let packed = packed.finish().expect("pack");
    let mut section = (content.len() as u32).to_be_bytes().to_vec();
    section.extend(packed);
    let mut elf = vec![0; 0x34];
    elf[..6].copy_from_slice(b"\x7fELF\x01\x02");
    elf[0x20..0x24].copy_from_slice(&0x34u32.to_be_bytes());
    elf[0x2e..0x30].copy_from_slice(&40u16.to_be_bytes());
    elf[0x30..0x32].copy_from_slice(&1u16.to_be_bytes());
    let mut header = [0; 40];
    header[8..12].copy_from_slice(&SHF_RPL_ZLIB.to_be_bytes());
    header[0x10..0x14].copy_from_slice(&(0x34u32 + 40).to_be_bytes());
    header[0x14..0x18].copy_from_slice(&(section.len() as u32).to_be_bytes());
    elf.extend(header);
    elf.extend(section);
    elf
}

#[test]
fn versions_are_read_from_plain_and_packed_apps() {
    let t = Temp::new("read");
    let plain = t.0.join("c2-3ds.3dsx");
    std::fs::write(&plain, b"3DSX....C2RS-APP:3ds:1.2.3;....").expect("write");
    assert_eq!(version_of(&plain, "3ds").as_deref(), Some("1.2.3"));
    assert_eq!(version_of(&plain, "wiiu"), None);

    let packed = t.0.join("app.rpx");
    let content = [&[7; 5000][..], b"C2RS-APP:wiiu:4.5.6;"].concat();
    let data = rpx(&content);
    assert!(find_stamp(&data, "wiiu").is_none(), "it is compressed");
    std::fs::write(&packed, &data).expect("write");
    assert_eq!(version_of(&packed, "wiiu").as_deref(), Some("4.5.6"));

    // Cut short or not an app: no version, no panic.
    for cut in [0, 5, 0x30, 0x40, data.len() - 3] {
        std::fs::write(&packed, &data[..cut]).expect("write");
        assert_eq!(version_of(&packed, "wiiu"), None, "{cut}");
    }
}

#[test]
fn a_build_records_the_version_of_the_app_it_used() {
    let t = Temp::new("record");
    let source = t.0.join("c2-3ds.elf");
    let built = t.0.join("mine.cia");
    std::fs::write(&source, b"C2RS-APP:3ds:1.2.3;").expect("write");
    std::fs::write(&built, b"a title, compressed").expect("write");
    let run = |source: &Path| {
        let job = crate::jobs::Job::start(
            String::from("record"),
            vec![record_step(source.into(), built.clone(), AppForm::Cia)],
        );
        while job.result().is_none() {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert_eq!(job.result(), Some(true), "{:?}", job.lines());
    };
    run(&source);
    assert_eq!(recorded(&built).as_deref(), Some("1.2.3"));
    // Another file under the same name is not that version.
    std::fs::write(&built, b"something else").expect("write");
    assert_eq!(recorded(&built), None);
    // A build from an app with no stamp forgets the old record.
    run(&source);
    std::fs::write(&source, b"an old app").expect("write");
    run(&source);
    assert_eq!(recorded(&built), None);
}

#[test]
fn the_user_is_told_about_old_apps_and_old_installs() {
    let tool = |version: Option<&str>| ToolApp {
        file: "c2-3ds.3dsx",
        platform: "3ds",
        version: version.map(str::to_owned),
    };
    assert!(advice(&[tool(Some(APP_VERSION))], &[("3ds", "a", APP_VERSION)]).is_empty());
    let old = advice(&[tool(Some("0.0.1"))], &[]);
    assert!(old[0].contains("older than this launcher"), "{old:?}");
    let none = advice(&[tool(None)], &[]);
    assert!(none[0].contains("no version"), "{none:?}");
    let newer = advice(&[tool(Some("999.0.0"))], &[]);
    assert!(newer[0].contains("Update the launcher"), "{newer:?}");
    // An install behind the tools folder's app; another console's is not
    // compared with it.
    let behind = advice(
        &[tool(Some(APP_VERSION))],
        &[("3ds", "mine", "0.0.1"), ("wiiu", "other", "0.0.1")],
    );
    assert_eq!(behind.len(), 1, "{behind:?}");
    assert!(behind[0].starts_with("mine was built"), "{behind:?}");
}

#[test]
fn a_cia_takes_its_apps_version() {
    let t = Temp::new("title-version");
    let elf = t.0.join("c2-3ds.elf");
    let args = |stamp: &str| {
        std::fs::write(&elf, stamp).expect("write");
        title_version_args(&elf).join(" ")
    };
    assert_eq!(args("C2RS-APP:3ds:0.9.1;"), "-major 0 -minor 9 -micro 1");
    // The most a title version holds.
    assert_eq!(
        args("C2RS-APP:3ds:70.80.20;"),
        "-major 63 -minor 63 -micro 15"
    );
    assert_eq!(args("an older app"), "");
}
