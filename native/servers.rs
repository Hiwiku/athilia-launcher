use crate::{HOST, Path, Result, ensure, fs};
use fastnbt::Value;
use std::{collections::HashMap, io::Write};

pub fn add(dir: &Path) -> Result<()> {
    let path = dir.join("servers.dat");
    ensure!(
        !path.is_symlink(),
        "Нельзя использовать ссылку на servers.dat"
    );
    let mut root: HashMap<String, Value> = match fs::read(&path) {
        Ok(bytes) => fastnbt::from_bytes(&bytes)?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => HashMap::new(),
        Err(e) => return Err(e.into()),
    };
    let Value::List(list) = root
        .entry("servers".into())
        .or_insert_with(|| Value::List(vec![]))
    else {
        anyhow::bail!("Некорректный список серверов");
    };
    let mut found = false;
    for server in list.iter_mut() {
        if let Value::Compound(fields) = server
            && let Some(Value::String(ip)) = fields.get("ip")
        {
            let ip = ip.trim();
            if ip
                .strip_suffix(":25565")
                .unwrap_or(ip)
                .trim_end_matches('.')
                .eq_ignore_ascii_case(HOST)
            {
                if fields.get("hidden") != Some(&Value::Byte(1)) {
                    return Ok(());
                }
                fields.remove("hidden");
                found = true;
                break;
            }
        }
    }
    if !found {
        list.push(Value::Compound(HashMap::from([
            ("name".into(), Value::String("Athilia".into())),
            ("ip".into(), Value::String(HOST.into())),
        ])));
    }
    let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
    tmp.write_all(&fastnbt::to_bytes(&root)?)?;
    tmp.as_file().sync_all()?;
    tmp.persist(path)?;
    Ok(())
}

#[test]
fn preserves_servers_and_invalid_files() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("servers.dat");
    let original = Value::Compound(HashMap::from([(
        "ip".into(),
        Value::String("localhost".into()),
    )]));
    fs::write(
        &path,
        fastnbt::to_bytes(&HashMap::from([(
            "servers",
            Value::List(vec![original.clone()]),
        )]))?,
    )?;
    add(dir.path())?;
    add(dir.path())?;
    let root: HashMap<String, Value> = fastnbt::from_bytes(&fs::read(&path)?)?;
    assert!(matches!(&root["servers"], Value::List(items) if items.len()==2 && items[0]==original));
    fs::write(&path, b"broken")?;
    assert!(add(dir.path()).is_err());
    assert_eq!(fs::read(path)?, b"broken");
    Ok(())
}
