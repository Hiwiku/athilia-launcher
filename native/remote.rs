use crate::*;
use anyhow::{Context, bail, ensure};
use base64::{Engine, engine::general_purpose::STANDARD};
use ed25519_dalek::{Signature, SigningKey, VerifyingKey};
use reqwest::blocking::{Client, RequestBuilder, Response};
#[cfg(test)]
use sha2::{Digest, Sha256};

const PUBLIC: &str = "athilia-launcher-v2";
const PIN: &str = "qOcAZZm7ASGZu6IQhVhKvxgWoHOR0fw7jsZ5jWkTS0Q=";
const BASE: &str = "https://service.athilia.fun/api/launcher";

pub struct Remote {
    pub http: Client,
    key: SigningKey,
    session: Mutex<Option<String>>,
    persistent: bool,
}

fn vault(name: &str) -> Result<keyring::Entry> {
    Ok(keyring::Entry::new("fun.athilia.launcher", name)?)
}

pub fn checked(request: RequestBuilder) -> Result<Response> {
    let response = request.send().context("Нет связи с Athilia")?;
    if response.status().is_success() {
        return Ok(response);
    }
    let status = response.status();
    let data = response.json::<Value>().unwrap_or_default();
    let detail = &data["detail"];
    bail!(
        "{}",
        detail
            .as_str()
            .or(detail["message"].as_str())
            .or(detail["reason"].as_str())
            .unwrap_or_else(|| match status.as_u16() {
                401 => "Войдите в аккаунт снова",
                403 => "Вход запрещён",
                429 => "Подождите минуту и попробуйте снова",
                _ => "Сервер отклонил запрос",
            })
    )
}

impl Remote {
    pub fn persistent(&self) -> bool {
        self.persistent
    }
    pub fn cache_secret(&self) -> [u8; 32] {
        self.key.to_bytes()
    }
    pub fn new() -> Result<Self> {
        let saved = vault("installation").and_then(|v| Ok(v.get_secret()?));
        if let Ok(bytes) = saved
            && let Ok(key) = <[u8; 32]>::try_from(bytes)
        {
            return Self::with_credentials(
                SigningKey::from_bytes(&key),
                vault("session").and_then(|v| Ok(v.get_password()?)).ok(),
                true,
            );
        }
        // The local key protects cached files and never leaves the keyring or process.
        let key = SigningKey::generate(&mut rand::rngs::OsRng);
        let persistent = vault("installation")
            .and_then(|v| match v.get_secret() {
                Err(keyring::Error::NoEntry) => Ok(v.set_secret(&key.to_bytes())?),
                _ => bail!("Хранилище ключей недоступно"),
            })
            .is_ok();
        if persistent {
            let _ = vault("session").and_then(|v| Ok(v.delete_credential()?));
        }
        Self::with_credentials(key, None, persistent)
    }

    pub fn isolated() -> Result<Self> {
        Self::with_credentials(SigningKey::generate(&mut rand::rngs::OsRng), None, false)
    }

    fn with_credentials(
        key: SigningKey,
        session: Option<String>,
        persistent: bool,
    ) -> Result<Self> {
        let http = Client::builder()
            .connect_timeout(Duration::from_secs(8))
            .timeout(Duration::from_secs(20))
            .redirect(reqwest::redirect::Policy::none())
            .build()?;
        Ok(Self {
            http,
            key,
            session: Mutex::new(session),
            persistent,
        })
    }
    pub fn token(&self) -> Result<String> {
        self.session
            .lock()
            .unwrap()
            .clone()
            .context("Войдите в аккаунт")
    }
    pub fn login(&self, action: &str, body: &Value) -> Result<Value> {
        let mut data = checked(
            self.http
                .post(format!("{BASE}/auth/{action}"))
                .bearer_auth(PUBLIC)
                .json(body),
        )?
        .json::<Value>()?;
        if data["status"] == "approved" {
            let token = data["session_token"]
                .take()
                .as_str()
                .context("Нет сессии")?
                .to_owned();
            *self.session.lock().unwrap() = Some(token.clone());
            if self.persistent {
                let _ = vault("session").and_then(|v| Ok(v.set_password(&token)?));
            }
        }
        Ok(data)
    }
    pub fn restore(&self) -> Result<Value> {
        let token = self.token()?;
        self.profile(&token)
    }
    pub fn profile(&self, token: &str) -> Result<Value> {
        let data = checked(
            self.http
                .get(format!("{BASE}/auth/session"))
                .bearer_auth(token),
        )?
        .json::<Value>()?;
        ensure!(
            data["user"]["is_banned"] != true && data["user"]["minecraft_uuid"].is_string(),
            "Вход запрещён"
        );
        Ok(data)
    }
    pub fn select(&self, token: Option<String>) -> Result<()> {
        ensure!(self.persistent, "Хранилище недоступно");
        match &token {
            Some(value) => vault("session")?.set_password(value)?,
            None => match vault("session")?.delete_credential() {
                Ok(()) | Err(keyring::Error::NoEntry) => (),
                Err(e) => return Err(e.into()),
            },
        }
        *self.session.lock().unwrap() = token;
        Ok(())
    }
    pub fn revoke(&self, token: String) {
        let _ = self
            .http
            .post(format!("{BASE}/auth/logout"))
            .bearer_auth(token)
            .send();
    }
    pub fn logout(&self) {
        if self.persistent {
            let _ = vault("session").and_then(|v| Ok(v.delete_credential()?));
        }
        if let Some(token) = self.session.lock().unwrap().take() {
            let _ = self
                .http
                .post(format!("{BASE}/auth/logout"))
                .bearer_auth(token)
                .send();
        }
    }
    pub fn ticket(&self, challenge: &str) -> Result<Value> {
        ensure!(
            challenge.len() == 32
                && challenge
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-')),
            "Неверный код подключения"
        );
        Ok(checked(
            self.http
                .post(format!("{BASE}/auth/ticket"))
                .bearer_auth(self.token()?)
                .json(&json!({"challenge":challenge})),
        )?
        .json()?)
    }

