//! Embeds the locale files (they stay in crates/rf-app/locales, where the translation scripts and contributors keep them).

fn main() {
    locales();
    partial_translation_keys();
}

/// `locales/<code>.json` (UI translations, `{"<id>": "text"}`) embedded in one contiguous
/// blob (`LOCALE_DATA` + `LOCALE_OFFSETS`), kept separate from `LOCALE_CODES` so
/// scanning language codes at start-up never faults unused compressed locales into RAM.
///
/// The ids stand once, in front (`LOCALE_IDS` of them, 4 bytes each): they are hashes, which do not compress, and every language
/// carried its own copy of them (1.2 MB of the 3.8 MB of translations). Behind them each language is one deflated run of texts in
/// the order of the ids, `\0` between them and `\u{1}` for a text it does not have. The order is that of the files, where related
/// texts stand together: it packs better than the sorted one.
fn locales() {
    use std::collections::HashMap;
    use std::io::Write as _;

    // (read when the script runs, not baked in when it is built: in a build folder shared by several checkouts of the repository,
    // a script built in one checkout ran for another and read the first one's locales, or a deleted folder)
    let dir = std::path::PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").expect("cargo sets CARGO_MANIFEST_DIR")).join("../rf-app/locales");
    println!("cargo:rerun-if-changed={}", dir.display());
    // A folder that cannot be read fails the build instead of embedding no translations: a quiet empty list built a program that
    // fell back to Turkish in every language, and the locale tests failed only on the machines whose build had hit it (2026-12-23).
    let entries = std::fs::read_dir(&dir).unwrap_or_else(|e| panic!("cannot read the locale folder {}: {e}", dir.display()));
    let mut found: Vec<(String, std::path::PathBuf)> = entries
        .map(|e| e.unwrap_or_else(|e| panic!("cannot read the locale folder {}: {e}", dir.display())).path())
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .filter_map(|p| {
            let code = p.file_stem()?.to_str()?.to_string();
            (!code.starts_with('_')).then_some((code, p))
        })
        .collect();
    found.sort();
    assert!(found.len() > 10, "only {} locale files in {}: the translations would be missing from the program", found.len(), dir.display());
    // Each file is watched by itself: a folder is only seen as changed when a file is added or removed, not when one's text changes
    // (on Windows a folder's time stays put then), so an edited translation was not embedded until something else rebuilt this crate.
    for (_, path) in &found {
        println!("cargo:rerun-if-changed={}", path.display());
    }
    // Store each locale deflated inside one contiguous `locales.bin`, separate from `LOCALE_CODES`.
    // Interleaving `("code", include_bytes!(...))` placed 5-byte codes between 80 KiB locale blobs, causing language lookup
    // to page in >1 MiB of unused locales on Linux; packed texts also remove startup JSON parsing and per-string leaks.
    let out_dir = std::path::PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let mut codes = String::from("const LOCALE_CODES: &[&str] = &[\n");
    let mut ids: Vec<u32> = Vec::new();
    let mut known = std::collections::HashSet::new();
    let mut tables: Vec<HashMap<u32, String>> = Vec::new();
    for (code, path) in &found {
        let json = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
        let texts = parse_locale_json(&json, path);
        for (id, val) in &texts {
            assert!(!val.contains(['\0', '\u{1}']), "{code}: {id:08x} holds a character the packing uses");
            if known.insert(*id) {
                ids.push(*id);
            }
        }
        tables.push(texts.into_iter().collect());
    }
    let mut blob: Vec<u8> = ids.iter().flat_map(|id| id.to_le_bytes()).collect();
    let mut offsets = vec![u32::try_from(blob.len()).expect("locales.bin fits u32")];
    for ((code, _), table) in found.iter().zip(&tables) {
        let mut raw = Vec::new();
        for (i, id) in ids.iter().enumerate() {
            if i > 0 {
                raw.push(0);
            }
            raw.extend_from_slice(table.get(id).map_or("\u{1}", String::as_str).as_bytes());
        }
        let mut enc = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::best());
        enc.write_all(&raw).expect("deflate a locale file");
        let packed = enc.finish().expect("deflate a locale file");
        blob.extend_from_slice(&packed);
        offsets.push(u32::try_from(blob.len()).expect("locales.bin fits u32"));
        codes += &format!("    {code:?},\n");
    }
    codes += "];\n";

    let data_path = out_dir.join("locales.bin");
    std::fs::write(&data_path, &blob).expect("write locales.bin");

    let mut out = codes;
    out += "const LOCALE_OFFSETS: &[u32] = &[";
    for (i, off) in offsets.iter().enumerate() {
        if i > 0 {
            out += ", ";
        }
        out += &off.to_string();
    }
    out += "];\n";
    out += &format!("const LOCALE_IDS: usize = {};\n", ids.len());
    out += &format!("static LOCALE_DATA: &[u8] = include_bytes!({:?});\n", data_path.display().to_string());
    let dest = out_dir.join("locales.rs");
    std::fs::write(dest, out).expect("write locales.rs");
}

