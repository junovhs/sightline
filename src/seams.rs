use crate::walk::{collect, SourceFile};
use regex::Regex;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

type LocMap = BTreeMap<String, Vec<String>>;

pub fn run(root: &Path) -> Result<(), String> {
    let files = collect(root)?;
    let c = |p| Regex::new(p).map_err(|e| format!("regex error: {e}"));
    let (re_tauri, re_fn) = (
        c(r"#\[tauri::command[^\]]*\]")?,
        c(r"\bfn\s+([a-zA-Z0-9_]+)\s*[(<]")?,
    );
    let re_invoke = c(r#"\binvoke\s*(?:<(?:[^<>]|<[^<>]*>)*>)?\s*\(\s*['"]([a-zA-Z0-9_-]+)['"]"#)?;
    let re_emit = c(r#"\.(?:emit\s*\(|emit_to\s*\([^,]+,\s*)"([a-zA-Z0-9_:-]+)""#)?;
    let re_listen = c(r#"\blisten\s*(?:<(?:[^<>]|<[^<>]*>)*>)?\s*\(\s*['"]([a-zA-Z0-9_:-]+)['"]"#)?;
    let (re_ffi, re_wgsl, re_post) = (
        c(r#"extern\s+"C"\s+fn\s+([a-zA-Z0-9_]+)"#)?,
        c(r"@compute\b")?,
        c(r"\.postMessage\s*\(")?,
    );
    let (mut cmds, mut invokes, mut emits, mut listens) =
        (LocMap::new(), LocMap::new(), LocMap::new(), LocMap::new());
    let (mut ffi, mut wgsl, mut post) = (Vec::new(), Vec::new(), BTreeSet::new());
    for f in &files {
        let is_rs = f.ext == "rs";
        let is_js = matches!(f.ext.as_str(), "ts" | "tsx" | "js" | "jsx" | "mjs");
        if is_rs {
            scan_attr_fn(f, &re_tauri, &re_fn, 5, |n, l| {
                cmds.entry(n).or_default().push(l)
            });
        } else if f.ext == "wgsl" {
            scan_attr_fn(f, &re_wgsl, &re_fn, 4, |n, loc| wgsl.push((n, loc)));
            continue;
        } else if !is_js {
            continue;
        }
        for (i, line) in f.content.lines().enumerate() {
            let loc = || format!("{}:{}", f.rel, i + 1);
            if is_rs {
                for cap in re_emit.captures_iter(line) {
                    emits.entry(cap[1].into()).or_default().push(loc());
                }
                if let Some(cap) = re_ffi.captures(line) {
                    ffi.push((cap[1].into(), loc()));
                }
            } else {
                for cap in re_invoke.captures_iter(line) {
                    invokes.entry(cap[1].into()).or_default().push(loc());
                }
                for cap in re_listen.captures_iter(line) {
                    listens.entry(cap[1].into()).or_default().push(loc());
                }
                if re_post.is_match(line) {
                    post.insert(loc());
                }
            }
        }
    }

    println!("# Sightline Seams\n");
    print_paired("Tauri Commands", &cmds, &invokes, "rust-only", "ui-only");
    print_paired("Tauri Events", &emits, &listens, "emit-only", "listen-only");
    for (title, items) in [("C FFI Exports", &ffi), ("WGSL Compute Kernels", &wgsl)] {
        if !items.is_empty() {
            println!("## {title} ({})", items.len());
            for (n, loc) in items {
                println!("  {n:<32} {loc}");
            }
            println!();
        }
    }
    if !post.is_empty() {
        println!("## postMessage Sites ({})", post.len());
        post.iter().for_each(|loc| println!("  {loc}"));
        println!();
    }
    Ok(())
}

fn scan_attr_fn(
    f: &SourceFile,
    attr: &Regex,
    re: &Regex,
    n: usize,
    mut hit: impl FnMut(String, String),
) {
    let ls: Vec<&str> = f.content.lines().collect();
    for (i, line) in ls.iter().enumerate() {
        if attr.is_match(line) {
            for (off, next) in ls[i..ls.len().min(i + n)].iter().enumerate() {
                if let Some(c) = re.captures(next) {
                    hit(c[1].into(), format!("{}:{}", f.rel, i + off + 1));
                    break;
                }
            }
        }
    }
}

fn print_paired(title: &str, left: &LocMap, right: &LocMap, ltag: &str, rtag: &str) {
    if left.is_empty() && right.is_empty() {
        return;
    }
    let all: BTreeSet<&String> = left.keys().chain(right.keys()).collect();
    let paired = all
        .iter()
        .filter(|k| left.contains_key(**k) && right.contains_key(**k))
        .count();
    println!("## {title} ({paired} paired / {} total)", all.len());
    for name in all {
        match (left.get(name), right.get(name)) {
            (Some(l), Some(r)) => {
                println!("  {name:<30} {}  <->  {} ({} calls)", l[0], r[0], r.len())
            }
            (Some(l), None) => println!("  {name:<30} [{ltag}] {}", l[0]),
            (None, Some(r)) => println!("  {name:<30} [{rtag}] {} ({} calls)", r[0], r.len()),
            (None, None) => {}
        }
    }
    println!();
}
