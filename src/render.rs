//! Markdown to a complete, sanitised HTML page.

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::fmt::{self, Write};
use std::path::Path;
use std::sync::OnceLock;

use comrak::adapters::{SyntaxHighlightMeta, SyntaxHighlighterAdapter};
use comrak::options::Plugins;
use comrak::plugins::syntect::{SyntectAdapter, SyntectAdapterBuilder};
use comrak::{Options, markdown_to_html_with_plugins};

use crate::assets::PREFIX;

const STYLE: &str = include_str!("../assets/style.css");
const SCRIPT: &str = include_str!("../assets/app.js");

pub const THEMES: [(&str, &str); 8] = [
    ("auto", "Auto (system)"),
    ("github-light", "GitHub Light"),
    ("github-dark", "GitHub Dark"),
    ("github-dimmed", "GitHub Dimmed"),
    ("solarized-light", "Solarized Light"),
    ("sepia", "Sepia"),
    ("dracula", "Dracula"),
    ("nord", "Nord"),
];

pub fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// The language to highlight as, for names the syntax set does not know itself.
fn alias(language: &str) -> &str {
    match language {
        "shell" | "console" | "shellsession" | "bitbake" => "bash",
        "docker" => "dockerfile",
        "proto" => "protobuf",
        "jsonc" | "json5" => "json",
        "dts" | "devicetree" => "c",
        "systemd" => "ini",
        other => other,
    }
}

/// Syntect with the larger syntax set that `bat` ships.
struct Highlighter(SyntectAdapter);

impl Highlighter {
    fn new() -> Self {
        let syntaxes = two_face::syntax::extra_newlines();
        Highlighter(SyntectAdapterBuilder::new().syntax_set(syntaxes).css().build())
    }
}

impl SyntaxHighlighterAdapter for Highlighter {
    fn write_highlighted(&self, out: &mut dyn Write, meta: &SyntaxHighlightMeta<'_>) -> fmt::Result {
        let mut meta = meta.clone();
        meta.lang = alias(meta.lang);
        self.0.write_highlighted(out, &meta)
    }

    fn write_pre_tag(
        &self,
        out: &mut dyn Write,
        meta: &SyntaxHighlightMeta<'_>,
        attributes: BTreeMap<&str, Cow<'_, str>>,
    ) -> fmt::Result {
        self.0.write_pre_tag(out, meta, attributes)
    }

    fn write_code_tag(
        &self,
        out: &mut dyn Write,
        meta: &SyntaxHighlightMeta<'_>,
        attributes: BTreeMap<&str, Cow<'_, str>>,
    ) -> fmt::Result {
        self.0.write_code_tag(out, meta, attributes)
    }
}

/// GitHub Flavored Markdown to HTML. Raw HTML is kept, then cleaned of anything active.
pub fn body(markdown: &str) -> String {
    static HIGHLIGHTER: OnceLock<Highlighter> = OnceLock::new();

    let mut options = Options::default();
    options.extension.strikethrough = true;
    options.extension.table = true;
    options.extension.autolink = true;
    options.extension.tasklist = true;
    options.extension.footnotes = true;
    options.extension.alerts = true;
    options.extension.math_dollars = true;
    options.extension.math_code = true;
    options.extension.header_id_prefix = Some(String::new());
    options.extension.front_matter_delimiter = Some("---".into());
    options.render.r#unsafe = true;

    let mut plugins = Plugins::default();
    plugins.render.codefence_syntax_highlighter =
        Some(HIGHLIGHTER.get_or_init(Highlighter::new));

    let html = markdown_to_html_with_plugins(markdown, &options, &plugins);
    ammonia::Builder::default()
        .add_tags(["input", "section"])
        .add_generic_attributes(["class", "id", "align", "data-math-style"])
        .add_tag_attributes("input", ["type", "checked", "disabled"])
        .add_url_schemes(["data"])
        .clean(&html)
        .to_string()
}

/// The folder sidebar: its root and list items, whether it is showing, and its width.
pub struct Side {
    pub root: Option<(String, String)>,
    pub shown: bool,
    pub width: u32,
}

