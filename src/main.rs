mod assets;
mod folder;
mod render;

use std::borrow::Cow;
use std::collections::HashSet;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

use tao::event::{Event, StartCause, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder};
use tao::platform::unix::WindowExtUnix;
use tao::window::WindowBuilder;
use wry::http::{Request, Response, header};
use wry::{DragDropEvent, NewWindowResponse, WebViewBuilder, WebViewBuilderExtUnix};

const BASE: &str = "mdview://doc";
const WELCOME: &str = "# mdview\n\nOpen a Markdown file with **Ctrl+O**, drop one on this window, \
or right-click it in your file manager and choose *Open With → mdview*.";

#[derive(Default)]
struct State {
    /// File on screen, and its modification time when last checked.
    current: Option<PathBuf>,
    modified: Option<SystemTime>,
    /// Files the user opened directly; these are shown whatever their extension.
    opened: HashSet<PathBuf>,
    theme: String,
    wide: bool,
    /// The folder chosen for the sidebar, whether the sidebar shows, and how wide it is.
    folder: Option<PathBuf>,
    side: bool,
    side_width: u32,
}

enum Message {
    Ipc(String),
    Open(PathBuf),
    Title(String),
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let hex = (b[i] == b'%')
            .then(|| s.get(i + 1..i + 3))
            .flatten()
            .and_then(|h| u8::from_str_radix(h, 16).ok());
        match hex {
            Some(v) => {
                out.push(v);
                i += 3;
            }
            None => {
                out.push(b[i]);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn url_for(path: &Path) -> String {
    let mut url = String::from(BASE);
    for &b in path.as_os_str().as_encoded_bytes() {
        if b.is_ascii_alphanumeric() || b"/-_.~".contains(&b) {
            url.push(b as char);
        } else {
            url.push_str(&format!("%{b:02X}"));
        }
    }
    url
}

/// The file behind one of our URLs; None for the welcome page.
fn path_of(url_path: &str) -> Option<PathBuf> {
    let path = url_path.split(['#', '?']).next().unwrap_or_default();
    (path.len() > 1).then(|| PathBuf::from(percent_decode(path)))
}

fn extension(path: &Path) -> String {
    path.extension()
        .and_then(|e| e.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase()
}

fn image_type(path: &Path) -> Option<&'static str> {
    Some(match extension(path).as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "svg" => "image/svg+xml",
        _ => return None,
    })
}

fn modified(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

/// Hands a link to the desktop. A document must not be able to start a program.
fn open_externally(target: &str) {
    if let Ok(mut child) = std::process::Command::new("xdg-open").arg(target).spawn() {
        std::thread::spawn(move || child.wait());
    }
}

fn safe_to_hand_over(path: &Path) -> bool {
    std::fs::metadata(path).is_ok_and(|m| m.is_dir() || m.permissions().mode() & 0o111 == 0)
        && extension(path) != "desktop"
}

fn serve(state: &Mutex<State>, request: &Request<Vec<u8>>) -> Response<Cow<'static, [u8]>> {
    let respond = |status: u16, kind: &str, csp: &str, body: Vec<u8>| {
        Response::builder()
            .status(status)
            .header(header::CONTENT_TYPE, kind)
            .header(header::CONTENT_SECURITY_POLICY, csp)
            .header(header::CACHE_CONTROL, "no-store")
            .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")
            .body(Cow::Owned(body))
            .expect("static headers are valid")
    };
    if let Some((kind, bytes)) = assets::find(request.uri().path()) {
        return respond(200, kind, "default-src 'none'", bytes.to_vec());
    }
    let path = path_of(request.uri().path());
    if let Some(path) = &path {
        if let Some(kind) = image_type(path) {
            return match std::fs::read(path) {
                Ok(bytes) => respond(200, kind, "default-src 'none'", bytes),
                Err(_) => respond(404, "text/plain", "default-src 'none'", Vec::new()),
            };
        }
    }
    let markdown = match &path {
        None => WELCOME.to_owned(),
        Some(p) => match std::fs::read(p) {
            Ok(bytes) => String::from_utf8_lossy(&bytes).replace("\r\n", "\n"),
            Err(e) => format!("# Cannot open file\n\n`{}`\n\n{e}", p.display()),
        },
    };
    let (theme, wide, chosen, shown, width) = {
        let state = state.lock().unwrap();
        (state.theme.clone(), state.wide, state.folder.clone(), state.side, state.side_width)
    };
    // The chosen folder while the document is inside it, otherwise the document's own folder.
    let root = match (&chosen, &path) {
        (Some(folder), Some(p)) if p.starts_with(folder) => chosen.clone(),
        (_, Some(p)) => p.parent().map(Path::to_path_buf),
        (_, None) => chosen.clone(),
    };
    let side = render::Side {
        root: root.map(|r| {
            let name = r.file_name().unwrap_or(r.as_os_str()).to_string_lossy().into_owned();
            (name, folder::tree(&r, path.as_deref(), &url_for))
        }),
        shown,
        width,
    };
    let (html, csp) = render::page(path.as_deref(), &markdown, &theme, wide, &side);
    respond(200, "text/html; charset=utf-8", &csp, html.into_bytes())
}

/// Decides whether the view may go to `url`.
fn navigate(state: &Mutex<State>, url: &str) -> bool {
    let Some(rest) = url.strip_prefix(BASE) else {
        if ["http://", "https://", "mailto:"].iter().any(|s| url.starts_with(s)) {
            open_externally(url);
        }
        return false;
    };
    let path = path_of(rest);
    let mut state = state.lock().unwrap();
    if let Some(p) = &path {
        if !folder::is_markdown(p) && !state.opened.contains(p) {
            if safe_to_hand_over(p) {
                open_externally(&p.to_string_lossy());
            }
            return false;
        }
    }
    state.modified = path.as_deref().and_then(modified);
    state.current = path;
    true
}

fn config_file(name: &str) -> Option<PathBuf> {
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| Path::new(&h).join(".config")))?;
    Some(config.join("mdview").join(name))
}

