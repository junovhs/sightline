use std::fs;
use std::path::Path;

const MAX_WHOLE_LINES: usize = 300;

struct Match {
    kind: &'static str,
    qualified: String,
    start: usize,
    end: usize,
}

pub fn run(root: &Path, targets: &[String], force: bool) -> Result<(), String> {
    for (idx, raw) in targets.iter().enumerate() {
        if idx > 0 {
            println!();
        }
        read_one(root, raw, force)?;
    }
    Ok(())
}

fn read_one(root: &Path, raw: &str, force: bool) -> Result<(), String> {
    let (file_str, selector) = split_target(raw);
    let path = if Path::new(file_str).is_absolute() {
        Path::new(file_str).to_path_buf()
    } else {
        root.join(file_str)
    };
    let content = fs::read_to_string(&path).map_err(|e| format!("cannot read {file_str}: {e}"))?;
    let lines: Vec<&str> = content.lines().collect();

    let Some(sel) = selector else {
        if lines.len() > MAX_WHOLE_LINES && !force {
            return Err(format!(
                "{file_str} is {} lines (> {MAX_WHOLE_LINES}). Run `sightline outline {file_str}`, pass `:L1-L2` / `:symbol`, or `--force`.",
                lines.len()
            ));
        }
        print_slice(file_str, &lines, 1, lines.len());
        return Ok(());
    };

    if let Some((start, end)) = parse_line_range(sel) {
        print_slice(file_str, &lines, start, end);
        return Ok(());
    }

    let matches = find_symbol(&path, &content, sel);
    match matches.as_slice() {
        [] => Err(format!(
            "symbol '{sel}' not found in {file_str}. Run `sightline outline {file_str}`."
        )),
        [m] => {
            print_slice(file_str, &lines, m.start, m.end);
            Ok(())
        }
        many => {
            println!("// ambiguous symbol '{sel}' in {file_str} ({} matches — pick Scope::name or Lstart-Lend):", many.len());
            for m in many {
                println!("  L{}-{:<6} {:<6} {}", m.start, m.end, m.kind, m.qualified);
            }
            Ok(())
        }
    }
}

fn split_target(raw: &str) -> (&str, Option<&str>) {
    // Handle `file:Scope::symbol` by splitting on the first single `:` (not `::` or Windows drive `C:\`).
    let bytes = raw.as_bytes();
    for i in 0..bytes.len() {
        if bytes[i] == b':' {
            let next_colon = bytes.get(i + 1) == Some(&b':');
            let drive = i == 1 && bytes.get(i + 1).is_some_and(|b| *b == b'\\' || *b == b'/');
            if !next_colon && !drive {
                return (&raw[..i], Some(&raw[i + 1..]));
            }
        }
    }
    (raw, None)
}

fn parse_line_range(sel: &str) -> Option<(usize, usize)> {
    let s = sel.strip_prefix('L').or_else(|| sel.strip_prefix('l'))?;
    if let Some((a, b)) = s.split_once('-') {
        let start = a.parse::<usize>().ok()?;
        let end = b.trim_start_matches(['L', 'l']).parse::<usize>().ok()?;
        Some((start, end))
    } else {
        let line = s.parse::<usize>().ok()?;
        Some((line, line))
    }
}

fn find_symbol(path: &Path, content: &str, query: &str) -> Vec<Match> {
    let mut out = Vec::new();
    for f in omni_ast::extract_functions(path, content) {
        let qualified = match &f.parent_scope {
            Some(s) if !s.is_empty() => format!("{s}::{}", f.name),
            _ => f.name.clone(),
        };
        if f.name == query || qualified == query {
            out.push(Match {
                kind: "fn",
                qualified,
                start: f.span.start_line,
                end: f.span.end_line,
            });
        }
    }
    for t in omni_ast::extract_types(path, content) {
        if t.name == query {
            out.push(Match {
                kind: "type",
                qualified: t.name,
                start: t.span.start_line,
                end: t.span.end_line,
            });
        }
    }
    for s in omni_ast::extract_statics(path, content) {
        if s.name == query {
            out.push(Match {
                kind: "static",
                qualified: s.name,
                start: s.span.start_line,
                end: s.span.end_line,
            });
        }
    }
    out
}

fn print_slice(file: &str, lines: &[&str], start: usize, end: usize) {
    let s = start.max(1);
    let e = end.min(lines.len());
    println!("// {file}:L{s}-L{e}");
    for idx in s..=e {
        if let Some(line) = lines.get(idx - 1) {
            println!("{idx:>5} | {line}");
        }
    }
}
