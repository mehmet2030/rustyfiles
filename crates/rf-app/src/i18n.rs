//! UI language. The Turkish source string is the key; English comes from `i18n_en::EN`, the other
//! languages from `locales/<code>.json` (embedded at build time, see build.rs).
//!
//! `t!("Yeni klasör")` returns the string for the active language. Everything is looked up at
//! render time (nothing is cached at startup), so switching the language only needs a window
//! refresh. Strings produced on worker threads (e.g. date-group labels in a finished listing)
//! are translated again where they are drawn, via [`td`].
//!
//! A locale file maps ids to text: the id of a key is its FNV-1a 32 hash in hex
//! (`locales/_source.json` lists every key with its id; `scripts/i18n_check.py` checks files).
//! A missing text falls back to English, then to the Turkish source.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU16, AtomicU8, Ordering};
use std::sync::{LazyLock, OnceLock};

use serde::{Deserialize, Deserializer, Serialize, Serializer};

include!(concat!(env!("OUT_DIR"), "/locales.rs"));

/// The language setting. `Other(i)` is `LOCALES[i]`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Lang {
    /// Follow the Windows UI language.
    #[default]
    System,
    Tr,
    En,
    Other(u16),
}

impl Lang {
    /// "system", "tr", "en" (kept as they were stored before), or a locale code ("de-DE").
    pub fn code(self) -> &'static str {
        match self {
            Lang::System => "system",
            Lang::Tr => "tr",
            Lang::En => "en",
            Lang::Other(i) => LOCALES.get(i as usize).map_or("en", |l| l.0),
        }
    }

    pub fn from_code(code: &str) -> Lang {
        match code {
            "system" => Lang::System,
            "tr" | "tr-TR" => Lang::Tr,
            "en" | "en-US" => Lang::En,
            c => LOCALES.iter().position(|l| l.0.eq_ignore_ascii_case(c)).map_or(Lang::System, |i| Lang::Other(i as u16)),
        }
    }

    /// `System` resolved to a concrete language.
    pub fn resolve(self) -> Lang {
        match self {
            Lang::System => system_lang(),
            other => other,
        }
    }

    /// The language's own name for itself ("Deutsch", "日本語").
    pub fn native_name(self) -> &'static str {
        match self {
            Lang::System => "",
            Lang::Tr => "Türkçe",
            Lang::En => "English",
            Lang::Other(_) => {
                let code = self.code();
                NATIVE.iter().find(|n| n.0 == code).map_or(code, |n| n.1)
            }
        }
    }

    /// Every language offered: Turkish, English, then the locale files, by name. Right-to-left
    /// languages are left out until GPUI lays text out right to left (they draw reversed now),
    /// except Persian: its Settings and menus are translated, and the rest stays English
    /// (see [`TranslationScope`]; issue 769).
    pub fn all() -> Vec<Lang> {
        let mut v = vec![Lang::Tr, Lang::En];
        let mut others: Vec<Lang> = (0..LOCALES.len() as u16)
            .map(Lang::Other)
            .filter(|l| !l.is_rtl() || l.code() == "fa-IR")
            .collect();
        others.sort_by_key(|l| l.native_name().to_lowercase());
        v.extend(others);
        v
    }
}

impl Lang {
    /// Whether this language is written right to left.
    pub(crate) fn is_rtl(self) -> bool {
        RTL.contains(&self.code())
    }
}

/// Written right to left; translated, but not offered yet (see [`Lang::all`]).
const RTL: &[&str] = &["ar", "he-IL", "fa-IR"];

/// How much of a language with a partial translation is used. Persian is the only
/// one so far: its full translation waits on right-to-left drawing (issue 769), so
/// its Settings and menus are translated and the rest stays English.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum TranslationScope {
    /// Settings and menus in the language, everything else in English.
    #[default]
    SettingsAndMenus,
    /// The whole interface in the language.
    Full,
}

impl Serialize for Lang {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(self.code())
    }
}

impl<'de> Deserialize<'de> for Lang {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Ok(Lang::from_code(&String::deserialize(d)?))
    }
}

/// Names in their own language, for every locale Files ships (shown when a file exists).
const NATIVE: &[(&str, &str)] = &[
    ("af", "Afrikaans"),
    ("ar", "العربية"),
    ("be-BY", "Беларуская"),
    ("bg", "Български"),
    ("ca", "Català"),
    ("cs-CZ", "Čeština"),
    ("da", "Dansk"),
    ("de-DE", "Deutsch"),
    ("el", "Ελληνικά"),
    ("en-GB", "English (United Kingdom)"),
    ("es-419", "Español (Latinoamérica)"),
    ("es-ES", "Español (España)"),
    ("fa-IR", "فارسی"),
    ("fi-FI", "Suomi"),
    ("fil-PH", "Filipino"),
    ("fr-FR", "Français"),
    ("he-IL", "עברית"),
    ("hi-IN", "हिन्दी"),
    ("hr-HR", "Hrvatski"),
    ("hu-HU", "Magyar"),
    ("hy-AM", "Հայերեն"),
    ("id-ID", "Bahasa Indonesia"),
    ("it-IT", "Italiano"),
    ("ja-JP", "日本語"),
    ("ka", "ქართული"),
    ("km-KH", "ខ្មែរ"),
    ("ko-KR", "한국어"),
    ("lt-LT", "Lietuvių"),
    ("lv-LV", "Latviešu"),
    ("ms-MY", "Bahasa Melayu"),
    ("nb-NO", "Norsk bokmål"),
    ("nl-NL", "Nederlands"),
    ("pl-PL", "Polski"),
    ("pt-BR", "Português (Brasil)"),
    ("pt-PT", "Português (Portugal)"),
    ("ro-RO", "Română"),
    ("ru-RU", "Русский"),
    ("sk-SK", "Slovenčina"),
    ("sq-AL", "Shqip"),
    ("sr-Cyrl", "Српски"),
    ("sv-SE", "Svenska"),
    ("ta", "தமிழ்"),
    ("th-TH", "ไทย"),
    ("uk-UA", "Українська"),
    ("vi", "Tiếng Việt"),
    ("zh-Hans", "简体中文"),
    ("zh-Hant", "繁體中文"),
];

/// Picks the translation for a Windows language tag ("de-AT", "zh-TW", "sr-Cyrl-RS").
fn match_tag(tag: &str) -> Lang {
    let tag = tag.trim();
    let lower = tag.to_ascii_lowercase();
    let lang = lower.split('-').next().unwrap_or("");
    match lang {
        "tr" => return Lang::Tr,
        "en" if lower != "en-gb" => return Lang::En,
        // right to left: English until GPUI can draw it (Persian is offered: its
        // Settings and menus are translated, the rest stays English)
        "ar" | "he" | "iw" => return Lang::En,
        "fa" => {
            return LOCALES
                .iter()
                .position(|l| l.0 == "fa-IR")
                .map_or(Lang::En, |i| Lang::Other(i as u16));
        }
        _ => {}
    }
    let pick = |code: &str| LOCALES.iter().position(|l| l.0.eq_ignore_ascii_case(code)).map(|i| Lang::Other(i as u16));
    // exact tag first ("pt-BR", "en-GB", "es-ES")
    if let Some(l) = pick(tag) {
        return l;
    }
    let special = match lang {
        "zh" => Some(if ["-tw", "-hk", "-mo", "-hant"].iter().any(|s| lower.contains(s)) { "zh-Hant" } else { "zh-Hans" }),
        "sr" => Some("sr-Cyrl"),
        "no" | "nb" | "nn" => Some("nb-NO"),
        "es" => Some(if lower == "es-es" { "es-ES" } else { "es-419" }),
        "pt" => Some(if lower == "pt-br" { "pt-BR" } else { "pt-PT" }),
        "en" => Some("en-GB"),
        _ => None,
    };
    if let Some(l) = special.and_then(pick) {
        return l;
    }
    // same language, any region ("de-AT" → "de-DE")
    LOCALES
        .iter()
        .position(|l| l.0.split('-').next().is_some_and(|x| x.eq_ignore_ascii_case(lang)))
        .map_or(Lang::En, |i| Lang::Other(i as u16))
}

