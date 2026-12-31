//! Puts the screens and the product's name into the program, so that it is one file with nothing beside it.
use std::{env, fmt::Write, fs, path::Path};

fn main() {
    // WebKit only sends localhost through a proxy for apps that say they were made with an SDK older than macOS 15. See docs/decisions/0002-localhost-through-the-proxy.md.
    if env::var("CARGO_CFG_TARGET_OS").is_ok_and(|os| os == "macos") {
        for kind in ["bins", "examples"] {
            println!("cargo:rustc-link-arg-{kind}=-Wl,-platform_version,macos,14.0,14.5");
        }
    }
    let root = Path::new(&env::var("CARGO_MANIFEST_DIR").unwrap()).join("../..").canonicalize().unwrap();
    // A program with an add-on can have a name and settings of its own: PRODUCT is then its Cargo.toml.
    let product = env::var_os("PRODUCT").map_or_else(|| root.join("Cargo.toml"), Into::into);
    println!("cargo:rerun-if-env-changed=PRODUCT\ncargo:rerun-if-changed={}", product.display());
    let settings = fs::read_to_string(&product).unwrap_or_else(|e| panic!("{}: {e}", product.display()));
    let product = settings.split(".metadata.product]").nth(1).expect("the product's name is missing in Cargo.toml");
    for (key, name) in [("name", "PRODUCT_NAME"), ("id", "PRODUCT_ID"), ("app-id", "PRODUCT_APP_ID")] {
        let line = product.lines().find(|l| l.trim_start().starts_with(&format!("{key} "))).unwrap_or_else(|| panic!("{key} is missing in Cargo.toml"));
        println!("cargo:rustc-env={name}={}", line.split('"').nth(1).unwrap());
    }
    let mut list = String::from("&[\n");
    let mut add = |key: String, file: &Path| {
        let kind = match file.extension().and_then(|e| e.to_str()) {
            Some("html") => "text/html",
            Some("js" | "mjs") => "text/javascript",
            Some("css") => "text/css",
            Some("webp") => "image/webp",
            _ => return,
        };
        writeln!(list, "({key:?}, {kind:?}, include_bytes!({:?})),", file.display().to_string()).unwrap();
    };
    let screens = root.join("screens");
    for host in ["ui", "term", "device", "film"] {
        for entry in fs::read_dir(screens.join(host)).unwrap() {
            let file = entry.unwrap().path();
            add(format!("{host}/{}", file.file_name().unwrap().to_str().unwrap()), &file);
        }
        for name in ["look.css", "tell.mjs", "quote.mjs"] {
            add(format!("{host}/{name}"), &screens.join("shared").join(name));
        }
    }
    for name in ["dye.js", "devices.mjs"] {
        add(format!("device/{name}"), &screens.join("shared").join(name));
    }
    add("device/dom.js".into(), &screens.join("ui/dom.js"));
    for name in ["dom.js", "film.js", "welcome.css"] {
        add(format!("film/{name}"), &screens.join("ui").join(name));
    }
    for name in ["xterm.css", "xterm.mjs", "addon-fit.mjs", "addon-web-links.mjs"] {
        add(format!("term/{name}"), &screens.join("xterm").join(name));
    }
    list.push(']');
    fs::write(Path::new(&env::var("OUT_DIR").unwrap()).join("screens.rs"), list).unwrap();
    println!("cargo:rerun-if-changed={}", screens.display());
    println!("cargo:rerun-if-changed={}", root.join("Cargo.toml").display());
}