    pub fn skin(&self, upload: Option<&Value>) -> Result<Value> {
        let url = format!("{BASE}/auth/skin");
        let token = self.token()?;
        if let Some(body) = upload {
            let variant = body["variant"].as_str().context("Выберите модель")?;
            ensure!(matches!(variant, "classic" | "slim"), "Неизвестная модель");
            let png = STANDARD.decode(body["png"].as_str().context("Выберите PNG")?)?;
            ensure!(png.len() <= 2 * 1024 * 1024, "Максимум 2 МБ");
            let saved = checked(
                self.http
                    .post(url)
                    .query(&[("variant", variant)])
                    .bearer_auth(token)
                    .header("Content-Type", "image/png")
                    .body(png),
            )?
            .json::<Value>()?;
            ensure!(saved["skin_id"].is_string(), "Core не вернул ID скина");
            return Ok(saved);
        }
        let bytes = checked(self.http.get(url).bearer_auth(token))?.bytes()?;
        Ok(json!({"image":format!("data:image/png;base64,{}",STANDARD.encode(bytes))}))
    }
    pub fn manifest(&self) -> Result<Value> {
        self.manifest_for("fabric")
    }
    pub fn manifest_for(&self, loader: &str) -> Result<Value> {
        let data = checked(
            self.http
                .get(format!("{BASE}/manifest"))
                .bearer_auth(PUBLIC)
                .query(&[
                    ("platform", platform()),
                    ("minecraft_version", MC),
                    ("loader", loader),
                ]),
        )?
        .json()?;
        verify(data, PIN)
    }
    pub fn catalog(&self, loader: &str, sources: &str, body: &Value) -> Result<Value> {
        let offset = body["offset"].as_u64().unwrap_or(0);
        let limit = body["limit"].as_u64().unwrap_or(20);
        let q = body["q"].as_str().unwrap_or("").trim();
        let category = body["category"].as_str().unwrap_or("mod");
        ensure!(
            offset <= 10000 && (1..=50).contains(&limit),
            "Недоступная страница каталога"
        );
        ensure!(q.chars().count() <= 128, "Поиск ограничен 128 символами");
        let page: Value = checked(
            self.http
                .get("https://web.athilia.fun/api/launcher/catalog")
                .bearer_auth(PUBLIC)
                .query(&[
                    ("platform", platform()),
                    ("minecraft_version", MC),
                    ("loader", loader),
                    ("category", category),
                    ("sources", sources),
                    ("q", q),
                    ("offset", &offset.to_string()),
                    ("limit", &limit.to_string()),
                ]),
        )?
        .json()?;
        check_page(&page, loader)?;
        ensure!(
            page["files"]
                .as_array()
                .unwrap()
                .iter()
                .all(|e| e["category"] == category && sources.split(',').any(|s| e["source"] == s)),
            "Core вернул другой раздел библиотеки"
        );
        Ok(page)
    }
    pub fn file(&self, id: &str) -> Result<Response> {
        ensure!(
            !id.is_empty() && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'),
            "Недопустимый ID файла"
        );
        checked(
            self.http
                .get(format!("{BASE}/files/{id}"))
                .timeout(Duration::from_secs(600))
                .bearer_auth(PUBLIC),
        )
    }
}