/// The Windows UI language's best translation (English when there is none).
#[cfg(windows)]
fn system_lang() -> Lang {
    use windows::Win32::Globalization::{GetUserDefaultUILanguage, LCIDToLocaleName};
    let mut buf = [0u16; 85];
    let n = unsafe { LCIDToLocaleName(GetUserDefaultUILanguage() as u32, Some(&mut buf), 0) };
    if n <= 1 {
        return Lang::En;
    }
    match_tag(&String::from_utf16_lossy(&buf[..n as usize - 1]))
}

#[cfg(not(windows))]
fn system_lang() -> Lang {
    for var in ["LC_ALL", "LC_MESSAGES", "LANG"] {
        if let Ok(val) = std::env::var(var) {
            let tag = val.split('.').next().unwrap_or("").split('@').next().unwrap_or("").replace('_', "-");
            if !tag.is_empty() && !tag.eq_ignore_ascii_case("C") && !tag.eq_ignore_ascii_case("POSIX") {
                return match_tag(&tag);
            }
        }
    }
    Lang::En
}

// 0 = Tr, 1 = En, 2 + i = LOCALES[i] (resolved; never System).
static ACTIVE: AtomicU16 = AtomicU16::new(0);

/// Languages whose translation is partial: only the Settings + menu texts come
/// from their table (see `SETTINGS_MENU_IDS`); the rest falls back to English.
const PARTIAL: &[&str] = &["fa-IR"];

// The scope the user picked in Settings (0 = SettingsAndMenus, 1 = Full).
static SCOPE: AtomicU8 = AtomicU8::new(0);

