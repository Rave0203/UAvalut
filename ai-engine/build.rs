//! 組み立てるときに、エンジンのコード（src の .rs）から版の目印を作る。
//! コードが1文字でも変わると目印が変わるので、試合の記録が同じエンジンで作られたかを確かめられる。
//! 改行の違い（Windows の CRLF）は無視する。

use std::path::{Path, PathBuf};

fn main() {
    println!("cargo:rerun-if-changed=src");
    println!("cargo:rerun-if-changed=build.rs");
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut files = Vec::new();
    collect(&root.join("src"), &mut files);
    files.sort();
    let mut h = Fnv::new();
    for f in &files {
        let rel = f.strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/");
        h.write(rel.as_bytes());
        h.write(&[0]);
        let text = std::fs::read(f).unwrap_or_else(|e| panic!("{} を読めません: {e}", f.display()));
        h.write_no_cr(&text);
        h.write(&[0]);
    }
    println!("cargo:rustc-env=UA_ENGINE_CODE_HASH={:016x}", h.0);
}

fn collect(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).unwrap_or_else(|e| panic!("{} を読めません: {e}", dir.display())) {
        let p = e.unwrap().path();
        if p.is_dir() {
            collect(&p, out);
        } else if p.extension().is_some_and(|x| x == "rs") {
            out.push(p);
        }
    }
}

/// FNV-1a（64ビット）。src/version.rs と同じ計算。
struct Fnv(u64);

impl Fnv {
    fn new() -> Fnv {
        Fnv(0xcbf2_9ce4_8422_2325)
    }
    fn write(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.0 = (self.0 ^ b as u64).wrapping_mul(0x0100_0000_01b3);
        }
    }
    fn write_no_cr(&mut self, bytes: &[u8]) {
        for &b in bytes.iter().filter(|&&b| b != b'\r') {
            self.0 = (self.0 ^ b as u64).wrapping_mul(0x0100_0000_01b3);
        }
    }
}
