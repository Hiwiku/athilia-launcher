// Linux keeps GTK and WebKit in a disposable process. The parent owns all
// accounts, downloads, the game and the tray. IPC uses inherited pipes only.
use crate::*;
use ksni::blocking::TrayMethods;
use std::{
    io::{BufRead, Write},
    os::unix::net::{UnixListener, UnixStream},
    process::{Command, Stdio},
    sync::mpsc::{Sender, channel},
};

enum Event {
    Control(Ui),
    Request(u64, u64, String, Value),
    End(u64),
    Quit,
}
struct Tray(Sender<Event>);
impl ksni::Tray for Tray {
    fn id(&self) -> String {
        "athilia-launcher".into()
    }
    fn title(&self) -> String {
        "Athilia".into()
    }
    fn icon_name(&self) -> String {
        "athilia-launcher".into()
    }
    fn activate(&mut self, _: i32, _: i32) {
        let _ = self.0.send(Event::Control(Ui::Restore));
    }
    fn menu(&self) -> Vec<ksni::MenuItem<Self>> {
        use ksni::menu::StandardItem;
        vec![
            StandardItem {
                label: "Открыть Athilia".into(),
                activate: Box::new(|t: &mut Self| t.activate(0, 0)),
                ..Default::default()
            }
            .into(),
            StandardItem {
                label: "Выйти".into(),
                activate: Box::new(|t: &mut Self| {
                    let _ = t.0.send(Event::Quit);
                }),
                ..Default::default()
            }
            .into(),
        ]
    }
}

pub fn wake(root: &Path) -> Result<()> {
    UnixStream::connect(root.join("show.sock"))?;
    Ok(())
}

pub fn run(root: PathBuf, testing: bool) -> Result<()> {
    let (tx, rx) = channel();
    let socket = root.join("show.sock");
    if socket.exists() {
        use std::os::unix::fs::FileTypeExt;
        ensure!(
            socket.symlink_metadata()?.file_type().is_socket(),
            "Некорректный файл show.sock"
        );
        fs::remove_file(&socket)?;
    }
    let listener = UnixListener::bind(socket)?;
    let show = tx.clone();
    thread::spawn(move || {
        for stream in listener.incoming() {
            if stream.is_err() || show.send(Event::Control(Ui::Restore)).is_err() {
                break;
            }
        }
    });
    let _tray = if testing {
        None
    } else {
        Tray(tx.clone()).spawn().ok()
    };
    let control = tx.clone();
    let app = App::new(
        root,
        Arc::new(move |ui| {
            let _ = control.send(Event::Control(ui));
        }),
        testing,
    )?;
    let mut generation = 0u64;
    let mut child: Option<std::process::Child> = None;
    tx.send(Event::Control(Ui::Restore))?;
    if testing {
        thread::spawn(|| {
            thread::sleep(Duration::from_secs(30));
            std::process::exit(1);
        });
    }
    for event in rx {
        let ui = match event {
            Event::Quit => {
                let _ = app.stop_game();
                break;
            }
            Event::End(g) if g == generation && child.is_some() => {
                bail!("Окно Athilia неожиданно закрылось")
            }
            Event::Request(g, id, path, body) if g == generation && child.is_some() => {
                match path.as_str() {
                    "/api/window/minimize" => Ui::Minimize,
                    "/api/window/close" => Ui::Close,
                    "/api/window/ready" => Ui::Ready,
                    _ => {
                        window::dispatch(app.clone(), g, id, path, body);
                        continue;
                    }
                }
            }
            Event::Control(ui) => ui,
            _ => continue,
        };
        match ui {
            Ui::Restart => {
                use std::os::unix::process::CommandExt;
                stop(&mut child);
                return Err(Command::new("/opt/athilia-launcher/athilia-launcher")
                    .exec()
                    .into());
            }
            Ui::Ready if testing => {
                if generation == 2 {
                    break;
                }
                tx.send(Event::Control(Ui::Minimize))?;
                let later = tx.clone();
                thread::spawn(move || {
                    thread::sleep(Duration::from_secs(2));
                    let _ = later.send(Event::Control(Ui::Restore));
                });
            }
            Ui::Restore if child.is_none() => {
                generation += 1;
                let g = generation;
                let mut process = Command::new(std::env::current_exe()?)
                    .arg("--view")
                    .stdin(Stdio::piped())
                    .stdout(Stdio::piped())
                    .spawn()?;
                let output = process.stdout.take().unwrap();
                child = Some(process);
                let sender = tx.clone();
                thread::spawn(move || {
                    for line in std::io::BufReader::new(output)
                        .lines()
                        .map_while(Result::ok)
                    {
                        if let Ok((id, path, body)) =
                            serde_json::from_str::<(u64, String, Value)>(&line)
                            && sender.send(Event::Request(g, id, path, body)).is_err()
                        {
                            break;
                        }
                    }
                    let _ = sender.send(Event::End(g));
                });
            }
            Ui::Close if app.state.lock().unwrap()["settings"]["close_behavior"] == "quit" => {
                let _ = app.stop_game();
                break;
            }
            Ui::Minimize | Ui::Close => stop(&mut child),
            Ui::Result(g, js) if g == generation => {
                if let Some(input) = child.as_mut().and_then(|c| c.stdin.as_mut()) {
                    writeln!(input, "{}", serde_json::to_string(&js)?)?;
                }
            }
            Ui::Restore => {
                if let Some(input) = child.as_mut().and_then(|c| c.stdin.as_mut()) {
                    writeln!(input, "null")?;
                }
            }
            _ => (),
        }
    }
    stop(&mut child);
    Ok(())
}
fn stop(child: &mut Option<std::process::Child>) {
    if let Some(mut c) = child.take() {
        drop(c.stdin.take());
        for _ in 0..30 {
            if let Ok(Some(_)) = c.try_wait() {
                return;
            }
            thread::sleep(Duration::from_millis(10));
        }
        let _ = c.kill();
        let _ = c.wait();
    }
}