// Settings + menu texts only (generated by scripts/i18n_scope.py):
// the FNV-1a ids of the t! / tx / t_tip / cmd! keys in the settings and menu
// modules. In partial mode only these come from the language's table.
const SETTINGS_MENU_IDS: &[u32] = &[
    0x00394817, 0x005c2997, 0x00ab5b55, 0x00ab9813, 0x0123a144, 0x017b480c, 0x019032e2, 0x01903f01,
    0x01af9d35, 0x01e543e3, 0x021302a8, 0x0218bbfd, 0x0242ad26, 0x028363f1, 0x028972e9, 0x02975d23,
    0x029b1203, 0x029eb454, 0x029f1227, 0x02d5ad5f, 0x02d6a8d4, 0x03619c19, 0x036af04c, 0x036fd427,
    0x0382ff55, 0x03ce689b, 0x03dab241, 0x04290fd3, 0x042f5fe1, 0x04339c77, 0x04358069, 0x047f356f,
    0x048a70ae, 0x04ada9f2, 0x04b80b7a, 0x04c303d5, 0x04ddef5c, 0x0504d607, 0x0524f598, 0x057c4528,
    0x0595b100, 0x05b2afbf, 0x05ccf7fe, 0x05e02537, 0x05e28ade, 0x05ebba14, 0x05f199a6, 0x05f2a11f,
    0x05fcfc72, 0x063918f8, 0x065bb6aa, 0x0663223a, 0x0675a937, 0x067fc2a0, 0x0687aac1, 0x06966e31,
    0x06d97d2f, 0x0709f168, 0x071dc5a4, 0x073ff794, 0x079f7bde, 0x07a1c604, 0x080ceea7, 0x0843712f,
    0x0884e8a7, 0x08d5e24a, 0x08db405d, 0x08e92a8b, 0x09309107, 0x094f9b59, 0x09b065ec, 0x0a30972d,
    0x0a4fc336, 0x0a670d2f, 0x0a8ba63b, 0x0a963614, 0x0acc11a4, 0x0ae48f68, 0x0b29da65, 0x0b2d3472,
    0x0b39882c, 0x0b7b7177, 0x0b9b6e35, 0x0ba6fe8a, 0x0be1c4d5, 0x0be9a005, 0x0c14b71e, 0x0c153ab1,
    0x0c7a0e57, 0x0cd2e165, 0x0d0746d6, 0x0d16ceea, 0x0d2d0072, 0x0da193c9, 0x0da749f0, 0x0dd38456,
    0x0ddbc7e2, 0x0ddf757e, 0x0e00912e, 0x0e16b51d, 0x0e27a81b, 0x0e512431, 0x0e6e8888, 0x0e85b339,
    0x0e9713e0, 0x0ed41bef, 0x0f0daa46, 0x0f20b5c8, 0x0f220cd4, 0x0f3e315e, 0x0f642ea9, 0x0f7d40ac,
    0x0fbc0487, 0x0fe26161, 0x10326180, 0x105a7f91, 0x106e3f32, 0x109ffa73, 0x10b07e23, 0x10bd2c92,
    0x10ef9c03, 0x11bc9f8f, 0x11c9ec19, 0x11cdbeac, 0x11e5071f, 0x11f9cfba, 0x11ffe062, 0x120ba667,
    0x1219bdd1, 0x1226ff75, 0x1228645f, 0x1230b35c, 0x1236e674, 0x12410f1f, 0x127858b6, 0x12ca0ab2,
    0x13637409, 0x1367bfa9, 0x13a5cc5e, 0x13a98935, 0x13d59b25, 0x1411699b, 0x14173894, 0x14192177,
    0x14203032, 0x153420dd, 0x15cf593f, 0x15ffe033, 0x1602474a, 0x162b2359, 0x162d7464, 0x16622163,
    0x1667210f, 0x16ce2cd3, 0x172cd93e, 0x173a07d0, 0x17d99477, 0x17dde1d1, 0x17ee12ed, 0x1800d79f,
    0x181419ba, 0x183e77bf, 0x18442b6a, 0x187b7a51, 0x18892f1d, 0x189240f0, 0x18a4e2da, 0x1945f670,
    0x194f61c8, 0x19933c6f, 0x19e2c99d, 0x1a86cf38, 0x1a92eb40, 0x1aba871e, 0x1ac198b9, 0x1ac925a6,
    0x1b222370, 0x1b859fcc, 0x1c0163bd, 0x1c183f80, 0x1c9b0657, 0x1d01504d, 0x1d271460, 0x1d37501f,
    0x1d82c134, 0x1d914c84, 0x1da3cadc, 0x1dc537af, 0x1e09e1a9, 0x1e347849, 0x1e55263e, 0x1edf1574,
    0x1ee08506, 0x1f3041d1, 0x1f3b5f26, 0x1f5380d9, 0x1f677b2a, 0x1f769a35, 0x1f94180f, 0x1f9abf3e,
    0x1f9f298f, 0x1fa03c14, 0x1fdf6441, 0x20898a0c, 0x20cff639, 0x20dea12a, 0x2142b9ce, 0x2144f97e,
    0x2155789d, 0x21b2aaca, 0x22203b5e, 0x22542ba8, 0x22810671, 0x228ff042, 0x23132a3f, 0x232ac1b7,
    0x233f076f, 0x23e9789e, 0x241b2a9f, 0x243608f8, 0x246e7853, 0x248a7939, 0x24d2b2fb, 0x2520ef4f,
    0x252ff602, 0x2531c005, 0x25320754, 0x255f41a7, 0x25ac4d3a, 0x25c0e2a2, 0x25c27519, 0x25d0098f,
    0x262b5d77, 0x2657242b, 0x26613a51, 0x267fe7d7, 0x26a20120, 0x26a92876, 0x26cc0e90, 0x26ea62eb,
    0x2716175c, 0x27565139, 0x279e7bd2, 0x27a44249, 0x27d8e0cb, 0x27ecd901, 0x28aa280c, 0x28c642ed,
    0x28e997cf, 0x290b8263, 0x292bc3e6, 0x292d1545, 0x29358266, 0x29b4f21c, 0x2a186a48, 0x2a67555c,
    0x2a67b024, 0x2a7e09bc, 0x2aec6260, 0x2b8123a5, 0x2b973089, 0x2c1c163f, 0x2c399601, 0x2cb70287,
    0x2cedf68f, 0x2cf069d0, 0x2d11f303, 0x2da8c341, 0x2db1a682, 0x2db765e2, 0x2de4c016, 0x2e754af5,
    0x2e8c7ea1, 0x2e8dc7af, 0x2ebe6243, 0x2f47f124, 0x2f4ffabc, 0x2f51588f, 0x2f843bbd, 0x2f99c3cb,
    0x2fa8e288, 0x30198356, 0x3026d95c, 0x3079523a, 0x30b905e5, 0x30cd1f85, 0x30d23dc2, 0x3106ef2a,
    0x3120359f, 0x315046aa, 0x3154a02f, 0x318246da, 0x31b01718, 0x31be91c8, 0x31bfe9db, 0x31d132e2,
    0x31ecc0bf, 0x31fa4d02, 0x32894336, 0x3295e63e, 0x32d22832, 0x32e6819a, 0x33681af1, 0x338db07f,
    0x33a923e6, 0x33ebb83b, 0x34691c46, 0x346e8945, 0x34c59476, 0x35002534, 0x3511f646, 0x35579e4f,
    0x35b8fa67, 0x35eaf82b, 0x3610bfe5, 0x36613af3, 0x36808bc4, 0x36a2fa33, 0x36dba32b, 0x37169df2,
    0x3717d319, 0x37209f9b, 0x3723d54e, 0x3750ec36, 0x37853e54, 0x3798a312, 0x37adb9f6, 0x37def16a,
    0x37f09a19, 0x3807d101, 0x3832829d, 0x38d8fe5e, 0x38e2b303, 0x38e53d30, 0x38ffe584, 0x3a195863,
    0x3a64fe4d, 0x3aa6d78e, 0x3aae437a, 0x3b26c5cf, 0x3bb4e588, 0x3bbd886c, 0x3c1fb5c1, 0x3c57d9b0,
    0x3c93ae13, 0x3c9ad0a5, 0x3d136994, 0x3d198f2c, 0x3d870f7b, 0x3dc302ff, 0x3dc6a0d8, 0x3e3de923,
    0x3e425cec, 0x3e4c9ef3, 0x3eddfaa9, 0x3f68bb41, 0x3f6e1382, 0x3f76cdf1, 0x3fbd0b3e, 0x3fdc09d4,
    0x3fdd1252, 0x406f55f2, 0x40761adf, 0x40b27c00, 0x40b2bbfd, 0x40b68d77, 0x40bc51c7, 0x40d45e5e,
    0x41c4c6a3, 0x41e10276, 0x42482137, 0x42721e6c, 0x4285aa87, 0x429e714c, 0x42a0fcb5, 0x42aeb8f3,
    0x431d7079, 0x433c5806, 0x433def14, 0x438fff43, 0x43ce1f24, 0x43d0576f, 0x444dd415, 0x4463d036,
    0x447c7811, 0x4480b4fe, 0x44907765, 0x44eefb21, 0x4502c7f3, 0x4522bb07, 0x458320e0, 0x458f2ed2,
    0x45c9b6e9, 0x45e0c23b, 0x46715048, 0x46d54a78, 0x46e90d38, 0x4744585d, 0x475cf8e1, 0x47889b6a,
    0x479d7896, 0x483baf12, 0x4849cec4, 0x486cd422, 0x487dd316, 0x489a5671, 0x48a24d60, 0x48c675f7,
    0x4941cf4b, 0x495a1795, 0x4986a377, 0x49c06a30, 0x4a39f235, 0x4a78550e, 0x4a8ba002, 0x4ac9d922,
    0x4ae2535e, 0x4b4d3d2d, 0x4b9ccf75, 0x4bb4c9c9, 0x4bc7c81a, 0x4bd0c988, 0x4bd1437f, 0x4be1d184,
    0x4bf92434, 0x4c05d412, 0x4c8e2dfd, 0x4cc75906, 0x4cc97246, 0x4ce6c2e0, 0x4cfdf78c, 0x4d8a3ff0,
    0x4d8a48fb, 0x4dde4dcd, 0x4deb6dc5, 0x4e52239c, 0x4e5b63f3, 0x4e935827, 0x4ed5ef9b, 0x4ee3f794,
    0x4f013e0c, 0x4f15d849, 0x4f293163, 0x4f35e99c, 0x4f72cd3e, 0x4faff9d0, 0x4fc8af2d, 0x500463d4,
    0x50202475, 0x5048580a, 0x504bc2be, 0x51441772, 0x5170353f, 0x51cb585f, 0x51e21e96, 0x524a71f7,
    0x52574a2e, 0x5270ffb3, 0x529850df, 0x52e147b9, 0x530b5f54, 0x530bebfa, 0x53144cf3, 0x533f3598,
    0x536e705f, 0x537e3910, 0x539307de, 0x53d55eef, 0x54089fab, 0x54113b92, 0x54a42be4, 0x54d3539c,
    0x5511c7de, 0x5546865e, 0x556959e2, 0x55c15296, 0x5606ac90, 0x560d8138, 0x569c9389, 0x56d96350,
    0x56f397c4, 0x56fff0c0, 0x570fd826, 0x572794ae, 0x5728a093, 0x5782bd1d, 0x57d5367d, 0x580b64ab,
    0x58bb3168, 0x58c73c25, 0x58cfd5f1, 0x58de2772, 0x592b041e, 0x5935f483, 0x593a37da, 0x599512ee,
    0x59bb7a0c, 0x59c01024, 0x59d38c05, 0x59fecfec, 0x5a0598af, 0x5a1e48c1, 0x5a259a23, 0x5a520a49,
    0x5a689474, 0x5a6f6276, 0x5a82f544, 0x5b115208, 0x5b2c141f, 0x5b6b8e5c, 0x5bbca378, 0x5bd6255e,
    0x5bde3bd1, 0x5c06606e, 0x5c26267c, 0x5c56b813, 0x5cd66585, 0x5d0ea08e, 0x5d31970a, 0x5d3b5c88,
    0x5d3e18c7, 0x5d57c6f0, 0x5d7b8dba, 0x5d7cc22a, 0x5d889afb, 0x5dd42bca, 0x5e476957, 0x5e85cc54,
    0x5f82ea1c, 0x5faa6695, 0x60613d08, 0x60c89886, 0x60e27fc2, 0x612308e9, 0x6146db4e, 0x61b74bec,
    0x61f180c5, 0x61f3fc9b, 0x62896a21, 0x62ac3faf, 0x62db791c, 0x633195f9, 0x633435a8, 0x6353cef7,
    0x6373a42c, 0x63d7c6ab, 0x63facfe7, 0x6414c806, 0x643a93b6, 0x647939bb, 0x64bd112d, 0x64fda4d7,
    0x64fff824, 0x656d98f0, 0x6612a056, 0x6657b9d8, 0x6685455e, 0x66b31c7b, 0x66d9020f, 0x66e09026,
    0x6715de6e, 0x6742b93e, 0x675e9367, 0x67be4f91, 0x67c42259, 0x6822d89c, 0x6834f5db, 0x687cc38f,
    0x688c5828, 0x68ab8279, 0x68d86bcb, 0x69146383, 0x69574009, 0x697defdf, 0x69ae25fc, 0x69cd3367,
    0x6a0092e7, 0x6a2e4fd5, 0x6abadce2, 0x6abaf1f8, 0x6addbdac, 0x6b2a49a2, 0x6b4ba407, 0x6b5528e8,
    0x6b77b711, 0x6ba24d2e, 0x6bf8cf20, 0x6bf96e13, 0x6bfc8b1c, 0x6c403ff8, 0x6c546d93, 0x6c618e39,
    0x6ce78400, 0x6d339b9a, 0x6d5c4fbb, 0x6d732a25, 0x6e06f194, 0x6e082a3c, 0x6e28ef8b, 0x6e3dc8de,
    0x6e91c611, 0x6e9fc29f, 0x6ee0fb2b, 0x6f0f5329, 0x6f1274ed, 0x6f634ec7, 0x6fc96644, 0x6fee9305,
    0x6ff5ec59, 0x7092bc86, 0x709af136, 0x70ab9724, 0x70b1f4e1, 0x70fd9283, 0x71329280, 0x714b676f,
    0x718edd4d, 0x71e6d529, 0x72318c2f, 0x72c3cd33, 0x72ca8b6c, 0x72dd3929, 0x74633f5a, 0x74962df3,
    0x74ca1ac0, 0x74d94e0b, 0x751626e3, 0x7528216b, 0x7540225a, 0x754af74f, 0x757d6e7d, 0x7596f080,
    0x7625ff9e, 0x76298339, 0x764abb10, 0x768be356, 0x76c2c559, 0x76ce6444, 0x7707587c, 0x7756e1f2,
    0x7763f150, 0x77af2c39, 0x77b68886, 0x77c5f9fb, 0x783e6d3f, 0x7841e58b, 0x7844d12e, 0x78e8ad72,
    0x796c4fa1, 0x796ff4fc, 0x7973ed20, 0x7998c337, 0x7a06e7dc, 0x7a4a3b5f, 0x7b2a57ab, 0x7b70dc1d,
    0x7b7f910c, 0x7b8096c3, 0x7bd35446, 0x7c44cbfe, 0x7c68c733, 0x7c98a34c, 0x7ca2d3bd, 0x7ca86f86,
    0x7cf1d9e4, 0x7d0f3772, 0x7d668833, 0x7d75d806, 0x7d965929, 0x7d969391, 0x7dbe8ecc, 0x7e55fbf3,
    0x7e56aaf5, 0x7e772904, 0x7e87bf34, 0x7ea5d2fd, 0x7f183f26, 0x7f657a3a, 0x7f67551b, 0x7f9f54f7,
    0x7fd2f9c1, 0x7ff7e27d, 0x7ffae596, 0x80844c0a, 0x80951c00, 0x809a61d8, 0x80a231d5, 0x80c8b505,
    0x81271cf2, 0x816059f9, 0x819bdc03, 0x81db0eae, 0x81e77636, 0x81ee8375, 0x81f1277b, 0x8207de4b,
    0x82254b3b, 0x823cf624, 0x82548d68, 0x8269ae1f, 0x82813838, 0x82ae79d8, 0x83029ff5, 0x8308868b,
    0x8346535e, 0x83649501, 0x8395560c, 0x83b06d09, 0x83c9fb4a, 0x83ecca07, 0x84283d09, 0x8434c82c,
    0x8437438d, 0x84511fe8, 0x845aa8fc, 0x8478471b, 0x847b2e54, 0x84de037b, 0x85389958, 0x857a1cdb,
    0x85dd58d7, 0x86ac3b17, 0x86b05647, 0x86d940cb, 0x86f728f4, 0x86fc237f, 0x86fd65cd, 0x8732269c,
    0x8736ac6a, 0x87c66ee5, 0x881fa961, 0x8834e343, 0x8872682e, 0x888bc089, 0x889f460c, 0x88c306d9,
    0x88f3ba7d, 0x89288286, 0x89331ecb, 0x895bd04f, 0x89ba9e89, 0x89e56688, 0x89e95bd9, 0x8a246859,
    0x8a2639f6, 0x8a926ab5, 0x8a95eecb, 0x8aa98812, 0x8abfda23, 0x8ae3ab5f, 0x8af750b0, 0x8af80f09,
    0x8b5738a8, 0x8b74d71b, 0x8b88fde2, 0x8b968fdf, 0x8b9b4581, 0x8ba64dc3, 0x8c378a6e, 0x8c3ee7bd,
    0x8c41cace, 0x8d12f9dc, 0x8d42f00c, 0x8dd08d22, 0x8e1885d3, 0x8e213343, 0x8e28ae64, 0x8e7c7264,
    0x8e9479aa, 0x8eb0c7e6, 0x8ebdfd9c, 0x8f1f6d93, 0x8f2de26a, 0x8f85e23e, 0x8f96afe7, 0x8fcab901,
    0x8fcaf5a8, 0x8fcddc58, 0x8ff40f9f, 0x900b674c, 0x9022ecfc, 0x90338bf4, 0x903c8a40, 0x906c6ce2,
    0x90f3dea3, 0x919d3537, 0x91b236f9, 0x91f2d40a, 0x91f50efa, 0x9296cef7, 0x92bb08fc, 0x92e6a753,
    0x931e77b3, 0x932121c5, 0x93c562d1, 0x93f617e4, 0x9487b0dd, 0x9488bdd0, 0x94c0b6c3, 0x94df6e26,
    0x94e2b14e, 0x9519dc7d, 0x951a7d36, 0x952763d0, 0x952a6973, 0x954384ba, 0x9588eee4, 0x95cddeab,
    0x95ce893a, 0x95d43336, 0x962259c8, 0x966d3385, 0x96c3efbc, 0x96efee34, 0x970cb91f, 0x9737466e,
    0x975e41e0, 0x976b42f8, 0x977ff775, 0x979862c3, 0x97db1edd, 0x985e4d39, 0x98846aae, 0x98d6784e,
    0x98d8faa4, 0x991da57f, 0x99214f37, 0x992466d5, 0x9949a996, 0x9951c9aa, 0x9a13c276, 0x9a4c914b,
    0x9a50e29f, 0x9a5d6be5, 0x9a6fe2c6, 0x9ab1b2c6, 0x9ab46316, 0x9abb8662, 0x9ae2ea7f, 0x9af51a05,
    0x9b090a49, 0x9b4987aa, 0x9b538f36, 0x9bb3431d, 0x9bf734a4, 0x9c07bbfa, 0x9c45e5e6, 0x9c4b8901,
    0x9c4bfa5e, 0x9c85c4e6, 0x9cad85f6, 0x9cafcf11, 0x9cc9278c, 0x9cf0110b, 0x9d175f65, 0x9d7266b2,
    0x9de6b920, 0x9e055bd0, 0x9e4cc8c8, 0x9e680daf, 0x9e69592d, 0x9e6a1779, 0x9ed0e8eb, 0x9ee271eb,
    0x9efb58a1, 0x9f0f515e, 0x9f4e1e0b, 0x9f5199f6, 0x9fe834f1, 0x9ff8af44, 0x9ffa56bf, 0xa019461a,
    0xa039a0e5, 0xa04ecc69, 0xa07795df, 0xa091e32c, 0xa0be23b5, 0xa0d1894a, 0xa224c2e2, 0xa229717d,
    0xa2311e45, 0xa24b72ea, 0xa27364ef, 0xa27671a5, 0xa28aaea5, 0xa2d2dfbd, 0xa2e62d37, 0xa2f514e1,
    0xa344537c, 0xa3f81de3, 0xa44623b5, 0xa4708792, 0xa492319a, 0xa4bdd8ed, 0xa4d5e985, 0xa5826d46,
    0xa5a16f98, 0xa5a78dab, 0xa5dd3b19, 0xa61a5fa1, 0xa61e352c, 0xa64c6129, 0xa6a7c06f, 0xa6ae0e02,
    0xa6c4a1fe, 0xa6d41ede, 0xa6e79cfe, 0xa70d96de, 0xa7125249, 0xa71428b1, 0xa719b3fa, 0xa736d505,
    0xa7573fc8, 0xa75cba32, 0xa7729d22, 0xa7859007, 0xa79bdf6e, 0xa7caf1ba, 0xa7f4d116, 0xa821856f,
    0xa82526d1, 0xa872ef8b, 0xa8e17645, 0xa9893b03, 0xa9978194, 0xaa39b260, 0xaa435564, 0xaa4c0d79,
    0xaa79ea3e, 0xaa7a252b, 0xaa99ce8f, 0xab0406ce, 0xab6905d4, 0xab898666, 0xabb07624, 0xabbdc17e,
    0xabecddc8, 0xac244368, 0xac50ef93, 0xac6c7d5d, 0xacb447fe, 0xad2d0214, 0xad33ae05, 0xad40cdd0,
    0xada2ba5f, 0xada95c72, 0xae239d6a, 0xae896ef8, 0xaed5a071, 0xaef898a4, 0xaf04a10d, 0xaf6d7e70,
    0xaf866e2d, 0xaf8ad394, 0xaf996016, 0xafdf3b24, 0xb0662dc3, 0xb069751d, 0xb1599cfc, 0xb18fd0c8,
    0xb1ad206c, 0xb1f5924f, 0xb1f85e5b, 0xb2489267, 0xb256768b, 0xb2599e37, 0xb2789163, 0xb2ccb7d9,
    0xb3003e52, 0xb304ec67, 0xb320227d, 0xb35a9606, 0xb390b9a1, 0xb3b66933, 0xb3fed76e, 0xb40e45bd,
    0xb41e771a, 0xb439e524, 0xb47392d6, 0xb480ac5a, 0xb48198a6, 0xb4a6907d, 0xb4f212e4, 0xb543dfbf,
    0xb5555dcb, 0xb561918a, 0xb580039f, 0xb589c22e, 0xb596207c, 0xb598e051, 0xb5d56656, 0xb5df98d4,
    0xb5e275f5, 0xb640b1fc, 0xb6507806, 0xb671ab2f, 0xb6aea286, 0xb6b609d6, 0xb6bbfb20, 0xb6cd3060,
    0xb6e06660, 0xb6e36abe, 0xb6ef6a66, 0xb729a34f, 0xb7316ded, 0xb744be45, 0xb74f9edb, 0xb7543128,
    0xb76de95b, 0xb783f0cf, 0xb78f4720, 0xb7b1a1a3, 0xb7eaf7b5, 0xb8404574, 0xb849b878, 0xb8537b4f,
    0xb8cd47d5, 0xb8cdb81e, 0xb91ae75d, 0xb93f9c14, 0xb9676345, 0xb9f4dbfc, 0xba0cfc07, 0xba4be124,
    0xba5140a8, 0xba7469af, 0xba7eb970, 0xbaa38b4f, 0xbadacddf, 0xbb04ef49, 0xbb155f09, 0xbb4229cb,
    0xbb978821, 0xbbacef14, 0xbbd838dd, 0xbbee80be, 0xbbfed558, 0xbc36c19a, 0xbca10113, 0xbcb960f0,
    0xbcdb8e4b, 0xbcf9f69d, 0xbd3c41cf, 0xbd479de9, 0xbd58a7bc, 0xbd71b9ec, 0xbd8c34a9, 0xbd94ff4a,
    0xbdbd120c, 0xbe36da8a, 0xbebe4aea, 0xbee02e0f, 0xbef273ec, 0xbf91b281, 0xc01f4972, 0xc02ab6a5,
    0xc02bb8f6, 0xc0582a77, 0xc07172fd, 0xc0ab3205, 0xc15abd86, 0xc2055349, 0xc24c9952, 0xc261faa6,
    0xc2db7ff4, 0xc31acb32, 0xc3948923, 0xc3d9566e, 0xc3f0ab9e, 0xc42ebb7e, 0xc45f5421, 0xc4890a4d,
    0xc49041fe, 0xc4a8dab1, 0xc4f93a4d, 0xc508b954, 0xc531359b, 0xc5662c10, 0xc5e022bb, 0xc622ae00,
    0xc649535d, 0xc6655cfc, 0xc681d9b3, 0xc684c8a9, 0xc6ac0bcd, 0xc70d2cd3, 0xc713ec23, 0xc75be923,
    0xc76ab496, 0xc794ba0b, 0xc7bdaf80, 0xc7f23ea4, 0xc7fe25e5, 0xc808916f, 0xc8425bb7, 0xc8aa8271,
    0xc8f73ffb, 0xc920928a, 0xc935867b, 0xc9a39f9e, 0xc9f22cd9, 0xc9fb2fd7, 0xca34f097, 0xca7298dc,
    0xca9284e5, 0xcabc5f93, 0xcabf845b, 0xcb4114f9, 0xcb52831d, 0xcb992407, 0xcba0f573, 0xcba3366a,
    0xcc27d363, 0xcc39b4be, 0xcc60c527, 0xcc929223, 0xccc1f993, 0xccd59608, 0xcd04e20a, 0xcd710c4b,
    0xcda3815c, 0xcdb193bd, 0xce195c5a, 0xce1cbb7f, 0xce92e96d, 0xce943359, 0xcee01668, 0xcef0594f,
    0xcf1e0c2e, 0xcf1eae61, 0xcf43a3ab, 0xcfc8f206, 0xcfe00126, 0xcff0e606, 0xd00c5f5b, 0xd013761e,
    0xd04ff3d6, 0xd0738923, 0xd073f7af, 0xd076b437, 0xd14d53d5, 0xd154b901, 0xd18b4aa3, 0xd1b0f8d9,
    0xd1ef5321, 0xd2138cfc, 0xd255de46, 0xd2721fea, 0xd2dad715, 0xd2e1c6b4, 0xd304af18, 0xd30999b2,
    0xd30b08cb, 0xd331b15f, 0xd33523e6, 0xd3e880a6, 0xd40ed9c8, 0xd439d830, 0xd4b35b70, 0xd4bfa755,
    0xd4f61fbf, 0xd4fbab32, 0xd5428771, 0xd560a77b, 0xd5724b8b, 0xd58d671a, 0xd58e2bb0, 0xd59927ac,
    0xd5cacc0d, 0xd61501a6, 0xd6479d5a, 0xd674d172, 0xd6806c89, 0xd68bc2da, 0xd6a6416c, 0xd6da89e7,
    0xd6e0e0a4, 0xd6e6d0df, 0xd7044aa5, 0xd71ad8ca, 0xd73b36b3, 0xd784d1f3, 0xd7c96bc0, 0xd7cd82d9,
    0xd7cdaa85, 0xd7f0ee24, 0xd820a85a, 0xd841e9cd, 0xd85f7891, 0xd8b485fc, 0xd8d58d7b, 0xd8f517bd,
    0xd91e135c, 0xd95775ca, 0xd95f3c3f, 0xd9e3c85c, 0xda7717ca, 0xdaad8c01, 0xdabd936b, 0xdac24e1d,
    0xdaca8d7f, 0xdb3e8830, 0xdb7893e9, 0xdb9a3a3d, 0xdbb620a7, 0xdbdc5cd2, 0xdc05729c, 0xdc29599a,
    0xdc33e16e, 0xdc3a62d2, 0xdc648a0f, 0xdc801c91, 0xdc82a0b8, 0xdc8493b0, 0xdc862c8c, 0xdc9b73ff,
    0xdcdc4ca3, 0xdcfbc9e0, 0xdd69b8f7, 0xdd7e1a82, 0xddbfdd0c, 0xddf74c2d, 0xde1da14b, 0xde35b75c,
    0xde6544e0, 0xde8c1911, 0xdf115b77, 0xdf48764e, 0xdf4cb168, 0xdf593bb9, 0xdf5cca29, 0xdf63b602,
    0xe037bd08, 0xe059e274, 0xe073e569, 0xe08b2a58, 0xe09c5fc4, 0xe0d8e883, 0xe0eca68c, 0xe1056a5c,
    0xe141bf70, 0xe1866cb6, 0xe1ce9cee, 0xe1e5b9e3, 0xe21d771f, 0xe23b7c62, 0xe24828f3, 0xe2abb64f,
    0xe2d063fd, 0xe2e00af6, 0xe2f5c7de, 0xe3206357, 0xe3d34600, 0xe3e02555, 0xe3f50a0d, 0xe3f873e0,
    0xe44dca40, 0xe48e04f7, 0xe52cb829, 0xe58f6b2f, 0xe59d4182, 0xe5afa18e, 0xe62dacfe, 0xe6317cde,
    0xe655d9bd, 0xe6672c8e, 0xe6bd8804, 0xe7126efa, 0xe71288c1, 0xe76796f3, 0xe79aa946, 0xe7d40b66,
    0xe7f52df6, 0xe7f92613, 0xe7fa9786, 0xe80edf36, 0xe834b6ed, 0xe84f38cc, 0xe870a0d4, 0xe8d8e017,
    0xe8e8f707, 0xe8ee7d00, 0xe927fa58, 0xe98750a7, 0xe9d341f7, 0xe9f27745, 0xea283943, 0xea38eca8,
    0xea7c5db9, 0xeb00c16e, 0xeb3e4c29, 0xeb46a863, 0xeb95aac1, 0xebd4364a, 0xebf98d02, 0xec8fc977,
    0xece6b9c5, 0xed28986b, 0xed4a7f5d, 0xed80f329, 0xed8b3754, 0xed9d6cf6, 0xedd8f528, 0xedda4d66,
    0xedf2047c, 0xee0eb92e, 0xee1a102a, 0xee21c1f7, 0xee56658b, 0xeebdebd9, 0xef07eda4, 0xef1d4db8,
    0xef31e5e6, 0xef3eb48d, 0xef865654, 0xefbd31b1, 0xefdcd320, 0xefed7ea4, 0xf0758d83, 0xf0d351a7,
    0xf0dc3ca1, 0xf10a5596, 0xf13da91b, 0xf14a1e41, 0xf15e9dd4, 0xf19b9d2a, 0xf1ce8aa1, 0xf1e4f2ed,
    0xf1ff0bf0, 0xf22aae5d, 0xf26f2b09, 0xf2a18b26, 0xf2ad9bf3, 0xf35516ac, 0xf3ab2710, 0xf3bf0570,
    0xf3d216a8, 0xf403b061, 0xf4191aa7, 0xf425b081, 0xf4955e82, 0xf4cd9476, 0xf4d44539, 0xf501009b,
    0xf5075245, 0xf5a6fb37, 0xf5b308a5, 0xf60a90ca, 0xf6586229, 0xf65a0ac5, 0xf67615c4, 0xf687d5c9,
    0xf693ad0b, 0xf6a82729, 0xf6c8ceb6, 0xf70dcee9, 0xf715b2a2, 0xf775da76, 0xf77e9ebf, 0xf7943450,
    0xf7b48006, 0xf82ab724, 0xf8438044, 0xf8634147, 0xf87ce35b, 0xf8fbf8fa, 0xf905d89d, 0xf925a5dc,
    0xf928dc4d, 0xf950a0a7, 0xf9537561, 0xf976bce7, 0xf9b86540, 0xf9f785b8, 0xfa21d86c, 0xfa4a75c3,
    0xfab7cbfe, 0xfb2db8ea, 0xfb510192, 0xfb574807, 0xfb760995, 0xfbb14389, 0xfbc0074e, 0xfbcbc2f8,
    0xfbd43181, 0xfbe2c98c, 0xfc061e36, 0xfc27762e, 0xfc3bb67d, 0xfc3c0cef, 0xfc79c26e, 0xfc9c9875,
    0xfcc36417, 0xfd5a0486, 0xfd64037a, 0xfdef4553, 0xfe040188, 0xfe3bfd58, 0xfe3fd448, 0xfe9a050a,
    0xfeb20fe4, 0xfee9f170, 0xff1d62fa, 0xff28e1db, 0xff9b641e,
];

