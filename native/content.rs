use crate::*;
use anyhow::{Context, bail, ensure};
use semver::Version;
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use std::io::{self, Read};

pub fn save(path: &Path, data: &Value) -> Result<()> {
    let mut tmp = tempfile::NamedTempFile::new_in(path.parent().unwrap())?;
    serde_json::to_writer(&mut tmp, data)?;
    tmp.as_file().sync_all()?;
    tmp.persist(path)?;
    Ok(())
}

pub fn read(path: &Path) -> Value {
    fs::read(path)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

fn directory(path: &Path) -> Result<()> {
    ensure!(
        !path.is_symlink(),
        "Нельзя использовать ссылку вместо каталога игры"
    );
    fs::create_dir_all(path)?;
    Ok(())
}

fn filename(name: &str, ext: &str) -> Result<()> {
    ensure!(
        !name.starts_with('.')
            && !name.contains(['/', '\\', ':'])
            && !name.chars().any(char::is_control)
            && name.to_ascii_lowercase().ends_with(ext),
        "Неизвестный формат файла"
    );
    Ok(())
}

fn matches(path: &Path, entry: &Value) -> Result<bool> {
    if path.is_symlink()
        || !path.is_file()
        || entry["size"].as_u64() != Some(path.metadata()?.len())
    {
        return Ok(false);
    }
    let mut hash = Sha256::new();
    io::copy(&mut fs::File::open(path)?, &mut hash)?;
    Ok(entry["sha256"] == hex::encode(hash.finalize()))
}

fn place(source: &Path, target: &Path) -> Result<()> {
    let mut tmp = tempfile::NamedTempFile::new_in(target.parent().unwrap())?;
    io::copy(&mut fs::File::open(source)?, &mut tmp)?;
    tmp.as_file().sync_all()?;
    tmp.persist(target)?;
    Ok(())
}

pub fn update(data: &Value) -> Value {
    let mut releases = data["releases"].as_array().into_iter().flatten();
    let latest = releases.find(|r| r["platform"] == platform());
    let Some(release) = latest else {
        return json!({"available":false,"checked":true});
    };
    let version = Version::parse(VERSION).unwrap();
    let newer = |s: &Value| {
        s.as_str()
            .and_then(|v| Version::parse(v.trim_start_matches('v')).ok())
            .is_some_and(|v| v > version)
    };
    let installer = data["files"].as_array().into_iter().flatten().find(|f| {
        f["id"] == release["file_id"] && f["category"] == "launcher" && f["platform"] == platform()
    });
    json!({"latest":release,"installer":installer,"available":newer(&release["version"]),"checked":true,"required":newer(&release["minimum_version"])})
}

impl App {
    fn fetch(&self, entry: &Value, install: bool) -> Result<tempfile::NamedTempFile> {
        let dir = self.root.join("store");
        directory(&dir)?;
        let hash = entry["sha256"].as_str().context("Нет контрольной суммы")?;
        ensure!(
            hash.len() == 64 && hash.bytes().all(|c| c.is_ascii_hexdigit()),
            "Неверная сумма"
        );
        let target = dir.join(hash);
        let size = entry["size"].as_u64().context("Нет размера")?;
        ensure!(size <= 4_294_967_296, "Слишком большой файл");
        let key = self.remote.cache_secret();
        let mut plain = tempfile::NamedTempFile::new_in(&dir)?;
        if matches(&target, entry)? {
            io::copy(&mut fs::File::open(&target)?, &mut plain)?;
        } else {
            if target.is_file()
                && !target.is_symlink()
                && cache::transform(fs::File::open(&target)?, &mut plain, &key, entry, false)
                    .is_ok()
                && matches(plain.path(), entry)?
            {
                return Ok(plain);
            }
            ensure!(install, "guard_needs_install");
            plain.as_file_mut().set_len(0)?;
            std::io::Seek::rewind(plain.as_file_mut())?;
            let response = self.remote.file(entry["id"].as_str().context("Нет ID")?)?;
            io::copy(&mut response.take(size + 1), &mut plain)?;
        }
        ensure!(matches(plain.path(), entry)?, "Ошибка проверки файла");
        let mut sealed = tempfile::NamedTempFile::new_in(&dir)?;
        cache::transform(
            fs::File::open(plain.path())?,
            &mut sealed,
            &key,
            entry,
            true,
        )?;
        sealed.as_file().sync_all()?;
        sealed.persist(target)?;
        Ok(plain)
    }

    pub fn install_update(&self) -> Result<Value> {
        let data = update(&self.remote.manifest()?);
        ensure!(data["available"] == true, "Установлена последняя версия");
        let entry = &data["installer"];
        let ext = match platform() {
            "arch" => ".pkg.tar.zst",
            "deb" => ".deb",
            "windows" => ".exe",
            _ => bail!("Нет пакета для этой ОС"),
        };
        filename(entry["filename"].as_str().context("Нет установщика")?, ext)?;
        let target = self.root.join(format!("athilia-update{ext}"));
        place(self.fetch(entry, true)?.path(), &target)?;
        ensure!(matches(&target, entry)?, "Установщик повреждён");
        #[cfg(windows)]
        {
            use std::os::windows::ffi::OsStrExt;
            use windows_sys::{
                Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL},
                core::w,
            };
            let path: Vec<u16> = target.as_os_str().encode_wide().chain([0]).collect();
            let args: Vec<u16> = format!("/S /UPDATE /WAITPID={}", std::process::id())
                .encode_utf16()
                .chain([0])
                .collect();
            // The old process exits only after Windows accepts the elevation request.
            let result = unsafe {
                ShellExecuteW(
                    std::ptr::null_mut(),
                    w!("runas"),
                    path.as_ptr(),
                    args.as_ptr(),
                    std::ptr::null(),
                    SW_SHOWNORMAL,
                )
            };
            ensure!(
                result as isize > 32,
                "Обновление отменено или Windows не смогла открыть установщик"
            );
            (self.events)(Ui::Quit);
        }
        #[cfg(target_os = "linux")]
        {
            let status = linux_installer(platform(), &target)?.status().context(
                "Не удалось запустить pkexec. Установите polkit и проверьте агент авторизации",
            )?;
            if matches!(status.code(), Some(126 | 127)) {
                bail!("Установка отменена или нет прав администратора. Проверьте агент polkit");
            }
            ensure!(
                status.success(),
                "Ошибка установки ({status}). Пакет сохранён: {}",
                target.display()
            );
            let _ = fs::remove_file(target);
            (self.events)(Ui::Restart);
        }
        Ok(json!({"ok":true}))
    }

    pub fn market(&self, body: &Value) -> Result<Value> {
        self.remote.token()?;
        self.market_catalog(body, &self.remote.manifest()?)
    }

    fn market_catalog(&self, body: &Value, data: &Value) -> Result<Value> {
        let path = self.choices_path();

        let mut choices = read(&path);
        if !choices.is_object() {
            choices = json!({});
        }
        let mut items = Vec::new();
        let mut found = false;
        for entry in data["files"].as_array().unwrap() {
            let Some("mod" | "shader" | "resourcepack") = entry["category"].as_str() else {
                continue;
            };
            let required = entry["required"] != false;
            let id = entry["id"].as_str().context("Нет ID")?;
            if required || (self.loader() != "fabric" && entry["category"] == "mod") {
                continue;
            }
            if body["id"] == id {
                found = true;
                match body["action"].as_str() {
                    Some("enable" | "install") => {
                        self.fetch(entry, true)?;
                        choices[id] = json!(true);
                    }
                    Some("disable" | "remove") => {
                        let (folder, ext) = match entry["category"].as_str() {
                            Some("mod") => ("mods", ".jar"),
                            Some("shader") => ("shaderpacks", ".zip"),
                            _ => ("resourcepacks", ".zip"),
                        };
                        let name = entry["filename"].as_str().context("Нет имени файла")?;
                        filename(name, ext)?;
                        let dir = self.working_dir()?.join(folder);
                        directory(&dir)?;
                        let target = dir.join(name);
                        if matches(&target, entry)? {
                            fs::remove_file(target)?;
                        }
                        choices[id] = json!(false);
                    }
                    _ => bail!("Неизвестное действие"),
                }
                self.sync(data, &choices, true, entry["category"] == "mod")?;
                if body["action"] == "remove" {
                    if self.preset_id() == "auto" && entry["category"] == "mod" {
                        // Missing keys opt into the default mods. Remember explicit removals.
                        choices[id] = json!("removed");
                    } else if let Some(obj) = choices.as_object_mut() {
                        obj.remove(id);
                    }
                }
                save(&path, &choices)?;
                if body["action"] == "remove"
                    && self.state.lock().unwrap()["presets"]["items"]
                        .as_object()
                        .is_some_and(|p| p.len() == 1)
                    && !data["files"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .any(|e| e["id"] != id && e["sha256"] == entry["sha256"])
                    && let Some(hash) = entry["sha256"]
                        .as_str()
                        .filter(|h| h.len() == 64 && h.bytes().all(|b| b.is_ascii_hexdigit()))
                {
                    let store = self.root.join("store");
                    directory(&store)?;
                    match fs::remove_file(store.join(hash)) {
                        Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e.into()),
                        _ => {}
                    }
                }
            }
            if self.preset_id() == "auto" && entry["category"] == "mod" && choices[id].is_null() {
                choices[id] = json!(true);
            }
            items.push(json!({
                "id": id, "name": entry["name"], "version": entry["version"],
                "category": entry["category"], "size": entry["size"],
                "enabled": choices[id].as_bool(), "required": required
            }));
        }
        ensure!(body["id"].is_null() || found, "Пакет больше недоступен");
        Ok(json!({"items":items}))
    }

    pub fn sync(
        &self,
        data: &Value,
        choices: &Value,
        install: bool,
        with_mods: bool,
    ) -> Result<Vec<String>> {
        let mut mods = Vec::new();
        let dir_root = self.working_dir()?;
        let auto = self.preset_id() == "auto";
        directory(&dir_root)?;
        for (category, folder, ext) in [
            ("mod", "mods", ".jar"),
            ("resourcepack", "resourcepacks", ".zip"),
            ("shader", "shaderpacks", ".zip"),
        ] {
            if category == "mod" && (!with_mods || self.loader() != "fabric") {
                continue;
            }
            let dir = dir_root.join(folder);
            directory(&dir)?;
            let mut names = BTreeSet::new();
            for entry in data["files"]
                .as_array()
                .context("Нет каталога")?
                .iter()
                .filter(|e| e["category"] == category)
            {
                let name = entry["filename"].as_str().context("Нет имени файла")?;
                filename(name, ext)?;
                ensure!(
                    names.insert(name.to_lowercase()),
                    "В каталоге совпали имена файлов"
                );
                let target = dir.join(name);
                let choice = &choices[entry["id"].as_str().unwrap_or("")];
                let shared = category == "mod"
                    && (entry["name"] == "Fabric API"
                        || entry["id"] == "c770eb6bbbfd402c9add06b9a3fe70e2");
                let enabled = if entry["required"] == true {
                    auto || shared
                } else {
                    choice == true || (choice.is_null() && auto && category == "mod")
                };
                if !enabled {
                    continue;
                }
                let cache = self.fetch(entry, install)?;
                if !matches(&target, entry)? {
                    ensure!(
                        auto || !target.exists(),
                        "В папке уже есть другой файл с таким именем"
                    );
                    place(cache.path(), &target)?;
                }
                ensure!(matches(&target, entry)?, "Файлы игры изменились");
                if category == "mod" {
                    mods.push(entry["sha256"].as_str().unwrap().to_string())
                }
            }
        }
        mods.sort();
        Ok(mods)
    }
}

