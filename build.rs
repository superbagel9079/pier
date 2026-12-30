//! Writes down the commit Pier is built from (Settings › Updates shows it), and puts Pier's icon in pier.exe.

fn main() {
    let commit = std::process::Command::new("git")
        .args(["rev-parse", "--short", "HEAD"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
        .unwrap_or_default();
    println!("cargo:rustc-env=PIER_COMMIT={commit}");
    println!("cargo:rerun-if-changed=.git/HEAD");
    println!("cargo:rerun-if-changed=.git/refs/heads");
    println!("cargo:rerun-if-changed=assets/pier.ico");
    if std::env::var("CARGO_CFG_TARGET_ENV").is_ok_and(|e| e == "msvc") {
        let res = std::path::Path::new(&std::env::var("OUT_DIR").unwrap()).join("pier.res");
        std::fs::write(&res, resources(&std::fs::read("assets/pier.ico").unwrap())).unwrap();
        println!("cargo:rustc-link-arg-bins={}", res.display());
    }
}

/// The icon file as the resources Windows reads in a program (a .res file, which Microsoft's linker takes as it is): each
/// size apart, then their list, number 1.
fn resources(ico: &[u8]) -> Vec<u8> {
    const ICON: u16 = 3;
    const GROUP_ICON: u16 = 14;
    fn add(res: &mut Vec<u8>, kind: u16, id: u16, data: &[u8]) {
        res.extend((data.len() as u32).to_le_bytes());
        res.extend(32u32.to_le_bytes()); // this header
        for n in [0xffff, kind, 0xffff, id] {
            res.extend(n.to_le_bytes());
        }
        res.extend([0; 16]); // version, flags, language: none
        res.extend(data);
        res.resize(res.len().next_multiple_of(4), 0);
    }
    let mut res = Vec::new();
    add(&mut res, 0, 0, &[]); // how such a file starts
    let count = usize::from(u16::from_le_bytes([ico[4], ico[5]]));
    let mut list = ico[..6].to_vec();
    for (i, entry) in ico[6..6 + 16 * count].chunks(16).enumerate() {
        let at = |n: usize| u32::from_le_bytes(entry[n..n + 4].try_into().unwrap()) as usize;
        let id = i as u16 + 1;
        add(&mut res, ICON, id, &ico[at(12)..at(12) + at(8)]);
        list.extend(&entry[..12]);
        list.extend(id.to_le_bytes());
    }
    add(&mut res, GROUP_ICON, 1, &list);
    res
}
