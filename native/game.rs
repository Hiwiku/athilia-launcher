use crate::*;
use anyhow::{Context, ensure};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use lyceris::{
    auth::AuthMethod,
    minecraft::{
        config::{ConfigBuilder, Memory},
        emitter::Emitter,
        install::install,
        launch::launch,
        loader::fabric::Fabric,
    },
};
use std::{
    io::{Read, Write},
    process::{ChildStdin, Command, Stdio},
};
use tiny_http::{Method, Response, Server};

const FABRIC: &str = "0.20.1";

fn conf(
    path: &Path,
    user: &Value,
) -> lyceris::minecraft::config::Config<Box<dyn lyceris::minecraft::loader::Loader>> {
    ConfigBuilder::new(
        path,
        MC.into(),
        AuthMethod::Offline {
            username: user["minecraft_nickname"]
                .as_str()
                .unwrap_or_default()
                .into(),
            uuid: user["minecraft_uuid"].as_str().map(String::from),
        },
    )
    .loader(Fabric(FABRIC.to_string()).into())
    .custom_java_args(vec![
        "-XX:+DisableAttachMechanism".into(),
        "-XX:-EnableDynamicAgentLoading".into(),
    ])
    .memory(Memory::Gigabyte(4))
    .build()
}

fn choose_loader(
    config: &mut lyceris::minecraft::config::Config<Box<dyn lyceris::minecraft::loader::Loader>>,
    loader: &str,
) -> Result<()> {
    use lyceris::minecraft::loader::{forge::Forge, neoforge::NeoForge, quilt::Quilt};
    config.loader = match loader {
        "fabric" => Some(Fabric(FABRIC.into()).into()),
        "quilt" => Some(Quilt("0.30.1".into()).into()),
        "forge" => Some(Forge("61.2.6".into()).into()),
        "neoforge" => Some(NeoForge("21.11.48".into()).into()),
        "vanilla" => None,
        _ => bail!("Неизвестный загрузчик"),
    };
    Ok(())
}

// Loader metadata is separate. All presets share the same vanilla client bytes.
struct SharedClient(Option<PathBuf>);
impl Drop for SharedClient {
    fn drop(&mut self) {
        if let Some(path) = &self.0 {
            let _ = fs::remove_file(path);
        }
    }
}
fn prepare_loader(path: &Path, loader: &str, jar: &Path) -> Result<SharedClient> {
    if loader == "fabric" {
        return Ok(SharedClient(None));
    }
    let mut config = download_config(path)?;
    choose_loader(&mut config, loader)?;
    let link = config.get_version_jar_path();
    fs::create_dir_all(config.get_version_path())?;
    if link.is_file() {
        ensure!(
            !link.is_symlink() && fs::metadata(&link)?.len() == fs::metadata(jar)?.len(),
            "Проверьте файл версии"
        );
        ensure!(fs::read(&link)? == fs::read(jar)?, "Клиент изменён");
        fs::remove_file(&link)?;
    }
    fs::hard_link(jar, &link).context("Для пресетов нужна поддержка жёстких ссылок")?;
    let guard = SharedClient(Some(link));
    runtime()?
        .block_on(install(&config, None))
        .context("Не удалось установить загрузчик")?;
    Ok(guard)
}

pub fn installed(path: &Path) -> bool {
    let config = conf(path, &Value::Null);
    content::read(&path.join("installation.json")) == json!([MC, FABRIC, platform()])
        && config.get_version_json_path().is_file()
        && (config.get_version_jar_path().is_file()
            || config
                .get_version_jar_path()
                .with_extension("athcache")
                .is_file())
        && config
            .get_runtime_path()
            .join("java-runtime-delta/bin")
            .join(if cfg!(windows) { "javaw.exe" } else { "java" })
            .is_file()
}

fn download_config(
    path: &Path,
) -> Result<lyceris::minecraft::config::Config<Box<dyn lyceris::minecraft::loader::Loader>>> {
    let mut config = conf(path, &Value::Null);
    config.client = Some(
        reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(15))
            .read_timeout(Duration::from_secs(60))
            .build()?,
    );
    Ok(config)
}

fn finish_install(path: &Path) -> Result<()> {
    content::save(
        &path.join("installation.json"),
        &json!([MC, FABRIC, platform()]),
    )?;
    ensure!(installed(path), "Установка Minecraft или Java не завершена");
    Ok(())
}

fn runtime() -> Result<tokio::runtime::Runtime> {
    Ok(tokio::runtime::Builder::new_multi_thread()
        .worker_threads(4)
        .enable_all()
        .build()?)
}

