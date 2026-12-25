#![allow(clippy::expect_used)]
use std::fs;
use std::path::Path;
use std::process::Command;

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_sightline")
}

fn run_ok(args: &[&str]) -> String {
    let out = Command::new(bin())
        .args(args)
        .output()
        .expect("spawn sightline");
    assert!(
        out.status.success(),
        "sightline {:?} failed:\nstderr: {}",
        args,
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn write(root: &Path, rel: &str, body: &str) {
    let p = root.join(rel);
    if let Some(par) = p.parent() {
        fs::create_dir_all(par).expect("mkdir");
    }
    fs::write(p, body).expect("write");
}

/// 1. Directory-name collision simulator:
///    Source directories named `src/target`, `src/build`, `src/dist`, `src/gen` must NOT be hidden,
///    while real build/vendor directories (`target/debug`, `node_modules`, `.venv`, `__pycache__`) MUST be skipped.
#[test]
fn sim_directory_name_collisions() {
    let dir = std::env::temp_dir().join(format!("sightline-sim-dirs-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);

    for rel in [
        "src/target/codegen.rs",
        "src/build/planner.rs",
        "src/dist/distance.rs",
        "src/gen/tokens.rs",
    ] {
        write(&dir, rel, "pub fn real_source() {}\n");
    }
    for rel in [
        "target/debug/artifact.rs",
        "node_modules/pkg/index.js",
        ".venv/lib/site.py",
        "__pycache__/cached.py",
    ] {
        write(&dir, rel, "pub fn vendor_noise() {}\n");
    }

    let out = run_ok(&["map", dir.to_str().expect("utf8"), "--top", "20"]);
    for expected in [
        "src/target/codegen.rs",
        "src/build/planner.rs",
        "src/dist/distance.rs",
        "src/gen/tokens.rs",
    ] {
        assert!(
            out.contains(expected),
            "real source dir wrongly skipped ({expected}):\n{out}"
        );
    }
    for noise in ["artifact.rs", "node_modules", ".venv", "__pycache__"] {
        assert!(
            !out.contains(noise),
            "build/vendor noise leaked ({noise}):\n{out}"
        );
    }
    let _ = fs::remove_dir_all(&dir);
}

/// 2. 6-language ground-truth import-graph oracle:
///    Plants known import edges across Rust, Go (hyphenated module), Python (local + decoy fixture),
///    TypeScript (barrel index.ts + import type), JS/MJS, and C (#include) and verifies every edge.
#[test]
fn sim_six_language_import_oracle() {
    let dir = std::env::temp_dir().join(format!("sightline-sim-graph-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);

    // Rust: mod.rs + cross-subdir crate:: import
    write(
        &dir,
        "Cargo.toml",
        "[package]\nname = \"my-app\"\nversion = \"0.1.0\"\n",
    );
    write(&dir, "src/core/mod.rs", "pub struct Core;\n");
    write(
        &dir,
        "src/ui/view.rs",
        "use crate::core::Core;\npub fn draw(_: Core) {}\n",
    );

    // Go: hyphenated module path in go.mod
    write(
        &dir,
        "go.mod",
        "module github.com/acme/my-service\n\ngo 1.22\n",
    );
    write(
        &dir,
        "internal/auth/auth.go",
        "package auth\nfunc Check() {}\n",
    );
    write(&dir, "cmd/srv/main.go", "package main\nimport \"github.com/acme/my-service/internal/auth\"\nfunc main() { auth.Check() }\n");

    // Python: package + indented function-local import + decoy test fixture with same filename
    write(&dir, "py/engine.py", "def run(): return 1\n");
    write(&dir, "tests/fixtures/engine.py", "def decoy(): return 0\n");
    write(
        &dir,
        "py/worker.py",
        "def start():\n    from engine import run\n    return run()\n",
    );

    // TypeScript: barrel index.ts + import type
    write(
        &dir,
        "web/models/index.ts",
        "export interface User { id: string }\n",
    );
    write(
        &dir,
        "web/app.ts",
        "import type { User } from './models';\nexport const u: User = { id: '1' };\n",
    );

    // JS/MJS: relative import
    write(
        &dir,
        "scripts/util.mjs",
        "export function fmt(x) { return String(x); }\n",
    );
    write(
        &dir,
        "scripts/run.mjs",
        "import { fmt } from './util.mjs';\nconsole.log(fmt(1));\n",
    );

    // C: local #include
    write(&dir, "native/buf.h", "int buf_len(void);\n");
    write(
        &dir,
        "native/buf.c",
        "#include \"buf.h\"\nint buf_len(void) { return 0; }\n",
    );

    let root = dir.to_str().expect("utf8");
    let cases = [
        ("src/core/mod.rs", "src/ui/view.rs"),
        ("internal/auth/auth.go", "cmd/srv/main.go"),
        ("py/engine.py", "py/worker.py"),
        ("web/models/index.ts", "web/app.ts"),
        ("scripts/util.mjs", "scripts/run.mjs"),
        ("native/buf.h", "native/buf.c"),
    ];
    for (target, expected_importer) in cases {
        let out = run_ok(&["deps", target, "--root", root]);
        assert!(
            out.contains(expected_importer),
            "deps({target}) missed expected importer {expected_importer}:\n{out}"
        );
    }

    // Decoy test fixture must NOT steal py/worker.py from py/engine.py
    let decoy = run_ok(&["deps", "tests/fixtures/engine.py", "--root", root]);
    assert!(
        !decoy.contains("py/worker.py"),
        "decoy test fixture stole importer:\n{decoy}"
    );

    let _ = fs::remove_dir_all(&dir);
}

/// 3. Outline <-> Read round-trip consistency oracle across Rust, TS, Python, Go, and WGSL:
///    Every line span emitted by `sightline outline` must be readable via `sightline read file:start-end`.
#[test]
fn sim_outline_read_roundtrip_consistency() {
    let dir = std::env::temp_dir().join(format!("sightline-sim-rt-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);

    write(
        &dir,
        "a.rs",
        "pub struct S { pub x: i32 }\npub fn calc(v: i32) -> i32 { v + 1 }\n",
    );
    write(
        &dir,
        "b.ts",
        "export interface Cfg { ok: boolean }\nexport function boot(c: Cfg) { return c.ok; }\n",
    );
    write(
        &dir,
        "c.py",
        "class Runner:\n    def step(self):\n        return 42\n",
    );
    write(
        &dir,
        "d.go",
        "package d\ntype Opt struct{}\nfunc Init(o Opt) {}\n",
    );
    write(
        &dir,
        "e.wgsl",
        "struct Params { w: u32 }\n@compute @workgroup_size(8, 8)\nfn kernel() {}\n",
    );

    let root = dir.to_str().expect("utf8");
    for file in ["a.rs", "b.ts", "c.py", "d.go", "e.wgsl"] {
        let outline = run_ok(&["outline", "--root", root, file]);
        let mut checked = 0usize;
        for line in outline.lines().skip(1) {
            let Some(span_tok) = line.split_whitespace().next() else {
                continue;
            };
            let Some(nums) = span_tok.strip_prefix('L') else {
                continue;
            };
            let target = format!("{file}:{nums}");
            let slice = run_ok(&["read", "--root", root, &target]);
            assert!(
                slice.contains(&format!("// {file}:L")),
                "bad read header for {target}:\n{slice}"
            );
            checked += 1;
        }
        assert!(
            checked >= 2,
            "expected >=2 outlined items for {file}, got {checked}:\n{outline}"
        );
    }

    let _ = fs::remove_dir_all(&dir);
}

/// 4. Chaos fuzzer: CRLF, multibyte UTF-8, empty files, binary garbage, syntax errors,
///    broken symlinks, and read-only target-repo guarantee.
#[test]
fn sim_chaos_messy_repo_never_panics_or_mutates() {
    let dir = std::env::temp_dir().join(format!("sightline-sim-chaos-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);

    write(&dir, "src/empty.rs", "");
    write(&dir, "src/crlf.ts", "export const π = 3.14;\r\n// INVARIANT: naïve café check\r\nexport function go() { return π; }\r\n");
    write(&dir, "src/syntax_err.py", "def broken(\n    x = [\n");
    fs::write(dir.join("src/garbage.go"), [0x00, 0xff, 0xfe, 0x80, 0x0a]).expect("write binary");
    #[cfg(unix)]
    let _ = std::os::unix::fs::symlink(dir.join("missing.rs"), dir.join("src/dangling.rs"));

    let before: Vec<_> = fs::read_dir(&dir)
        .expect("ls")
        .flatten()
        .map(|e| e.file_name())
        .collect();
    let root = dir.to_str().expect("utf8");

    let map = run_ok(&["map", root]);
    assert!(
        map.contains("naïve café check"),
        "unicode/CRLF invariant missed:\n{map}"
    );
    let _ = run_ok(&["seams", root]);
    let _ = run_ok(&[
        "outline",
        "--root",
        root,
        "src/crlf.ts",
        "src/empty.rs",
        "src/syntax_err.py",
    ]);

    let after: Vec<_> = fs::read_dir(&dir)
        .expect("ls")
        .flatten()
        .map(|e| e.file_name())
        .collect();
    assert_eq!(before, after, "sightline mutated target repo under chaos");

    let _ = fs::remove_dir_all(&dir);
}
