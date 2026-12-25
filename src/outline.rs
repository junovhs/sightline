use omni_ast::{FunctionDef, LinkedDocComment, TypeDef, Visibility};
use regex::Regex;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

type Entry = (usize, usize, String, Option<String>);

pub fn run(root: &Path, files: &[PathBuf], show_all: bool) -> Result<(), String> {
    let re = Regex::new(r"^\s*(?://|#)\s*[-=]{3,}\s*(.+?)\s*[-=]*\s*$")
        .map_err(|e| format!("regex error: {e}"))?;
    for (idx, file) in files.iter().enumerate() {
        if idx > 0 {
            println!();
        }
        outline_one(root, file, show_all, &re)?;
    }
    Ok(())
}

fn outline_one(root: &Path, file: &Path, show_all: bool, re: &Regex) -> Result<(), String> {
    let abs = if file.is_absolute() {
        file.to_path_buf()
    } else {
        root.join(file)
    };
    let content =
        fs::read_to_string(&abs).map_err(|e| format!("cannot read {}: {e}", file.display()))?;
    let total = content.lines().count();
    let funcs = omni_ast::extract_functions(&abs, &content);
    let types = omni_ast::extract_types(&abs, &content);
    let statics = omni_ast::extract_statics(&abs, &content);
    let docs = index_docs(&omni_ast::link_doc_to_symbols(
        &abs, &content, &funcs, &types, &statics,
    ));

    let nested = |s, e| {
        funcs
            .iter()
            .any(|o| o.span.start_line < s && e <= o.span.end_line)
    };
    let is_pub = |v| v == Visibility::Public;
    let top_pub = funcs
        .iter()
        .filter(|f| is_pub(f.visibility) && !nested(f.span.start_line, f.span.end_line))
        .count()
        + types
            .iter()
            .filter(|t| is_pub(t.visibility) && !nested(t.span.start_line, t.span.end_line))
            .count();
    let priv_ok = show_all || top_pub == 0 || (total > 200 && top_pub <= 3);

    let mut items: Vec<Entry> = Vec::new();
    for (i, line) in content.lines().enumerate() {
        if let Some(t) = re
            .captures(line)
            .map(|c| c[1].trim_matches(['-', '=', ' ']).trim().to_string())
        {
            if !t.is_empty() && t.len() <= 60 {
                items.push((i + 1, i + 1, format!("§ {t}"), None));
            }
        }
    }
    for t in &types {
        if (priv_ok || is_pub(t.visibility))
            && (show_all || !nested(t.span.start_line, t.span.end_line))
        {
            items.push(fmt_type(t, docs.get(&t.name)));
        }
    }
    for s in &statics {
        if (priv_ok || is_pub(s.visibility))
            && (show_all || !nested(s.span.start_line, s.span.end_line))
        {
            let kind = if s.is_mutable { "static" } else { "const" };
            let label = format!("{}{kind} {}", vis(s.visibility), s.name);
            items.push((
                s.span.start_line,
                s.span.end_line,
                label,
                docs.get(&s.name).cloned(),
            ));
        }
    }
    for f in &funcs {
        if (priv_ok || is_pub(f.visibility))
            && (show_all || !nested(f.span.start_line, f.span.end_line))
        {
            items.push(fmt_fn(f, docs.get(&f.name)));
        }
    }
    items.sort_by_key(|it| (it.0, it.1));

    let note = if priv_ok {
        ""
    } else {
        ", public only; --all for private"
    };
    println!(
        "# {} ({total} LOC | {} types, {} fn{note})",
        file.display(),
        types.len(),
        funcs.len()
    );
    for (s, e, label, doc) in items {
        let span = if s == e {
            format!("L{s}")
        } else {
            format!("L{s}-{e}")
        };
        match doc {
            Some(d) => println!("  {span:<12} {label}  // {d}"),
            None => println!("  {span:<12} {label}"),
        }
    }
    Ok(())
}

fn index_docs(docs: &[LinkedDocComment]) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for d in docs {
        if let (Some(n), Some(first)) = (
            &d.symbol_name,
            d.content.lines().find(|l| !l.trim().is_empty()),
        ) {
            map.entry(n.clone())
                .or_insert_with(|| first.trim().chars().take(72).collect());
        }
    }
    map
}

fn vis(v: Visibility) -> &'static str {
    if v == Visibility::Public {
        "pub "
    } else if v == Visibility::Internal {
        "int "
    } else {
        ""
    }
}

fn fmt_type(t: &TypeDef, doc: Option<&String>) -> Entry {
    let label = format!(
        "{}{} {}",
        vis(t.visibility),
        format!("{:?}", t.kind).to_lowercase(),
        t.name
    );
    (t.span.start_line, t.span.end_line, label, doc.cloned())
}

fn fmt_fn(f: &FunctionDef, doc: Option<&String>) -> Entry {
    let scope = f.parent_scope.as_deref().filter(|s| !s.is_empty());
    let name = scope.map_or_else(|| f.name.clone(), |s| format!("{s}::{}", f.name));
    let ret = f
        .return_type
        .as_ref()
        .map_or(String::new(), |r| format!(" -> {}", r.text));
    let label = format!("{}fn {name}({}){ret}", vis(f.visibility), f.parameter_count);
    (f.span.start_line, f.span.end_line, label, doc.cloned())
}