// A second invocation of this executable isolates the JVM environment. Closing
// its stdin (including when the launcher exits) tells it to terminate the game.
pub fn supervise() -> Result<()> {
    let mut line = String::new();
    std::io::stdin().read_line(&mut line)?;
    let args: Value = serde_json::from_str(&line)?;
    let mut config = conf(
        Path::new(args["path"].as_str().context("Нет каталога")?),
        &args["user"],
    );
    choose_loader(&mut config, args["loader"].as_str().unwrap_or("fabric"))?;
    if let Some(dir) = args["profile"].as_str() {
        config.profile = Some(lyceris::minecraft::config::Profile::new(
            String::new(),
            PathBuf::from(dir),
        ));
    }
    runtime()?.block_on(async {
        let emitter = Emitter::default();
        let mut game = launch(&config, Some(&emitter)).await?;
        println!("{}", game.id().context("Java не запущена")?);
        std::io::stdout().flush()?;
        let (send, recv) = tokio::sync::oneshot::channel();
        thread::spawn(move || {
            let _ = std::io::stdin().read(&mut [0u8]);
            let _ = send.send(());
        });
        tokio::select! {
            result=game.wait()=>ensure!(result?.success(),"Minecraft завершился с ошибкой"),
            _=recv=>game.kill().await?
        }
        Ok(())
    })
}

pub struct Game {
    pub pid: u32,
    pub control: ChildStdin,
}

fn serve_ticket(req: &mut tiny_http::Request, auth: &str, app: &App) -> Result<Value> {
    ensure!(
        req.method() == &Method::Post && req.url() == "/ticket",
        "Неверный запрос"
    );
    ensure!(
        req.headers()
            .iter()
            .any(|h| h.field.equiv("Authorization") && h.value.as_str() == auth),
        "Доступ запрещён"
    );
    ensure!(
        !req.headers().iter().any(|h| h.field.equiv("Origin")),
        "Браузер не поддерживается"
    );
    ensure!(
        req.body_length().is_some_and(|size| size <= 512),
        "Неверная длина запроса"
    );
    let body: Value = serde_json::from_reader(req.as_reader().take(512))?;
    app.remote
        .ticket(body["challenge"].as_str().context("Нет запроса")?)
}

