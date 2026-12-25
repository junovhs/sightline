use omni_ast::{FunctionDef, LinkedDocComment, TypeDef, Visibility};
use regex::Regex;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

struct Item {
    line: usize,
    end: usize,
    label: String,
    doc: Option<String>,
}

pub fn run(root: &Path, files: &[PathBuf], show_all: bool) -> Result<(), String> {
    let re_banner = Regex::new(r"^\s*(?://|#)\s*[-=]{3,}\s*(.+?)\s*[-=]*\s*$")
        .map_err(|e| format!("regex error: {e}"))?;

    for (idx, file) in files.iter().enumerate() {
        if idx > 0 {
            println!();
        }
        let abs = if file.is_absolute() {
            file.clone()
        } else {
            root.join(file)
        };
        let content =
            fs::read_to_string(&abs).map_err(|e| format!("cannot read {}: {e}", file.display()))?;
        let total = content.lines().count();

        let funcs = omni_ast::extract_functions(&abs, &content);
        let types = omni_ast::extract_types(&abs, &content);
        let statics = omni_ast::extract_statics(&abs, &content);
        let docs = omni_ast::link_doc_to_symbols(&abs, &content, &funcs, &types, &statics);
        let doc_map = index_docs(&docs);

        let has_pub = funcs.iter().any(|f| f.visibility == Visibility::Public)
            || types.iter().any(|t| t.visibility == Visibility::Public);
        let include_priv = show_all || !has_pub;

        let mut items: Vec<Item> = Vec::new();
        for (i, line) in content.lines().enumerate() {
            if let Some(cap) = re_banner.captures(line) {
                let title = cap[1].trim_matches(['-', '=', ' ']).trim();
                if !title.is_empty() && title.len() <= 60 {
                    items.push(Item {
                        line: i + 1,
                        end: i + 1,
                        label: format!("§ {title}"),
                        doc: None,
                    });
                }
            }
        }
        for t in &types {
            if include_priv || t.visibility == Visibility::Public {
                items.push(format_type(t, doc_map.get(&t.name)));
            }
        }
        for f in &funcs {
            if include_priv || f.visibility == Visibility::Public {
                items.push(format_fn(f, doc_map.get(&f.name)));
            }
        }
        items.sort_by_key(|it| (it.line, it.end));

        println!(
            "# {} ({} LOC | {} types, {} fn{})",
            file.display(),
            total,
            types.len(),
            funcs.len(),
            if include_priv {
                ""
            } else {
                ", public only; --all for private"
            }
        );
        for it in items {
            let span = if it.line == it.end {
                format!("L{}", it.line)
            } else {
                format!("L{}-{}", it.line, it.end)
            };
            match it.doc {
                Some(d) => println!("  {span:<12} {}  // {d}", it.label),
                None => println!("  {span:<12} {}", it.label),
            }
        }
    }
    Ok(())
}

fn index_docs(docs: &[LinkedDocComment]) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for d in docs {
        if let Some(name) = &d.symbol_name {
            if let Some(first) = d.content.lines().find(|l| !l.trim().is_empty()) {
                let s = first.trim();
                let short: String = s.chars().take(72).collect();
                map.entry(name.clone()).or_insert(short);
            }
        }
    }
    map
}

fn vis_tag(v: Visibility) -> &'static str {
    match v {
        Visibility::Public => "pub ",
        Visibility::Internal => "int ",
        Visibility::Private | Visibility::Unknown => "",
    }
}

fn format_type(t: &TypeDef, doc: Option<&String>) -> Item {
    let kind = format!("{:?}", t.kind).to_lowercase();
    let label = format!("{}{kind} {}", vis_tag(t.visibility), t.name);
    Item {
        line: t.span.start_line,
        end: t.span.end_line,
        label,
        doc: doc.cloned(),
    }
}

fn format_fn(f: &FunctionDef, doc: Option<&String>) -> Item {
    let name = match &f.parent_scope {
        Some(scope) if !scope.is_empty() => format!("{scope}::{}", f.name),
        _ => f.name.clone(),
    };
    let ret = f
        .return_type
        .as_ref()
        .map(|r| format!(" -> {}", r.text))
        .unwrap_or_default();
    let label = format!(
        "{}fn {name}({}){ret}",
        vis_tag(f.visibility),
        f.parameter_count
    );
    Item {
        line: f.span.start_line,
        end: f.span.end_line,
        label,
        doc: doc.cloned(),
    }
}
