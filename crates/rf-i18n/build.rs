//! Embeds the locale files (they stay in crates/rf-app/locales, where the translation scripts and contributors keep them).

fn main() {
    locales();
    partial_translation_keys();
}

/// `locales/<code>.json` (UI translations, `{"<id>": "text"}`) embedded as
/// `LOCALES: &[(code, json)]`, sorted by code. Files starting with "_" are not locales.
fn locales() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../rf-app/locales");
    println!("cargo:rerun-if-changed={}", dir.display());
    let mut found: Vec<(String, std::path::PathBuf)> = std::fs::read_dir(&dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .filter_map(|p| {
            let code = p.file_stem()?.to_str()?.to_string();
            (!code.starts_with('_')).then_some((code, p))
        })
        .collect();
    found.sort();
    // A `static`, not a `const`: a const is written out again where it is used, and the release build came to hold every translation
    // twice (6.8 MB more in rustyfiles.exe and in directlook.exe, seen in 0.9.8 against 0.9.4, and a start some 14 ms longer: issue 289).
    // Each file is stored DEFLATED and opened when its language is first used: 13 MB of JSON took that much of the program, which is
    // read from the disk at every start (~2 ms a MB measured on 2026-12-20), and the download carried it for every language.
    let out_dir = std::path::PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let mut out = String::from("pub static LOCALES: &[(&str, &[u8])] = &[\n");
    for (code, path) in &found {
        use std::io::Write as _;
        let json = std::fs::read(path).expect("read a locale file");
        let mut enc = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::best());
        enc.write_all(&json).expect("deflate a locale file");
        let packed = out_dir.join(format!("{code}.json.deflate"));
        std::fs::write(&packed, enc.finish().expect("deflate a locale file")).expect("write a locale file");
        out += &format!("    ({code:?}, include_bytes!({:?})),\n", packed.display().to_string());
    }
    out += "];\n";
    let dest = std::path::Path::new(&std::env::var("OUT_DIR").unwrap()).join("locales.rs");
    std::fs::write(dest, out).expect("write locales.rs");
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

