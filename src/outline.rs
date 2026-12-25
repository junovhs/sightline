use omni_ast::Visibility;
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
    let mut items: Vec<Entry> = Vec::new();
    for (i, line) in content.lines().enumerate() {
        if let Some(c) = re.captures(line) {
            let t = c[1].trim_matches(['-', '=', ' ']).trim();
            if !t.is_empty() && t.len() <= 60 {
                items.push((i + 1, i + 1, format!("§ {t}"), None));
            }
        }
    }
    if abs.extension().and_then(|e| e.to_str()) == Some("wgsl") {
        if let Ok(wre) = Regex::new(r"^\s*(struct|fn)\s+([a-zA-Z0-9_]+)") {
            let ls: Vec<&str> = content.lines().collect();
            for (i, line) in ls.iter().enumerate() {
                if let Some(c) = wre.captures(line) {
                    let lo = i.saturating_sub(2);
                    let comp = &c[1] == "fn" && ls[lo..=i].iter().any(|l| l.contains("@compute"));
                    let tag = if comp { "@compute fn" } else { &c[1] };
                    items.push((i + 1, i + 1, format!("{tag} {}", &c[2]), None));
                }
            }
        }
        items.sort_by_key(|it| (it.0, it.1));
        println!(
            "# {} ({total} LOC | {} wgsl items)",
            file.display(),
            items.len()
        );
        print_items(items);
        return Ok(());
    }

    let funcs = omni_ast::extract_functions(&abs, &content);
    let types = omni_ast::extract_types(&abs, &content);
    let statics = omni_ast::extract_statics(&abs, &content);
    let mut docs = HashMap::new();
    for d in omni_ast::link_doc_to_symbols(&abs, &content, &funcs, &types, &statics) {
        if let (Some(n), Some(l)) = (
            d.symbol_name,
            d.content.lines().find(|l| !l.trim().is_empty()),
        ) {
            docs.entry(n)
                .or_insert_with(|| l.trim().chars().take(72).collect::<String>());
        }
    }
    let is_pub = |v| v == Visibility::Public;
    let vis = |v| match v {
        Visibility::Public => "pub ",
        Visibility::Internal => "int ",
        _ => "",
    };

    let mut top_fns = Vec::new();
    for f in &funcs {
        let (s, e) = (f.span.start_line, f.span.end_line);
        if !funcs
            .iter()
            .any(|o| o.span.start_line < s && e <= o.span.end_line)
        {
            top_fns.push((s, e));
        }
    }
    let wrap = (total > 200 && items.is_empty() && top_fns.len() == 1).then(|| top_fns[0]);
    let nested = |s, e| {
        funcs.iter().any(|o| {
            let sp = (o.span.start_line, o.span.end_line);
            wrap != Some(sp) && sp.0 < s && e <= sp.1
        })
    };
    let mut top_pub = 0usize;
    for f in &funcs {
        if is_pub(f.visibility) && !nested(f.span.start_line, f.span.end_line) {
            top_pub += 1;
        }
    }
    for t in &types {
        if is_pub(t.visibility) && !nested(t.span.start_line, t.span.end_line) {
            top_pub += 1;
        }
    }
    let priv_ok = show_all || top_pub == 0 || (total > 200 && top_pub <= 3);
    let keep = |v, s, e| (priv_ok || is_pub(v)) && (show_all || !nested(s, e));

    for t in &types {
        if keep(t.visibility, t.span.start_line, t.span.end_line) {
            let k = format!("{:?}", t.kind).to_lowercase();
            let lbl = format!("{}{k} {}", vis(t.visibility), t.name);
            items.push((
                t.span.start_line,
                t.span.end_line,
                lbl,
                docs.get(&t.name).cloned(),
            ));
        }
    }
    for s in &statics {
        if keep(s.visibility, s.span.start_line, s.span.end_line) {
            let k = if s.is_mutable { "static" } else { "const" };
            let lbl = format!("{}{k} {}", vis(s.visibility), s.name);
            items.push((
                s.span.start_line,
                s.span.end_line,
                lbl,
                docs.get(&s.name).cloned(),
            ));
        }
    }
    for f in &funcs {
        if keep(f.visibility, f.span.start_line, f.span.end_line) {
            let scope = f.parent_scope.as_deref().filter(|s| !s.is_empty());
            let name = scope.map_or_else(|| f.name.clone(), |s| format!("{s}::{}", f.name));
            let ret = f
                .return_type
                .as_ref()
                .map_or(String::new(), |r| format!(" -> {}", r.text));
            let lbl = format!("{}fn {name}({}){ret}", vis(f.visibility), f.parameter_count);
            items.push((
                f.span.start_line,
                f.span.end_line,
                lbl,
                docs.get(&f.name).cloned(),
            ));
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
    print_items(items);
    Ok(())
}

fn print_items(items: Vec<Entry>) {
    for (s, e, label, doc) in items {
        let span = if s == e {
            format!("L{s}")
        } else {
            format!("L{s}-{e}")
        };
        if let Some(d) = doc {
            println!("  {span:<12} {label}  // {d}");
        } else {
            println!("  {span:<12} {label}");
        }
    }
}