fn setting(name: &str) -> Option<String> {
    std::fs::read_to_string(config_file(name)?).ok()
}

fn save_setting(name: &str, value: &str) {
    if let Some(file) = config_file(name) {
        let _ = file.parent().map(std::fs::create_dir_all);
        let _ = std::fs::write(file, value);
    }
}

fn known_theme(name: &str) -> Option<&'static str> {
    render::THEMES.iter().map(|t| t.0).find(|id| *id == name.trim())
}

/// Records a file the user chose and returns the URL that shows it.
fn choose(state: &Mutex<State>, path: PathBuf) -> String {
    let path = std::path::absolute(&path).unwrap_or(path);
    let url = url_for(&path);
    state.lock().unwrap().opened.insert(path);
    url
}

/// Shows a folder in the sidebar and returns the URL of its README, or of the welcome page.
fn choose_folder(state: &Mutex<State>, dir: PathBuf) -> String {
    let dir = std::path::absolute(&dir).unwrap_or(dir);
    let readme = ["README.md", "readme.md", "index.md"].iter().map(|n| dir.join(n)).find(|p| p.is_file());
    {
        let mut state = state.lock().unwrap();
        state.folder = Some(dir);
        state.side = true;
    }
    match readme {
        Some(file) => choose(state, file),
        None => format!("{BASE}/"),
    }
}