#[cfg(target_os = "linux")]
fn linux_installer(os: &str, package: &Path) -> Result<std::process::Command> {
    ensure!(package.is_absolute(), "Нужен абсолютный путь к пакету");
    let mut cmd = std::process::Command::new("/usr/bin/pkexec");
    match os {
        "arch" => cmd.args(["/usr/bin/pacman", "-U", "--noconfirm"]),
        "deb" => cmd.args(["/usr/bin/apt-get", "install", "-y", "--no-remove"]),
        _ => bail!("Нет пакета для этой ОС"),
    };
    cmd.arg(package).stdin(std::process::Stdio::null());
    Ok(cmd)
}

#[cfg(target_os = "linux")]
#[test]
fn linux_update_uses_package_manager() -> Result<()> {
    for (os, manager, action) in [
        ("arch", "/usr/bin/pacman", "-U"),
        ("deb", "/usr/bin/apt-get", "install"),
    ] {
        let package = Path::new("/home/test user/Athilia/update");
        let cmd = linux_installer(os, package)?;
        assert_eq!(cmd.get_program(), "/usr/bin/pkexec");
        let args: Vec<_> = cmd.get_args().collect();
        assert_eq!(args[0], manager);
        assert_eq!(args[1], action);
        assert_eq!(args.last().copied(), Some(package.as_os_str()));
    }
    Ok(())
}

