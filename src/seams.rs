use crate::walk::{collect, SourceFile};
use regex::Regex;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

type LocMap = BTreeMap<String, Vec<String>>;

#[derive(Default)]
struct Seams {
    cmds: LocMap,
    invokes: LocMap,
    emits: LocMap,
    listens: LocMap,
    ffi: Vec<(String, String)>,
    wgsl: Vec<(String, String)>,
    post: BTreeSet<String>,
}

pub fn run(root: &Path) -> Result<(), String> {
    let files = collect(root)?;
    let re = Regexes::new()?;
    let mut s = Seams::default();

    for f in &files {
        match f.ext.as_str() {
            "rs" => scan_rust(f, &re, &mut s),
            "ts" | "tsx" | "js" | "jsx" | "mjs" => scan_js(f, &re, &mut s),
            "wgsl" => scan_attr_fn(f, &re.wgsl, &re.fn_name, 4, |n, loc| s.wgsl.push((n, loc))),
            _ => {}
        }
    }

    println!("# Sightline Seams\n");
    print_paired(
        "Tauri Commands (Rust <-> UI)",
        &s.cmds,
        &s.invokes,
        "rust-only",
        "ui-only",
    );
    print_paired(
        "Tauri Events (emit <-> listen)",
        &s.emits,
        &s.listens,
        "emit-only",
        "listen-only",
    );
    print_list("C FFI Exports", &s.ffi);
    print_list("WGSL Compute Kernels", &s.wgsl);
    if !s.post.is_empty() {
        println!("## postMessage Sites ({})", s.post.len());
        s.post.iter().for_each(|loc| println!("  {loc}"));
        println!();
    }
    Ok(())
}

struct Regexes {
    tauri: Regex,
    fn_name: Regex,
    invoke: Regex,
    emit: Regex,
    listen: Regex,
    ffi: Regex,
    wgsl: Regex,
    post: Regex,
}

impl Regexes {
    fn new() -> Result<Self, String> {
        let c = |p| Regex::new(p).map_err(|e| format!("regex error: {e}"));
        Ok(Self {
            tauri: c(r"#\[tauri::command[^\]]*\]")?,
            fn_name: c(r"\bfn\s+([a-zA-Z0-9_]+)\s*[(<]")?,
            invoke: c(r#"\binvoke\s*(?:<(?:[^<>]|<[^<>]*>)*>)?\s*\(\s*['"]([a-zA-Z0-9_-]+)['"]"#)?,
            emit: c(r#"\.(?:emit\s*\(|emit_to\s*\([^,]+,\s*)"([a-zA-Z0-9_:-]+)""#)?,
            listen: c(r#"\blisten\s*(?:<(?:[^<>]|<[^<>]*>)*>)?\s*\(\s*['"]([a-zA-Z0-9_:-]+)['"]"#)?,
            ffi: c(r#"extern\s+"C"\s+fn\s+([a-zA-Z0-9_]+)"#)?,
            wgsl: c(r"@compute\b")?,
            post: c(r"\.postMessage\s*\(")?,
        })
    }
}

fn scan_rust(f: &SourceFile, re: &Regexes, s: &mut Seams) {
    scan_attr_fn(f, &re.tauri, &re.fn_name, 5, |n, loc| {
        push(&mut s.cmds, n, loc)
    });
    for (i, line) in f.content.lines().enumerate() {
        let loc = || format!("{}:{}", f.rel, i + 1);
        for cap in re.emit.captures_iter(line) {
            push(&mut s.emits, cap[1].to_string(), loc());
        }
        if let Some(cap) = re.ffi.captures(line) {
            s.ffi.push((cap[1].to_string(), loc()));
        }
    }
}

fn scan_js(f: &SourceFile, re: &Regexes, s: &mut Seams) {
    for (i, line) in f.content.lines().enumerate() {
        let loc = || format!("{}:{}", f.rel, i + 1);
        for cap in re.invoke.captures_iter(line) {
            push(&mut s.invokes, cap[1].to_string(), loc());
        }
        for cap in re.listen.captures_iter(line) {
            push(&mut s.listens, cap[1].to_string(), loc());
        }
        if re.post.is_match(line) {
            s.post.insert(loc());
        }
    }
}

fn scan_attr_fn(
    f: &SourceFile,
    attr: &Regex,
    fn_re: &Regex,
    lookahead: usize,
    mut on_hit: impl FnMut(String, String),
) {
    let lines: Vec<&str> = f.content.lines().collect();
    for (i, line) in lines.iter().enumerate() {
        if attr.is_match(line) {
            for (off, next) in lines[i..lines.len().min(i + lookahead)].iter().enumerate() {
                if let Some(cap) = fn_re.captures(next) {
                    on_hit(cap[1].to_string(), format!("{}:{}", f.rel, i + off + 1));
                    break;
                }
            }
        }
    }
}

fn push(map: &mut LocMap, key: String, loc: String) {
    map.entry(key).or_default().push(loc);
}

fn print_list(title: &str, items: &[(String, String)]) {
    if items.is_empty() {
        return;
    }
    println!("## {title} ({})", items.len());
    for (name, loc) in items {
        println!("  {name:<32} {loc}");
    }
    println!();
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
