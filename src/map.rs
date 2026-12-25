use crate::walk::{collect, import_graph, is_code_ext, subsystem_of, SourceFile};
use regex::Regex;
use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use std::process::Command;

pub fn run(root: &Path, days: u32, top: usize) -> Result<(), String> {
    let files = collect(root)?;
    let total: usize = files.iter().map(|f| f.lines).sum();
    println!("# Sightline Map ({} files, {total} LOC)\n", files.len());
    let mut subs: BTreeMap<String, (usize, usize)> = BTreeMap::new();
    let mut big = HashMap::new();
    for f in &files {
        let e = subs.entry(subsystem_of(&f.rel)).or_default();
        (e.0, e.1) = (e.0 + 1, e.1 + f.lines);
        if is_code_ext(&f.ext) {
            big.insert(f.rel.clone(), f.lines);
        }
    }
    let mut v: Vec<_> = subs.into_iter().collect();
    v.sort_by(|a, b| b.1 .1.cmp(&a.1 .1));
    println!("## Subsystems");
    v.into_iter()
        .for_each(|(s, (n, l))| println!("  {s:<28} {n:>4} files  {l:>7} LOC"));
    println!("\n## Largest Files ([well] >= 800 LOC)");
    for (r, l) in top_counts(big, top) {
        let tag = if l >= 800 { "  [well]" } else { "" };
        println!("  {l:>6} LOC  {r}{tag}");
    }
    let loc: HashMap<&str, usize> = files.iter().map(|f| (f.rel.as_str(), f.lines)).collect();
    let mut fan: HashMap<String, usize> = HashMap::new();
    for dsts in import_graph(root, &files).into_values() {
        dsts.into_iter()
            .for_each(|d| *fan.entry(d).or_default() += 1);
    }
    let spine = top_counts(fan, top);
    if !spine.is_empty() {
        println!("\n## Spine Files (highest import fan-in)");
        for (r, n) in spine {
            let l = loc.get(r.as_str()).copied().unwrap_or(0);
            println!("  in:{n:<3} {l:>6} LOC  {r}");
        }
    }
    println!();
    print_invariants(&files, top);
    let since = format!("--since={days} days ago");
    let args = ["log", &since, "--name-only", "--format="];
    if let Ok(out) = Command::new("git").args(args).current_dir(root).output() {
        let mut counts: HashMap<String, usize> = HashMap::new();
        if out.status.success() {
            for p in String::from_utf8_lossy(&out.stdout).lines().map(str::trim) {
                if !p.is_empty() {
                    *counts.entry(p.into()).or_default() += 1;
                }
            }
        }
        let churn = top_counts(counts, top);
        if !churn.is_empty() {
            println!("## Recent Churn (last {days}d)");
            churn
                .into_iter()
                .for_each(|(p, n)| println!("  {n:>3}x  {p}"));
            println!();
        }
    }
    Ok(())
}

pub fn deps(root: &Path, file: &Path) -> Result<(), String> {
    let files = collect(root)?;
    let can = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
    let rel = file
        .strip_prefix(&can)
        .or_else(|_| file.strip_prefix(root))
        .unwrap_or(file);
    let needle = rel.to_string_lossy().replace('\\', "/");
    let suf = format!("/{needle}");
    let hit = files
        .iter()
        .find(|f| f.rel == needle || f.rel.ends_with(&suf));
    let target = hit
        .ok_or_else(|| format!("file '{needle}' not found"))?
        .rel
        .clone();
    let graph = import_graph(root, &files);
    println!("# Deps: {target}\n");
    let imports: Vec<_> = graph.get(&target).into_iter().flatten().cloned().collect();
    if !imports.is_empty() {
        println!(
            "## Imports ({})\n  {}\n",
            imports.len(),
            imports.join("\n  ")
        );
    }
    let mut importers = Vec::new();
    for (s, d) in &graph {
        if d.contains(&target) {
            importers.push(s.clone());
        }
    }
    if !importers.is_empty() {
        println!(
            "## Imported By ({})\n  {}\n",
            importers.len(),
            importers.join("\n  ")
        );
    }
    Ok(())
}

fn top_counts(map: HashMap<String, usize>, top: usize) -> Vec<(String, usize)> {
    let mut v: Vec<_> = map.into_iter().filter(|(_, n)| *n > 0).collect();
    v.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    v.truncate(top);
    v
}

fn print_invariants(files: &[SourceFile], top: usize) {
    let Ok(re) = Regex::new(r"(?i)(?:^|//|#|/\*)\s*(INVARIANT|CRITICAL|SAFETY):\s*(.+)") else {
        return;
    };
    let mut hits = Vec::new();
    for f in files.iter().filter(|f| is_code_ext(&f.ext)) {
        let ls: Vec<&str> = f.content.lines().collect();
        for (i, line) in ls.iter().enumerate() {
            if let Some(c) = re.captures(line) {
                let mut msg = c[2].trim().trim_end_matches("*/").trim().to_string();
                for next in &ls[i + 1..] {
                    let t = next.trim();
                    let Some(s) = t.strip_prefix("//").or_else(|| t.strip_prefix('#')) else {
                        break;
                    };
                    let s = s.trim_start_matches('/').trim();
                    if s.is_empty() || re.is_match(next) {
                        break;
                    }
                    msg.push(' ');
                    msg.push_str(s);
                }
                hits.push(format!(
                    "[{}] {}:{} — {msg}",
                    c[1].to_uppercase(),
                    f.rel,
                    i + 1
                ));
            }
        }
    }
    println!("## Invariants ({} tagged)", hits.len());
    hits.into_iter().take(top).for_each(|h| println!("  {h}"));
    println!();
}