pub fn check_page(page: &Value, loader: &str) -> Result<()> {
    ensure!(
        page["loader"] == loader && page["minecraft_version"] == MC,
        "Версия каталога не соответствует сборке"
    );
    verify(page.clone(), PIN)?;
    ensure!(
        page["files"]
            .as_array()
            .unwrap()
            .iter()
            .all(|e| e["loader"] == loader
                && e["minecraft_version"] == MC
                && matches!(e["source"].as_str(), Some("modrinth" | "curseforge"))
                && content::checksum(e).is_some()),
        "В каталоге есть несовместимый файл"
    );
    Ok(())
}

fn verify(mut data: Value, pin: &str) -> Result<Value> {
    ensure!(
        data["schema"] == 1 && data["public_key"] == pin && data["files"].is_array(),
        "Неизвестный каталог"
    );
    let sig = data
        .as_object_mut()
        .unwrap()
        .remove("signature")
        .context("Каталог без подписи")?;
    let signature = Signature::from_slice(&STANDARD.decode(sig.as_str().context("Нет подписи")?)?)?;
    let key = VerifyingKey::from_bytes(
        &STANDARD
            .decode(pin)?
            .try_into()
            .map_err(|_| anyhow::anyhow!("Неверный ключ"))?,
    )?;
    key.verify_strict(&serde_json::to_vec(&data)?, &signature)
        .context("Подпись каталога недействительна")?;
    Ok(data)
}

#[test]
fn signed_catalog() {
    use ed25519_dalek::Signer;
    let key = SigningKey::generate(&mut rand::rngs::OsRng);
    let pin = STANDARD.encode(key.verifying_key().to_bytes());
    let mut data = json!({"schema":1,"public_key":pin,"files":[],"news":["Привет"]});
    data["signature"] =
        json!(STANDARD.encode(key.sign(&serde_json::to_vec(&data).unwrap()).to_bytes()));
    assert!(verify(data.clone(), &pin).is_ok());
    data["news"][0] = json!("changed");
    assert!(verify(data, &pin).is_err());
}

#[test]
#[ignore = "Checks signed production API and downloads one catalog file via Core"]
fn live_library() -> Result<()> {
    let remote = Remote::isolated()?;
    for loader in ["fabric", "quilt", "forge", "neoforge", "vanilla"] {
        let data = remote.manifest_for(loader)?;
        ensure!(
            data["loader"] == loader && data["minecraft_version"] == MC,
            "Несовместимый манифест {loader}"
        );
        let logins = data["files"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|e| content::login(e))
            .count();
        ensure!(
            logins == usize::from(loader != "vanilla"),
            "Проверьте Login: {loader}"
        );
        let category = if loader == "vanilla" {
            "resourcepack"
        } else {
            "mod"
        };
        let page = remote.catalog(loader, "modrinth", &json!({"category":category}))?;
        let entries = page["files"].as_array().unwrap();
        ensure!(
            !entries.is_empty(),
            "Пустой каталог {loader}: {}",
            page["warnings"]
        );
        for entry in entries {
            ensure!(
                entry["category"] == category
                    && entry["source"] == "modrinth"
                    && content::checksum(entry).is_some(),
                "Проверьте метаданные {loader}"
            );
        }
        if loader == "fabric" {
            let root = tempfile::tempdir()?;
            let app = App::new(root.path().into(), Arc::new(|_| {}), true)?;
            let item = entries.iter().min_by_key(|e| e["size"].as_u64()).unwrap();
            app.fetch(item, true)?;
        }
    }
    Ok(())
}

#[test]
#[ignore = "Checks the public production catalog"]
fn live_catalog() -> Result<()> {
    let remote = Remote::isolated()?;
    for target in ["windows", "arch", "deb"] {
        let data = checked(
            remote
                .http
                .get(format!("{BASE}/manifest"))
                .bearer_auth(PUBLIC)
                .query(&[("platform", target), ("minecraft_version", MC)]),
        )?
        .json()?;
        let data = verify(data, PIN)?;
        for entry in data["files"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|e| e["category"] == "mod")
        {
            let bytes = remote.file(entry["id"].as_str().unwrap())?.bytes()?;
            assert_eq!(entry["size"], bytes.len());
            assert_eq!(entry["sha256"], hex::encode(Sha256::digest(&bytes)));
            println!("{target} {} {}", entry["filename"], entry["sha256"]);
        }
    }
    Ok(())
}

#[test]
#[ignore = "Run with an isolated unavailable DBus session on Linux"]
#[cfg(target_os = "linux")]
fn unavailable_keyring() -> Result<()> {
    ensure!(
        std::env::var("DBUS_SESSION_BUS_ADDRESS").as_deref() == Ok("unix:path=/nonexistent"),
        "Expected offline test bus"
    );
    let remote = Remote::new()?;
    assert!(!remote.persistent);
    assert!(remote.token().is_err());
    remote.logout();
    Ok(())
}
