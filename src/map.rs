use crate::walk::{collect, is_code_ext, subsystem_of, SourceFile};
use regex::Regex;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;
use std::process::Command;

pub fn run(root: &Path, days: u32, top: usize) -> Result<(), String> {
    let files = collect(root)?;
    let total_lines: usize = files.iter().map(|f| f.lines).sum();
    println!(
        "# Sightline Map ({} files, {} LOC)\n",
        files.len(),
        total_lines
    );

    print_subsystems(&files);
    print_gravity_wells(&files, top);
    print_spine_files(&files, top);
    print_invariants(&files, top);
    print_churn(root, days, top);
    Ok(())
}

fn print_subsystems(files: &[SourceFile]) {
    let mut subs: BTreeMap<String, (usize, usize)> = BTreeMap::new();
    for f in files {
        let entry = subs.entry(subsystem_of(&f.rel)).or_default();
        entry.0 += 1;
        entry.1 += f.lines;
    }
    let mut rows: Vec<_> = subs.into_iter().collect();
    rows.sort_by(|a, b| b.1 .1.cmp(&a.1 .1));
    println!("## Subsystems");
    for (sub, (count, loc)) in rows {
        println!("  {sub:<28} {count:>4} files  {loc:>7} LOC");
    }
    println!();
}

fn print_gravity_wells(files: &[SourceFile], top: usize) {
    let mut big: Vec<&SourceFile> = files
        .iter()
        .filter(|f| f.lines >= 800 && is_code_ext(&f.ext))
        .collect();
    if big.is_empty() {
        return;
    }
    big.sort_by(|a, b| b.lines.cmp(&a.lines));
    println!("## Gravity Wells (>= 800 LOC — run `sightline outline <file>` before reading)");
    for f in big.into_iter().take(top) {
        println!("  {:>6} LOC  {}", f.lines, f.rel);
    }
    println!();
}

fn print_spine_files(files: &[SourceFile], top: usize) {
    let known: HashSet<&str> = files.iter().map(|f| f.rel.as_str()).collect();
    let mut by_stem: HashMap<String, Vec<&str>> = HashMap::new();
    for f in files.iter().filter(|f| is_code_ext(&f.ext)) {
        if let Some(stem) = f.path.file_stem().and_then(|s| s.to_str()) {
            by_stem
                .entry(stem.to_string())
                .or_default()
                .push(f.rel.as_str());
        }
    }

    let mut fan_in: HashMap<String, usize> = HashMap::new();
    let mut lines_by_rel: HashMap<&str, usize> = HashMap::new();
    for f in files {
        lines_by_rel.insert(f.rel.as_str(), f.lines);
        if !is_code_ext(&f.ext) {
            continue;
        }
        let mut targets: HashSet<String> = HashSet::new();
        for (target, _) in
            omni_ast::resolve_imports(Path::new(&f.rel), &f.content, &known, None, None)
        {
            if target != f.rel {
                targets.insert(target);
            }
        }
        // Fallback: resolve local Rust/TS module stems when crate prefixes differ from repo root.
        if targets.is_empty() {
            let dir = f.rel.rsplit_once('/').map_or("", |(d, _)| d);
            for raw in omni_ast::extract_import_strings(Path::new(&f.rel), &f.content, None) {
                let stem = raw
                    .rsplit(['/', ':'])
                    .next()
                    .unwrap_or(&raw)
                    .trim_start_matches("./");
                if let Some(cands) = by_stem.get(stem) {
                    if let Some(hit) = cands.iter().find(|c| c.starts_with(dir) && **c != f.rel) {
                        targets.insert((*hit).to_string());
                    }
                }
            }
        }
        for t in targets {
            *fan_in.entry(t).or_default() += 1;
        }
    }

    let mut ranked: Vec<_> = fan_in.into_iter().filter(|(_, n)| *n > 0).collect();
    ranked.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    if ranked.is_empty() {
        return;
    }
    println!("## Spine Files (highest import fan-in)");
    for (rel, count) in ranked.into_iter().take(top) {
        let loc = lines_by_rel.get(rel.as_str()).copied().unwrap_or(0);
        println!("  in:{count:<3} {loc:>6} LOC  {rel}");
    }
    println!();
}

fn print_invariants(files: &[SourceFile], top: usize) {
    let Ok(re) = Regex::new(r"(?i)(?:^|//|#|/\*)\s*(INVARIANT|CRITICAL|SAFETY):\s*(.+)") else {
        return;
    };
    let mut hits = Vec::new();
    for f in files.iter().filter(|f| is_code_ext(&f.ext)) {
        for (idx, line) in f.content.lines().enumerate() {
            if let Some(cap) = re.captures(line) {
                let tag = cap.get(1).map_or("", |m| m.as_str()).to_uppercase();
                let msg = cap
                    .get(2)
                    .map_or("", |m| m.as_str())
                    .trim()
                    .trim_end_matches("*/")
                    .trim();
                hits.push((format!("{}:{}", f.rel, idx + 1), tag, msg.to_string()));
            }
        }
    }
    if hits.is_empty() {
        return;
    }
    println!("## Invariants ({} tagged)", hits.len());
    for (loc, tag, msg) in hits.into_iter().take(top) {
        println!("  [{tag}] {loc} — {msg}");
    }
    println!();
}

fn print_churn(root: &Path, days: u32, top: usize) {
    let Ok(out) = Command::new("git")
        .args([
            "log",
            &format!("--since={days} days ago"),
            "--name-only",
            "--format=",
        ])
        .current_dir(root)
        .output()
    else {
        return;
    };
    if !out.status.success() {
        return;
    }
    let mut counts: HashMap<String, usize> = HashMap::new();
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        let path = line.trim();
        if !path.is_empty() {
            *counts.entry(path.to_string()).or_default() += 1;
        }
    }
    let mut ranked: Vec<_> = counts.into_iter().collect();
    ranked.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    if ranked.is_empty() {
        return;
    }
    println!("## Recent Churn (last {days}d)");
    for (path, n) in ranked.into_iter().take(top) {
        println!("  {n:>3}x  {path}");
    }
    println!();
}
