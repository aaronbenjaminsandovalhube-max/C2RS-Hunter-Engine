//! The Android app's checks on a downloaded release APK before it goes to the
//! system installer: the same package, a higher version code and the same
//! signing key as the installed app. Android itself refuses a mismatch, but
//! with an error that does not say why, or, for another key, only after the
//! player uninstalls the app and loses its saves. The values come from
//! `PackageManager` (`apk_install.rs`); the decision is here, with no Android
//! calls, so it is tested on the host.

use std::collections::BTreeSet;
use std::fmt;

/// What `PackageManager` says about an app: the installed one, or an APK file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackageInfo {
    pub package: String,
    pub version_code: i64,
    /// SHA-256 of each certificate the APK is signed with now, in hex.
    pub signers: Vec<String>,
    /// SHA-256 of each certificate of the signer's rotation history (APK
    /// signature scheme v3), oldest first; empty without one.
    pub lineage: Vec<String>,
}

impl PackageInfo {
    /// The fields `UpdateInstaller.info` returns, in order: package, version
    /// code, signers and lineage (both comma-separated). None when any is
    /// missing or the version code is not a number.
    pub fn from_fields(fields: &[String]) -> Option<Self> {
        let [package, code, signers, lineage] = fields else {
            return None;
        };
        let list = |s: &str| -> Vec<String> {
            s.split(',')
                .map(|h| h.trim().to_ascii_lowercase())
                .filter(|h| !h.is_empty())
                .collect()
        };
        Some(Self {
            package: package.trim().to_string(),
            version_code: code.trim().parse().ok()?,
            signers: list(signers),
            lineage: list(lineage),
        })
    }
}

/// Why a downloaded APK is not handed to the installer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    /// The APK is another app.
    OtherPackage {
        installed: String,
        candidate: String,
    },
    /// The APK is not newer than the installed app.
    NotNewer { installed: i64, candidate: i64 },
    /// The APK has no signature Android could read.
    Unsigned,
    /// The installed app's signer could not be read, so the APK's cannot be
    /// compared with it.
    InstalledSignerUnknown,
    /// The APK is signed with another key.
    OtherSigner,
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Refusal::OtherPackage {
                installed,
                candidate,
            } => write!(
                f,
                "The download is the app {candidate}, not this one ({installed}), so it was not \
                 installed."
            ),
            Refusal::NotNewer {
                installed,
                candidate,
            } => write!(
                f,
                "The download is version code {candidate}, and the installed app is \
                 {installed}. Android only installs a newer version over it, so it was not \
                 installed."
            ),
            Refusal::Unsigned => write!(
                f,
                "The download has no signature Android can read, so it was not installed."
            ),
            Refusal::InstalledSignerUnknown => write!(
                f,
                "Android did not say which key the installed app is signed with, so the \
                 download could not be checked and was not installed. Get it from the release \
                 page."
            ),
            Refusal::OtherSigner => write!(
                f,
                "The download is signed with a different key than the installed app. Android \
                 would only install it after the app is uninstalled, which deletes its saves, \
                 so it was not installed. See the release page."
            ),
        }
    }
}