// IN A TEST BUILD the language a test sets is its own thread's (every test runs on a thread of its own): one test goes through all
// the languages and loads every locale file, which takes long enough that tests comparing Turkish texts on other threads failed
// now and then in a full run (two different ones in two runs on 2026-11-14, each fine alone). A thread that set nothing reads
// the process's value, which no test changes any more, so it stays Turkish. (The number-format words in rf-core are still one
// value for the process.)
#[cfg(test)]
thread_local! {
    static TEST_ACTIVE: std::cell::Cell<Option<u16>> = const { std::cell::Cell::new(None) };
    static TEST_SCOPE: std::cell::Cell<Option<u8>> = const { std::cell::Cell::new(None) };
}

/// Sets the UI language (resolving `System`) and the number-format words in rf-core.
pub fn set(lang: Lang) {
    // the shared crates' own texts (errors of file operations and archives) go through the same translations (issue 1225)
    rf_core::tr::set_translator(t);
    rf_win::tr::set_translator(t);
    rf_archive::tr::set_translator(t);
    let l = lang.resolve();
    let code = match l {
        Lang::Tr | Lang::System => 0,
        Lang::En => 1,
        Lang::Other(i) => 2 + i,
    };
    #[cfg(test)]
    TEST_ACTIVE.set(Some(code));
    #[cfg(not(test))]
    ACTIVE.store(code, Ordering::Relaxed);
    rf_core::format::set_english(l != Lang::Tr);
    rf_core::format::set_relative_words(relative_words);
    // (the size names of the language, where it has its own: issue 283, "МБ instead of MB" in Russian)
    rf_core::format::set_units(match l {
        Lang::Other(_) => rf_core::format::units_for(l.code()),
        _ => None,
    });
}

