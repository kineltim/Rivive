use std::{env, fmt::Write, fs, path::PathBuf};

fn main() {
    println!("cargo:rerun-if-changed=assets");
    let mut catalog = String::from("static PRESETS: &[(&str,&str)] = &[\n");
    let mut textures = String::new();
    let mut parts = String::from("pub const PARTS: [&[&str];6] = [\n");
    let files = |folder: &str, ext: &str| {
        let mut names = fs::read_dir(folder)
            .unwrap()
            .map(|e| e.unwrap().path())
            .filter(|p| p.extension().is_some_and(|s| s == ext))
            .map(|p| p.file_stem().unwrap().to_str().unwrap().to_owned())
            .collect::<Vec<_>>();
        names.sort();
        names
    };
    for name in files("assets/skins7", "json") {
        writeln!(catalog,r#"({name:?},include_str!(concat!(env!("CARGO_MANIFEST_DIR"),"/assets/skins7/{name}.json"))),"#).unwrap();
    }
    catalog.push_str("];\n");
    textures.push_str("pub static SKINS7: &[(&str,&str,&[u8])] = &[\n");
    for dir in ["body", "marking", "decoration", "hands", "feet", "eyes"] {
        let names = files(&format!("assets/skins7/{dir}"), "png");
        writeln!(parts, "&{names:?},").unwrap();
        for name in names {
            writeln!(textures,r#"({dir:?},{name:?},include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"),"/assets/skins7/{dir}/{name}.png"))),"#).unwrap();
        }
    }
    textures.push_str("];\n");
    parts.push_str("];\n");
    fs::write(
        PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("skins7.rs"),
        catalog + &parts,
    )
    .unwrap();
    if env::var_os("CARGO_FEATURE_DESKTOP").is_none() {
        return;
    }
    #[cfg(feature = "desktop")]
    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        winresource::WindowsResource::new()
            .set_icon("assets/rivive.ico")
            .set("FileDescription", "Rivive")
            .set("ProductName", "Rivive")
            .compile_for("rivive")
            .expect("embed Rivive application icon");
    }
    languages();
    let mut code = textures;
    for dir in ["mapres", "skins", "audio", "countryflags", "themes"] {
        let path = PathBuf::from("assets").join(dir);
        let mut files = fs::read_dir(path)
            .unwrap()
            .map(|e| e.unwrap().path())
            .collect::<Vec<_>>();
        files.sort();
        if dir == "countryflags" {
            files.sort_by(|a, b| a.file_stem().cmp(&b.file_stem()));
        }
        writeln!(
            code,
            "pub static {}: &[(&str,&[u8])] = &[",
            dir.to_uppercase()
        )
        .unwrap();
        for file in files {
            if !matches!(
                file.extension().and_then(|e| e.to_str()),
                Some("png" | "pcm" | "map")
            ) {
                continue;
            }
            let key = file.file_stem().unwrap().to_str().unwrap();
            writeln!(code,"({key:?},include_bytes!(concat!(env!(\"CARGO_MANIFEST_DIR\"),\"/assets/{dir}/{}\"))),",file.file_name().unwrap().to_str().unwrap()).unwrap();
        }
        code.push_str("];\n");
    }
    code.push_str("pub static SOUND_SETS:&[&[&[u8]]]=&[\n");
    for id in 0..40 {
        write!(code, "&[AUDIO[{id}].1,").unwrap();
        for variant in 1..100 {
            let path = format!("assets/audio/variants/{id:02}_{variant:02}.pcm");
            if !std::path::Path::new(&path).is_file() {
                break;
            }
            writeln!(
                code,
                r#"include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"),"/{path}")),"#
            )
            .unwrap();
        }
        code.push_str("],\n");
    }
    code.push_str("];\n");
    fs::write(
        PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("assets.rs"),
        code,
    )
    .unwrap();
}

fn languages() {
    let index = fs::read_to_string("assets/languages/index.txt").unwrap();
    let mut lines = index
        .lines()
        .filter(|s| !s.is_empty() && !s.starts_with('#'));
    let mut entries = vec![("English", "", 826, "en")];
    while let Some(file) = lines.next() {
        let mut next = || lines.next().unwrap().strip_prefix("== ").unwrap();
        entries.push((next(), file, next().parse::<i32>().unwrap(), next()));
    }
    entries.sort_unstable();
    let mut code = format!("static CATALOG: [Entry; {}] = [\n", entries.len());
    let mut constants = String::new();
    for (i, (name, file, country, tags)) in entries.iter().enumerate() {
        let (path, source) = if file.is_empty() {
            (String::new(), "\"\"".to_string())
        } else {
            let path = format!("languages/{file}.txt");
            let source =
                format!(r#"include_str!(concat!(env!("CARGO_MANIFEST_DIR"),"/assets/{path}"))"#);
            (path, source)
        };
        writeln!(code,"Entry {{name:{name:?},path:{path:?},country:{country},tags:{tags:?},source:{source},translations:OnceLock::new()}},").unwrap();
        if file.is_empty() || *file == "russian" {
            let id = if file.is_empty() {
                "ENGLISH"
            } else {
                "RUSSIAN"
            };
            writeln!(constants, "pub(super) const {id}: Self = Self({i});").unwrap();
        }
    }
    write!(code, "];\nimpl Locale {{ {constants} }}").unwrap();
    fs::write(
        PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("languages.rs"),
        code,
    )
    .unwrap();
}
