//! `cargo dist`: build the web app and write dist/index.html, one self-contained file (CSS, JS glue and the
//! WebAssembly module inlined as base64). The Android WebView and Vercel both serve that single file.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::{env, fs};

fn main() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().to_path_buf();
    let out = root.join("target/web");
    let wasm_in = root.join("target/wasm32-unknown-unknown/release/kurva_web.wasm");

    // Panic messages embed source paths. Map the machine-specific registry path to a fixed one so every machine
    // builds the same bytes (CI checks the committed page against its own build) and no home path ships.
    let cargo_home = env::var_os("CARGO_HOME").map(PathBuf::from).or_else(|| env::var_os("HOME").map(|h| Path::new(&h).join(".cargo")));
    let mut build = Command::new(env::var("CARGO").unwrap_or("cargo".into()));
    if let Some(h) = cargo_home {
        build.env("CARGO_ENCODED_RUSTFLAGS", format!("--remap-path-prefix={}=/cargo", h.display()));
    }
    run(build.current_dir(&root).args([
        "build",
        "-p",
        "kurva-web",
        "--target",
        "wasm32-unknown-unknown",
        "--release",
    ]));
    run(Command::new("wasm-bindgen").arg(&wasm_in).args(["--target", "no-modules", "--no-typescript", "--remove-name-section", "--remove-producers-section", "--out-dir"]).arg(&out));

    let wasm = out.join("kurva_web_bg.wasm");
    if Command::new("wasm-opt").arg("--version").output().is_ok() {
        let opt = out.join("kurva_web_opt.wasm");
        run(Command::new("wasm-opt").args(["-Oz", "--enable-bulk-memory", "--enable-nontrapping-float-to-int", "--enable-sign-ext", "--enable-mutable-globals"]).arg(&wasm).arg("-o").arg(&opt));
        fs::rename(&opt, &wasm).unwrap();
    } else {
        eprintln!("note: wasm-opt not found, skipping size optimisation");
    }

    let bytes = stable_markers(fs::read(&wasm).unwrap());
    let glue = fs::read_to_string(out.join("kurva_web.js")).unwrap();
    let js = format!(
        "{glue}\n(function(){{const s=atob(\"{}\");const b=new Uint8Array(s.length);for(let i=0;i<s.length;i++)b[i]=s.charCodeAt(i);wasm_bindgen.initSync({{module:b}});}})();",
        base64(&bytes)
    )
    .replace("</script", "<\\/script");
    let css = fs::read_to_string(root.join("web/style.css")).unwrap();
    let html = fs::read_to_string(root.join("web/index.html")).unwrap().replacen("/*CSS*/", &css, 1).replacen("/*JS*/", &js, 1);
    let html = html.replacen("<!--CSP-->", &csp(&html), 1);

    let dist: PathBuf = root.join("dist");
    fs::create_dir_all(&dist).unwrap();
    fs::write(dist.join("index.html"), &html).unwrap();
    println!("dist/index.html: {} KB (wasm {} KB)", html.len() / 1024, bytes.len() / 1024);
}

/// `wasm_split` names a zero-sized export after a hash of its crate's absolute manifest path, which differs per
/// machine. Nothing imports it, so give each one a fixed name of the same length (the section stays valid).
fn stable_markers(mut wasm: Vec<u8>) -> Vec<u8> {
    const TAG: &[u8] = b"_WASM_SPLIT_MARKER_";
    let mut seen: Vec<Vec<u8>> = Vec::new();
    let mut i = 0;
    while let Some(at) = wasm[i..].windows(TAG.len()).position(|w| w == TAG).map(|p| p + i) {
        let h = at + TAG.len();
        if wasm.len() >= h + 16 && wasm[h..h + 16].iter().all(u8::is_ascii_hexdigit) {
            let old = wasm[h..h + 16].to_vec();
            let n = seen.iter().position(|s| *s == old).unwrap_or_else(|| {
                seen.push(old);
                seen.len() - 1
            });
            wasm[h..h + 16].copy_from_slice(format!("{n:016x}").as_bytes());
        }
        i = h;
    }
    wasm
}

/// A strict Content-Security-Policy: only the page's own inline scripts (pinned by hash) may run, plus the
/// inlined WebAssembly; nothing is fetched. This keeps any future HTML injection away from `navigator.hid`.
fn csp(html: &str) -> String {
    use sha2::{Digest, Sha256};
    let mut hashes = String::new();
    let mut rest = html;
    while let Some(i) = rest.find("<script>") {
        let body = &rest[i + 8..];
        let end = body.find("</script>").expect("unclosed <script>");
        hashes.push_str(&format!(" 'sha256-{}'", base64(&Sha256::digest(&body.as_bytes()[..end]))));
        rest = &body[end..];
    }
    format!(
        r#"<meta http-equiv="Content-Security-Policy" content="default-src 'none'; script-src{hashes} 'wasm-unsafe-eval'; style-src 'unsafe-inline'; img-src data: blob:; connect-src 'none'; base-uri 'none'; form-action 'none'">"#
    )
}

fn run(c: &mut Command) {
    let st = c.status().unwrap_or_else(|e| panic!("could not run {c:?}: {e}"));
    assert!(st.success(), "{c:?} failed");
}

fn base64(b: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::with_capacity(b.len().div_ceil(3) * 4);
    for c in b.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            s.push(if i <= c.len() { T[(n >> (18 - 6 * i) & 63) as usize] as char } else { '=' });
        }
    }
    s
}