#[test]
fn rejects_paths() {
    for name in [
        "../x.jar",
        "..\\x.jar",
        "file:stream.jar",
        ".private.jar",
        "mod.exe",
    ] {
        assert!(filename(name, ".jar").is_err());
    }
    assert!(filename("Mod 1.0.jar", ".jar").is_ok());
}

#[test]
fn cache_integrity() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("j");
    let info = json!({"sha256":hex::encode(Sha256::digest(b"abc")),"size":3});
    fs::write(&path, b"abc").unwrap();
    assert!(matches(&path, &info).unwrap());
    fs::write(&path, b"xyz").unwrap();
    assert!(!matches(&path, &info).unwrap());
}

#[test]
fn market_lifecycle() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let app = App::new(dir.path().into(), Arc::new(|_| {}), true)?;
    let store = dir.path().join("store");
    directory(&store)?;
    let mut files = vec![];
    for (id, category, required, ext) in [
        ("s", "shader", false, "zip"),
        ("r", "resourcepack", false, "zip"),
        ("m", "mod", true, "jar"),
        ("o", "mod", false, "jar"),
        ("x", "shader", true, "zip"),
    ] {
        let hash = hex::encode(Sha256::digest(id.as_bytes()));
        fs::write(store.join(&hash), id)?;
        files.push(json!({"id":id,"category":category,"filename":format!("{id}.{ext}"),"required":required,"sha256":hash,"size":1}));
    }
    let mut data = json!({"files":files});
    let action = |id: &str, op: &str| app.market_catalog(&json!({"id":id,"action":op}), &data);
    assert_eq!(
        app.market_catalog(&json!({}), &data)?["items"]
            .as_array()
            .unwrap()
            .len(),
        3
    );
    let optional = app.game.join("mods/o.jar");
    action("o", "install")?;
    assert!(optional.exists());
    let status = |catalog: Value| {
        catalog["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|item| item["id"] == "o")
            .unwrap()["enabled"]
            .clone()
    };
    assert_eq!(status(action("o", "disable")?), false);
    assert!(!optional.exists());
    action("o", "enable")?;
    assert!(status(action("o", "remove")?).is_null());
    assert!(status(app.market_catalog(&json!({}), &data)?).is_null());
    app.sync(&data, &read(&app.choices_path()), true, true)?;
    assert!(!optional.exists());
    assert!(action("m", "install").is_err());
    assert!(action("x", "disable").is_err());
    let shader = app.game.join("shaderpacks/s.zip");
    let pack = app.game.join("resourcepacks/r.zip");
    action("s", "install")?;
    action("r", "install")?;
    assert!(shader.exists() && pack.exists());
    action("s", "disable")?;
    assert!(!shader.exists() && pack.exists());
    action("s", "enable")?;
    assert!(shader.exists());
    action("s", "remove")?;
    assert!(!shader.exists() && !store.join(files[0]["sha256"].as_str().unwrap()).exists());
    let choices = read(&dir.path().join("market.json"));
    assert_eq!(app.sync(&data, &choices, false, true)?.len(), 1);
    let jar = app.game.join("mods/m.jar");
    fs::write(&jar, b"tamper")?;
    let extra = app.game.join("mods/custom.jar");
    fs::write(&extra, b"extra")?;
    fs::write(&optional, b"o")?;
    data["files"].as_array_mut().unwrap().remove(1);
    app.sync(&data, &choices, false, true)?;
    assert!(pack.exists());
    assert_eq!(fs::read(jar)?, b"m");
    assert_eq!(fs::read(extra)?, b"extra");
    assert_eq!(fs::read(optional)?, b"o");
    Ok(())
}
