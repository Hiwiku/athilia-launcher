use crate::*;

pub fn load(root: &Path) -> Value {
    let mut list = content::read(&root.join("presets.json"));
    if !list["items"].is_object() {
        list = json!({"items":{},"active":"auto"});
    }
    list["items"]["auto"] = json!({"name":"Athilia","loader":"fabric"});
    if list["active"]
        .as_str()
        .is_none_or(|id| !valid(id) || !list["items"][id].is_object())
    {
        list["active"] = json!("auto");
    }
    list
}

fn valid(id: &str) -> bool {
    id == "auto" || (id.len() == 16 && id.bytes().all(|c| c.is_ascii_hexdigit()))
}

impl App {
    pub fn preset_id(&self) -> String {
        self.state.lock().unwrap()["presets"]["active"]
            .as_str()
            .unwrap_or("auto")
            .into()
    }
    pub fn loader(&self) -> String {
        let id = self.preset_id();
        self.state.lock().unwrap()["presets"]["items"][id]["loader"]
            .as_str()
            .unwrap_or("fabric")
            .to_owned()
    }
    pub fn working_dir(&self) -> Result<PathBuf> {
        self.preset_dir(&self.preset_id())
    }

    fn preset_dir(&self, id: &str) -> Result<PathBuf> {
        ensure!(
            valid(id) && self.state.lock().unwrap()["presets"]["items"][id].is_object(),
            "Сборка не найдена. Выберите её заново"
        );
        if id == "auto" {
            ensure!(!self.game.is_symlink(), "Недопустимый каталог игры");
            return Ok(self.game.clone());
        }
        let parent = self.root.join("presets");
        let dir = parent.join(id);
        ensure!(
            !parent.is_symlink() && !dir.is_symlink(),
            "Недопустимый путь"
        );
        fs::create_dir_all(&dir)?;
        Ok(dir)
    }
    fn folder_for(&self, _body: &Value) -> Result<PathBuf> {
        let dir = self.working_dir()?;
        fs::create_dir_all(&dir)?;
        for folder in ["mods", "resourcepacks", "shaderpacks"] {
            let path = dir.join(folder);
            if !path.exists() && !path.is_symlink() {
                fs::create_dir_all(path)?;
            }
        }
        Ok(dir)
    }

    pub fn open_preset_folder(&self, body: &Value) -> Result<()> {
        open::that_detached(self.folder_for(body)?)?;
        Ok(())
    }
    pub fn choices_path(&self) -> PathBuf {
        let id = self.preset_id();
        if id == "auto" {
            self.root.join("market.json")
        } else {
            self.root.join(format!("market-{id}.json"))
        }
    }
    pub fn preset_action(&self, body: &Value) -> Result<Value> {
        let mut state = self.state.lock().unwrap();
        let mut data = state["presets"].clone();
        let name = body["name"].as_str().unwrap_or_default().trim();
        let action = body["action"].as_str().unwrap_or_default();
        let mut id = data["active"].as_str().unwrap_or("auto").to_owned();
        if action != "open" {
            ensure!(
                state["game_pid"].as_u64().unwrap_or(0) == 0
                    && state["launching"] != true
                    && state["downloading"].is_null(),
                "Закройте игру и дождитесь завершения загрузки"
            );
        }
        if matches!(action, "create" | "rename") {
            ensure!(
                !name.is_empty()
                    && name.chars().count() <= 30
                    && !name.chars().any(char::is_control),
                "Введите название до 30 символов"
            );
            ensure!(
                !data["items"]
                    .as_object()
                    .unwrap()
                    .values()
                    .any(|v| v["name"] == name),
                "Название уже занято"
            );
        }
        match action {
            "create" => {
                let loader = body["loader"].as_str().context("Выберите загрузчик")?;
                ensure!(
                    matches!(
                        loader,
                        "fabric" | "vanilla" | "quilt" | "forge" | "neoforge"
                    ),
                    "Загрузчик недоступен"
                );
                id = format!("{:016x}", rand::random::<u64>());
                data["items"][&id] = json!({"name":name,"loader":loader});
            }
            "select" => {
                id = body["id"].as_str().unwrap_or_default().into();
                ensure!(
                    valid(&id) && data["items"][&id].is_object(),
                    "Пресет не найден"
                );
            }
            "rename" if id != "auto" => data["items"][&id]["name"] = json!(name),
            "delete" => {
                ensure!(
                    id != "auto" && valid(&id) && body["id"] == id,
                    "Сборка недоступна для удаления"
                );
                data["items"].as_object_mut().unwrap().remove(&id);
                id = "auto".into();
            }
            "open" => {
                drop(state);
                self.open_preset_folder(body)?;
                return Ok(data);
            }
            _ => bail!("Недоступное действие"),
        }
        data["active"] = json!(id);
        content::save(&self.root.join("presets.json"), &data)?;
        state["presets"] = data.clone();
        Ok(data)
    }
}

#[test]
fn profile_paths() -> Result<()> {
    let root = tempfile::tempdir()?;
    let app = App::new(root.path().into(), Arc::new(|_| {}), true)?;
    assert!(
        app.preset_action(&json!({"action":"select","id":"../../"}))
            .is_err()
    );
    app.preset_action(&json!({"action":"create","name":"Вечер","loader":"vanilla"}))?;
    assert_eq!(app.loader(), "vanilla");
    let dir = app.working_dir()?;
    assert!(dir.starts_with(root.path().join("presets")));
    app.preset_action(&json!({"action":"rename","name":"Семья"}))?;
    assert_eq!(dir, app.working_dir()?);
    let id = app.preset_id();
    assert_eq!(app.folder_for(&json!({"id":id}))?, dir);
    assert!(dir.join("mods").is_dir());
    assert_eq!(app.folder_for(&json!({"id":"auto"}))?, dir);
    assert!(dir.join("resourcepacks").is_dir() && dir.join("shaderpacks").is_dir());
    assert_eq!(app.folder_for(&json!({}))?, dir);
    assert_eq!(app.folder_for(&json!({"id":"../minecraft"}))?, dir);
    assert!(
        app.preset_action(&json!({"action":"delete","id":"auto"}))
            .is_err()
    );
    app.preset_action(&json!({"action":"delete","id":id}))?;
    assert_eq!(app.folder_for(&json!({"id":id}))?, app.game);
    assert!(dir.exists());
    assert!(load(root.path())["items"][&id].is_null());
    assert!(
        app.preset_action(&json!({"action":"delete","id":"auto"}))
            .is_err()
    );
    assert_eq!(app.game, app.working_dir()?);
    Ok(())
}
