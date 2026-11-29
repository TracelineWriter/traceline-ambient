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

fn main() {
    let mut hash = Sha256::new();
    for source in ["src", "assets", "styles", "Cargo.toml"] {
        hash_tree(&Path::new("../ambient").join(source), &mut hash);
    }
    hash_tree(Path::new("../../Cargo.toml"), &mut hash);
    hash_tree(Path::new("../../Cargo.lock"), &mut hash);
    println!("cargo:rustc-env=TRACELINE_ENGINE_ID={:x}", hash.finalize());
}
