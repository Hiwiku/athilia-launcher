use crate::*;
use include_dir::{Dir, include_dir};
use tao::{
    dpi::LogicalSize,
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder},
    window::{Window, WindowBuilder},
};
use tiny_http::{Header, Response, Server};
use wry::{WebView, WebViewBuilder};

static FRONTEND: Dir<'_> = include_dir!("$CARGO_MANIFEST_DIR/src/launcher/frontend");

pub enum Ui {
    #[cfg(target_os = "linux")]
    Restart,
    #[cfg(windows)]
    Quit,
    Minimize,
    Restore,
    Close,
    Drag,
    Ready,
    Result(u64, String),
}

fn assets() -> Result<String> {
    // Only immutable assets are served. Commands and credentials use native IPC.
    let server = Server::http("127.0.0.1:0").map_err(|e| anyhow::anyhow!(e))?;
    let url = format!("http://{}/", server.server_addr());
    thread::spawn(move || {
        for req in server.incoming_requests() {
            let name = match req.url() {
                "/" => "index.html",
                v => v.strip_prefix("/frontend/").unwrap_or(""),
            };
            if let Some(file) = FRONTEND.get_file(name) {
                let mime = mime_guess::from_path(name).first_or_octet_stream();
                let resp=Response::from_data(file.contents()).with_header(Header::from_bytes(b"Content-Type",mime.as_ref()).unwrap())
                    .with_header(Header::from_bytes(b"Content-Security-Policy",b"default-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob:; frame-ancestors 'none'; form-action 'none'; object-src 'none'; base-uri 'none'").unwrap());
                let _ = req.respond(resp);
            } else {
                let _ = req.respond(Response::empty(404));
            }
        }
    });
    Ok(url)
}

pub fn dispatch(app: Arc<App>, generation: u64, id: u64, path: String, body: Value) {
    thread::spawn(move || {
        let response = match app.route(&path, &body) {
            Ok(data) => json!([id, true, data]),
            Err(e) => json!([id, false, e.to_string()]),
        };
        (app.events)(Ui::Result(
            generation,
            format!("window.athiliaReply?.(...{response})"),
        ));
    });
}

fn view(
    window: &Window,
    url: &str,
    #[cfg(windows)] profile: std::path::PathBuf,
    send: impl Fn(u64, String, Value) + 'static,
) -> Result<WebView> {
    let allowed = url.to_string();
    #[cfg(windows)]
    let mut context = wry::WebContext::new(Some(profile));
    #[cfg(windows)]
    let builder = WebViewBuilder::new_with_web_context(&mut context);
    #[cfg(not(windows))]
    let builder = WebViewBuilder::new();
    let builder = builder
        .with_url(url)
        .with_devtools(false)
        .with_background_color((16, 27, 25, 255))
        .with_initialization_script(include_str!("desktop.js"))
        .with_navigation_handler(move |u| u == allowed)
        .with_new_window_req_handler(|_, _| wry::NewWindowResponse::Deny)
        .with_ipc_handler(move |req| {
            let Ok((id, path, body)) = serde_json::from_str::<(u64, String, Value)>(req.body())
            else {
                return;
            };
            send(id, path, body);
        });
    #[cfg(target_os = "linux")]
    {
        use tao::platform::unix::WindowExtUnix;
        use webkit2gtk::WebViewExt;
        use wry::WebViewBuilderExtUnix;
        use wry::WebViewExtUnix;
        let web = builder.build_gtk(window.default_vbox().unwrap())?;
        web.webview().connect_context_menu(|_, _, _, _| true);
        Ok(web)
    }
    #[cfg(not(target_os = "linux"))]
    {
        #[cfg(windows)]
        let builder = {
            use wry::WebViewBuilderExtWindows;
            builder.with_browser_accelerator_keys(false)
        };
        Ok(builder.build(window)?)
    }
}

pub fn smoke() -> Result<()> {
    for name in ["index.html", "script.js", "market.js", "ui.js"] {
        ensure!(FRONTEND.get_file(name).is_some(), "Missing {name}");
    }
    Ok(())
}

fn fixed_window(events: &tao::event_loop::EventLoop<Ui>) -> Result<Window> {
    // Reserve room for the taskbar after applying the desktop's DPI scale.
    let size = events
        .primary_monitor()
        .map_or(LogicalSize::new(1200., 760.), |monitor| {
            let screen = monitor.size().to_logical::<f64>(monitor.scale_factor());
            LogicalSize::new(
                (screen.width - 32.).clamp(640., 1200.),
                (screen.height - 80.).clamp(460., 760.),
            )
        });
    let window = WindowBuilder::new()
        .with_title("Athilia")
        .with_decorations(false)
        .with_visible(false)
        .with_resizable(false)
        .with_maximizable(false)
        .with_inner_size(size)
        .with_min_inner_size(size)
        .with_max_inner_size(size)
        .build(events)?;
    #[cfg(target_os = "linux")]
    {
        use gtk::prelude::*;
        use tao::platform::unix::WindowExtUnix;
        let gtk = window.gtk_window();
        gtk.set_type_hint(gtk::gdk::WindowTypeHint::Dialog);
        gtk.set_default_size(size.width as i32, size.height as i32);
        gtk.set_size_request(size.width as i32, size.height as i32);
        gtk.set_resizable(false);
    }
    Ok(window)
}