/// The translation scope in force (Settings: `translation_scope`).
pub fn set_scope(scope: TranslationScope) {
    #[cfg(test)]
    TEST_SCOPE.set(Some(scope as u8));
    #[cfg(not(test))]
    SCOPE.store(scope as u8, Ordering::Relaxed);
}

fn scope() -> TranslationScope {
    #[cfg(test)]
    let code = TEST_SCOPE.get().unwrap_or_else(|| SCOPE.load(Ordering::Relaxed));
    #[cfg(not(test))]
    let code = SCOPE.load(Ordering::Relaxed);
    if code == 0 { TranslationScope::SettingsAndMenus } else { TranslationScope::Full }
}

/// The words of the relative times ("5 minutes ago") in the active language, for `rf-core` (which has no table of its own).
///
/// "Just now" is the Start panel's own text. The three counted ones are templates ("{n} min ago", "vor {n} Min.", "3 分钟前"),
/// because the place of the number differs: Turkish puts it first ("5 dakika önce"), German and Chinese do not. A language
/// that has not translated them falls back to English, as every other missing text does.
fn relative_words(kind: rf_core::format::Relative) -> &'static str {
    use rf_core::format::Relative;
    match kind {
        Relative::Now => t("Az önce"),
        Relative::Minute => ago_template("@ago_minute", "{n} dakika önce", "{n} min ago"),
        Relative::Hour => ago_template("@ago_hour", "{n} saat önce", "{n} h ago"),
        Relative::Day => ago_template("@ago_day", "{n} gün önce", "{n} d ago"),
    }
}

