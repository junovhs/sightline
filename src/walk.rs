use ignore::WalkBuilder;
use std::fs;
use std::path::{Path, PathBuf};

pub struct SourceFile {
    pub rel: String,
    pub path: PathBuf,
    pub ext: String,
    pub content: String,
    pub lines: usize,
}

const SKIP_DIRS: &[&str] = &[
    ".git", ".venv", "venv", "node_modules", "target", "dist", "dist-release",
    "build", "__pycache__", ".ishoo", ".semmap", ".ruff_cache", "gen",
];

const SOURCE_EXTS: &[&str] = &[
    "rs", "ts", "tsx", "js", "jsx", "mjs", "cjs", "py", "go",
    "c", "cc", "cpp", "h", "hpp", "swift", "wgsl", "css", "html",
];

pub fn collect(root: &Path) -> Result<Vec<SourceFile>, String> {
    let root = root.canonicalize().map_err(|e| format!("{}: {e}", root.display()))?;
    let mut out = Vec::new();
    let walker = WalkBuilder::new(&root)
        .hidden(true)
        .git_ignore(true)
        .git_global(true)
        .git_exclude(true)
        .filter_entry(|entry| {
            let name = entry.file_name().to_str().unwrap_or("");
            !(entry.file_type().is_some_and(|t| t.is_dir()) && SKIP_DIRS.contains(&name))
        })
        .build();

    for entry in walker.flatten() {
        if !entry.file_type().is_some_and(|t| t.is_file()) {
            continue;
        }
        let path = entry.into_path();
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
        if !SOURCE_EXTS.contains(&ext.as_str()) {
            continue;
        }
        let Ok(content) = fs::read_to_string(&path) else {
            continue;
        };
        let rel = path
            .strip_prefix(&root)
            .unwrap_or(&path)
            .to_string_lossy()
            .replace('\\', "/");
        let lines = content.lines().count();
        out.push(SourceFile { rel, path, ext, content, lines });
    }
    out.sort_by(|a, b| a.rel.cmp(&b.rel));
    Ok(out)
}

pub fn subsystem_of(rel: &str) -> String {
    let parts: Vec<&str> = rel.split('/').collect();
    match parts.as_slice() {
        [_] => "(root)".into(),
        [a, _] => (*a).into(),
        [a, b, ..] => format!("{a}/{b}"),
        [] => "(root)".into(),
    }
}

pub fn is_code_ext(ext: &str) -> bool {
    !matches!(ext, "css" | "html")
}
