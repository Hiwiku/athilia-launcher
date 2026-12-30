// Each object has a random salt, a distinct HKDF key and sequential nonces.
// The expected length and digest come from the verified catalogue.
use crate::*;
use ring::{aead::*, hkdf};
use std::io::{Read, Write};

pub fn transform(
    mut input: impl Read,
    mut output: impl Write,
    secret: &[u8],
    entry: &Value,
    encrypt: bool,
) -> Result<()> {
    let bad = |_| anyhow::anyhow!("Повреждён кэш игры");
    let mut salt = rand::random::<[u8; 32]>();
    if encrypt {
        output.write_all(&salt)?;
    } else {
        input.read_exact(&mut salt)?;
    }
    let hash = content::checksum(entry)
        .or_else(|| entry["sha256"].as_str().filter(|v| !v.is_empty()))
        .context("Нет суммы")?
        .as_bytes();
    let prk = hkdf::Salt::new(hkdf::HKDF_SHA256, &salt).extract(secret);
    let mut key = [0u8; 32];
    prk.expand(&[b"athilia-cache-v1", hash], hkdf::HKDF_SHA256)
        .map_err(bad)?
        .fill(&mut key)
        .map_err(bad)?;
    let cipher = LessSafeKey::new(UnboundKey::new(&AES_256_GCM, &key).map_err(bad)?);
    let mut left = entry["size"].as_u64().context("Нет размера")?;
    let mut block = Vec::with_capacity(262144 + 16);
    for counter in 0u64.. {
        let n = left.min(262144) as usize;
        block.resize(n + if encrypt { 0 } else { 16 }, 0);
        input.read_exact(&mut block)?;
        let mut bytes = [0u8; 12];
        bytes[4..].copy_from_slice(&counter.to_be_bytes());
        let nonce = Nonce::assume_unique_for_key(bytes);
        if encrypt {
            cipher
                .seal_in_place_append_tag(nonce, Aad::from(hash), &mut block)
                .map_err(bad)?;
            output.write_all(&block)?;
        } else {
            output.write_all(
                cipher
                    .open_in_place(nonce, Aad::from(hash), &mut block)
                    .map_err(bad)?,
            )?;
        }
        left -= n as u64;
        if left == 0 {
            break;
        }
    }
    ensure!(input.read(&mut [0u8])? == 0, "Неверный размер кэша");
    Ok(())
}

// A sealed Minecraft jar has a fixed destination determined by the loader.
// Never trust paths from local metadata. Keep it separate from downloaded mods.
pub fn seal_game(path: &Path, key: &[u8]) -> Result<()> {
    ensure!(
        path.is_file() && !path.is_symlink(),
        "Нет клиента Minecraft"
    );
    let mut source = fs::File::open(path)?;
    let size = source.metadata()?.len();
    let mut out = tempfile::NamedTempFile::new_in(path.parent().unwrap())?;
    out.write_all(&size.to_le_bytes())?;
    transform(
        &mut source,
        &mut out,
        key,
        &json!({"size":size,"sha256":"minecraft-1.21.11-client"}),
        true,
    )?;
    out.as_file().sync_all()?;
    out.persist(path.with_extension("athcache"))?;
    fs::remove_file(path)?;
    Ok(())
}

pub fn restore_game(path: &Path, key: &[u8]) -> Result<()> {
    let sealed = path.with_extension("athcache");
    ensure!(
        !sealed.is_symlink() && !path.is_symlink(),
        "Недопустимый путь клиента"
    );
    let mut input = fs::File::open(sealed)?;
    let mut bytes = [0u8; 8];
    input.read_exact(&mut bytes)?;
    let size = u64::from_le_bytes(bytes);
    ensure!((1..=536870912).contains(&size), "Повреждён клиент");
    let mut out = tempfile::NamedTempFile::new_in(path.parent().unwrap())?;
    transform(
        input,
        &mut out,
        key,
        &json!({"size":size,"sha256":"minecraft-1.21.11-client"}),
        false,
    )?;
    out.persist(path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn encrypted_roundtrip() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("client.jar");
        let blob = vec![71u8; 528000];
        fs::write(&path, &blob)?;
        seal_game(&path, &[1; 32])?;
        assert!(!path.exists());
        assert!(restore_game(&path, &[2; 32]).is_err());
        restore_game(&path, &[1; 32])?;
        assert_eq!(fs::read(&path)?, blob);
        fs::remove_file(&path)?;
        let sealed = path.with_extension("athcache");
        let mut bytes = fs::read(&sealed)?;
        bytes[144] ^= 1;
        fs::write(sealed, bytes)?;
        assert!(restore_game(&path, &[1; 32]).is_err());
        assert!(!path.exists());
        Ok(())
    }
}