/// A relative time's template: the language's own ("@ago_minute"), else Turkish or English.
fn ago_template(key: &str, tr: &'static str, en: &'static str) -> &'static str {
    if is_tr() {
        return tr;
    }
    template(key).unwrap_or(en)
}

/// The active (resolved) language.
pub fn active() -> Lang {
    #[cfg(test)]
    let code = TEST_ACTIVE.get().unwrap_or_else(|| ACTIVE.load(Ordering::Relaxed));
    #[cfg(not(test))]
    let code = ACTIVE.load(Ordering::Relaxed);
    match code {
        0 => Lang::Tr,
        1 => Lang::En,
        n => Lang::Other(n - 2),
    }
}

pub fn is_tr() -> bool {
    active() == Lang::Tr
}

static EN: LazyLock<HashMap<&'static str, &'static str>> =
    LazyLock::new(|| crate::i18n_en::EN.iter().copied().collect());

/// Parsed locale files, each on first use. Texts are leaked once (a few hundred per language).
static TABLES: LazyLock<Vec<OnceLock<HashMap<u32, &'static str>>>> = LazyLock::new(|| LOCALES.iter().map(|_| OnceLock::new()).collect());

fn table(i: u16) -> Option<&'static HashMap<u32, &'static str>> {
    let cell = TABLES.get(i as usize)?;
    Some(cell.get_or_init(|| {
        let raw: HashMap<String, String> = serde_json::from_str(LOCALES[i as usize].1).unwrap_or_else(|e| {
            log::warn!("i18n: {} unreadable: {e}", LOCALES[i as usize].0);
            HashMap::new()
        });
        // A right-to-left language's texts are wrapped in the right-to-left isolate (U+2067 ... U+2069)
        // the way a right-to-left file name is (`rtl::display_text`): the toolkit then draws each text
        // right to left, with its letters joined, whatever the direction of the text around it. A text
        // whose first strong character is Latin ("git çalıştırılamadı" in Persian) stays as it is.
        let rtl = RTL.contains(&LOCALES[i as usize].0);
        raw.into_iter()
            .filter_map(|(k, v)| Some((u32::from_str_radix(&k, 16).ok()?, &*Box::leak(if rtl { crate::rtl::display_text(&v) } else { v }.into_boxed_str()))))
            .collect()
    }))
}

