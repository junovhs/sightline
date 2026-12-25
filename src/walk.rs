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

const SKIP: &str = ".git .venv venv node_modules dist dist-release build __pycache__ .ishoo .semmap .ruff_cache gen";
const EXTS: &str = "rs ts tsx js jsx mjs cjs py go c cc cpp h hpp swift wgsl css html";

pub fn collect(root: &Path) -> Result<Vec<SourceFile>, String> {
    let root = root
        .canonicalize()
        .map_err(|e| format!("{}: {e}", root.display()))?;
    let mut out = Vec::new();
    let walker = WalkBuilder::new(&root)
        .hidden(true)
        .filter_entry(|e| {
            let (n, p) = (e.file_name().to_str().unwrap_or(""), e.path());
            let ct = n == "target" && (p.join("CACHEDIR.TAG").exists() || p.join("debug").is_dir());
            !(e.file_type().is_some_and(|t| t.is_dir())
                && (ct || SKIP.split_whitespace().any(|d| d == n)))
        })
        .build();
    for entry in walker.flatten() {
        let path = entry.into_path();
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_lowercase();
        if path.is_file() && EXTS.split_whitespace().any(|x| x == ext) {
            if let Ok(content) = fs::read_to_string(&path) {
                let p = path.strip_prefix(&root).unwrap_or(&path);
                let rel = p.to_string_lossy().replace('\\', "/");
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
    }
    out.sort_by(|a, b| a.rel.cmp(&b.rel));
    Ok(out)
}

pub fn import_graph(root: &Path, files: &[SourceFile]) -> BTreeMap<String, BTreeSet<String>> {
    let find = |f, pat| {
        let re = Regex::new(pat).ok()?;
        fs::read_to_string(root.join(f))
            .ok()?
            .lines()
            .find_map(|l| Some(re.captures(l)?[1].into()))
    };
    let go: Option<String> = find("go.mod", r"^\s*module\s+(\S+)");
    let rs: Option<String> =
        find("Cargo.toml", r#"^\s*name\s*=\s*"([^"]+)""#).map(|s: String| s.replace('-', "_"));
    let known: HashSet<&str> = files.iter().map(|f| f.rel.as_str()).collect();
    let py_re = Regex::new(r"^\s*(?:from|import)\s+([a-zA-Z0-9_]+)").ok();
    let mut stems: HashMap<String, Vec<&str>> = HashMap::new();
    for f in files.iter().filter(|f| is_code_ext(&f.ext)) {
        if let Some(s) = f.path.file_stem().and_then(|s| s.to_str()) {
            let d = f.rel.rsplit_once('/').map_or("", |(d, _)| d);
            let k = if matches!(s, "mod" | "index" | "__init__") {
                d.rsplit('/').next().unwrap_or(s)
            } else {
                s
            };
            stems.entry(k.into()).or_default().push(f.rel.as_str());
        }
    }
    let add = |dsts: &mut BTreeSet<String>, dir: &str, scope: &str, rel: &str, raw: &str| {
        let s = raw
            .rsplit(['/', ':'])
            .next()
            .unwrap_or(raw)
            .trim_start_matches("./");
        if let Some(c) = stems.get(s) {
            for pfx in [dir, scope] {
                if let Some(h) = c
                    .iter()
                    .find(|x| x.starts_with(pfx) && **x != rel && !x.starts_with("tests/"))
                {
                    dsts.insert((*h).into());
                    break;
                }
            }
        }
    };
    let mut graph = BTreeMap::new();
    for f in files.iter().filter(|f| is_code_ext(&f.ext)) {
        let (p, mut dsts) = (Path::new(&f.rel), BTreeSet::new());
        for (t, _) in omni_ast::resolve_imports(p, &f.content, &known, rs.as_deref(), go.as_deref())
        {
            if t != f.rel {
                dsts.insert(t);
            }
        }
        let dir = f.rel.rsplit_once('/').map_or("", |(d, _)| d);
        let scope = match f.rel.find("/src/") {
            Some(i) => &f.rel[..i + 5],
            None if f.rel.starts_with("src/") => "src/",
            None => dir,
        };
        if dsts.is_empty() || matches!(f.ext.as_str(), "rs" | "py") {
            for r in omni_ast::extract_import_strings(p, &f.content, rs.as_deref()) {
                add(&mut dsts, dir, scope, &f.rel, &r);
            }
        }
        if let Some(re) = py_re.as_ref().filter(|_| f.ext == "py") {
            for c in f.content.lines().filter_map(|l| re.captures(l)) {
                add(&mut dsts, dir, scope, &f.rel, &c[1]);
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
