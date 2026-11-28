//! Where a test's result comes from.

use serde::{Deserialize, Serialize};

/// A platform a test can run on. Its [`Target`] follows from it, so an
/// emulator result cannot be recorded as a hardware one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Platform {
    PcLinux,
    PcWindows,
    /// The original game's executable under Wine, on Linux.
    OriginalWine,
    #[serde(rename = "3ds-azahar")]
    Azahar,
    #[serde(rename = "3ds-hardware")]
    ThreeDs,
    #[serde(rename = "wiiu-cemu")]
    Cemu,
    #[serde(rename = "wiiu-hardware")]
    WiiU,
    Android,
    /// A PC VR headset.
    Headset,
}

/// What a result says something about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Target {
    /// Code running natively on the computer that tests.
    Host,
    Emulator,
    Hardware,
}

impl Platform {
    pub const ALL: [Self; 9] = [
        Self::PcLinux,
        Self::PcWindows,
        Self::OriginalWine,
        Self::Azahar,
        Self::ThreeDs,
        Self::Cemu,
        Self::WiiU,
        Self::Android,
        Self::Headset,
    ];

    /// The name used in catalog files, records and `--platform`.
    pub fn key(self) -> &'static str {
        match self {
            Self::PcLinux => "pc-linux",
            Self::PcWindows => "pc-windows",
            Self::OriginalWine => "original-wine",
            Self::Azahar => "3ds-azahar",
            Self::ThreeDs => "3ds-hardware",
            Self::Cemu => "wiiu-cemu",
            Self::WiiU => "wiiu-hardware",
            Self::Android => "android",
            Self::Headset => "headset",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|p| p.key() == key)
    }

    pub fn target(self) -> Target {
        match self {
            Self::PcLinux | Self::PcWindows | Self::OriginalWine => Target::Host,
            Self::Azahar | Self::Cemu => Target::Emulator,
            Self::ThreeDs | Self::WiiU | Self::Android | Self::Headset => Target::Hardware,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_round_trip_and_match_the_serialized_names() {
        for p in Platform::ALL {
            assert_eq!(Platform::from_key(p.key()), Some(p));
            assert_eq!(serde_json::to_value(p).unwrap(), p.key());
        }
        assert_eq!(Platform::from_key("pc"), None);
    }

    #[test]
    fn emulators_are_never_hardware() {
        assert_eq!(Platform::Azahar.target(), Target::Emulator);
        assert_eq!(Platform::Cemu.target(), Target::Emulator);
        assert_eq!(Platform::ThreeDs.target(), Target::Hardware);
    }
}