/// The English words of a text shown in the active language (a setting's name in Spanish: its English name), for a search that
/// finds things by the names people read in English issues, notes and changelogs (issue 381). `None` for English itself and for a
/// text no table has. A table per language from shown text to English, made once.
pub fn english_of(shown: &str) -> Option<&'static str> {
    static MAPS: LazyLock<parking_lot::Mutex<HashMap<u16, &'static HashMap<&'static str, &'static str>>>> =
        LazyLock::new(|| parking_lot::Mutex::new(HashMap::new()));
    let (lang, i) = match active() {
        Lang::En => return None,
        Lang::Tr | Lang::System => (u16::MAX, None),
        Lang::Other(i) => (i, Some(i)),
    };
    let map = *MAPS.lock().entry(lang).or_insert_with(|| {
        let mut m: HashMap<&'static str, &'static str> = HashMap::with_capacity(EN.len());
        for (&tr, &en) in EN.iter() {
            let local = match i {
                None => tr,
                Some(i) => table(i).and_then(|t| t.get(&key_id(tr)).copied()).unwrap_or(en),
            };
            m.entry(local).or_insert(en);
        }
        Box::leak(Box::new(m))
    });
    map.get(shown).copied().filter(|en| *en != shown)
}

/// The id of a key: FNV-1a 32 over its UTF-8 bytes (same as the tools in scripts/).
pub fn key_id(key: &str) -> u32 {
    key.bytes().fold(0x811C_9DC5u32, |h, b| (h ^ b as u32).wrapping_mul(0x0100_0193))
}

/// Whether `key` may come from the active language's table: in partial mode only
/// the Settings + menu texts may, the rest falls back to English.
fn in_scope(key: &str) -> bool {
    scope() == TranslationScope::Full
        || !PARTIAL.contains(&active().code())
        || SETTINGS_MENU_IDS.binary_search(&key_id(key)).is_ok()
}

/// Looks `key` up in the active non-Turkish language (None when missing).
fn lookup(key: &str) -> Option<&'static str> {
    match active() {
        Lang::Tr | Lang::System => None,
        Lang::En => EN.get(key).copied(),
        Lang::Other(i) => {
            if !in_scope(key) {
                return EN.get(key).copied();
            }
            table(i).and_then(|t| t.get(&key_id(key)).copied()).or_else(|| EN.get(key).copied())
        }
    }
}

/// Translates a Turkish literal. Missing entries fall back to English, then to the Turkish text.
pub fn t(tr: &'static str) -> &'static str {
    if is_tr() {
        return tr;
    }
    match lookup(tr) {
        Some(s) => s,
        None => {
            log::debug!("i18n: missing text for {tr:?}");
            tr
        }
    }
}

/// [`t`] for a tooltip with its key at the end ("Geri al  (Ctrl+Z)"): a language that has no entry for the whole text gets the
/// words translated on their own and the key as it is, instead of the Turkish text (issue 415: Undo and Redo's buttons said
/// "Geri al" in Polish).
pub fn t_tip(tr: &'static str) -> String {
    if is_tr() {
        return tr.to_string();
    }
    if let Some(s) = lookup(tr) {
        return s.to_string();
    }
    match tr.split_once("  (") {
        Some((words, key)) => format!("{}  ({key}", t(words)),
        None => t(tr).to_string(),
    }
}

/// Inline pair for the rare Turkish word that needs two different English translations
/// (e.g. "Açık" = "Light" theme vs "On" toggle). Other languages key it by the English text.
pub fn tx(tr: &'static str, en: &'static str) -> &'static str {
    match active() {
        Lang::Tr | Lang::System => tr,
        Lang::En => en,
        Lang::Other(i) => {
            let key = format!("en:{en}");
            if !in_scope(&key) {
                return en;
            }
            table(i).and_then(|t| t.get(&key_id(&key)).copied()).unwrap_or(en)
        }
    }
}

/// Translates a dynamic string that may be a known Turkish text (error messages from the
/// lower crates, group labels, built-in tag names...). `"Klasör bulunamadı: C:\x"` is handled by
/// translating the part before the first `": "`. Unknown strings are returned unchanged.
/// A text that ends with a code in brackets, "<text> (kod <number>)": the text and the number.
fn coded(s: &str) -> Option<(&str, &str)> {
    let (head, code) = s.strip_suffix(')')?.rsplit_once(" (kod ")?;
    (!head.is_empty() && !code.is_empty() && code.chars().all(|c| c.is_ascii_digit() || c == '-')).then_some((head, code))
}

pub fn td(s: &str) -> String {
    if is_tr() {
        return s.to_string();
    }
    if let Some(t) = lookup(s) {
        return t.to_string();
    }
    // "<text> (kod 87)": a text with a system code after it. The number makes the whole text one nobody listed, so it was shown in
    // Turkish in every language (issue 23, a user of the English interface, with a picture: "Listeleme hatası (kod 87)").
    if let Some((head, code)) = coded(s) {
        return format!("{} ({} {code})", lookup(head).unwrap_or(head), lookup("kod").unwrap_or("code"));
    }
    // "<what>: <why>", each part on its own: an FTP error is "InternetConnect: zaman aşımı", whose first part is a name and whose
    // second is listed (issue 376: the reason stayed Turkish in the English interface)
    if s.contains(": ") {
        let parts: Vec<&str> = s.split(": ").collect();
        if parts.iter().any(|p| lookup(p).is_some()) {
            return parts.iter().map(|p| lookup(p).unwrap_or(p)).collect::<Vec<_>>().join(": ");
        }
    }
    s.to_string()
}

/// A counted / templated text of a non-Turkish, non-English language ("@items_one"...).
fn template(key: &str) -> Option<&'static str> {
    match active() {
        Lang::Other(i) => {
            if !in_scope(key) {
                return None;
            }
            table(i).and_then(|t| t.get(&key_id(key)).copied())
        }
        _ => None,
    }
}

/// Percentage in the UI language's order: Turkish "%53", English "53%", French "53 %".
pub fn pct(v: f32) -> String {
    let v = format!("{v:.0}");
    match active() {
        Lang::Tr | Lang::System => format!("%{v}"),
        _ => template("@percent").unwrap_or("{v}%").replace("{v}", &v),
    }
}

fn counted(n: usize, tr: &str, one: &str, other: &str, en_one: &str, en_other: &str) -> String {
    match active() {
        Lang::Tr | Lang::System => tr.replace("{n}", &n.to_string()),
        _ => {
            let fallback = if n == 1 { en_one } else { en_other };
            template(if n == 1 { one } else { other }).unwrap_or(fallback).replace("{n}", &n.to_string())
        }
    }
}

/// "1 öğe" / "5 öğe" (Tr), "1 item" / "5 items" (En).
pub fn items(n: usize) -> String {
    counted(n, "{n} öğe", "@items_one", "@items_other", "{n} item", "{n} items")
}

