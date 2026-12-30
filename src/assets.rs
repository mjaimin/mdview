//! Bundled KaTeX and Mermaid files, served to the page from inside the binary.

/// URL prefix of the bundled files; no real document lives under it.
pub const PREFIX: &str = "/__mdview__/";

macro_rules! asset {
    ($name:expr, $kind:literal) => {
        ($name, $kind, include_bytes!(concat!("../assets/vendor/", $name)).as_slice())
    };
}

macro_rules! font {
    ($name:literal) => {
        asset!(concat!("fonts/KaTeX_", $name, ".woff2"), "font/woff2")
    };
}

const FILES: &[(&str, &str, &[u8])] = &[
    asset!("mermaid.min.js", "text/javascript"),
    asset!("katex.min.js", "text/javascript"),
    asset!("katex.min.css", "text/css"),
    font!("AMS-Regular"),
    font!("Caligraphic-Bold"),
    font!("Caligraphic-Regular"),
    font!("Fraktur-Bold"),
    font!("Fraktur-Regular"),
    font!("Main-Bold"),
    font!("Main-BoldItalic"),
    font!("Main-Italic"),
    font!("Main-Regular"),
    font!("Math-BoldItalic"),
    font!("Math-Italic"),
    font!("SansSerif-Bold"),
    font!("SansSerif-Italic"),
    font!("SansSerif-Regular"),
    font!("Script-Regular"),
    font!("Size1-Regular"),
    font!("Size2-Regular"),
    font!("Size3-Regular"),
    font!("Size4-Regular"),
    font!("Typewriter-Regular"),
];

/// Content type and bytes of a bundled file, by URL path.
pub fn find(url_path: &str) -> Option<(&'static str, &'static [u8])> {
    let name = url_path.strip_prefix(PREFIX)?;
    FILES.iter().find(|f| f.0 == name).map(|f| (f.1, f.2))
}