pub fn page(path: Option<&Path>, markdown: &str, theme: &str, wide: bool, side: &Side) -> (String, String) {
    // The documents are already sanitised; the nonce is a second barrier against their scripts.
    let nonce = format!(
        "{:x}",
        std::time::UNIX_EPOCH.elapsed().map_or(0, |d| d.as_nanos())
    );
    let csp = format!(
        "default-src 'none'; script-src 'nonce-{nonce}'; style-src 'unsafe-inline' mdview:; font-src mdview:; \
         img-src mdview: data: https:; form-action 'none'; base-uri 'none'"
    );
    let name = path
        .and_then(Path::file_name)
        .map_or_else(|| "mdview".into(), |n| n.to_string_lossy().into_owned());
    let full = path.map(|p| p.display().to_string()).unwrap_or_default();
    let options: String = THEMES
        .iter()
        .map(|(id, label)| {
            let selected = if *id == theme { " selected" } else { "" };
            format!("<option value=\"{id}\"{selected}>{label}</option>")
        })
        .collect();

    let body = body(markdown);
    // The libraries are large, so a page only loads the ones it needs.
    let mut libraries = String::new();
    if body.contains("data-math-style") {
        libraries += &format!(
            "<link rel=\"stylesheet\" href=\"{PREFIX}katex.min.css\">\
             <script nonce=\"{nonce}\" src=\"{PREFIX}katex.min.js\"></script>"
        );
    }
    if body.contains("language-mermaid") {
        libraries += &format!("<script nonce=\"{nonce}\" src=\"{PREFIX}mermaid.min.js\"></script>");
    }

    let (root_name, tree) = match &side.root {
        Some((name, items)) if !items.is_empty() => (escape(name), format!("<ul>{items}</ul>")),
        Some((name, _)) => (escape(name), "<p>No Markdown files here.</p>".into()),
        None => ("No folder".into(), "<p>Press Ctrl+Shift+O to open a folder.</p>".into()),
    };
    let html = format!(
        "<!doctype html><html class=\"{width}{hidden}\" style=\"--side:{side_width}px\"><head><meta charset=\"utf-8\">\
         <title>{name} - mdview</title><style>{STYLE}</style></head><body>\
         <nav><button id=\"files\" title=\"Ctrl+B\" aria-pressed=\"{shown}\">Files</button>\
         <button id=\"open\" title=\"Ctrl+O\">Open</button>\
         <button id=\"folder\" title=\"Ctrl+Shift+O\">Folder</button>\
         <button id=\"back\" title=\"Alt+Left\">Back</button>\
         <span class=\"path\">{full}</span>\
         <button id=\"width\" title=\"Ctrl+Shift+F\" aria-pressed=\"{wide}\">Full width</button><select id=\"theme\">{options}</select></nav>\
         <aside id=\"side\"><h2>{root_name}</h2>{tree}<div id=\"grip\"></div></aside>\
         <main><div class=\"box\"><header>{name}</header><article>{body}</article></div></main>\
         {libraries}<script nonce=\"{nonce}\">{SCRIPT}</script></body></html>",
        width = if wide { "wide" } else { "" },
        hidden = if side.shown { "" } else { " noside" },
        side_width = side.width,
        shown = side.shown,
        name = escape(&name),
        full = escape(&full),
    );
    (html, csp)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn github_features() {
        let html = body("---\nt: hidden\n---\n# My Title\n\n| a |\n|---|\n| 1 |\n\n- [x] d\n\n> [!NOTE]\n> n\n\n```rust\nfn main() {}\n```\n");
        for part in ["id=\"my-title\"", "<table>", "checkbox", "markdown-alert-note", "class=\""] {
            assert!(html.contains(part), "{part} missing in {html}");
        }
        assert!(!html.contains("hidden"));
    }

    #[test]
    fn highlighting() {
        for language in ["rust", "typescript", "toml", "dockerfile", "shell", "jsonc", "proto", "kotlin"] {
            let html = body(&format!("```{language}\n# x = \"y\" // z\n```\n"));
            assert!(html.contains("<span class="), "{language} not highlighted: {html}");
        }
    }

    #[test]
    fn math_and_diagrams() {
        let html = body("$a^2$\n\n$$\nb\n$$\n\n```math\nc\n```\n\n```mermaid\ngraph TD; A-->B\n```\n");
        assert_eq!(html.matches("data-math-style").count(), 3, "{html}");
        assert!(html.contains("language-mermaid"), "{html}");
        let (plain, _) = page(None, "costs $5 and $10", "auto", false, &Side { root: None, shown: false, width: 260 });
        assert!(!plain.contains("katex.min.js\""));
    }

    #[test]
    fn active_content_is_removed() {
        let html = body("<script>x()</script><img src=a.png onerror=x()><meta http-equiv=refresh content=0><a href=\"javascript:x()\">a</a>");
        for part in ["<script", "onerror", "<meta", "javascript:"] {
            assert!(!html.contains(part), "{part} left in {html}");
        }
    }
}