/// Parses a flat `{"<hex-id>": "<text>", ...}` locale JSON file, in its order, without pulling serde_json into build-dependencies.
fn parse_locale_json(text: &str, path: &std::path::Path) -> Vec<(u32, String)> {
    let bytes = text.strip_prefix('\u{feff}').unwrap_or(text).as_bytes();
    let mut i = 0usize;
    let skip_ws = |i: &mut usize| {
        while *i < bytes.len() && matches!(bytes[*i], b' ' | b'\t' | b'\r' | b'\n') {
            *i += 1;
        }
    };
    let expect = |i: &mut usize, ch: u8| {
        skip_ws(i);
        assert!(*i < bytes.len() && bytes[*i] == ch, "{}: expected '{}' at byte {}", path.display(), ch as char, *i);
        *i += 1;
    };
    let mut map = Vec::new();
    expect(&mut i, b'{');
    skip_ws(&mut i);
    if i < bytes.len() && bytes[i] == b'}' {
        return map;
    }
    loop {
        skip_ws(&mut i);
        let key = parse_json_string(bytes, &mut i, path);
        expect(&mut i, b':');
        skip_ws(&mut i);
        let val = parse_json_string(bytes, &mut i, path);
        if let Ok(id) = u32::from_str_radix(&key, 16) {
            map.push((id, val));
        }
        skip_ws(&mut i);
        assert!(i < bytes.len(), "{}: unexpected end of file", path.display());
        match bytes[i] {
            b',' => i += 1,
            b'}' => {
                i += 1;
                break;
            }
            b => panic!("{}: unexpected byte '{}' at {}", path.display(), b as char, i),
        }
    }
    skip_ws(&mut i);
    assert_eq!(i, bytes.len(), "{}: trailing data after JSON object at byte {i}", path.display());
    map
}

fn parse_hex4(bytes: &[u8], i: &mut usize, path: &std::path::Path) -> u16 {
    assert!(*i + 4 <= bytes.len(), "{}: truncated \\u escape at byte {}", path.display(), *i);
    let s = std::str::from_utf8(&bytes[*i..*i + 4]).unwrap_or_else(|_| panic!("{}: invalid \\u escape at byte {}", path.display(), *i));
    let v = u16::from_str_radix(s, 16).unwrap_or_else(|_| panic!("{}: invalid hex {s:?} at byte {}", path.display(), *i));
    *i += 4;
    v
}

