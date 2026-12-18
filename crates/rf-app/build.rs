/// "b241ace" (plus "+" when the tree had uncommitted changes) and a time, shown next to the
/// version so every copy says which code it is. The time is the commit's, so the stamp only
/// changes with a commit or a checkout; RUSTYFILES_STAMP_BUILD=1 stamps the build time instead.
///
/// Git runs with --no-optional-locks: a plain `git status` rewrites .git/index, and anything
/// watching it (as this script used to) then rebuilt rf-app on every build.
fn build_info() {
    let git = |args: &[&str]| {
        std::process::Command::new("git")
            .arg("--no-optional-locks")
            .args(args)
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
    };
    let hash = git(&["rev-parse", "--short=7", "HEAD"]).unwrap_or_else(|| "unknown".into());
    let dirty = git(&["status", "--porcelain", "--untracked-files=no"]).is_some_and(|s| !s.is_empty());
    let now = || std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let secs = if std::env::var_os("RUSTYFILES_STAMP_BUILD").is_some() {
        now()
    } else {
        git(&["log", "-1", "--format=%ct"]).and_then(|s| s.parse().ok()).unwrap_or_else(now)
    };
    println!("cargo:rustc-env=RUSTYFILES_COMMIT={hash}{}", if dirty { "+" } else { "" });
    println!("cargo:rustc-env=RUSTYFILES_BUILT={secs}");
    println!("cargo:rerun-if-env-changed=RUSTYFILES_STAMP_BUILD");
    // a new commit or a checkout rebuilds the stamp: HEAD, the branch it points at, packed refs
    // (refs live in the common dir when this is a worktree)
    if let Some(dir) = git(&["rev-parse", "--git-dir"]) {
        println!("cargo:rerun-if-changed={dir}/HEAD");
    }
    // only files that exist: Cargo counts a missing one as changed on every build
    if let Some(common) = git(&["rev-parse", "--git-common-dir"]) {
        let branch = git(&["symbolic-ref", "-q", "HEAD"]);
        for f in std::iter::once("packed-refs".to_string()).chain(branch) {
            let path = format!("{common}/{f}");
            if std::path::Path::new(&path).exists() {
                println!("cargo:rerun-if-changed={path}");
            }
        }
    }
}

/// `locales/<code>.json` (UI translations, `{"<id>": "text"}`) embedded as
/// `LOCALES: &[(code, json)]`, sorted by code. Files starting with "_" are not locales.
fn locales() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("locales");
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
    let mut out = String::from("pub static LOCALES: &[(&str, &str)] = &[\n");
    for (code, path) in &found {
        out += &format!("    ({code:?}, include_str!({:?})),\n", path.display().to_string());
    }
    out += "];\n";
    let dest = std::path::Path::new(&std::env::var("OUT_DIR").unwrap()).join("locales.rs");
    std::fs::write(dest, out).expect("write locales.rs");
}

/// A debug build gets a main-thread stack of 8 MB instead of the linker's 1 MB.
///
/// WHY (issue 3304). Unoptimized, three frames of the first render (`Workspace::render` and the sidebar's two) take about 0.9 MB
/// between them, so the debug program overflowed its stack while drawing the first frame and ended before a window showed: the
/// command in AGENTS.md for trying a change did nothing. It is not a recursion, and the optimized builds keep those frames small,
/// so they are left as they are.
fn debug_stack() {
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") && std::env::var("OPT_LEVEL").as_deref() == Ok("0") {
        println!("cargo:rustc-link-arg-bin=rustyfiles=/STACK:8388608");
    }
}

