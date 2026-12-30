//! Puts manifest, icon and version details into the exe. Windows' resource format is simple enough to write it here,
//! so nobody needs a resource compiler.
use std::{env, fs, path::PathBuf};

fn main() {
    println!("cargo::rerun-if-changed=res/app.manifest");
    println!("cargo::rerun-if-changed=../../assets/icon.ico");
    println!("cargo::rerun-if-changed=build.rs");
    if env::var("CARGO_CFG_TARGET_ENV").as_deref() != Ok("msvc") {
        return;
    }
    // Resource 0 only says that this is the 32-bit format.
    let mut r = Res(vec![0, 0, 0, 0, 0x20, 0, 0, 0, 0xFF, 0xFF, 0, 0, 0xFF, 0xFF, 0, 0]);
    r.0.resize(32, 0);

    r.add(24, 1, &fs::read("res/app.manifest").expect("the manifest"));

    let ico = fs::read("../../assets/icon.ico").expect("the icon");
    let word = |at: usize| u16::from_le_bytes([ico[at], ico[at + 1]]);
    let long = |at: usize| u32::from_le_bytes(ico[at..at + 4].try_into().unwrap()) as usize;
    let mut group = ico[..6].to_vec();
    for i in 0..word(4) as usize {
        let e = 6 + i * 16;
        r.add(3, i as u16 + 1, &ico[long(e + 12)..long(e + 12) + long(e + 8)]);
        group.extend(&ico[e..e + 12]);
        group.extend((i as u16 + 1).to_le_bytes());
    }
    r.add(14, 1, &group);
    r.add(16, 1, &version());

    let to = PathBuf::from(env::var("OUT_DIR").unwrap()).join("app.res");
    fs::write(&to, r.0).expect("the resource file");
    println!("cargo::rustc-link-arg-bins={}", to.display());
    // Ours is the only manifest.
    println!("cargo::rustc-link-arg-bins=/MANIFEST:NO");
    // People start this from their Downloads folder. Nothing that lies next to it there may be loaded as a part of it.
    println!("cargo::rustc-link-arg-bins=/DEPENDENTLOADFLAG:0x800");
}

struct Res(Vec<u8>);
impl Res {
    fn add(&mut self, kind: u16, name: u16, data: &[u8]) {
        let v = &mut self.0;
        v.extend((data.len() as u32).to_le_bytes());
        v.extend(32u32.to_le_bytes());
        for id in [kind, name] {
            v.extend([0xFF, 0xFF]);
            v.extend(id.to_le_bytes());
        }
        v.extend(0u32.to_le_bytes());
        // Can be moved in memory, pure, loaded on demand. English, United States.
        v.extend(0x1030u16.to_le_bytes());
        v.extend(0x0409u16.to_le_bytes());
        v.extend([0; 8]);
        v.extend(data);
        while v.len() % 4 != 0 {
            v.push(0);
        }
    }
}

fn wide(s: &str) -> Vec<u8> {
    s.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect()
}
/// One block of the version details: its length, the length of the value, whether it's text, the name, the value, blocks inside.
fn block(name: &str, value: &[u8], text: bool, inside: &[Vec<u8>]) -> Vec<u8> {
    let pad = |v: &mut Vec<u8>| {
        while v.len() % 4 != 0 {
            v.push(0)
        }
    };
    let mut b = vec![0; 6];
    b.extend(wide(name));
    pad(&mut b);
    b.extend(value);
    for i in inside {
        pad(&mut b);
        b.extend(i);
    }
    let n = if text { value.len() / 2 } else { value.len() } as u16;
    let all = b.len() as u16;
    b[..2].copy_from_slice(&all.to_le_bytes());
    b[2..4].copy_from_slice(&n.to_le_bytes());
    b[4..6].copy_from_slice(&(text as u16).to_le_bytes());
    b
}
fn version() -> Vec<u8> {
    let v = env::var("CARGO_PKG_VERSION").unwrap();
    let n: Vec<u32> = v.split(['.', '-']).take(3).map(|x| x.parse().unwrap_or(0)).collect();
    let (hi, lo) = (n[0] << 16 | n[1], n[2] << 16);
    // Signature, format, file and product version, mask, flags, Windows, program, no date.
    let fixed: Vec<u8> = [0xFEEF_04BDu32, 0x0001_0000, hi, lo, hi, lo, 0x3F, 0, 0x0004_0004, 1, 0, 0, 0].iter().flat_map(|x| x.to_le_bytes()).collect();
    let texts = [
        ("CompanyName", "RafalOfficial"),
        ("FileDescription", "Why Is This So Loud?"),
        ("FileVersion", &v),
        ("InternalName", "why-is-this-so-loud"),
        ("LegalCopyright", "Copyright (c) 2026 RafalOfficial. MIT license."),
        ("OriginalFilename", "why-is-this-so-loud.exe"),
        ("ProductName", "Why Is This So Loud?"),
        ("ProductVersion", &v),
        ("Comments", "https://github.com/RafalOfficial/why-is-this-so-loud"),
    ];
    let strings: Vec<_> = texts.iter().map(|(k, t)| block(k, &wide(t), true, &[])).collect();
    block("VS_VERSION_INFO", &fixed, false, &[
        block("StringFileInfo", &[], true, &[block("040904B0", &[], true, &strings)]),
        block("VarFileInfo", &[], true, &[block("Translation", &[0x09, 0x04, 0xB0, 0x04], false, &[])]),
    ])
}
