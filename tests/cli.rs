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

    let map = Command::new(bin())
        .args(["map", dir.to_str().expect("utf8")])
        .output()
        .expect("map");
    assert!(map.status.success());
    let map_out = String::from_utf8_lossy(&map.stdout);
    assert!(map_out.contains("INVARIANT"));
    assert!(map_out.contains("src/api.rs:2"));

    let seams = Command::new(bin())
        .args(["seams", dir.to_str().expect("utf8")])
        .output()
        .expect("seams");
    assert!(seams.status.success());
    let seams_out = String::from_utf8_lossy(&seams.stdout);
    assert!(seams_out.contains("ping"));
    assert!(seams_out.contains("1 paired / 1 total"));

    let outline = Command::new(bin())
        .args([
            "outline",
            "--root",
            dir.to_str().expect("utf8"),
            "src/api.rs",
            "src/ui.ts",
        ])
        .output()
        .expect("outline");
    assert!(outline.status.success());
    let out_str = String::from_utf8_lossy(&outline.stdout);
    assert!(out_str.contains("§ core"));
    assert!(out_str.contains("Alpha::new"));
    assert!(out_str.contains("pub fn check"));

    // Ambiguous symbol lists all candidates instead of silently picking the first
    let ambig = Command::new(bin())
        .args([
            "read",
            "--root",
            dir.to_str().expect("utf8"),
            "src/api.rs:new",
        ])
        .output()
        .expect("read ambig");
    assert!(ambig.status.success());
    let ambig_out = String::from_utf8_lossy(&ambig.stdout);
    assert!(ambig_out.contains("ambiguous symbol 'new'"));
    assert!(ambig_out.contains("Alpha::new"));
    assert!(ambig_out.contains("Beta::new"));

    // Qualified symbol resolves cleanly
    let exact = Command::new(bin())
        .args([
            "read",
            "--root",
            dir.to_str().expect("utf8"),
            "src/api.rs:Beta::new",
        ])
        .output()
        .expect("read exact");
    assert!(exact.status.success());
    let exact_out = String::from_utf8_lossy(&exact.stdout);
    assert!(exact_out.contains("src/api.rs:L9-L9"));

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn source_budget_enforced() {
    use std::path::{Path, PathBuf};

    fn collect_rs(dir: &Path, out: &mut Vec<PathBuf>) {
        for entry in fs::read_dir(dir).expect("read src dir").flatten() {
            let p = entry.path();
            if p.is_dir() {
                collect_rs(&p, out);
            } else if p.extension().and_then(|e| e.to_str()) == Some("rs") {
                out.push(p);
            }
        }
    }

    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let fmt = Command::new("cargo")
        .args(["fmt", "--", "--check"])
        .current_dir(root)
        .output()
        .expect("run cargo fmt --check");
    assert!(
        fmt.status.success(),
        "cargo fmt --check failed:\n{}",
        String::from_utf8_lossy(&fmt.stdout)
    );

    let mut files = Vec::new();
    collect_rs(&root.join("src"), &mut files);
    files.sort();
    assert!(!files.is_empty());

    let (mut total_lines, mut total_bytes) = (0usize, 0usize);
    let mut violations = Vec::new();
    for path in &files {
        let content = fs::read_to_string(path).expect("read src file");
        let (lines, bytes) = (content.lines().count(), content.len());
        total_lines += lines;
        total_bytes += bytes;
        let rel = path.strip_prefix(root).unwrap_or(path).display();
        if lines > 200 {
            violations.push(format!("{rel}: {lines} LOC > 200 per-file cap"));
        }
        if bytes > 7_500 {
            violations.push(format!("{rel}: {bytes} bytes > 7500 per-file cap"));
        }
    }
    if total_lines > 800 {
        violations.push(format!("total src/: {total_lines} LOC > 800 cap"));
    }
    if total_bytes > 28_672 {
        violations.push(format!("total src/: {total_bytes} bytes > 28672 cap"));
    }
    assert!(
        violations.is_empty(),
        "DEC-02 budget exceeded ({total_lines} LOC, {total_bytes} bytes):\n  {}",
        violations.join("\n  ")
    );
}

