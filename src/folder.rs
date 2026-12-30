//! The sidebar: a tree of the Markdown files under one folder.

use std::path::{Path, PathBuf};

use crate::render::escape;

/// Limits keep a huge folder, such as a home directory, from stalling the page.
const MAX_DEPTH: usize = 6;
const MAX_ENTRIES: usize = 20_000;

pub fn is_markdown(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| ["md", "markdown", "mdown", "mkd"].contains(&e.to_ascii_lowercase().as_str()))
}

/// List items for `dir`. Folders without any Markdown are left out.
pub fn tree(dir: &Path, current: Option<&Path>, link: &dyn Fn(&Path) -> String) -> String {
    let mut budget = MAX_ENTRIES;
    let mut out = String::new();
    walk(dir, current, link, 0, &mut budget, &mut out);
    out
}

fn walk(dir: &Path, current: Option<&Path>, link: &dyn Fn(&Path) -> String, depth: usize, budget: &mut usize, out: &mut String) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    let (mut folders, mut files): (Vec<PathBuf>, Vec<PathBuf>) = (Vec::new(), Vec::new());
    for entry in entries.flatten() {
        if *budget == 0 {
            break;
        }
        *budget -= 1;
        let name = entry.file_name();
        let name = name.to_string_lossy();
        // A symlinked folder reports as neither, so loops cannot happen.
        let Ok(kind) = entry.file_type() else { continue };
        if name.starts_with('.') || name == "node_modules" || name == "target" {
        } else if kind.is_dir() {
            folders.push(entry.path());
        } else if is_markdown(&entry.path()) {
            files.push(entry.path());
        }
    }
    folders.sort();
    files.sort();

    let name = |p: &Path| escape(&p.file_name().unwrap_or_default().to_string_lossy());
    for folder in folders {
        if depth >= MAX_DEPTH {
            break;
        }
        let mut inside = String::new();
        walk(&folder, current, link, depth + 1, budget, &mut inside);
        if !inside.is_empty() {
            let open = if current.is_some_and(|c| c.starts_with(&folder)) { " open" } else { "" };
            out.push_str(&format!("<li><details{open}><summary>{}</summary><ul>{inside}</ul></details></li>", name(&folder)));
        }
    }
    for file in files {
        let mark = if current == Some(file.as_path()) { " aria-current=\"page\"" } else { "" };
        out.push_str(&format!("<li><a href=\"{}\"{mark}>{}</a></li>", escape(&link(&file)), name(&file)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_only_markdown_and_folders_that_hold_it() {
        let root = std::env::temp_dir().join(format!("mdview-tree-{}", std::process::id()));
        for dir in ["docs", "empty", ".hidden"] {
            std::fs::create_dir_all(root.join(dir)).unwrap();
        }
        for file in ["a.md", "b.txt", "docs/<c>.md", ".hidden/d.md"] {
            std::fs::write(root.join(file), "x").unwrap();
        }
        let current = root.join("docs/<c>.md");
        let html = tree(&root, Some(&current), &|_| "u".into());
        std::fs::remove_dir_all(&root).unwrap();
        assert!(html.contains("<details open><summary>docs</summary>"));
        assert!(html.contains("aria-current=\"page\">&lt;c&gt;.md</a>") && html.contains(">a.md</a>"));
        assert!(!html.contains("b.txt") && !html.contains("empty") && !html.contains("d.md"));
    }
}
