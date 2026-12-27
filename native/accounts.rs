use crate::*;

fn slot(id: &str) -> Result<keyring::Entry> {
    ensure!(
        id.len() == 36 && id.bytes().all(|c| c.is_ascii_hexdigit() || c == b'-'),
        "Неверный UUID"
    );
    Ok(keyring::Entry::new(
        "fun.athilia.launcher",
        &format!("account-{id}"),
    )?)
}

impl App {
    pub fn remember(&self, user: &Value) -> Result<()> {
        ensure!(
            self.remote.persistent(),
            "Системное хранилище паролей недоступно"
        );
        let id = user["minecraft_uuid"].as_str().context("Нет UUID")?;
        slot(id)?.set_password(&self.remote.token()?)?;
        let path = self.root.join("accounts.json");
        let mut list = content::read(&path);
        if !list.is_object() {
            list = json!({});
        }
        list[id] = user["minecraft_nickname"].clone();
        content::save(&path, &list)?;
        self.state.lock().unwrap()["accounts"] = list;
        Ok(())
    }

    pub fn account(&self, body: &Value) -> Result<Value> {
        let id = body["id"].as_str().unwrap_or_default();
        let state = self.state.lock().unwrap();
        let current = state["auth"]["user"].clone();
        let mut list = state["accounts"].clone();
        ensure!(state["pending"].is_null(), "Завершите подтверждение входа");
        drop(state);
        match body["action"].as_str() {
            Some("add") => {
                self.remember(&current)?;
                self.remote.select(None)?;
                self.state.lock().unwrap()["auth"] = json!({"logged_in":false});
            }
            Some("switch") if list[id].is_string() => {
                let token = slot(id)?
                    .get_password()
                    .context("Войдите в аккаунт заново")?;
                let data = self.remote.profile(&token)?;
                ensure!(data["user"]["minecraft_uuid"] == id, "Войдите заново");
                self.remote.select(Some(token))?;
                self.set_profile(&data);
            }
            Some("forget") if list[id].is_string() => {
                let entry = slot(id)?;
                let token = entry.get_password().ok();
                match entry.delete_credential() {
                    Ok(()) | Err(keyring::Error::NoEntry) => (),
                    Err(e) => return Err(e.into()),
                }
                list.as_object_mut().unwrap().remove(id);
                self.state.lock().unwrap()["accounts"] = list.clone();
                content::save(&self.root.join("accounts.json"), &list)?;
                if current["minecraft_uuid"] == id {
                    self.remote.logout();
                    self.state.lock().unwrap()["auth"] = json!({"logged_in":false});
                } else if let Some(token) = token {
                    self.remote.revoke(token);
                }
            }
            _ => bail!("Аккаунт не найден"),
        }
        Ok(json!({}))
    }
}