#[test]
fn outline_suppresses_nested_closures_and_expands_private_heavy_files() {
    let dir = std::env::temp_dir().join(format!("sightline-outline-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("mkdir");

    // TS file with nested helpers inside a top-level exported function
    fs::write(
        dir.join("big.ts"),
        "export interface Host { id: string }\nexport function outer() {\n  // ---- inner section ----\n  function innerHelper() { return 1; }\n  return innerHelper();\n}\n",
    )
    .expect("write big.ts");

    // Private-heavy Rust file >200 LOC with only 1 pub fn
    let mut rs =
        String::from("pub fn entry() { helper_a(); }\nfn helper_a() {}\nfn helper_b() {}\n");
    for i in 0..210 {
        rs.push_str(&format!("// filler line {i}\n"));
    }
    fs::write(dir.join("priv_heavy.rs"), rs).expect("write priv_heavy.rs");

    let out = Command::new(bin())
        .args([
            "outline",
            "--root",
            dir.to_str().expect("utf8"),
            "big.ts",
            "priv_heavy.rs",
        ])
        .output()
        .expect("outline");
    assert!(out.status.success());
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("pub fn outer"), "missing outer: {text}");
    assert!(text.contains("§ inner section"), "missing banner: {text}");
    assert!(
        !text.contains("innerHelper"),
        "nested closure leaked: {text}"
    );
    assert!(
        text.contains("fn helper_a"),
        "private-heavy file did not auto-expand: {text}"
    );
    assert!(
        text.contains("fn helper_b"),
        "private-heavy file did not auto-expand: {text}"
    );

    // --all reveals nested helpers
    let all = Command::new(bin())
        .args([
            "outline",
            "--all",
            "--root",
            dir.to_str().expect("utf8"),
            "big.ts",
        ])
        .output()
        .expect("outline --all");
    assert!(String::from_utf8_lossy(&all.stdout).contains("innerHelper"));

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn read_only_and_stateless() {
    use std::io::Read;
    use std::process::Stdio;

    let dir = std::env::temp_dir().join(format!("sightline-messy-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("src")).expect("mkdir");

    // Binary/non-UTF-8 file with a source extension
    fs::write(dir.join("src/binary.rs"), [0xff_u8, 0xfe, 0x00, 0x01]).expect("write binary");
    // Half-edited syntax error file
    fs::write(
        dir.join("src/broken.rs"),
        "pub fn half_written( {\n  let x =\n",
    )
    .expect("write broken");
    // Normal file with many lines to trigger BrokenPipe when piped
    let mut big = String::new();
    for i in 0..80 {
        big.push_str(&format!("pub fn f_{i}() {{}}\n"));
    }
    fs::write(dir.join("src/many.rs"), big).expect("write many");

    // Broken symlink on Unix
    #[cfg(unix)]
    let _ = std::os::unix::fs::symlink(dir.join("does-not-exist.rs"), dir.join("src/dangling.rs"));

    let before: Vec<_> = fs::read_dir(&dir)
        .expect("read dir")
        .flatten()
        .map(|e| e.file_name())
        .collect();

    // Non-git dir + binary + syntax error + broken symlink must succeed cleanly
    let map = Command::new(bin())
        .args(["map", dir.to_str().expect("utf8")])
        .output()
        .expect("map");
    assert!(
        map.status.success(),
        "map failed: {}",
        String::from_utf8_lossy(&map.stderr)
    );

    let seams = Command::new(bin())
        .args(["seams", dir.to_str().expect("utf8")])
        .output()
        .expect("seams");
    assert!(seams.status.success());

    // Read-only guarantee: no .sightline or index files created
    let after: Vec<_> = fs::read_dir(&dir)
        .expect("read dir")
        .flatten()
        .map(|e| e.file_name())
        .collect();
    assert_eq!(before, after, "sightline mutated target directory");

    // BrokenPipe: close stdout after reading 1 byte — must exit 0 with empty stderr
    let mut child = Command::new(bin())
        .args([
            "outline",
            "--root",
            dir.to_str().expect("utf8"),
            "src/many.rs",
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn outline");
    let mut buf = [0u8; 1];
    if let Some(mut out) = child.stdout.take() {
        let _ = out.read(&mut buf);
        drop(out); // closes pipe immediately
    }
    let status = child.wait_with_output().expect("wait");
    assert!(
        status.status.success(),
        "BrokenPipe did not exit 0: {:?}",
        status.status
    );
    assert!(
        status.stderr.is_empty(),
        "BrokenPipe emitted stderr: {}",
        String::from_utf8_lossy(&status.stderr)
    );

    // Missing file / missing symbol return non-zero with clear stderr
    let miss = Command::new(bin())
        .args([
            "read",
            "--root",
            dir.to_str().expect("utf8"),
            "src/nope.rs:foo",
        ])
        .output()
        .expect("missing");
    assert!(!miss.status.success());
    assert!(String::from_utf8_lossy(&miss.stderr).contains("cannot read"));

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn deps_shows_forward_imports_and_reverse_importers() {
    let dir = std::env::temp_dir().join(format!("sightline-deps-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("src")).expect("mkdir");

    fs::write(dir.join("src/core.ts"), "export const X = 1;\n").expect("write core");
    fs::write(
        dir.join("src/mid.ts"),
        "import { X } from './core';\nexport const Y = X + 1;\n",
    )
    .expect("write mid");
    fs::write(
        dir.join("src/app.ts"),
        "import { Y } from './mid';\nconsole.log(Y);\n",
    )
    .expect("write app");

    let out = Command::new(bin())
        .args(["deps", "src/mid.ts", "--root", dir.to_str().expect("utf8")])
        .output()
        .expect("deps");
    assert!(
        out.status.success(),
        "deps failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("## Imports (1)"), "missing imports: {text}");
    assert!(text.contains("src/core.ts"), "missing core.ts: {text}");
    assert!(
        text.contains("## Imported By (1)"),
        "missing importers: {text}"
    );
    assert!(text.contains("src/app.ts"), "missing app.ts: {text}");

    let _ = fs::remove_dir_all(&dir);
}