/// "3 öğe seçildi" / "3 items selected".
pub fn items_selected(n: usize) -> String {
    counted(n, "{n} öğe seçildi", "@selected_one", "@selected_other", "{n} item selected", "{n} items selected")
}

#[macro_export]
macro_rules! t {
    ($s:literal) => {
        $crate::i18n::t($s)
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn en_keys_unique_and_nonempty() {
        let mut seen = std::collections::HashSet::new();
        for (tr, en) in crate::i18n_en::EN {
            assert!(seen.insert(*tr), "duplicate key {tr:?}");
            assert!(!en.is_empty(), "empty English for {tr:?}");
        }
        assert_eq!(EN.len(), crate::i18n_en::EN.len());
    }

    #[test]
    fn ids_match_the_tools() {
        // python: fnv1a32("Aranacak metin") in scripts → 29b4f21c
        assert_eq!(format!("{:08x}", key_id("Aranacak metin")), "29b4f21c");
    }

    #[test]
    fn codes_round_trip_and_windows_tags_match() {
        assert_eq!(Lang::from_code("tr"), Lang::Tr);
        assert_eq!(Lang::from_code("en"), Lang::En);
        assert_eq!(Lang::from_code("system"), Lang::System);
        assert_eq!(Lang::from_code("xx-YY"), Lang::System);
        assert_eq!(match_tag("tr-TR"), Lang::Tr);
        assert_eq!(match_tag("en-US"), Lang::En);
        for l in Lang::all() {
            assert_eq!(Lang::from_code(l.code()), l);
            assert!(!l.native_name().is_empty());
            assert!(!l.is_rtl() || l.code() == "fa-IR");
        }
        assert_eq!(match_tag("ar-SA"), Lang::En);
        if let Some(i) = LOCALES.iter().position(|l| l.0 == "fa-IR") {
            assert_eq!(match_tag("fa-IR"), Lang::Other(i as u16));
        }
        if let Some(i) = LOCALES.iter().position(|l| l.0 == "de-DE") {
            assert_eq!(match_tag("de-AT"), Lang::Other(i as u16));
        }
        if let Some(i) = LOCALES.iter().position(|l| l.0 == "zh-Hant") {
            assert_eq!(match_tag("zh-TW"), Lang::Other(i as u16));
        }
        if let Some(i) = LOCALES.iter().position(|l| l.0 == "es-419") {
            assert_eq!(match_tag("es-MX"), Lang::Other(i as u16));
        }
    }

    #[test]
    fn persian_is_partial_by_default() {
        let Some(i) = LOCALES.iter().position(|l| l.0 == "fa-IR") else { return };
        set(Lang::Other(i as u16));
        set_scope(TranslationScope::SettingsAndMenus);
        // a Settings text renders in Persian
        assert_eq!(t("Dil"), "زبان");
        // a file-list text falls back to English ("Bu klasör boş" is the empty-folder
        // message: it is not among the Settings + menu ids, and "Yeni klasör" would
        // not do here, it is the file menu's New folder)
        assert!(SETTINGS_MENU_IDS.binary_search(&key_id("Bu klasör boş")).is_err());
        assert_eq!(t("Bu klasör boş"), "This folder is empty");
        // full scope renders the file-list text in Persian
        set_scope(TranslationScope::Full);
        assert_eq!(t("Bu klasör boş"), "این پوشه خالی است");
        set(Lang::Tr);
        set_scope(TranslationScope::SettingsAndMenus);
    }

    #[test]
    fn turkish_is_identity_and_english_translates() {
        // One test mutates the global language; keep everything in it.
        set(Lang::Tr);
        for (tr, _) in crate::i18n_en::EN {
            assert_eq!(t(tr), *tr);
        }
        assert_eq!(items(1), "1 öğe");
        assert_eq!(pct(53.), "%53");
        set(Lang::En);
        assert_eq!(t("Yeni klasör"), "New folder");
        assert_eq!(items(1), "1 item");
        assert_eq!(items(3), "3 items");
        assert_eq!(items_selected(2), "2 items selected");
        assert_eq!(pct(53.), "53%");
        assert_eq!(td("Klasör bulunamadı: C:/x"), "Folder not found: C:/x");
        // a text with a system code after it is translated around its number
        assert_eq!(td("Listeleme hatası (kod 87)"), "Listing error (code 87)");
        // issue 376: every part of "<step>: <reason>" (FTP's errors), a name that is not listed kept as it is
        assert_eq!(td("FTP bağlantısı: zaman aşımı"), "FTP connection: timed out");
        assert_eq!(td("InternetConnect: zaman aşımı"), "InternetConnect: timed out");
        assert_eq!(td("FTP listeleme: bağlantı kesildi"), "FTP listing: the connection was lost");
        assert_eq!(td("Listeleme hatası (kod -5)"), "Listing error (code -5)");
        assert_eq!(td("bilinmeyen bir metin (kod 3)"), "bilinmeyen bir metin (code 3)", "a text nobody listed keeps its words");
        assert_eq!(td("rapor (kod yok).txt"), "rapor (kod yok).txt", "a file's name that only looks like it is left alone");
        assert_eq!(coded("Listeleme hatası (kod 87)"), Some(("Listeleme hatası", "87")));
        assert_eq!(coded("(kod 87)"), None);
        assert_eq!(coded("Listeleme hatası (kod )"), None);
        assert_eq!(td("kullanıcı dosyası.txt"), "kullanıcı dosyası.txt");
        assert_eq!(rf_core::format::size(1536), "1.50 KB");
        // the relative times of the file list follow the UI language, not just "Turkish or not"
        assert_eq!(relative_words(rf_core::format::Relative::Now), "Just now");
        assert_eq!(
            relative_words(rf_core::format::Relative::Minute),
            "{n} min ago"
        );
        assert_eq!(relative_words(rf_core::format::Relative::Day), "{n} d ago");
        // every locale file: readable, and a missing text falls back to English
        for i in 0..LOCALES.len() as u16 {
            set(Lang::Other(i));
            assert!(!table(i).unwrap().is_empty(), "{} is empty or unreadable", LOCALES[i as usize].0);
            assert!(!t("Yeni klasör").is_empty());
            assert!(items(5).contains('5'));
            // issue 381: a shown name leads to its English one (the settings search)
            let shown = t("Yeni klasör");
            assert!(shown == "New folder" || english_of(shown) == Some("New folder"), "{}: {shown}", LOCALES[i as usize].0);
            // every locale has the three counted relative times, and the number is in them
            for kind in [
                rf_core::format::Relative::Minute,
                rf_core::format::Relative::Hour,
                rf_core::format::Relative::Day,
            ] {
                let words = relative_words(kind);
                assert!(
                    words.contains("{n}"),
                    "{}: {words:?} has no number",
                    LOCALES[i as usize].0
                );
            }
        }
        if let Some(i) = LOCALES.iter().position(|l| l.0 == "zh-Hans") {
            set(Lang::Other(i as u16));
            assert_eq!(
                relative_words(rf_core::format::Relative::Minute),
                "{n} 分钟前"
            );
            assert_eq!(
                relative_words(rf_core::format::Relative::Hour),
                "{n} 小时前"
            );
            assert_eq!(relative_words(rf_core::format::Relative::Day), "{n} 天前");
        }
        set(Lang::Tr);
        assert_eq!(td("Listeleme hatası (kod 87)"), "Listeleme hatası (kod 87)", "Turkish is the text itself");
        assert_eq!(english_of("Yeni klasör"), Some("New folder"));
        assert_eq!(english_of("bambaşka bir metin"), None);
        assert_eq!(rf_core::format::size(1536), "1,50 KB");
        assert_eq!(relative_words(rf_core::format::Relative::Now), "Az önce");
        assert_eq!(
            relative_words(rf_core::format::Relative::Minute),
            "{n} dakika önce"
        );
    }
}
