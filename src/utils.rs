use compio::{buf::buf_try, fs, io::AsyncReadAtExt};

static CACHE_DIR_OVERRIDE: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();

pub mod style {
    use clap::builder::styling::{AnsiColor, Color, Style};

    pub const D: Style = Style::new().dimmed();
    pub const B: Style = Style::new().bold();
    pub const H1: Style = Style::new().bold().underline();
    pub const H2: Style = UL;
    pub const UL: Style = Style::new().underline();
    pub const EM: Style = Style::new().italic();
    pub const GR: Style = Style::new().fg_color(Some(Color::Ansi(AnsiColor::Green)));
    pub const MG: Style = Style::new().fg_color(Some(Color::Ansi(AnsiColor::BrightMagenta)));
    pub const BL: Style = Style::new().fg_color(Some(Color::Ansi(AnsiColor::Cyan)));
    pub const RD: Style = Style::new().fg_color(Some(Color::Ansi(AnsiColor::Red)));
}

pub fn projectdir() -> dirs::ProjectDirs {
    dirs::ProjectDirs::from("org", "sshwy", "pku3b").expect("could not find project directories")
}

pub fn default_config_path() -> std::path::PathBuf {
    crate::utils::projectdir().config_dir().join("cfg.toml")
}

pub fn set_cache_dir(path: std::path::PathBuf) {
    let _ = CACHE_DIR_OVERRIDE.set(path);
}

pub fn cache_dir() -> std::path::PathBuf {
    CACHE_DIR_OVERRIDE
        .get()
        .cloned()
        .unwrap_or_else(|| projectdir().cache_dir().to_path_buf())
}

/// 每个用户名各用一个 cookie 文件，避免改了配置里的用户名之后复用上一个账号的会话。
///
/// 用户名中小写字母、数字、`-`、`_` 以外的字节按 `%XX` 转义，保证不同用户名不会映射到同一个文件
/// （大写字母也转义，因为 macOS、Windows 的文件系统默认不区分大小写）。
pub fn user_agent_data_path(username: &str) -> std::path::PathBuf {
    let mut name = String::from("ua-");
    for b in username.bytes() {
        if b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_' {
            name.push(b as char);
        } else {
            name.push_str(&format!("%{b:02X}"));
        }
    }
    name.push_str(".json");
    cache_dir().join(name)
}

/// 删除旧版本所有账号共用的会话文件 `ua.json`。新版本已不再读取它，但里面可能还有有效的 cookie。
pub fn remove_legacy_session_file(cache_dir: &std::path::Path) {
    let path = cache_dir.join("ua.json");
    match std::fs::remove_file(&path) {
        Ok(()) => log::info!("removed legacy session file {}", path.display()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => log::warn!("fail to remove legacy session file {}: {e}", path.display()),
    }
}

fn cache_tmp_path(path: &std::path::Path) -> std::path::PathBuf {
    static TMP_COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

    path.with_extension(format!(
        "tmp-{}-{}",
        std::process::id(),
        TMP_COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ))
}

/// Write `data` to `path`. On Unix the file is made readable and writable only by
/// the current user, since it may hold passwords or session cookies.
pub fn write_private(path: &std::path::Path, data: &[u8]) -> std::io::Result<()> {
    use std::io::Write as _;

    let mut opts = std::fs::OpenOptions::new();
    // truncate only after tightening the permissions, so the new content is never
    // written into a file that other users can read
    opts.write(true).create(true).truncate(false);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        opts.mode(0o600);
    }
    let mut file = opts.open(path)?;
    // `mode` only applies when the file is created; also tighten files written by
    // older versions.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        if let Err(e) = file.set_permissions(std::fs::Permissions::from_mode(0o600)) {
            log::warn!("fail to restrict permissions of {}: {e}", path.display());
        }
    }
    file.set_len(0)?;
    file.write_all(data)
}

/// If the cache file exists and is not expired, return the deserialized content.
/// Otherwise, execute the future, serialize the result to the cache file, and return the result.
pub async fn with_cache<T, F>(
    name: &str,
    ttl: Option<&std::time::Duration>,
    fut: F,
) -> anyhow::Result<T>
where
    F: std::future::Future<Output = anyhow::Result<T>>,
    T: serde::de::DeserializeOwned + serde::Serialize + 'static,
{
    let name_hash = {
        use std::hash::{Hash, Hasher};
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        name.hash(&mut hasher);
        let type_id = std::any::TypeId::of::<T>();
        type_id.hash(&mut hasher);
        hasher.finish()
    };
    let name = format!("with_cache-{name_hash:x}");

    let path = &cache_dir().join(&name);

    if let Ok(f) = fs::File::open(path).await
        && let Some(ttl) = ttl
        && f.metadata().await?.modified()?.elapsed()? < *ttl
    {
        let r = f.read_to_end_at(Vec::new(), 0).await;
        let (_, buf) = buf_try!(@try r);
        // ignore deserialization error
        if let Ok(r) = serde_json::from_slice(&buf) {
            log::trace!("cache hit: {name}");
            return Ok(r);
        }
    }

    let r = fut.await?;
    write_atomic(path, serde_json::to_vec(&r)?).await?;

    Ok(r)
}

