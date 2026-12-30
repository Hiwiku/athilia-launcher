#![cfg_attr(windows, windows_subsystem = "windows")]
mod accounts;
mod cache;
mod content;
mod game;
mod presets;
mod remote;
mod servers;
#[cfg(target_os = "linux")]
mod shell;
#[cfg(windows)]
mod tray;
mod window;
#[cfg(not(target_os = "linux"))]
use window as shell;

use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    thread,
    time::Duration,
};
type UiSender = Arc<dyn Fn(Ui) + Send + Sync>;
use window::Ui;

const MC: &str = "1.21.11";
const VERSION: &str = env!("CARGO_PKG_VERSION");
const HOST: &str = "play.athilia.fun";
fn platform() -> &'static str {
    if cfg!(windows) {
        "windows"
    } else if Path::new("/usr/bin/pacman").exists() {
        "arch"
    } else {
        "deb"
    }
}

struct App {
    root: PathBuf,
    game: PathBuf,
    remote: remote::Remote,
    state: Arc<Mutex<Value>>,
    events: UiSender,
    child: Mutex<Option<game::Game>>,
    commands: Mutex<()>,
    catalog_pages: Mutex<std::collections::VecDeque<Value>>,
    market_manifest: Mutex<Option<(std::time::Instant, Value)>>,
}

