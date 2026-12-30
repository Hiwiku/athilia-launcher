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

pub fn checksum(entry: &Value) -> Option<&str> {
    [("sha256", 64), ("sha512", 128), ("sha1", 40)]
        .into_iter()
        .find_map(|(key, len)| {
            entry[key]
                .as_str()
                .filter(|s| s.len() == len && s.bytes().all(|c| c.is_ascii_hexdigit()))
        })
}

fn matches(path: &Path, entry: &Value) -> Result<bool> {
    if path.is_symlink()
        || !path.is_file()
        || entry["size"].as_u64() != Some(path.metadata()?.len())
    {
        return Ok(false);
    }
    let expected = checksum(entry).context("Нет контрольной суммы")?;
    fn digest(mut hash: impl Digest + io::Write, path: &Path) -> Result<String> {
        io::copy(&mut fs::File::open(path)?, &mut hash)?;
        Ok(hex::encode(hash.finalize()))
    }
    let actual = match expected.len() {
        128 => digest(sha2::Sha512::new(), path)?,
        40 => digest(sha1::Sha1::new(), path)?,
        _ => digest(Sha256::new(), path)?,
    };
    Ok(actual.eq_ignore_ascii_case(expected))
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

const LOGIN_ID: &str = "c770eb6bbbfd402c9add06b9a3fe70e2";

fn same_project(a: &Value, b: &Value) -> bool {
    a["id"] == b["id"]
        || (!a["project_id"].is_null()
            && a["source"] == b["source"]
            && a["project_id"] == b["project_id"])
}

pub(crate) fn login(entry: &Value) -> bool {
    entry["category"] == "mod" && (entry["id"] == LOGIN_ID || entry["required_custom"] == true)
}

fn required_for(entry: &Value, auto: bool) -> bool {
    login(entry) || ((auto || entry["category"] != "mod") && entry["required"] == true)
}

fn dependency_of_required(entry: &Value, data: &Value) -> bool {
    entry["category"] == "mod"
        && !entry["project_id"].is_null()
        && data["files"].as_array().into_iter().flatten().any(|other| {
            other["required"] == true
                && other["source"] == entry["source"]
                && other["dependencies"]
                    .as_array()
                    .is_some_and(|deps| deps.contains(&entry["project_id"]))
        })
}

// Only replace a managed Login jar. Never infer ownership from a filename alone.
fn previous_login(root: &Path) -> Value {
    let path = root.join("athilia-login.json");
    if path.exists() {
        return read(&path);
    }
    json!({
        "filename":"athilia-login-4.0.0.jar",
        "sha256":"27ec4002026cc93f98e306a88b336c8c998a626709e6a6784261f540ffb72bcf",
        "size":227702
    })
}

fn selected(entry: &Value, choice: &Value, auto: bool) -> Option<bool> {
    if choice.is_null() && auto && entry["category"] == "mod" {
        return (entry["default_enabled"] == true).then_some(true);
    }
    choice.as_bool()
}

impl App {
    pub(crate) fn fetch(&self, entry: &Value, install: bool) -> Result<tempfile::NamedTempFile> {
        let dir = self.root.join("store");
        directory(&dir)?;
        let hash = checksum(entry).context("Нет контрольной суммы")?;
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
            let mut response = self
                .remote
                .file(entry["id"].as_str().context("Нет ID")?)?
                .take(size + 1);
            let mut buffer = vec![0u8; 128 * 1024];
            let mut done = 0u64;
            let mut last = std::time::Instant::now();
            loop {
                let n = response.read(&mut buffer)?;
                if n == 0 {
                    break;
                }
                io::Write::write_all(&mut plain, &buffer[..n])?;
                done += n as u64;
                if done == size || last.elapsed() >= Duration::from_millis(150) {
                    let mut state = self.state.lock().unwrap();
                    if state["downloading"] == entry["id"] {
                        state["transfer"] = json!({"done":done,"size":size});
                    }
                    last = std::time::Instant::now();
                }
            }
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

    pub fn profile_files(&self) -> Result<Value> {
        let data = self.library_files(false)?;
        let loader = self.loader();
        if loader != "vanilla" {
            ensure!(
                data["files"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .filter(|e| login(e))
                    .count()
                    == 1,
                "Для {loader} {MC} не опубликован Athilia Login"
            );
        }
        Ok(data)
    }

    fn library_files(&self, cached: bool) -> Result<Value> {
        let loader = self.loader();
        let recent = self
            .market_manifest
            .lock()
            .unwrap()
            .as_ref()
            .filter(|(time, data)| {
                cached && time.elapsed().as_secs() < 90 && data["loader"] == loader
            })
            .map(|(_, data)| data.clone());
        let mut data = match recent {
            Some(data) => data,
            None => {
                let data = self.remote.manifest_for(&loader)?;
                *self.market_manifest.lock().unwrap() =
                    Some((std::time::Instant::now(), data.clone()));
                data
            }
        };
        ensure!(
            data["loader"] == loader && data["minecraft_version"] == MC,
            "Core не подтвердил версию Minecraft и загрузчик {loader}"
        );
        let files = data["files"].as_array_mut().context("Нет каталога")?;
        let choices = read(&self.choices_path());
        if self.preset_id() != "auto" {
            // A curated version must not override a player's signed catalog selection.
            files.retain(|entry| {
                entry["category"] != "mod"
                    || login(entry)
                    || entry["id"]
                        .as_str()
                        .is_some_and(|id| choices[id].is_boolean())
            });
        }
        if let Some(pages) = choices["_catalog"].as_object() {
            for (id, page) in pages {
                if !choices[id].is_boolean() || files.iter().any(|e| e["id"] == *id) {
                    continue;
                }
                remote::check_page(page, &loader)?;
                let entry = page["files"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .find(|e| e["id"] == *id)
                    .context("Не найден установленный файл")?;
                if !files.iter().any(|e| same_project(e, entry)) {
                    files.push(entry.clone());
                }
            }
        }
        Ok(data)
    }

    fn apply_item(&self, entry: &Value, enable: bool, data: &Value) -> Result<()> {
        let (folder, ext) = match entry["category"].as_str() {
            Some("mod") => ("mods", ".jar"),
            Some("shader") => ("shaderpacks", ".zip"),
            Some("resourcepack") => ("resourcepacks", ".zip"),
            _ => bail!("Неизвестный тип файла"),
        };
        let root = self.working_dir()?;
        directory(&root)?;
        let dir = root.join(folder);
        directory(&dir)?;
        let name = entry["filename"].as_str().context("Нет имени файла")?;
        filename(name, ext)?;
        ensure!(
            !data["files"]
                .as_array()
                .unwrap()
                .iter()
                .any(|e| e["id"] != entry["id"]
                    && e["category"] == entry["category"]
                    && e["filename"]
                        .as_str()
                        .is_some_and(|s| s.eq_ignore_ascii_case(name))),
            "В сборке уже есть файл с таким именем"
        );
        let path = dir.join(name);
        if enable {
            let exists = matches(&path, entry)?;
            ensure!(
                exists || (!path.exists() && !path.is_symlink()),
                "В папке уже есть другой файл с таким именем"
            );
            let cache = self.fetch(entry, true)?;
            if !exists {
                place(cache.path(), &path)?;
            }
        } else if matches(&path, entry)? {
            fs::remove_file(path)?;
        }
        Ok(())
    }

    fn installed_items(&self, body: &Value, data: &Value) -> Result<Value> {
        let dir = self.working_dir()?;
        let auto = self.preset_id() == "auto";
        let choices = read(&self.choices_path());
        let query = body["q"].as_str().unwrap_or("").trim().to_lowercase();
        let mut items = vec![];
        for (category, folder, ext) in [
            ("mod", "mods", ".jar"),
            ("shader", "shaderpacks", ".zip"),
            ("resourcepack", "resourcepacks", ".zip"),
        ] {
            if body["category"] != category {
                continue;
            }
            let path = dir.join(folder);
            ensure!(!path.is_symlink(), "Неверный каталог сборки");
            let mut local = BTreeSet::new();
            if path.is_dir() {
                for file in fs::read_dir(&path)? {
                    let file = file?;
                    let name = file.file_name().to_string_lossy().into_owned();
                    if file.file_type()?.is_file() && filename(&name, ext).is_ok() {
                        local.insert(name);
                    }
                }
            }
            for entry in data["files"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|e| e["category"] == category)
            {
                let id = entry["id"].as_str().context("Нет ID")?;
                let required =
                    required_for(entry, auto) || (auto && dependency_of_required(entry, data));
                let enabled = selected(entry, &choices[id], auto);
                let present = local.remove(entry["filename"].as_str().unwrap_or(""));
                let cached =
                    checksum(entry).is_some_and(|h| self.root.join("store").join(h).is_file());
                if !present && !(cached && (required || enabled.is_some())) {
                    continue;
                }
                if !required && enabled.is_none() && present {
                    local.insert(entry["filename"].as_str().unwrap().to_string());
                    continue;
                }
                items.push(json!({"id":id,"category":category,"name":entry["name"],"version":entry["version"],
                    "size":entry["size"],"source":entry["source"],"required":required,"enabled":required || enabled==Some(true)}));
            }
            for name in local {
                items.push(json!({"name":name,"category":category,"local":true,"enabled":true}));
            }
        }
        items.retain(|e| {
            e["name"]
                .as_str()
                .unwrap_or("")
                .to_lowercase()
                .contains(&query)
        });
        Ok(json!({"items":items,"has_more":false,"warnings":[]}))
    }

    pub fn market(&self, body: &Value) -> Result<Value> {
        self.remote.token()?;
        let preset = self.preset_id();
        let loader = self.loader();
        let mut data = self.library_files(true)?;
        ensure!(
            preset == self.preset_id() && loader == data["loader"],
            "Сборка изменилась"
        );
        if body["installed"] == true && body["id"].is_null() {
            return self.installed_items(body, &data);
        }
        let settings = self.state.lock().unwrap()["settings"].clone();
        let sources = ["modrinth", "curseforge"]
            .into_iter()
            .filter(|s| settings[*s] == true)
            .collect::<Vec<_>>()
            .join(",");
        let category = body["category"].as_str().unwrap_or("mod");
        let action = body["id"].is_string();
        let mut warnings = vec![];
        let page = if sources.is_empty() || (category == "mod" && loader == "vanilla") {
            Value::Null
        } else if action {
            self.catalog_pages
                .lock()
                .unwrap()
                .iter()
                .find(|p| {
                    p["preset"] == preset
                        && p["sources"] == sources
                        && p["page"]["files"]
                            .as_array()
                            .is_some_and(|files| files.iter().any(|e| e["id"] == body["id"]))
                })
                .map(|p| p["page"].clone())
                .unwrap_or_default()
        } else {
            let page = match self.remote.catalog(&loader, &sources, body) {
                Ok(page) => page,
                Err(e) => {
                    warnings.push(json!(format!("Не удалось загрузить каталог: {e}")));
                    Value::Null
                }
            };
            ensure!(preset == self.preset_id(), "Сборка изменилась");
            let mut pages = self.catalog_pages.lock().unwrap();
            pages.push_front(json!({"page":page,"preset":preset,"sources":sources}));
            pages.truncate(12);
            page
        };
        if let Some(w) = page["warnings"].as_array() {
            warnings.extend(w.iter().cloned());
        }
        let results = page["files"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_default();
        let files = data["files"].as_array_mut().unwrap();
        if action {
            if let Some(entry) = results
                .iter()
                .find(|e| e["id"] == body["id"] && e["category"] == category)
                && !files.iter().any(|e| same_project(e, entry))
            {
                files.push(entry.clone());
            }
            return self.market_with_page(body, &data, &page);
        }
        for entry in results {
            if entry["category"] == category
                && !data["files"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|e| same_project(e, entry))
            {
                data["files"].as_array_mut().unwrap().push(entry.clone());
            }
        }
        let mut response = self.market_with_page(&Value::Null, &data, &page)?;
        let first = body["offset"].as_u64().unwrap_or(0) == 0;
        let query = body["q"].as_str().unwrap_or("").trim().to_lowercase();
        response["items"].as_array_mut().unwrap().retain(|item| {
            item["category"] == category
                && ((first
                    && item["enabled"].is_boolean()
                    && item["name"]
                        .as_str()
                        .unwrap_or("")
                        .to_lowercase()
                        .contains(&query))
                    || results.iter().any(|e| same_project(e, item)))
        });
        response["warnings"] = json!(warnings);
        response["has_more"] = json!(
            page["has_more"] == true
                && body["offset"]
                    .as_u64()
                    .unwrap_or(0)
                    .saturating_add(body["limit"].as_u64().unwrap_or(20))
                    <= 10000
        );
        Ok(response)
    }

    #[cfg(test)]
    fn market_catalog(&self, body: &Value, data: &Value) -> Result<Value> {
        self.market_with_page(body, data, &Value::Null)
    }

    fn market_with_page(&self, body: &Value, data: &Value, page: &Value) -> Result<Value> {
        let path = self.choices_path();

        let mut choices = read(&path);
        if !choices.is_object() {
            choices = json!({});
        }
        let auto = self.preset_id() == "auto";
        let mut items = Vec::new();
        let mut found = false;
        for entry in data["files"].as_array().unwrap() {
            let Some("mod" | "shader" | "resourcepack") = entry["category"].as_str() else {
                continue;
            };
            let required =
                required_for(entry, auto) || (auto && dependency_of_required(entry, data));
            let id = entry["id"].as_str().context("Нет ID")?;
            if self.loader() == "vanilla" && entry["category"] == "mod" {
                continue;
            }
            if body["id"] == id {
                ensure!(
                    body["category"].is_null() || body["category"] == entry["category"],
                    "Раздел библиотеки изменился"
                );
                ensure!(
                    entry["category"] != "mod" || self.state.lock().unwrap()["game_pid"].is_null(),
                    "Для изменения модов закройте игру"
                );
                ensure!(!required, "Этот файл нужен для работы сборки");
                found = true;
                match body["action"].as_str() {
                    Some("enable" | "install") => {
                        choices[id] = json!(true);
                        if page["files"]
                            .as_array()
                            .is_some_and(|files| files.iter().any(|e| e["id"] == id))
                        {
                            choices["_catalog"][id] = page.clone();
                        }
                    }
                    Some("disable" | "remove") => choices[id] = json!(false),
                    _ => bail!("Неизвестное действие"),
                }
                self.apply_item(entry, choices[id] == true, data)?;
                if body["action"] == "remove" {
                    if let Some(pages) = choices["_catalog"].as_object_mut() {
                        pages.remove(id);
                    }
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
                        .any(|e| e["id"] != id && checksum(e) == checksum(entry))
                    && let Some(hash) = checksum(entry)
                {
                    let store = self.root.join("store");
                    directory(&store)?;
                    match fs::remove_file(store.join(hash)) {
                        Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e.into()),
                        _ => {}
                    }
                }
            }
            items.push(json!({
                "id": id, "name": entry["name"], "version": entry["version"],
                "source": entry["source"], "project_id": entry["project_id"],
                "category": entry["category"], "size": entry["size"],
                "enabled": if required { Some(true) } else { selected(entry, &choices[id], auto) }, "required": required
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
            if category == "mod" && (!with_mods || self.loader() == "vanilla") {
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
                let enabled = if !auto && category != "mod" && entry["required"] == true {
                    false
                } else {
                    required_for(entry, auto)
                        || (auto && dependency_of_required(entry, data))
                        || selected(entry, choice, auto) == Some(true)
                };
                if !enabled {
                    continue;
                }
                let cache = self.fetch(entry, install || login(entry))?;
                let old = if !auto && login(entry) {
                    let old = previous_login(&dir_root);
                    let name = old["filename"].as_str().unwrap_or("");
                    if name.starts_with("athilia-login")
                        && filename(name, ".jar").is_ok()
                        && matches(&dir.join(name), &old)?
                    {
                        Some(dir.join(name))
                    } else {
                        None
                    }
                } else {
                    None
                };
                if !matches(&target, entry)? {
                    ensure!(
                        auto || !target.exists() || old.as_ref() == Some(&target),
                        "В папке уже есть другой файл с таким именем"
                    );
                    place(cache.path(), &target)?;
                }
                ensure!(matches(&target, entry)?, "Файлы игры изменились");
                if !auto && login(entry) {
                    if let Some(old) = old
                        && old != target
                    {
                        fs::remove_file(old)?;
                    }
                    save(&dir_root.join("athilia-login.json"), entry)?;
                }
                if category == "mod" {
                    mods.push(checksum(entry).context("Нет суммы мода")?.to_string())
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
#[ignore = "Downloads the official pack and a custom profile into a temporary directory"]
fn live_sync() -> Result<()> {
    let root = tempfile::tempdir()?;
    let app = App::new(root.path().into(), Arc::new(|_| {}), true)?;
    let data = app.profile_files()?;
    let mods = app.sync(&data, &json!({}), true, true)?;
    assert!(mods.len() >= 6);
    assert_eq!(mods, app.sync(&data, &json!({}), false, true)?);
    app.preset_action(&json!({"action":"create","name":"Local","loader":"fabric"}))?;
    assert_eq!(
        app.sync(&app.profile_files()?, &json!({}), true, true)?
            .len(),
        1
    );
    let page = app
        .remote
        .catalog("fabric", "modrinth", &json!({"category":"resourcepack"}))?;
    let item = page["files"]
        .as_array()
        .unwrap()
        .iter()
        .min_by_key(|e| e["size"].as_u64())
        .context("Нет ресурспаков")?;
    let mut profile = app.profile_files()?;
    profile["files"].as_array_mut().unwrap().push(item.clone());
    app.market_with_page(
        &json!({"id":item["id"],"action":"install"}),
        &profile,
        &page,
    )?;
    let path = app
        .working_dir()?
        .join("resourcepacks")
        .join(item["filename"].as_str().unwrap());
    assert!(path.exists());
    app.market_catalog(
        &json!({"id":item["id"],"action":"remove"}),
        &app.profile_files()?,
    )?;
    assert!(!path.exists());
    Ok(())
}

#[test]
fn provider_files_in_custom_profiles() -> Result<()> {
    let root = tempfile::tempdir()?;
    let app = App::new(root.path().into(), Arc::new(|_| {}), true)?;
    let store = root.path().join("store");
    directory(&store)?;
    let hash = hex::encode(sha2::Sha512::digest(b"mod"));
    let cf = hex::encode(sha1::Sha1::digest(b"pack"));
    fs::write(store.join(&hash), b"mod")?;
    fs::write(store.join(&cf), b"pack")?;
    let data = json!({"files":[
        {"id":"login","category":"mod","required_custom":true,"filename":"login.jar","sha512":hash,"size":3},
        {"id":"cf-1","category":"resourcepack","filename":"pack.zip","sha1":cf,"size":4,"source":"curseforge"}
    ]});
    for loader in ["quilt", "forge", "neoforge", "vanilla"] {
        app.preset_action(&json!({"action":"create","name":loader,"loader":loader}))?;
        let dir = app.working_dir()?;
        app.sync(&data, &json!({}), false, true)?;
        assert_eq!(dir.join("mods/login.jar").exists(), loader != "vanilla");
        let pack = dir.join("resourcepacks/pack.zip");
        assert!(!pack.exists());
        app.market_with_page(&json!({"id":"cf-1","action":"install"}), &data, &data)?;
        assert_eq!(fs::read(&pack)?, b"pack");
        assert_eq!(read(&app.choices_path())["_catalog"]["cf-1"], data);
        app.market_catalog(&json!({"id":"cf-1","action":"remove"}), &data)?;
        assert!(!pack.exists());
        assert!(read(&app.choices_path())["_catalog"]["cf-1"].is_null());
    }
    Ok(())
}

#[test]
fn preset_mod_policy() -> Result<()> {
    let root = tempfile::tempdir()?;
    let app = App::new(root.path().into(), Arc::new(|_| {}), true)?;
    let store = root.path().join("store");
    directory(&store)?;
    let mut files = vec![];
    for (id, required, default) in [
        (LOGIN_ID, true, true),
        ("lithium", true, true),
        ("sodium", false, true),
        ("extra", false, false),
    ] {
        let hash = hex::encode(Sha256::digest(id.as_bytes()));
        fs::write(store.join(&hash), id)?;
        files.push(
            json!({"category":"mod","id":id,"filename":format!("{id}.jar"),
            "required":required,"default_enabled":default,"sha256":hash,"size":id.len()}),
        );
    }
    let data = json!({"files":files});
    assert_eq!(app.sync(&data, &json!({}), false, true)?.len(), 3);
    assert_eq!(
        app.sync(&data, &json!({"sodium":"removed"}), false, true)?
            .len(),
        2
    );
    app.preset_action(&json!({"action":"create","name":"Test","loader":"fabric"}))?;
    assert_eq!(
        app.sync(&data, &json!({(LOGIN_ID):false}), false, true)?
            .len(),
        1
    );
    let mods = app.working_dir()?.join("mods");
    assert!(mods.join(format!("{LOGIN_ID}.jar")).exists());
    assert!(
        app.market_catalog(&json!({"id":LOGIN_ID,"action":"remove"}), &data)
            .is_err()
    );
    app.market_catalog(&json!({"id":"lithium","action":"install"}), &data)?;
    assert!(mods.join("lithium.jar").exists());
    assert!(!mods.join("sodium.jar").exists());
    Ok(())
}

#[test]
fn mandatory_search_results_are_read_only() -> Result<()> {
    let root = tempfile::tempdir()?;
    let app = App::new(root.path().into(), Arc::new(|_| {}), true)?;
    let data = json!({"files":[
        {"id":"iris","category":"mod","name":"Iris","source":"modrinth","required":true,"dependencies":["sodium"]},
        {"id":"extra","category":"mod","name":"Sodium Extra","source":"modrinth","required":true},
        {"id":"sodium","category":"mod","name":"Sodium","source":"modrinth","project_id":"sodium","default_enabled":true}
    ]});
    let result = app.market_catalog(&json!({}), &data)?;
    let items = result["items"].as_array().unwrap();
    assert_eq!(items.len(), 3);
    for item in items {
        assert!(item["required"] == true && item["enabled"] == true);
        for action in ["remove", "disable"] {
            assert!(
                app.market_catalog(&json!({"id":item["id"],"action":action}), &data)
                    .is_err()
            );
        }
    }
    Ok(())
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
        5
    );
    let optional = app.game.join("mods/o.jar");
    app.state.lock().unwrap()["game_pid"] = json!(777);
    assert!(action("o", "install").is_err());
    assert!(
        app.market_catalog(
            &json!({"id":"o","category":"shader","action":"install"}),
            &data
        )
        .is_err()
    );
    for id in ["s", "r"] {
        action(id, "install")?;
        action(id, "disable")?;
        action(id, "enable")?;
        action(id, "remove")?;
        let hash = hex::encode(Sha256::digest(id.as_bytes()));
        fs::write(store.join(hash), id)?;
    }
    app.state.lock().unwrap()["game_pid"] = Value::Null;
    action("o", "install")?;
    assert!(optional.exists());
    assert!(!app.game.join("mods/m.jar").exists());
    fs::write(app.game.join("mods/local.jar"), b"local")?;
    let installed = app.installed_items(&json!({"category":"mod","q":"LOCAL"}), &data)?;
    assert_eq!(installed["items"][0]["local"], true);
    fs::remove_file(app.game.join("mods/local.jar"))?;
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
    let disabled = app.installed_items(&json!({"category":"mod"}), &data)?;
    assert!(
        disabled["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["id"] == "o" && e["enabled"] == false)
    );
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
    fs::write(app.game.join("mods/M.jar.extra"), b"extra")?;
    data["files"].as_array_mut().unwrap().remove(1);
    app.sync(&data, &choices, false, true)?;
    assert!(pack.exists());
    assert_eq!(fs::read(jar)?, b"m");
    assert!(app.game.join("mods/M.jar.extra").exists());
    Ok(())
}