pub async fn with_cache_bytes<F>(
    name: &str,
    ttl: Option<std::time::Duration>,
    fut: F,
) -> anyhow::Result<bytes::Bytes>
where
    F: std::future::Future<Output = anyhow::Result<bytes::Bytes>>,
{
    let cache_name = cache_bytes_name(name);
    let path = cache_bytes_path(name);

    if let Ok(f) = fs::File::open(&path).await
        && let Some(ttl) = ttl
        && f.metadata().await?.modified()?.elapsed()? < ttl
    {
        let r = f.read_to_end_at(Vec::new(), 0).await;
        let (_, buf) = buf_try!(@try r);
        log::trace!("cache hit: {cache_name}");
        return Ok(bytes::Bytes::from(buf));
    }

    refresh_cache_bytes(name, fut).await
}

fn cache_bytes_name(name: &str) -> String {
    let name_hash = {
        use std::hash::{Hash, Hasher};
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        name.hash(&mut hasher);
        hasher.finish()
    };

    format!("with_cache_bytes-{name_hash:x}")
}

fn cache_bytes_path(name: &str) -> std::path::PathBuf {
    cache_dir().join(cache_bytes_name(name))
}

pub async fn refresh_cache_bytes<F>(name: &str, fut: F) -> anyhow::Result<bytes::Bytes>
where
    F: std::future::Future<Output = anyhow::Result<bytes::Bytes>>,
{
    let r = fut.await?;
    write_cache_bytes(&cache_bytes_path(name), r).await
}

async fn write_cache_bytes(
    path: &std::path::Path,
    bytes: bytes::Bytes,
) -> anyhow::Result<bytes::Bytes> {
    write_atomic(path, bytes.clone()).await?;

    Ok(bytes)
}

/// Write `data` to a temporary file next to `path` and rename it over `path`, so that
/// readers never see a partially written file. The temporary file is removed if
/// either step fails.
async fn write_atomic<B: compio::buf::IoBuf>(
    path: &std::path::Path,
    data: B,
) -> anyhow::Result<()> {
    fs::create_dir_all(path.parent().unwrap()).await?;
    let tmp_path = cache_tmp_path(path);
    let r = async {
        buf_try!(@try fs::write(&tmp_path, data).await);
        fs::rename(&tmp_path, path).await?;
        anyhow::Ok(())
    }
    .await;
    if r.is_err() {
        let _ = fs::remove_file(&tmp_path).await;
    }
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn user_agent_data_path_is_per_username() {
        let file = |u: &str| {
            user_agent_data_path(u)
                .file_name()
                .unwrap()
                .to_string_lossy()
                .into_owned()
        };
        assert_eq!(file("2300012345"), "ua-2300012345.json");
        // 不同用户名不能落到同一个文件，包括只差大小写或只差被转义的字符
        assert_ne!(file("Abc"), file("abc"));
        assert_ne!(file("a.b"), file("a_b"));
        assert_ne!(file("a%2Eb"), file("a.b"));
        assert_eq!(file("../x"), "ua-%2E%2E%2Fx.json");
    }

    #[compio::test]
    async fn write_atomic_removes_temp_file_when_rename_fails() {
        let dir = std::env::temp_dir().join(format!("pku3b-atomic-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        // a non-empty directory at the target path makes the rename fail
        let path = dir.join("entry");
        std::fs::create_dir_all(path.join("occupied")).unwrap();

        assert!(write_atomic(&path, b"data".to_vec()).await.is_err());

        let left: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(left, ["entry"]);
    }

    #[test]
    fn remove_legacy_session_file_keeps_per_user_sessions() {
        let dir = std::env::temp_dir().join(format!("pku3b-legacy-ua-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("ua.json"), "{}").unwrap();
        std::fs::write(dir.join("ua-2300012345.json"), "{}").unwrap();

        remove_legacy_session_file(&dir);
        // 已经删掉时再调用也不出错
        remove_legacy_session_file(&dir);

        let left = (
            dir.join("ua.json").exists(),
            dir.join("ua-2300012345.json").exists(),
        );
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(left, (false, true));
    }
}

#[cfg(all(test, unix))]
mod private_file_tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt as _;

    fn temp_path(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("pku3b-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir.join(name)
    }

    fn mode(path: &std::path::Path) -> u32 {
        std::fs::metadata(path).unwrap().permissions().mode() & 0o777
    }

    #[test]
    fn write_private_creates_owner_only_file() {
        let path = temp_path("new");
        let _ = std::fs::remove_file(&path);

        write_private(&path, b"secret").unwrap();

        assert_eq!(mode(&path), 0o600);
        assert_eq!(std::fs::read(&path).unwrap(), b"secret");
    }

    #[test]
    fn write_private_tightens_existing_file() {
        let path = temp_path("existing");
        std::fs::write(&path, b"old content that is longer").unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();

        write_private(&path, b"new").unwrap();

        assert_eq!(mode(&path), 0o600);
        assert_eq!(std::fs::read(&path).unwrap(), b"new");
    }
}