fn parse_json_string(bytes: &[u8], i: &mut usize, path: &std::path::Path) -> String {
    assert!(*i < bytes.len() && bytes[*i] == b'"', "{}: expected '\"' at byte {}", path.display(), *i);
    *i += 1;
    let mut out = Vec::new();
    while *i < bytes.len() {
        let start = *i;
        while *i < bytes.len() && bytes[*i] != b'"' && bytes[*i] != b'\\' {
            *i += 1;
        }
        out.extend_from_slice(&bytes[start..*i]);
        assert!(*i < bytes.len(), "{}: unterminated string", path.display());
        if bytes[*i] == b'"' {
            *i += 1;
            return String::from_utf8(out).unwrap_or_else(|e| panic!("{}: invalid UTF-8: {e}", path.display()));
        }
        *i += 1;
        assert!(*i < bytes.len(), "{}: truncated escape", path.display());
        let esc = bytes[*i];
        *i += 1;
        match esc {
            b'"' => out.push(b'"'),
            b'\\' => out.push(b'\\'),
            b'/' => out.push(b'/'),
            b'b' => out.push(0x08),
            b'f' => out.push(0x0C),
            b'n' => out.push(b'\n'),
            b'r' => out.push(b'\r'),
            b't' => out.push(b'\t'),
            b'u' => {
                let code = parse_hex4(bytes, i, path);
                let ch = if (0xD800..=0xDBFF).contains(&code) {
                    assert!(*i + 2 <= bytes.len() && bytes[*i] == b'\\' && bytes[*i + 1] == b'u', "{}: lone high surrogate at byte {}", path.display(), *i);
                    *i += 2;
                    let low = parse_hex4(bytes, i, path);
                    assert!((0xDC00..=0xDFFF).contains(&low), "{}: invalid low surrogate {low:#x}", path.display());
                    let cp = 0x10000 + (((code as u32) - 0xD800) << 10) + ((low as u32) - 0xDC00);
                    char::from_u32(cp).expect("valid surrogate pair")
                } else {
                    char::from_u32(code as u32).unwrap_or_else(|| panic!("{}: invalid unicode scalar {code:#x}", path.display()))
                };
                let mut buf = [0u8; 4];
                out.extend_from_slice(ch.encode_utf8(&mut buf).as_bytes());
            }
            b => panic!("{}: unknown escape '\\{}' at byte {}", path.display(), b as char, *i),
        }
    }
    panic!("{}: unterminated string", path.display());
}
/// Keys allowed to use Persian: only the twelve Settings sections (General, Appearance, Tabs, Files, Context menu,
/// Keyboard and mouse, Search, Dock and shell, DirectLook, Add-ons, Advanced, About) are Persian; the rest of the
/// app, menus included, stays English. These are the sources that build the Settings pages; adding a `t!` there
/// keeps the key in scope without changing the global locale source list. The list is built here, from the code,
/// so it never goes stale: a renamed or added text follows at once. A file that also holds other texts (Ferry's
/// dialogs and toasts) gives only its Settings page function, by name, so its other texts stay out of scope.
fn partial_translation_keys() {
    const SOURCES: &[&str] = &[
        "../rf-app/src/settings_view.rs",
        "../rf-app/src/settings_rows.rs",
        "../rf-app/src/settings.rs",
        "../rf-app/src/settings_transfer.rs",
        "../rf-app/src/settings_nav.rs",
        "../rf-app/src/settings_find.rs",
        "../rf-app/src/settings_related.rs",
        "../rf-app/src/settings_reset.rs",
        "../rf-app/src/dock_page.rs",
        "../rf-app/src/desktop_page.rs",
        "../rf-app/src/open_rules_page.rs",
        "../rf-app/src/addons_page.rs",
        "../rf-app/src/bench_view.rs",
        "../rf-app/src/keymap_editor.rs",
        "../rf-app/src/organizer/page.rs",
        "../rf-app/src/recycle_settings_view.rs",
        "../rf-app/src/settings_spec.rs",
        "../rf-app/src/settings_search.rs",
        "../rf-app/src/settings_risky.rs",
        "../rf-app/src/settings_overview.rs",
        "../rf-app/src/settings_keys.rs",
        "../rf-app/src/settings_changed.rs",
        "../rf-app/src/settings_cards.rs",
        "../rf-app/src/settings_bundle.rs",
    ];
    // (file, first function, next function): the Settings page in a file that also holds other texts.
    const SCOPES: &[(&str, &str, &str)] = &[
        ("../rf-app/src/ferry.rs", "pub(crate) fn page(", "pub(crate) fn page_seen("),
    ];
    // Keys that are not `t!(...)` call sites but reach `t()` through a variable: the Settings category and
    // sub-page names and blurbs in `settings_nav.rs` (`CATS`, `SUBS`, `shown_name`) and the page names in
    // `PAGES` (settings_view.rs) are translated with `t(label)` when the lists are drawn.
    const EXTRA_KEYS: &[&str] = &[
        "Akıcı kaydırma", "Ana Sayfa", "Ana Sayfa'nın bölümleri", "Animasyonlar, menüler, Dosya Gezgini görünümü, durum çubuğu",
        "Arama", "Arayüzün dili, tarih ve boyut biçimi", "Araç ve adres çubuğu", "Araç çubuğunun düğmeleri ve sırası, adres çubuğu",
        "Arşivler", "Arşivleri açma, sıkıştırma ve çıkarma", "Ayarları dışa ve içe aktarma, ayar dosyası", "Ayarları yedekle",
        "Açık ve koyu tema, arka plan, simge teması, yazı tipi", "Açılışta ne açılır, Windows ile başlatma, arka planda çalışma", "Başlangıç", "Başlat, arama, hava durumu",
        "Bölümler, sürücüler, klasör ağacı, satır yoğunluğu", "Davranış", "Dil ve bölge", "DirectLook",
        "DirectLook'u açma, penceresi ve davranışı", "Dock", "Dock ve kabuk", "Dock'u açma, boyutu, konumu, gizlenmesi, görünüşü",
        "Dock: alt ada", "Dock: orta ada", "Dock: sağ ada", "Dock: sol ada",
        "Dock: üst ada", "Dosya arama ve dizin", "Dosya düzenleyici", "Dosya türleri",
        "Dosyalar", "Dosyalar ve klasörler", "Düzen ve sıralama", "Düzenleyici, Git durumu",
        "Eklenti mağazası", "Eklentiler", "Eklentileri ve temaları kurma, kaldırma", "Etiketler",
        "Etiketlerin adları ve renkleri", "Eylemler", "Ferry", "Gelişmiş",
        "Geliştirici", "Genel", "Gizli öğeler, uzantılar, küçük resimler", "Görüntüleme",
        "Görünüm", "Günlük dosyası, önbellek, betikler", "Hakkında", "Hangi dosyaların önizleneceği",
        "Hangi dosyanın hangi programla açılacağı", "Her yerden arama: kısayolu, web araması, yer imleri", "HyperMouse", "HyperSearch",
        "Hız testi", "Kaydırma ve fare", "Kenar çubuğu", "Klasör boyutları",
        "Klasörlerde arama, hızlı arama dizini", "Klasörlere kısa adlar", "Klasörleri kurallarla düzenleme", "Klasörlerin toplam boyutu, ağ sürücüleri, Everything",
        "Klavye kısayolları, komut paleti", "Klavye ve fare", "Kopyalama ilerlemesi, bitince bildirim ve ses", "Kopyalama ve taşıma",
        "Kısayollar", "Masaüstü", "Menüdeki komutlar ve menünün davranışı", "Pencere",
        "Performans", "Performans bilgisi", "Resim zemini, videolar, metin", "Sayfa düzeni",
        "Sağ tık menüsü", "Sekmeler", "Sezonsal", "Silme onayı, Geri Dönüşüm Kutusu, yeniden adlandırma",
        "Silme ve adlandırma", "Sürükle-bırak, kopyalama hızı ve doğrulama", "Sürüm, güncellemeler, lisanslar", "Takma adlar",
        "Tanılama", "Tek tıklama, klasörde yazmak, seçim", "Tema ve renkler", "Tepsi, saat, takvim, bildirimler",
        "Uygulamalar, önizlemeler, simgeler", "Varsayılan dosya yöneticisi, Windows kabuğu, Aç / Kaydet", "Varsayılan düzen, sıralama, gruplama, sütunlar", "Windows ile bütünleşme",
        "Yakındaki cihazlara dosya gönderme", "Yeni sekme, son sekme kapanınca, sekme görünümü", "Yeri ve gösterdiği bilgiler", "Yönetici izinleri",
        "Yönetici izni gereken özellikler", "Yılbaşı gibi dönemlerin süsleri", "rustyfiles masaüstü ve simgeleri", "rustyfiles'ın hızını bu bilgisayarda ölçme",
        "Çift bölme", "Önizleme paneli", "Önizlenecek dosyalar", "İki bölme, yönü ve kapanınca ne olacağı",
        "İmleç hareket bulanıklığı, sallayınca büyüyen imleç", "İçerik", "İşlemler ve bildirimler",
            "Akıcı kaydırma, Ctrl+tekerlek, sıkıştırma",
        "Alt+Tab",
        "Animasyonlar, menüler, Dosya Gezgini görünümü, durum çubuğu, Windows simgeleri",
        "Araçlar",
        "Ayarları dışa ve içe aktarma, ayar dosyası, tümünü sıfırlama",
        "Aç ve Kaydet pencereleri",
        "Açık ve koyu tema, vurgu rengi, arka plan, simge teması",
        "Açılış ve arka plan",
        "Başlat menüsü, arama kutusu, Windows tuşu, hava durumu",
        "Başlat ve arama",
        "Boşlukla önizleme (DirectLook)",
        "Bulut hesapları sürücü olarak",
        "Cam ve saydamlık",
        "DirectLook'un gösterdikleri",
        "Diğer programların Aç, Kaydet ve klasör seçme pencereleri",
        "Dock tarzı, simgelerin boyutu ve büyümesi, köşeler, yazılar, hareket",
        "Dock ve masaüstü",
        "Dock'u açma, neleri üstlendiği, boyutu, yeri, gizlenmesi",
        "Dock'un görünüşü",
        "Dosya Gezgini'nin yerine",
        "Ekran alıntıları, çizim araçları, kendi ayarları",
        "En çok sorulan ayarlar, son değişiklikler ve özellikler",
        "Fare ve dokunmatik yüzey",
        "Genel bakış",
        "Gizlilik özeti",
        "Görev Yöneticisi yerine HyperTask, Ctrl+Shift+Esc",
        "Güncelleme denetimi, güncelleme kanalı, yenilikler",
        "Güncellemeler",
        "Günlük dosyası, bu bilgisayarda hız testi",
        "Hakkında ve yardım",
        "Her yerdeki kısayollar",
        "HyperGlass, Mica ve düz arka planlar; ekran görüntülerinde ne görünür",
        "HyperTask",
        "Hızlı kurulum, öneriler, yenilikler, kayıt klasörü",
        "Klasör ve pencere açma",
        "Klasörler, Win+E ve Dosya Gezgini rustyfiles'ta açılsın ya da Explorer kalsın",
        "Klasörlerde arama",
        "Klasörlerin toplam boyutu, üzerine gelince, önizlemede, Everything",
        "Klavye kısayolları, komut paleti, Total Commander tuşları",
        "Listede görünenler",
        "Resim zemini, videolar, metin, önizlenecek dosyalar",
        "Sekmeler ve pencereler",
        "Sistem",
        "Sürükle-bırak, kopyalama motoru, ilerleme ve bildirimler",
        "Sürüm, bağlantılar, lisanslar",
        "Süsler",
        "Tepsi simgeleri, ağ ve ses simgeleri, saat, takvim, bildirimler",
        "Tepsi, saat ve denetim merkezi",
        "Terminal, metin düzenleyici, kod düzenleyici, Git",
        "Tıklama ve seçme",
        "Uygulamalar",
        "Veri okuyan ya da gönderen her şey, bir bakışta",
        "Win+V, Win+., USB kısayolu, ekran alıntısı: rustyfiles'ın dışında da çalışan tuşlar",
        "Windows Arama dizini, rustyfiles'ın ad dizini, dizine alınan diskler ve klasörler",
        "Windows ile başlatma, pencere kapanınca arka planda çalışma",
        "Yardım ve ipuçları",
        "Yazı tipi, yazı boyutu ve ne kadar sık",
        "Yazı ve sıklık",
        "Yedekleme ve sıfırlama",
        "Yeni sekme mi yeni pencere mi, açılışta ne açılır",
        "Yılbaşı için kar ve buz",
        "hyperdownload",
        "hyperdrive",
        "hypersnip",
        "inalterm",
        "rustyfiles ve Windows",
        "rustyfiles'taki kısayollar",
        "rustyfiles'ın pencere değiştiricisi ya da Windows'unki",
        "rustyfiles'ın terminali olarak inalterm",
        "Çalışan ve sabitlenmiş uygulamalar, önizlemeler, HyperIsland",
        "Çizim yöntemi, küçük resim önbelleği",
        "Önizlemeler",
        "İndirme klasörü, kendi penceresi, tarayıcı eklentisi",
        "İzinler",
];

    fn ws(bytes: &[u8], mut i: usize) -> usize {
        while bytes.get(i).is_some_and(u8::is_ascii_whitespace) {
            i += 1;
        }
        i
    }

    /// Returns the exact Rust string-literal token and the byte after it.
    fn literal(text: &str, start: usize) -> Option<(String, usize)> {
        let bytes = text.as_bytes();
        if bytes.get(start) == Some(&b'"') {
            let mut i = start + 1;
            while i < bytes.len() {
                match bytes[i] {
                    b'\\' => i += 2,
                    b'"' => return Some((text[start..=i].to_string(), i + 1)),
                    _ => i += 1,
                }
            }
            return None;
        }
        if bytes.get(start) != Some(&b'r') {
            return None;
        }
        let mut quote = start + 1;
        while bytes.get(quote) == Some(&b'#') {
            quote += 1;
        }
        if bytes.get(quote) != Some(&b'"') {
            return None;
        }
        let hashes = quote - start - 1;
        let end = format!("\"{}", "#".repeat(hashes));
        let close = text[quote + 1..].find(&end)? + quote + 1 + end.len() - 1;
        Some((text[start..=close].to_string(), close + 1))
    }

    /// The first string literal of a macro call (`t!(...)`, `cmd!(...)`, `t_tip!(...)`).
    fn first_literal(text: &str, call: &str, keys: &mut std::collections::BTreeSet<String>) {
        let bytes = text.as_bytes();
        let mut from = 0;
        while let Some(at) = text[from..].find(call) {
            let pos = from + at;
            from = pos + call.len();
            if pos > 0 && (bytes[pos - 1].is_ascii_alphanumeric() || bytes[pos - 1] == b'_') {
                continue;
            }
            let mut i = ws(bytes, from);
            if bytes.get(i) != Some(&b'(') {
                continue;
            }
            i = ws(bytes, i + 1);
            if let Some((token, _)) = literal(text, i) {
                keys.insert(token);
            }
        }
    }

    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut keys = std::collections::BTreeSet::new();
    for key in EXTRA_KEYS {
        keys.insert(format!("{key:?}"));
    }
    let mut texts = Vec::new();
    for source in SOURCES {
        let path = root.join(source);
        println!("cargo:rerun-if-changed={}", path.display());
        texts.push(std::fs::read_to_string(&path).expect("read partial translation source"));
    }
    for &(source, start_marker, end_marker) in SCOPES {
        let path = root.join(source);
        println!("cargo:rerun-if-changed={}", path.display());
        let text = std::fs::read_to_string(&path).expect("read scoped partial translation source");
        let start = text.find(start_marker).expect("partial translation scope start") + start_marker.len();
        let end = if end_marker.is_empty() {
            text.len()
        } else {
            text[start..].find(end_marker).map(|offset| start + offset).expect("partial translation scope end")
        };
        texts.push(text[start..end].to_string());
    }

    for text in texts {
        let bytes = text.as_bytes();

        first_literal(&text, "t!", &mut keys);
        first_literal(&text, "cmd!", &mut keys);
        first_literal(&text, "t_tip!", &mut keys);

        // Inline translation pairs are keyed as `en:<English>`, just as in i18n.rs.
        let mut from = 0;
        while let Some(at) = text[from..].find("tx(") {
            let pos = from + at;
            from = pos + 3;
            if pos > 0 && (bytes[pos - 1].is_ascii_alphanumeric() || bytes[pos - 1] == b'_') {
                continue;
            }
            let i = ws(bytes, from);
            let Some((_, after_tr)) = literal(&text, i) else { continue };
            let comma = ws(bytes, after_tr);
            if bytes.get(comma) != Some(&b',') {
                continue;
            }
            let en = ws(bytes, comma + 1);
            if let Some((token, _)) = literal(&text, en) {
                keys.insert(format!("concat!(\"en:\", {token})"));
            }
        }
    }

    let mut out = String::from("pub const PARTIAL_TRANSLATION_KEYS: &[&str] = &[\n");
    for key in keys {
        out += &format!("    {key},\n");
    }
    out += "];\n";
    let dest = std::path::Path::new(&std::env::var("OUT_DIR").unwrap()).join("partial_translation_keys.rs");
    std::fs::write(dest, out).expect("write partial translation keys");
}