fn open(state: &Mutex<State>, path: PathBuf) -> String {
    if path.is_dir() { choose_folder(state, path) } else { choose(state, path) }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let theme = setting("theme")
        .and_then(|t| known_theme(&t))
        .unwrap_or("auto");
    let state = Arc::new(Mutex::new(State {
        theme: theme.into(),
        wide: setting("width").is_some_and(|w| w.trim() == "full"),
        side: setting("sidebar").is_some_and(|s| s.trim() == "show"),
        side_width: setting("sidebar-width").and_then(|w| w.trim().parse().ok()).unwrap_or(260),
        ..State::default()
    }));
    let start = match std::env::args_os().nth(1) {
        Some(file) => open(&state, file.into()),
        None => format!("{BASE}/"),
    };

    let event_loop = EventLoopBuilder::<Message>::with_user_event().build();
    let window = WindowBuilder::new()
        .with_title("mdview")
        .with_inner_size(tao::dpi::LogicalSize::new(1100.0, 850.0))
        .build(&event_loop)?;

    let (served, navigated) = (state.clone(), state.clone());
    let (ipc, dropped, titled) =
        (event_loop.create_proxy(), event_loop.create_proxy(), event_loop.create_proxy());
    let webview = WebViewBuilder::new()
        .with_custom_protocol("mdview".into(), move |_, request| serve(&served, &request))
        .with_navigation_handler(move |url| navigate(&navigated, &url))
        .with_new_window_req_handler(|_, _| NewWindowResponse::Deny)
        .with_ipc_handler(move |request| {
            let _ = ipc.send_event(Message::Ipc(request.into_body()));
        })
        .with_drag_drop_handler(move |event| match event {
            DragDropEvent::Drop { paths, .. } if !paths.is_empty() => {
                let _ = dropped.send_event(Message::Open(paths[0].clone()));
                true
            }
            _ => false,
        })
        .with_document_title_changed_handler(move |title| {
            let _ = titled.send_event(Message::Title(title));
        })
        .with_url(start)
        .build_gtk(window.default_vbox().ok_or("window has no container")?)?;

    let proxy = event_loop.create_proxy();
    let mut zoom = 1.0_f64;
    let tick = Duration::from_millis(700);
    event_loop.run(move |event, _, control_flow| {
        if matches!(*control_flow, ControlFlow::Exit) {
            return;
        }
        match event {
            Event::NewEvents(StartCause::Init | StartCause::ResumeTimeReached { .. }) => {
                // Reload when the file changes on disk; WebKit keeps the scroll position.
                let mut state = state.lock().unwrap();
                let now = state.current.as_deref().and_then(modified);
                if now.is_some() && now != state.modified {
                    state.modified = now;
                    let _ = webview.evaluate_script("location.reload()");
                }
                *control_flow = ControlFlow::WaitUntil(Instant::now() + tick);
            }
            Event::UserEvent(Message::Open(path)) => {
                let _ = webview.load_url(&open(&state, path));
            }
            Event::UserEvent(Message::Title(title)) => window.set_title(&title),
            Event::UserEvent(Message::Ipc(message)) => match message.split_once(':') {
                Some(("copy", text)) => {
                    gtk::Clipboard::get(&gtk::gdk::SELECTION_CLIPBOARD).set_text(text);
                }
                Some(("theme", name)) => {
                    if let Some(name) = known_theme(name) {
                        state.lock().unwrap().theme = name.into();
                        save_setting("theme", name);
                    }
                }
                Some(("width", how)) => {
                    state.lock().unwrap().wide = how == "full";
                    save_setting("width", how);
                }
                Some(("sidebar", how)) => {
                    state.lock().unwrap().side = how == "show";
                    save_setting("sidebar", how);
                }
                Some(("sidebar-width", pixels)) => {
                    if let Ok(width) = pixels.parse() {
                        state.lock().unwrap().side_width = width;
                        save_setting("sidebar-width", pixels);
                    }
                }
                _ if message == "folder" => {
                    if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                        let _ = proxy.send_event(Message::Open(dir));
                    }
                }
                Some(("zoom", how)) => {
                    zoom = match how {
                        "in" => (zoom * 1.1).min(3.0),
                        "out" => (zoom / 1.1).max(0.5),
                        _ => 1.0,
                    };
                    let _ = webview.zoom(zoom);
                }
                _ if message == "quit" => *control_flow = ControlFlow::Exit,
                _ if message == "open" => {
                    let dialog = rfd::FileDialog::new()
                        .add_filter("Markdown", &["md", "markdown", "mdown", "mkd"])
                        .add_filter("All files", &["*"]);
                    if let Some(path) = dialog.pick_file() {
                        let _ = proxy.send_event(Message::Open(path));
                    }
                }
                _ => {}
            },
            Event::WindowEvent { event: WindowEvent::CloseRequested, .. } => {
                *control_flow = ControlFlow::Exit;
            }
            _ => {}
        }
        // Keep the reload timer running after other events.
        if matches!(*control_flow, ControlFlow::Wait) {
            *control_flow = ControlFlow::WaitUntil(Instant::now() + tick);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn urls_round_trip() {
        let path = Path::new("/docs/a b#?%é.md");
        let url = url_for(path);
        assert_eq!(path_of(url.strip_prefix(BASE).unwrap()), Some(path.into()));
        assert_eq!(path_of("/"), None);
    }

    #[test]
    fn links_cannot_start_programs() {
        assert!(!safe_to_hand_over(Path::new("/bin/sh")));
        assert!(!safe_to_hand_over(Path::new("/nonexistent")));
    }
}
