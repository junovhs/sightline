use crate::walk::{collect, is_code_ext, subsystem_of, SourceFile};
use regex::Regex;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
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
        if f.lines >= 800 && is_code_ext(&f.ext) {
            big.insert(f.rel.clone(), f.lines);
        }
    }
    let mut v: Vec<_> = subs.into_iter().collect();
    v.sort_by(|a, b| b.1 .1.cmp(&a.1 .1));
    let sub_rows = v
        .into_iter()
        .map(|(s, (n, l))| format!("{s:<28} {n:>4} files  {l:>7} LOC"))
        .collect();
    section("Subsystems", sub_rows);
    let big_rows = top_counts(big, top)
        .into_iter()
        .map(|(r, l)| format!("{l:>6} LOC  {r}"))
        .collect();
    section("Gravity Wells (>= 800 LOC)", big_rows);
    print_spine_files(&files, top);
    print_invariants(&files, top);
    print_churn(root, days, top);
    Ok(())
}

pub fn deps(root: &Path, file: &Path) -> Result<(), String> {
    let files = collect(root)?;
    let needle = file.to_string_lossy().replace('\\', "/");
    let suf = format!("/{needle}");
    let hit = files
        .iter()
        .find(|f| f.rel == needle || f.rel.ends_with(&suf));
    let target = hit
        .ok_or_else(|| format!("file '{needle}' not found"))?
        .rel
        .clone();
    let graph = import_graph(&files);
    let imports: Vec<_> = graph.get(&target).into_iter().flatten().cloned().collect();
    let importers: Vec<_> = graph
        .iter()
        .filter(|(_, d)| d.contains(&target))
        .map(|(s, _)| s.clone())
        .collect();
    println!("# Deps: {target}\n");
    section(&format!("Imports ({})", imports.len()), imports);
    section(&format!("Imported By ({})", importers.len()), importers);
    Ok(())
}

fn section(title: &str, rows: Vec<String>) {
    if !rows.is_empty() {
        println!("## {title}\n  {}\n", rows.join("\n  "));
    }
}

fn import_graph(files: &[SourceFile]) -> BTreeMap<String, BTreeSet<String>> {
    let known: HashSet<&str> = files.iter().map(|f| f.rel.as_str()).collect();
    let py_re = Regex::new(r"^\s*(?:from|import)\s+([a-zA-Z0-9_]+)").ok();
    let mut stems: HashMap<String, Vec<&str>> = HashMap::new();
    for f in files.iter().filter(|f| is_code_ext(&f.ext)) {
        if let Some(s) = f.path.file_stem().and_then(|s| s.to_str()) {
            stems.entry(s.into()).or_default().push(f.rel.as_str());
        }
    }
    let add_stem = |dsts: &mut BTreeSet<String>, dir: &str, rel: &str, raw: &str| {
        let s = raw
            .rsplit(['/', ':'])
            .next()
            .unwrap_or(raw)
            .trim_start_matches("./");
        if let Some(c) = stems.get(s) {
            if let Some(h) = c.iter().find(|x| x.starts_with(dir) && **x != rel) {
                dsts.insert((*h).into());
            }
        }
    };
    let mut graph = BTreeMap::new();
    for f in files.iter().filter(|f| is_code_ext(&f.ext)) {
        let p = Path::new(&f.rel);
        let mut dsts = BTreeSet::new();
        for (t, _) in omni_ast::resolve_imports(p, &f.content, &known, None, None) {
            if t != f.rel {
                dsts.insert(t);
            }
        }
        let dir = f.rel.rsplit_once('/').map_or("", |(d, _)| d);
        if dsts.is_empty() || f.ext == "py" {
            for raw in omni_ast::extract_import_strings(p, &f.content, None) {
                add_stem(&mut dsts, dir, &f.rel, &raw);
            }
        }
        if f.ext == "py" {
            if let Some(re) = &py_re {
                for c in f.content.lines().filter_map(|l| re.captures(l)) {
                    add_stem(&mut dsts, dir, &f.rel, &c[1]);
                }
            }
        }
        graph.insert(f.rel.clone(), dsts);
    }
    graph
}

fn top_counts(map: HashMap<String, usize>, top: usize) -> Vec<(String, usize)> {
    let mut v: Vec<_> = map.into_iter().filter(|(_, n)| *n > 0).collect();
    v.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    v.truncate(top);
    v
}

fn print_spine_files(files: &[SourceFile], top: usize) {
    let loc: HashMap<&str, usize> = files.iter().map(|f| (f.rel.as_str(), f.lines)).collect();
    let mut fan_in: HashMap<String, usize> = HashMap::new();
    for dsts in import_graph(files).into_values() {
        for d in dsts {
            *fan_in.entry(d).or_default() += 1;
        }
    }
    let mut rows = Vec::new();
    for (r, n) in top_counts(fan_in, top) {
        let l = loc.get(r.as_str()).copied().unwrap_or(0);
        rows.push(format!("in:{n:<3} {l:>6} LOC  {r}"));
    }
    section("Spine Files (highest import fan-in)", rows);
}

fn print_invariants(files: &[SourceFile], top: usize) {
    let Ok(re) = Regex::new(r"(?i)(?:^|//|#|/\*)\s*(INVARIANT|CRITICAL|SAFETY):\s*(.+)") else {
        return;
    };
    let mut hits = Vec::new();
    for f in files.iter().filter(|f| is_code_ext(&f.ext)) {
        let lines: Vec<&str> = f.content.lines().collect();
        for (i, line) in lines.iter().enumerate() {
            if let Some(c) = re.captures(line) {
                let mut msg = c[2].trim().trim_end_matches("*/").trim().to_string();
                for next in &lines[i + 1..] {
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
    let title = format!("Invariants ({} tagged)", hits.len());
    hits.truncate(top);
    section(&title, hits);
}

fn print_churn(root: &Path, days: u32, top: usize) {
    let since = format!("--since={days} days ago");
    let args = ["log", &since, "--name-only", "--format="];
    let Ok(out) = Command::new("git").args(args).current_dir(root).output() else {
        return;
    };
    let mut counts: HashMap<String, usize> = HashMap::new();
    if out.status.success() {
        for p in String::from_utf8_lossy(&out.stdout).lines().map(str::trim) {
            if !p.is_empty() {
                *counts.entry(p.into()).or_default() += 1;
            }
        }
    }
    let mut rows = Vec::new();
    for (p, n) in top_counts(counts, top) {
        rows.push(format!("{n:>3}x  {p}"));
    }
    section(&format!("Recent Churn (last {days}d)"), rows);
}
