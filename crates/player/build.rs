use sha2::{Digest, Sha256};
use std::{fs, path::Path};

fn hash_tree(path: &Path, hash: &mut Sha256) {
    println!("cargo:rerun-if-changed={}", path.display());
    if path.is_dir() {
        let mut entries: Vec<_> = fs::read_dir(path)
            .expect("read engine source directory")
            .map(|entry| entry.expect("read engine source entry").path())
            .collect();
        entries.sort();
        for entry in entries {
            hash.update(entry.file_name().expect("source name").as_encoded_bytes());
            hash_tree(&entry, hash);
        }
    } else {
        let bytes = fs::read(path).expect("read engine source");
        hash.update((bytes.len() as u64).to_le_bytes());
        hash.update(bytes);
    }
}

fn build_quit_bridge() {
    println!("cargo:rerun-if-changed=src/quit_macos.m");
    println!("cargo:rerun-if-env-changed=MACOSX_DEPLOYMENT_TARGET");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("macos") {
        return;
    }
    let out =
        std::path::PathBuf::from(std::env::var_os("OUT_DIR").expect("build output directory"));
    let object = out.join("quit_macos.o");
    let archive = out.join("libtraceline_quit.a");
    let arch = match std::env::var("CARGO_CFG_TARGET_ARCH").as_deref() {
        Ok("aarch64") => "arm64",
        Ok("x86_64") => "x86_64",
        _ => panic!("unsupported macOS target architecture"),
    };
    let mut compile = std::process::Command::new("xcrun");
    compile
        .args([
            "--sdk",
            "macosx",
            "clang",
            "-arch",
            arch,
            "-fobjc-arc",
            "-Wall",
            "-Wextra",
            "-Werror",
            "-c",
            "src/quit_macos.m",
            "-o",
        ])
        .arg(&object);
    if let Ok(version) = std::env::var("MACOSX_DEPLOYMENT_TARGET") {
        compile.arg(format!("-mmacosx-version-min={version}"));
    }
    assert!(
        compile
            .status()
            .expect("compile the macOS Quit bridge with Xcode")
            .success(),
        "macOS Quit bridge compilation failed"
    );
    assert!(
        std::process::Command::new("xcrun")
            .args(["--sdk", "macosx", "ar", "crs"])
            .arg(&archive)
            .arg(&object)
            .status()
            .expect("archive the macOS Quit bridge")
            .success(),
        "macOS Quit bridge archive failed"
    );
    println!("cargo:rustc-link-search=native={}", out.display());
    println!("cargo:rustc-link-lib=static=traceline_quit");
    println!("cargo:rustc-link-lib=framework=AppKit");
}

fn main() {
    build_quit_bridge();
    let mut hash = Sha256::new();
    for source in ["src", "assets", "styles", "Cargo.toml"] {
        hash_tree(&Path::new("../ambient").join(source), &mut hash);
    }
    println!("cargo:rerun-if-changed=../../Cargo.toml");
    let workspace = fs::read_to_string("../../Cargo.toml").expect("read engine version inputs");
    let engine =
        fs::read_to_string("../ambient/Cargo.toml").expect("read engine dependency inputs");
    let dependencies: Vec<_> = engine
        .split_once("[dependencies]")
        .expect("engine dependencies section")
        .1
        .lines()
        .take_while(|line| !line.starts_with('['))
        .filter_map(|line| line.split_once('=').map(|(key, _)| key.trim()))
        .collect();
    for section in ["workspace.package", "workspace.dependencies"] {
        let mut selected = false;
        for line in workspace.lines() {
            if line.starts_with('[') {
                selected = line == format!("[{section}]");
            }
            let key = line.split('=').next().unwrap_or("").trim();
            if selected
                && match section {
                    "workspace.package" => matches!(key, "version" | "edition" | "rust-version"),
                    _ => dependencies.contains(&key),
                }
            {
                hash.update(line.as_bytes());
            }
        }
    }
    println!("cargo:rustc-env=TRACELINE_ENGINE_ID={:x}", hash.finalize());
}