/// The libraries the program loads only when the first call into them is made (`/DELAYLOAD`), not while the process is made.
///
/// WHY. The program is linked against 50 libraries (Direct3D, DirectWrite, Media Foundation, GDI+, WinINet, UI Automation...), and the
/// loader maps and starts each of them before `main` runs, in every process of it. That was 12 of the 59 ms and a third of the CPU of
/// a start that only hands a folder to the running window and ends: most of those libraries are first used by the window itself, in
/// the process that stays. Only what the loader needs anyway (kernel32, ntdll) and what every early step calls (advapi32 for the
/// registry, user32, the random numbers of std) stays out of the list.
fn delay_load() {
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() != Ok("msvc") {
        return;
    }
    const LIBRARIES: &[&str] = &[
        "oleaut32", "ws2_32", "netapi32", "version", "combase", "shell32", "ole32", "icuuc", "comctl32", "shlwapi", "userenv", "uiautomationcore", "bcrypt",
        "gdiplus", "gdi32", "api-ms-win-core-winrt-error-l1-1-0", "winmm", "api-ms-win-core-winrt-l1-1-0", "imm32", "api-ms-win-shcore-scaling-l1-1-1",
        "dwmapi", "dcomp", "dxgi", "d3d11", "dwrite", "pdh", "iphlpapi", "dxva2", "psapi", "wlanapi", "mpr", "powrprof", "d3dcompiler_47", "propsys",
        "oleacc", "mfplat", "setupapi", "cfgmgr32", "mf", "mfreadwrite", "wininet", "crypt32", "wintrust", "winhttp", "rstrtmgr", "secur32",
    ];
    println!("cargo:rustc-link-arg-bin=rustyfiles=delayimp.lib");
    for dll in LIBRARIES {
        println!("cargo:rustc-link-arg-bin=rustyfiles=/DELAYLOAD:{dll}.dll");
    }
}

/// Keys allowed to use Persian: only the twelve Settings sections (General, Appearance, Tabs, Files, Context menu,
/// Keyboard and mouse, Search, Dock and shell, DirectLook, Add-ons, Advanced, About) are Persian; the rest of the
/// app, menus included, stays English. These are the sources that build the Settings pages; adding a `t!` there
/// keeps the key in scope without changing the global locale source list. The list is built here, from the code,
/// so it never goes stale: a renamed or added text follows at once. A file that also holds other texts (Ferry's
/// dialogs and toasts) gives only its Settings page function, by name, so its other texts stay out of scope.
fn partial_translation_keys() {
    const SOURCES: &[&str] = &[
        "src/settings_view.rs",
        "src/settings_rows.rs",
        "src/settings.rs",
        "src/settings_transfer.rs",
        "src/settings_merge.rs",
        "src/settings_related.rs",
        "src/settings_reset.rs",
        "src/dock_page.rs",
        "src/desktop_page.rs",
        "src/open_rules_page.rs",
        "src/addons_page.rs",
        "src/bench_view.rs",
        "src/keymap_editor.rs",
        "src/organizer/page.rs",
    ];
    // (file, first function, next function): the Settings page in a file that also holds other texts.
    const SCOPES: &[(&str, &str, &str)] = &[
        ("src/ferry.rs", "pub(crate) fn page(", "pub(crate) fn page_seen("),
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

fn main() {
    build_info();
    delay_load();
    debug_stack();
    locales();
    partial_translation_keys();
    println!("cargo:rerun-if-changed=rustyfiles.rc");
    println!("cargo:rerun-if-changed=directlook.rc");
    println!("cargo:rerun-if-changed=assets/rustyfiles.ico");
    println!("cargo:rerun-if-changed=assets/directlook.ico");
    // each exe gets its own name (Windows shows FileDescription in Open with / Task Manager)
    // The .rc files say 0.1.0 as a placeholder: the version resource (Task Manager, Properties →
    // Details, Apps & features) gets the crate's real version, written into a copy in OUT_DIR.
    #[cfg(windows)]
    {
        let out = std::path::PathBuf::from(std::env::var("OUT_DIR").unwrap());
        let dir = std::path::PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
        let ver = std::env::var("CARGO_PKG_VERSION").unwrap();
        let nums: Vec<u32> = ver.split(['.', '-', '+']).take(3).map(|p| p.parse().unwrap_or(0)).collect();
        let commas = format!("{},{},{},0", nums.first().unwrap_or(&0), nums.get(1).unwrap_or(&0), nums.get(2).unwrap_or(&0));
        let out_assets = out.join("assets");
        let _ = std::fs::create_dir_all(&out_assets);
        let _ = std::fs::copy(dir.join("assets/rustyfiles.ico"), out_assets.join("rustyfiles.ico"));
        let _ = std::fs::copy(dir.join("assets/directlook.ico"), out_assets.join("directlook.ico"));
        for (rc, bin) in [("rustyfiles.rc", "rustyfiles"), ("directlook.rc", "directlook")] {
            let text = std::fs::read_to_string(dir.join(rc)).expect("read .rc")
                .replace("0,1,0,0", &commas)
                .replace("\"0.1.0\"", &format!("\"{ver}\""));
            let copy = out.join(rc);
            std::fs::write(&copy, text).expect("write .rc");
            embed_resource::compile_for(&copy, [bin], embed_resource::NONE).manifest_optional().expect("embed resources");
        }
    }
}