impl App {
    fn new(root: PathBuf, events: UiSender, testing: bool) -> Result<Arc<Self>> {
        let game = root.join("minecraft");
        let mut settings = json!({"after_launch":"hide","auto_update":true,"theme":"dark","liquid_glass":true,"close_behavior":"minimize","modrinth":true,"curseforge":false});
        if let Some(old) = content::read(&root.join("preferences.json")).as_object() {
            for (key, value) in old {
                if settings.get(key).is_some() {
                    settings[key] = value.clone();
                }
            }
            #[cfg(target_os = "linux")]
            if !testing
                && old.get("autostart") == Some(&Value::Bool(true))
                && let Some(home) = dirs::home_dir()
            {
                let entry = home.join(".config/autostart/Athilia.desktop");
                if fs::read_to_string(&entry).is_ok_and(|s| {
                    s.lines()
                        .any(|line| line.starts_with("Exec=") && line.contains("/athilia-launcher"))
                }) {
                    let _ = fs::remove_file(entry);
                }
            }
        }
        #[cfg(windows)]
        {
            settings["close_behavior"] = json!("quit");
        }
        let state = json!({"app":{"version":VERSION,"platform":platform(),"server_host":HOST},
            "presets":presets::load(&root),"accounts":content::read(&root.join("accounts.json")),"settings":settings,"client":{"installed":game::installed(&game)},
            "auth":{"logged_in":false},"update":{},"launching":false,"game_pid":null});
        let app = Arc::new(Self {
            root,
            game,
            remote: if testing {
                remote::Remote::isolated()?
            } else {
                remote::Remote::new()?
            },
            state: Arc::new(Mutex::new(state)),
            events,
            child: Mutex::new(None),
            commands: Mutex::new(()),
            catalog_pages: Mutex::new(Default::default()),
            market_manifest: Mutex::new(None),
        });
        if !testing && let Ok(profile) = app.remote.restore() {
            app.set_profile(&profile);
            let _ = app.remember(&profile["user"]);
        }
        Ok(app)
    }
    fn set_profile(&self, profile: &Value) {
        self.state.lock().unwrap()["auth"] =
            json!({"logged_in":true,"user":profile["user"],"maintenance":profile["maintenance"]});
    }
    fn settings(&self, body: &Value) -> Result<Value> {
        let mut state = self.state.lock().unwrap();
        let mut next = state["settings"].clone();
        for (k, v) in body.as_object().context("Нет параметров")? {
            match k.as_str() {
                "after_launch" if v == "hide" || v == "keep" => (),
                "theme" if v == "dark" || v == "light" => (),
                "close_behavior" if v == "quit" || v == "minimize" => (),
                "auto_update" | "liquid_glass" | "modrinth" | "curseforge" if v.is_boolean() => (),
                _ => bail!("Неизвестный параметр"),
            }
            next[k] = v.clone();
        }
        content::save(&self.root.join("preferences.json"), &next)?;
        state["settings"] = next.clone();
        Ok(next)
    }
    fn route(self: &Arc<Self>, path: &str, body: &Value) -> Result<Value> {
        match path {
            "/api/state" => {
                let mut state = self.state.lock().unwrap();
                if state["pending"]["expires"]
                    .as_u64()
                    .is_some_and(|t| t <= now())
                {
                    state["pending"] = Value::Null;
                }
                return Ok(state.clone());
            }
            "/api/auth/cancel" => {
                self.state.lock().unwrap()["pending"] = Value::Null;
                return Ok(json!({}));
            }
            "/api/server/status" => {
                let mut info = status().unwrap_or_else(|_| json!({"online":false}));
                if let Ok(token) = self.remote.token() {
                    match self.remote.profile(&token) {
                        Ok(profile) if self.remote.token().ok().as_ref() == Some(&token) => {
                            self.set_profile(&profile)
                        }
                        Err(err) => info["denied"] = json!(err.to_string()),
                        _ => (),
                    }
                }
                return Ok(info);
            }
            "/api/news" => {
                let data = self.remote.manifest()?;
                self.state.lock().unwrap()["update"] = content::update(&data);
                return Ok(
                    json!({"items":data["news"],"read":content::read(&self.root.join("read.json"))}),
                );
            }
            "/api/settings" => return self.settings(body),
            "/api/player/head" => return self.remote.skin(None),
            "/api/open-github" => {
                open::that_detached("https://github.com/Hiwiku/athilia-launcher")?;
                return Ok(json!({}));
            }
            "/api/open-folder" => {
                self.open_preset_folder(body)?;
                return Ok(json!({}));
            }
            "/api/game/stop" => return self.stop_game(),
            "/api/market" if body["id"].is_null() => return self.market(body),
            _ => (),
        }
        let _command = self
            .commands
            .try_lock()
            .map_err(|_| anyhow::anyhow!("Дождитесь завершения операции"))?;
        match path {
            "/api/update/check" => {
                let info = content::update(&self.remote.manifest()?);
                self.state.lock().unwrap()["update"] = info.clone();
                return Ok(info);
            }
            "/api/player/skin" => {
                let uuid = self.state.lock().unwrap()["auth"]["user"]["minecraft_uuid"].clone();
                ensure!(
                    uuid.is_string() && uuid == body["uuid"],
                    "Выберите скин заново для текущего аккаунта"
                );
                let result = self.remote.skin(Some(body))?;
                self.state.lock().unwrap()["auth"]["user"]["skin_id"] = result["skin_id"].clone();
                return Ok(result);
            }
            _ if path.starts_with("/api/news/") && path.ends_with("/read") => {
                let id = path[10..path.len() - 5].parse::<u64>()?;
                let file = self.root.join("read.json");
                let mut ids = content::read(&file).as_array().cloned().unwrap_or_default();
                if !ids.contains(&json!(id)) {
                    ids.push(json!(id));
                }
                content::save(&file, &json!(ids))?;
                return Ok(json!({}));
            }
            _ => (),
        }
        ensure!(
            self.child.lock().unwrap().is_none()
                || (path == "/api/market"
                    && matches!(body["category"].as_str(), Some("shader" | "resourcepack"))),
            "Сначала закройте игру"
        );
        match path {
            "/api/auth/login" | "/api/auth/poll" => {
                let data = self.remote.login(path.rsplit('/').next().unwrap(), body)?;
                if path == "/api/auth/login" && data["status"] == "pending" {
                    self.state.lock().unwrap()["pending"] = json!({"challenge":data["challenge"],"expires":now()+data["ttl_seconds"].as_u64().unwrap_or(90).min(90)});
                } else if data["status"] != "pending" {
                    self.state.lock().unwrap()["pending"] = Value::Null;
                }
                if data["status"] == "approved" {
                    self.set_profile(&data);
                    let _ = self.remember(&data["user"]);
                }
                Ok(data)
            }
            "/api/presets" => self.preset_action(body),
            "/api/account" => self.account(body),
            "/api/auth/logout" => {
                let id = self.state.lock().unwrap()["auth"]["user"]["minecraft_uuid"].clone();
                let saved = id
                    .as_str()
                    .is_some_and(|id| self.state.lock().unwrap()["accounts"][id].is_string());
                if saved {
                    return self.account(&json!({"action":"forget","id":id}));
                }
                self.remote.logout();
                self.state.lock().unwrap()["auth"] = json!({"logged_in":false});
                Ok(json!({}))
            }
            "/api/update/install" => self.install_update(),
            "/api/client/install" => {
                self.remote.restore()?;
                self.state.lock().unwrap()["client"] = json!({"in_progress":true});
                let result = self.install_game();
                self.state.lock().unwrap()["client"] = json!({"in_progress":false,"installed":game::installed(&self.game)&&result.is_ok(),"error":result.as_ref().err().map(ToString::to_string)});
                result
            }
            "/api/launch" => {
                self.state.lock().unwrap()["launching"] = json!(true);
                let result = self.start_game(body["install_missing"] == true);
                self.state.lock().unwrap()["launching"] = json!(false);
                result
            }
            "/api/market" => {
                if matches!(body["action"].as_str(), Some("enable" | "install")) {
                    self.state.lock().unwrap()["downloading"] = body["id"].clone();
                }
                let result = self.market(body);
                self.state.lock().unwrap()["downloading"] = Value::Null;
                self.state.lock().unwrap()["transfer"] = Value::Null;
                result
            }
            _ => bail!("Неизвестная команда"),
        }
    }
}

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

