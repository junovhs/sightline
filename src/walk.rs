use ignore::WalkBuilder;
use regex::Regex;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

pub struct SourceFile {
    pub rel: String,
    pub path: PathBuf,
    pub ext: String,
    pub content: String,
    pub lines: usize,
}

const SKIP: &str = ".git .venv venv node_modules target dist dist-release build __pycache__ .ishoo .semmap .ruff_cache gen";
const EXTS: &str = "rs ts tsx js jsx mjs cjs py go c cc cpp h hpp swift wgsl css html";

pub fn collect(root: &Path) -> Result<Vec<SourceFile>, String> {
    let root = root
        .canonicalize()
        .map_err(|e| format!("{}: {e}", root.display()))?;
    let mut out = Vec::new();
    let walker = WalkBuilder::new(&root)
        .hidden(true)
        .filter_entry(|e| {
            let n = e.file_name().to_str().unwrap_or("");
            !(e.file_type().is_some_and(|t| t.is_dir()) && SKIP.split_whitespace().any(|d| d == n))
        })
        .build();
    for entry in walker.flatten() {
        let path = entry.into_path();
        if !path.is_file() {
            continue;
        }
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_lowercase();
        if !EXTS.split_whitespace().any(|x| x == ext) {
            continue;
        }
        if let Ok(content) = fs::read_to_string(&path) {
            let rel = path
                .strip_prefix(&root)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            let lines = content.lines().count();
            out.push(SourceFile {
                rel,
                path,
                ext,
                content,
                lines,
            });
        }
    }
    out.sort_by(|a, b| a.rel.cmp(&b.rel));
    Ok(out)
}

pub fn import_graph(root: &Path, files: &[SourceFile]) -> BTreeMap<String, BTreeSet<String>> {
    let go = fs::read_to_string(root.join("go.mod")).ok().and_then(|s| {
        s.lines().find_map(|l| {
            l.trim()
                .strip_prefix("module ")
                .map(|m| m.trim().to_string())
        })
    });
    let rs = fs::read_to_string(root.join("Cargo.toml"))
        .ok()
        .and_then(|s| {
            s.lines().find_map(|l| {
                let v = l
                    .trim()
                    .strip_prefix("name")?
                    .trim()
                    .strip_prefix('=')?
                    .trim();
                Some(v.trim_matches('"').replace('-', "_"))
            })
        });
    let known: HashSet<&str> = files.iter().map(|f| f.rel.as_str()).collect();
    let py_re = Regex::new(r"^\s*(?:from|import)\s+([a-zA-Z0-9_]+)").ok();
    let mut stems: HashMap<String, Vec<&str>> = HashMap::new();
    for f in files.iter().filter(|f| is_code_ext(&f.ext)) {
        if let Some(s) = f.path.file_stem().and_then(|s| s.to_str()) {
            stems.entry(s.into()).or_default().push(f.rel.as_str());
        }
    }
    let add = |dsts: &mut BTreeSet<String>, dir: &str, rel: &str, raw: &str| {
        let s = raw
            .rsplit(['/', ':'])
            .next()
            .unwrap_or(raw)
            .trim_start_matches("./");
        if let Some(h) = stems
            .get(s)
            .and_then(|c| c.iter().find(|x| x.starts_with(dir) && **x != rel))
        {
            dsts.insert((*h).into());
        }
    };
    let mut graph = BTreeMap::new();
    for f in files.iter().filter(|f| is_code_ext(&f.ext)) {
        let p = Path::new(&f.rel);
        let mut dsts = BTreeSet::new();
        let resolved =
            omni_ast::resolve_imports(p, &f.content, &known, rs.as_deref(), go.as_deref());
        for (t, _) in resolved {
            if t != f.rel {
                dsts.insert(t);
            }
        }
        let dir = f.rel.rsplit_once('/').map_or("", |(d, _)| d);
        if dsts.is_empty() || f.ext == "py" {
            for raw in omni_ast::extract_import_strings(p, &f.content, rs.as_deref()) {
                add(&mut dsts, dir, &f.rel, &raw);
            }
        }
        if let Some(re) = py_re.as_ref().filter(|_| f.ext == "py") {
            for c in f.content.lines().filter_map(|l| re.captures(l)) {
                add(&mut dsts, dir, &f.rel, &c[1]);
            }
        }
        graph.insert(f.rel.clone(), dsts);
    }
    graph
}

pub fn subsystem_of(rel: &str) -> String {
    let mut it = rel.split('/');
    match (it.next(), it.next(), it.next()) {
        (Some(a), Some(b), Some(_)) => format!("{a}/{b}"),
        (Some(a), Some(_), None) => a.into(),
        _ => "(root)".into(),
    }
}

pub fn is_code_ext(ext: &str) -> bool {
    !matches!(ext, "css" | "html")
}