impl App {
    pub fn install_game(&self) -> Result<Value> {
        ensure!(!self.game.is_symlink(), "Недопустимый каталог игры");
        let config = download_config(&self.game)?;
        let marker = self.game.join("installation.json");
        if marker.exists() {
            fs::remove_file(marker)?;
        }
        let state = self.state.clone();
        let result = runtime()?.block_on(async move {
            use lyceris::minecraft::emitter::Event;
            let emitter = Emitter::default();
            emitter
                .on(
                    Event::MultipleDownloadProgress,
                    move |(_, current, total, _): (String, u64, u64, String)| {
                        let mut status = state.lock().unwrap();
                        status["client"]["progress"] = json!(current);
                        status["client"]["max"] = json!(total);
                    },
                )
                .await;
            install(&config, Some(&emitter)).await
        });
        result.context("Проверьте подключение и повторите установку Minecraft")?;
        let data = self.remote.manifest()?;
        self.sync(&data, &content::read(&self.choices_path()), true, true)?;
        self.clear_staged(&data);
        if self.remote.persistent() {
            let jar = conf(&self.game, &Value::Null).get_version_jar_path();
            cache::seal_game(&jar, &self.remote.cache_secret())?;
        }
        finish_install(&self.game)?;
        Ok(json!({"ok":true}))
    }
    pub fn start_game(self: &Arc<Self>, force: bool) -> Result<Value> {
        use std::io::BufRead;
        ensure!(installed(&self.game), "Переустановите клиент");
        let account = self.remote.restore()?;
        ensure!(
            account["maintenance"]["enabled"] != true,
            "На сервере технические работы"
        );
        let data = self.remote.manifest()?;
        ensure!(
            content::update(&data)["required"] != true,
            "Обновите лаунчер в настройках"
        );
        let install = force || self.state.lock().unwrap()["settings"]["auto_update"] == true;
        let mods = self.sync(&data, &content::read(&self.choices_path()), install, true)?;
        ensure!(
            self.loader() != "fabric" || !mods.is_empty(),
            "Обязательные моды пока не опубликованы"
        );
        let jar = conf(&self.game, &Value::Null).get_version_jar_path();
        let sealed = jar.with_extension("athcache");
        if !sealed.exists() && self.remote.persistent() {
            cache::seal_game(&jar, &self.remote.cache_secret())?;
        }
        if sealed.exists()
            && let Err(error) = cache::restore_game(&jar, &self.remote.cache_secret())
        {
            self.state.lock().unwrap()["client"]["installed"] = json!(false);
            return Err(error.context("Переустановите клиент через лаунчер"));
        }
        let loader = self.loader();
        let profile = if self.preset_id() == "auto" {
            None
        } else {
            Some(self.working_dir()?)
        };
        let shared = prepare_loader(&self.game, &loader, &jar)?;
        let server = Server::http("127.0.0.1:0").map_err(|e| anyhow::anyhow!(e))?;
        let port = server.server_addr().to_ip().unwrap().port();
        let capability = URL_SAFE_NO_PAD.encode(rand::random::<[u8; 32]>());
        let mut cmd = Command::new(std::env::current_exe()?);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x08000000);
        }
        let mut helper = cmd
            .arg("--game")
            .env("ATHILIA_GAME_PORT", port.to_string())
            .env("ATHILIA_GAME_CAPABILITY", &capability)
            .env_remove("JAVA_TOOL_OPTIONS")
            .env_remove("_JAVA_OPTIONS")
            .env_remove("JDK_JAVA_OPTIONS")
            .env_remove("CLASSPATH")
            .env_remove("LD_PRELOAD")
            .env_remove("DYLD_INSERT_LIBRARIES")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;
        let mut control = helper.stdin.take().unwrap();
        writeln!(
            control,
            "{}",
            json!({"path":self.game,"user":account["user"],"loader":loader,"profile":profile})
        )?;
        let mut line = String::new();
        std::io::BufReader::new(helper.stdout.take().unwrap()).read_line(&mut line)?;
        let pid = line
            .trim()
            .parse::<u32>()
            .context("Не удалось запустить Java. Переустановите клиент")?;
        *self.child.lock().unwrap() = Some(Game { pid, control });
        self.state.lock().unwrap()["game_pid"] = json!(pid);
        let delayed = self.clone();
        thread::spawn(move || {
            thread::sleep(Duration::from_secs(3));
            if delayed.state.lock().unwrap()["settings"]["after_launch"] == "keep" {
                return;
            }
            if delayed
                .child
                .lock()
                .unwrap()
                .as_ref()
                .is_some_and(|game| game.pid == pid)
            {
                (delayed.events)(Ui::Minimize);
            }
        });
        let app = self.clone();
        let server = Arc::new(server);
        let broker = server.clone();
        let target = app.clone();
        thread::spawn(move || {
            let bearer = format!("Bearer {capability}");
            while let Ok(mut req) = broker.recv() {
                if target
                    .child
                    .lock()
                    .unwrap()
                    .as_ref()
                    .is_none_or(|g| g.pid != pid)
                {
                    break;
                }
                let response = match serve_ticket(&mut req, &bearer, &target) {
                    Ok(data) => Response::from_string(data.to_string()),
                    Err(_) => Response::from_string("{}").with_status_code(403),
                };
                let _ = req.respond(response.with_header(
                    tiny_http::Header::from_bytes(b"Content-Type", b"application/json").unwrap(),
                ));
            }
        });
        thread::spawn(move || {
            let _ = helper.wait();
            drop(shared);
            server.unblock();
            app.clear_staged(&data);
            if sealed.is_file() {
                let _ = fs::remove_file(&jar);
            }
            app.child.lock().unwrap().take();
            app.state.lock().unwrap()["game_pid"] = Value::Null;
            (app.events)(Ui::Restore);
        });
        Ok(json!({"pid":pid}))
    }
    pub fn stop_game(&self) -> Result<Value> {
        if let Some(game) = self.child.lock().unwrap().as_mut() {
            game.control.write_all(&[1])?;
        }
        Ok(json!({}))
    }
}

#[test]
#[ignore = "Downloads the complete Minecraft runtime to a temporary directory"]
fn clean_install() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let config = download_config(dir.path())?;
    runtime()?.block_on(async { install(&config, Some(&Emitter::default())).await })?;
    ensure!(!installed(dir.path()), "Uncommitted install");
    finish_install(dir.path())?;
    ensure!(
        content::read(&config.get_version_json_path())["mainClass"]
            == "net.fabricmc.loader.impl.launch.knot.KnotClient",
        "Missing Fabric"
    );
    Ok(())
}