fn status() -> Result<Value> {
    use std::{
        io::{Read, Write},
        net::{TcpStream, ToSocketAddrs},
    };
    fn varint(stream: &mut TcpStream) -> Result<usize> {
        let mut n = 0;
        for i in 0..5 {
            let mut b = [0];
            stream.read_exact(&mut b)?;
            n |= usize::from(b[0] & 127) << (7 * i);
            if b[0] & 128 == 0 {
                return Ok(n);
            }
        }
        bail!("Неверная длина")
    }
    let endpoint = (HOST, 25565)
        .to_socket_addrs()?
        .next()
        .context("Нет адреса")?;
    let timeout = Duration::from_secs(3);
    let mut stream = TcpStream::connect_timeout(&endpoint, timeout)?;
    stream.set_read_timeout(Some(timeout))?;
    stream.set_write_timeout(Some(timeout))?;
    // Java server status handshake, protocol 774.
    let mut packet = vec![HOST.len() as u8 + 7, 0, 0x86, 6, HOST.len() as u8];
    packet.extend_from_slice(HOST.as_bytes());
    packet.extend_from_slice(&[0x63, 0xdd, 1, 1, 0]);
    stream.write_all(&packet)?;
    ensure!(
        varint(&mut stream)? <= 1024 * 1024 && varint(&mut stream)? == 0,
        "Неверный ответ"
    );
    let len = varint(&mut stream)?;
    ensure!(len <= 1024 * 1024, "Длинный ответ");
    let data: Value = serde_json::from_reader(stream.take(len as u64))?;
    Ok(
        json!({"online":true,"players":data["players"]["online"],"max":data["players"]["max"],"version":data["version"]["name"]}),
    )
}

fn main() -> Result<()> {
    if std::env::args().nth(1).as_deref() == Some("--game") {
        return game::supervise();
    }
    match std::env::args().nth(1).as_deref() {
        Some("--version") => {
            println!("{VERSION}");
            return Ok(());
        }
        #[cfg(target_os = "linux")]
        Some("--view") => return window::linux_view(),
        Some("--smoke-test") => return window::smoke(),
        Some("--ui-test") => {
            let root = tempfile::tempdir()?;
            return shell::run(root.path().to_owned(), true);
        }
        _ => {}
    }
    let root = dirs::data_local_dir()
        .context("Не найден каталог приложений")?
        .join("Athilia");
    fs::create_dir_all(&root)?;
    let guard = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(root.join("instance.lock"))?;
    if fs2::FileExt::try_lock_exclusive(&guard).is_err() {
        #[cfg(target_os = "linux")]
        shell::wake(&root)?;
        return Ok(());
    }
    shell::run(root, false)
}

#[test]
fn remember_after_launch() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let open = || App::new(dir.path().into(), Arc::new(|_| {}), true);
    let app = open()?;
    assert_eq!(
        app.route("/api/state", &json!({}))?["settings"]["after_launch"],
        "hide"
    );
    app.settings(&json!({"after_launch":"keep"}))?;
    assert!(app.settings(&json!({"after_launch":"other"})).is_err());
    assert_eq!(
        open()?.route("/api/state", &json!({}))?["settings"]["after_launch"],
        "keep"
    );
    Ok(())
}
