#![allow(clippy::expect_used)]
use std::fs;
use std::process::Command;

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_sightline")
}

#[test]
fn end_to_end_map_seams_outline_and_disambiguated_read() {
    let dir = std::env::temp_dir().join(format!("sightline-test-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("src")).expect("mkdir");

    fs::write(
        dir.join("src/api.rs"),
        r#"// ---- core ----
// INVARIANT: always keep packet length aligned to 4 bytes.
pub struct Alpha;
impl Alpha {
    pub fn new() -> Self { Self }
}
pub struct Beta;
impl Beta {
    pub fn new() -> Self { Self }
}
#[tauri::command]
pub fn ping() -> &'static str { "pong" }
"#,
    )
    .expect("write api.rs");

    fs::write(
        dir.join("src/ui.ts"),
        r#"import { invoke } from '@tauri-apps/api/core';
export async function check() { return invoke<Record<string, string>>('ping'); }
"#,
    )
    .expect("write ui.ts");

    let map = Command::new(bin()).args(["map", dir.to_str().expect("utf8")]).output().expect("map");
    assert!(map.status.success());
    let map_out = String::from_utf8_lossy(&map.stdout);
    assert!(map_out.contains("INVARIANT"));
    assert!(map_out.contains("src/api.rs:2"));

    let seams = Command::new(bin()).args(["seams", dir.to_str().expect("utf8")]).output().expect("seams");
    assert!(seams.status.success());
    let seams_out = String::from_utf8_lossy(&seams.stdout);
    assert!(seams_out.contains("ping"));
    assert!(seams_out.contains("1 paired / 1 total"));

    let outline = Command::new(bin())
        .args(["outline", "--root", dir.to_str().expect("utf8"), "src/api.rs", "src/ui.ts"])
        .output()
        .expect("outline");
    assert!(outline.status.success());
    let out_str = String::from_utf8_lossy(&outline.stdout);
    assert!(out_str.contains("§ core"));
    assert!(out_str.contains("Alpha::new"));
    assert!(out_str.contains("pub fn check"));

    // Ambiguous symbol lists all candidates instead of silently picking the first
    let ambig = Command::new(bin())
        .args(["read", "--root", dir.to_str().expect("utf8"), "src/api.rs:new"])
        .output()
        .expect("read ambig");
    assert!(ambig.status.success());
    let ambig_out = String::from_utf8_lossy(&ambig.stdout);
    assert!(ambig_out.contains("ambiguous symbol 'new'"));
    assert!(ambig_out.contains("Alpha::new"));
    assert!(ambig_out.contains("Beta::new"));

    // Qualified symbol resolves cleanly
    let exact = Command::new(bin())
        .args(["read", "--root", dir.to_str().expect("utf8"), "src/api.rs:Beta::new"])
        .output()
        .expect("read exact");
    assert!(exact.status.success());
    let exact_out = String::from_utf8_lossy(&exact.stdout);
    assert!(exact_out.contains("src/api.rs:L9-L9"));

    let _ = fs::remove_dir_all(&dir);
}
