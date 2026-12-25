use crate::walk::{collect, SourceFile};
use regex::Regex;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

type LocMap = BTreeMap<String, Vec<String>>;

pub fn run(root: &Path) -> Result<(), String> {
    let files = collect(root)?;
    let mut tauri_cmds: LocMap = BTreeMap::new();
    let mut invokes: LocMap = BTreeMap::new();
    let mut emits: LocMap = BTreeMap::new();
    let mut listens: LocMap = BTreeMap::new();
    let mut ffi_fns: Vec<(String, String)> = Vec::new();
    let mut wgsl_kernels: Vec<(String, String)> = Vec::new();
    let mut post_msgs: BTreeSet<String> = BTreeSet::new();

    let re_tauri = compile(r"#\[tauri::command[^\]]*\]")?;
    let re_fn = compile(r"\bfn\s+([a-zA-Z0-9_]+)\s*[(<]")?;
    let re_invoke = compile(r#"\binvoke\s*(?:<(?:[^<>]|<[^<>]*>)*>)?\s*\(\s*['"]([a-zA-Z0-9_-]+)['"]"#)?;
    let re_emit = compile(r#"\.(?:emit\s*\(|emit_to\s*\([^,]+,\s*)"([a-zA-Z0-9_:-]+)""#)?;
    let re_listen = compile(r#"\blisten\s*(?:<(?:[^<>]|<[^<>]*>)*>)?\s*\(\s*['"]([a-zA-Z0-9_:-]+)['"]"#)?;
    let re_ffi = compile(r#"extern\s+"C"\s+fn\s+([a-zA-Z0-9_]+)"#)?;
    let re_wgsl_attr = compile(r"@compute\b")?;
    let re_post = compile(r"\.postMessage\s*\(")?;

    for f in &files {
        match f.ext.as_str() {
            "rs" => scan_rust(f, &re_tauri, &re_fn, &re_emit, &re_ffi, &mut tauri_cmds, &mut emits, &mut ffi_fns),
            "ts" | "tsx" | "js" | "jsx" | "mjs" => {
                scan_js(f, &re_invoke, &re_listen, &re_post, &mut invokes, &mut listens, &mut post_msgs);
            }
            "wgsl" => scan_wgsl(f, &re_wgsl_attr, &re_fn, &mut wgsl_kernels),
            _ => {}
        }
    }

    println!("# Sightline Seams\n");
    print_paired("Tauri Commands (Rust #[tauri::command] <-> UI invoke)", &tauri_cmds, &invokes, "rust-only", "ui-only");
    print_paired("Tauri Events (Rust emit <-> UI listen)", &emits, &listens, "emit-only", "listen-only");

    if !ffi_fns.is_empty() {
        println!("## C FFI Exports ({})", ffi_fns.len());
        for (name, loc) in &ffi_fns {
            println!("  {name:<32} {loc}");
        }
        println!();
    }
    if !wgsl_kernels.is_empty() {
        println!("## WGSL Compute Kernels ({})", wgsl_kernels.len());
        for (name, loc) in &wgsl_kernels {
            println!("  {name:<32} {loc}");
        }
        println!();
    }
    if !post_msgs.is_empty() {
        println!("## postMessage Sites ({})", post_msgs.len());
        for loc in &post_msgs {
            println!("  {loc}");
        }
        println!();
    }
    Ok(())
}

fn compile(pat: &str) -> Result<Regex, String> {
    Regex::new(pat).map_err(|e| format!("regex error: {e}"))
}

#[allow(clippy::too_many_arguments)]
fn scan_rust(
    f: &SourceFile,
    re_tauri: &Regex,
    re_fn: &Regex,
    re_emit: &Regex,
    re_ffi: &Regex,
    cmds: &mut LocMap,
    emits: &mut LocMap,
    ffi: &mut Vec<(String, String)>,
) {
    let lines: Vec<&str> = f.content.lines().collect();
    for (i, line) in lines.iter().enumerate() {
        if re_tauri.is_match(line) {
            for (off, next) in lines[i..lines.len().min(i + 5)].iter().enumerate() {
                if let Some(cap) = re_fn.captures(next) {
                    let name = cap[1].to_string();
                    cmds.entry(name).or_default().push(format!("{}:{}", f.rel, i + off + 1));
                    break;
                }
            }
        }
        for cap in re_emit.captures_iter(line) {
            emits.entry(cap[1].to_string()).or_default().push(format!("{}:{}", f.rel, i + 1));
        }
        if let Some(cap) = re_ffi.captures(line) {
            ffi.push((cap[1].to_string(), format!("{}:{}", f.rel, i + 1)));
        }
    }
}

fn scan_js(
    f: &SourceFile,
    re_invoke: &Regex,
    re_listen: &Regex,
    re_post: &Regex,
    invokes: &mut LocMap,
    listens: &mut LocMap,
    post_msgs: &mut BTreeSet<String>,
) {
    for (i, line) in f.content.lines().enumerate() {
        for cap in re_invoke.captures_iter(line) {
            invokes.entry(cap[1].to_string()).or_default().push(format!("{}:{}", f.rel, i + 1));
        }
        for cap in re_listen.captures_iter(line) {
            listens.entry(cap[1].to_string()).or_default().push(format!("{}:{}", f.rel, i + 1));
        }
        if re_post.is_match(line) {
            post_msgs.insert(format!("{}:{}", f.rel, i + 1));
        }
    }
}

fn scan_wgsl(f: &SourceFile, re_attr: &Regex, re_fn: &Regex, out: &mut Vec<(String, String)>) {
    let lines: Vec<&str> = f.content.lines().collect();
    for (i, line) in lines.iter().enumerate() {
        if re_attr.is_match(line) {
            for (off, next) in lines[i..lines.len().min(i + 4)].iter().enumerate() {
                if let Some(cap) = re_fn.captures(next) {
                    out.push((cap[1].to_string(), format!("{}:{}", f.rel, i + off + 1)));
                    break;
                }
            }
        }
    }
}

fn print_paired(title: &str, left: &LocMap, right: &LocMap, left_tag: &str, right_tag: &str) {
    if left.is_empty() && right.is_empty() {
        return;
    }
    let all: BTreeSet<&String> = left.keys().chain(right.keys()).collect();
    let paired = all.iter().filter(|k| left.contains_key(**k) && right.contains_key(**k)).count();
    println!("## {title} ({paired} paired / {} total)", all.len());
    for name in all {
        match (left.get(name), right.get(name)) {
            (Some(l), Some(r)) => println!("  {name:<30} {}  <->  {} ({} calls)", first(l), first(r), r.len()),
            (Some(l), None) => println!("  {name:<30} [{left_tag}] {}", first(l)),
            (None, Some(r)) => println!("  {name:<30} [{right_tag}] {} ({} calls)", first(r), r.len()),
            (None, None) => {}
        }
    }
    println!();
}

fn first(v: &[String]) -> &str {
    v.first().map_or("", String::as_str)
}