/// Whether `candidate` (the downloaded APK) may go to the installer as an
/// update of `installed`: the same package, a higher version code, and the
/// same signers, or (key rotation) one signer whose lineage holds the
/// installed app's one signer.
pub fn check_update(installed: &PackageInfo, candidate: &PackageInfo) -> Result<(), Refusal> {
    if candidate.package != installed.package {
        return Err(Refusal::OtherPackage {
            installed: installed.package.clone(),
            candidate: candidate.package.clone(),
        });
    }
    if candidate.version_code <= installed.version_code {
        return Err(Refusal::NotNewer {
            installed: installed.version_code,
            candidate: candidate.version_code,
        });
    }
    if candidate.signers.is_empty() {
        return Err(Refusal::Unsigned);
    }
    if installed.signers.is_empty() {
        return Err(Refusal::InstalledSignerUnknown);
    }
    let set =
        |v: &[String]| -> BTreeSet<String> { v.iter().map(|h| h.to_ascii_lowercase()).collect() };
    let (old, new) = (set(&installed.signers), set(&candidate.signers));
    if old == new {
        return Ok(());
    }
    let rotated = old.len() == 1 && new.len() == 1 && set(&candidate.lineage).is_superset(&old);
    if rotated {
        Ok(())
    } else {
        Err(Refusal::OtherSigner)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: &str = "aa11";
    const OTHER: &str = "bb22";

    fn info(package: &str, code: i64, signers: &[&str]) -> PackageInfo {
        PackageInfo {
            package: package.into(),
            version_code: code,
            signers: signers.iter().map(|s| s.to_string()).collect(),
            lineage: Vec::new(),
        }
    }

    fn installed() -> PackageInfo {
        info("io.github.c2rs", 10000, &[KEY])
    }

    #[test]
    fn the_same_app_newer_and_signed_alike_is_accepted() {
        assert_eq!(
            check_update(&installed(), &info("io.github.c2rs", 10100, &[KEY])),
            Ok(())
        );
        // Hex case does not matter.
        assert_eq!(
            check_update(&installed(), &info("io.github.c2rs", 10100, &["AA11"])),
            Ok(())
        );
    }

    #[test]
    fn another_package_is_refused() {
        let r = check_update(&installed(), &info("com.example.other", 10100, &[KEY]));
        assert_eq!(
            r,
            Err(Refusal::OtherPackage {
                installed: "io.github.c2rs".into(),
                candidate: "com.example.other".into()
            })
        );
        let text = r.unwrap_err().to_string();
        assert!(text.contains("com.example.other"), "{text}");
        assert!(text.contains("not installed"), "{text}");
    }

    #[test]
    fn the_same_or_an_older_version_is_refused() {
        for code in [10000, 9999] {
            let r = check_update(&installed(), &info("io.github.c2rs", code, &[KEY]));
            assert_eq!(
                r,
                Err(Refusal::NotNewer {
                    installed: 10000,
                    candidate: code
                })
            );
            let text = r.unwrap_err().to_string();
            assert!(text.contains("newer"), "{text}");
            assert!(text.contains(&code.to_string()), "{text}");
        }
    }

    #[test]
    fn another_key_is_refused_and_the_message_names_the_saves() {
        let r = check_update(&installed(), &info("io.github.c2rs", 10100, &[OTHER]));
        assert_eq!(r, Err(Refusal::OtherSigner));
        let text = r.unwrap_err().to_string();
        assert!(text.contains("different key"), "{text}");
        assert!(text.contains("saves"), "{text}");
        // An extra signer is another set of keys too.
        assert_eq!(
            check_update(&installed(), &info("io.github.c2rs", 10100, &[KEY, OTHER])),
            Err(Refusal::OtherSigner)
        );
    }

    #[test]
    fn a_missing_signature_on_either_side_is_refused() {
        assert_eq!(
            check_update(&installed(), &info("io.github.c2rs", 10100, &[])),
            Err(Refusal::Unsigned)
        );
        assert_eq!(
            check_update(
                &info("io.github.c2rs", 10000, &[]),
                &info("io.github.c2rs", 10100, &[KEY])
            ),
            Err(Refusal::InstalledSignerUnknown)
        );
    }

    #[test]
    fn a_rotated_key_whose_lineage_holds_the_installed_key_is_accepted() {
        let mut new = info("io.github.c2rs", 10100, &[OTHER]);
        new.lineage = vec![KEY.into(), OTHER.into()];
        assert_eq!(check_update(&installed(), &new), Ok(()));
        new.lineage = vec!["cc33".into(), OTHER.into()];
        assert_eq!(check_update(&installed(), &new), Err(Refusal::OtherSigner));
    }

    #[test]
    fn the_java_fields_are_read_in_order() {
        let f = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(
            PackageInfo::from_fields(&f(&["io.github.c2rs", "10100", "AA11,bb22", ""])),
            Some(PackageInfo {
                package: "io.github.c2rs".into(),
                version_code: 10100,
                signers: vec!["aa11".into(), "bb22".into()],
                lineage: Vec::new(),
            })
        );
        assert_eq!(
            PackageInfo::from_fields(&f(&["io.github.c2rs", "x", "aa11", ""])),
            None
        );
        assert_eq!(PackageInfo::from_fields(&f(&["io.github.c2rs", "1"])), None);
    }
}