#[cfg(target_os = "linux")]
pub fn linux_view() -> Result<()> {
    use std::io::{BufRead, Write};
    let events = EventLoopBuilder::<Ui>::with_user_event().build();
    let window = fixed_window(&events)?;
    let proxy = events.create_proxy();
    let web = view(&window, &assets()?, move |id, path, body| {
        if path == "/api/window/drag" {
            let _ = proxy.send_event(Ui::Drag);
            return;
        }
        let mut out = std::io::stdout().lock();
        let _ = writeln!(out, "{}", json!([id, path, body]));
        let _ = out.flush();
    })?;
    let proxy = events.create_proxy();
    thread::spawn(move || {
        for line in std::io::stdin().lock().lines().map_while(Result::ok) {
            let ui = match serde_json::from_str::<Option<String>>(&line) {
                Ok(Some(js)) => Ui::Result(0, js),
                Ok(None) => Ui::Restore,
                Err(_) => break,
            };
            if proxy.send_event(ui).is_err() {
                return;
            }
        }
        let _ = proxy.send_event(Ui::Close);
    });
    window.set_visible(true);
    let mut closing = false;
    events.run(move |event, _, control| {
        *control = ControlFlow::Wait;
        match event {
            Event::UserEvent(Ui::Close) => *control = ControlFlow::Exit,
            Event::UserEvent(Ui::Result(_, js)) => {
                let _ = web.evaluate_script(&js);
            }
            Event::UserEvent(Ui::Drag) => {
                let _ = window.drag_window();
            }
            Event::UserEvent(Ui::Restore) => {
                window.set_minimized(false);
                window.set_focus();
            }
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => println!("{}", json!([0, "/api/window/close", {}])),
            Event::MainEventsCleared if !closing && window.is_minimized() => {
                closing = true;
                println!("{}", json!([0, "/api/window/minimize", {}]));
            }
            _ => (),
        }
    })
}

#[cfg(not(target_os = "linux"))]
fn local_view(window: &Window, app: Arc<App>, url: &str, generation: u64) -> Result<WebView> {
    view(
        window,
        url,
        #[cfg(windows)]
        app.root.join("WebView2"),
        move |id, path, body| {
            let event = match path.as_str() {
                "/api/window/minimize" => Ui::Minimize,
                "/api/window/close" => Ui::Close,
                "/api/window/drag" => Ui::Drag,
                "/api/window/ready" => Ui::Ready,
                _ => {
                    dispatch(app.clone(), generation, id, path, body);
                    return;
                }
            };
            (app.events)(event);
        },
    )
}

#[cfg(not(target_os = "linux"))]
pub fn run(root: PathBuf, testing: bool) -> Result<()> {
    let events = EventLoopBuilder::<Ui>::with_user_event().build();
    let proxy = events.create_proxy();
    let app = App::new(
        root,
        Arc::new(move |event| {
            let _ = proxy.send_event(event);
        }),
        testing,
    )?;
    let url = assets()?;
    let window = fixed_window(&events)?;
    window.set_visible(true);
    let mut generation = 0;
    let mut web = Some(local_view(&window, app.clone(), &url, generation)?);
    #[cfg(windows)]
    crate::tray::install(&window, app.events.clone());
    if testing {
        thread::spawn(|| {
            thread::sleep(Duration::from_secs(90));
            std::process::exit(1);
        });
    }
    events.run(move |event, _, control| {
        *control = ControlFlow::Wait;
        match event {
            Event::UserEvent(Ui::Result(g, js)) if g == generation => {
                if let Some(view) = &web {
                    let _ = view.evaluate_script(&js);
                }
            }
            Event::UserEvent(Ui::Ready) if testing => {
                if generation == 0 {
                    let proxy = app.events.clone();
                    proxy(Ui::Minimize);
                    thread::spawn(move || {
                        thread::sleep(Duration::from_secs(2));
                        proxy(Ui::Restore);
                    });
                } else {
                    *control = ControlFlow::Exit;
                }
            }
            Event::UserEvent(Ui::Drag) => {
                let _ = window.drag_window();
            }
            #[cfg(windows)]
            Event::UserEvent(Ui::Quit) => {
                let _ = app.stop_game();
                *control = ControlFlow::Exit;
            }
            Event::UserEvent(Ui::Close)
            | Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => {
                if cfg!(windows)
                    || app.state.lock().unwrap()["settings"]["close_behavior"] == "quit"
                {
                    let _ = app.stop_game();
                    *control = ControlFlow::Exit;
                } else {
                    (app.events)(Ui::Minimize);
                }
            }
            Event::UserEvent(Ui::Minimize) => {
                window.set_visible(false);
                web.take();
            }
            Event::UserEvent(Ui::Restore) => {
                window.set_visible(true);
                window.set_minimized(false);
                window.set_focus();
                if web.is_none() {
                    generation += 1;
                    match local_view(&window, app.clone(), &url, generation) {
                        Ok(view) => web = Some(view),
                        Err(error) => {
                            eprintln!("Не удалось открыть интерфейс: {error}");
                            if testing {
                                std::process::exit(1);
                            }
                            window.set_visible(false);
                        }
                    }
                }
            }
            Event::MainEventsCleared if web.is_some() && window.is_minimized() => {
                window.set_visible(false);
                web.take();
            }
            _ => (),
        }
    })
}
