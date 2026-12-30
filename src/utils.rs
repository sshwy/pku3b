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

/// 缓存目录里存放课程回放分片的目录，每个回放一个子目录，以回放 ID 为名
pub const VIDEO_DOWNLOAD_DIR: &str = "video_download";

/// 回放目录里的标记文件，清理缓存时靠它确认目录是 pku3b 建的
pub const CACHE_TAG_NAME: &str = "CACHEDIR.TAG";

/// 标记文件的内容，格式见 <https://bford.info/cachedir/>，支持它的备份软件会跳过这些目录。
/// 不要改动，否则已有的标记就认不出来了。
const CACHE_TAG: &str = "Signature: 8a477f597d28d172789f06886806bc55\n\
    # This file is a cache directory tag created by pku3b.\n";

/// 建立存放回放 `id` 的分片的目录，并在里面留下标记
#[cfg(any(feature = "video-download", test))]
pub fn create_video_dir(
    cache_dir: &std::path::Path,
    id: &str,
) -> std::io::Result<std::path::PathBuf> {
    let dir = cache_dir.join(VIDEO_DOWNLOAD_DIR).join(id);
    std::fs::create_dir_all(&dir)?;
    std::fs::write(dir.join(CACHE_TAG_NAME), CACHE_TAG)?;
    Ok(dir)
}

/// `dir` 里是否有 [`create_video_dir`] 留下的标记
pub fn has_cache_tag(dir: &std::path::Path) -> bool {
    std::fs::read(dir.join(CACHE_TAG_NAME)).is_ok_and(|tag| tag == CACHE_TAG.as_bytes())
}

fn file_name(path: &std::path::Path) -> &str {
    path.file_name().and_then(|n| n.to_str()).unwrap_or("")
}

/// `path` 的名字是否像回放目录。时间戳之类的名字也长这样，要确认得看 [`has_cache_tag`]。
pub fn is_video_dir(path: &std::path::Path) -> bool {
    is_hash(file_name(path))
}

/// `path` 是否是 pku3b 写进回放目录的文件：分片（包括合并后的）、写到一半的临时文件、播放列表和标记
pub fn is_video_file(path: &std::path::Path) -> bool {
    let name = file_name(path);
    name.ends_with(".ts")
        || name.ends_with(".tmp")
        || name == "playlist.m3u8"
        || name == CACHE_TAG_NAME
}

/// `path` 是否是 pku3b 写进缓存目录的文件，[`VIDEO_DOWNLOAD_DIR`] 除外。
///
/// 缓存目录可以由用户指定，里面可能还有别的文件，清理缓存时不能动它们。
/// 往缓存目录里写新名字的文件时，要在这里加上。
pub fn is_cache_file(path: &std::path::Path) -> bool {
    let name = file_name(path);
    // 写到一半的临时文件，见 `cache_tmp_path`
    let name = name.split_once(".tmp-").map_or(name, |(name, _)| name);
    name.strip_prefix("with_cache-").is_some_and(is_hash)
        || name.strip_prefix("with_cache_bytes-").is_some_and(is_hash)
        || is_session_file(path)
}

/// `path` 是否是 pku3b 保存的登录状态。别的程序也可能用这样的文件名，所以还要看内容。
fn is_session_file(path: &std::path::Path) -> bool {
    let name = file_name(path);
    (name == "ua.json" || (name.starts_with("ua-") && name.ends_with(".json")))
        && std::fs::read(path)
            .is_ok_and(|data| cookie_store::serde::json::load_all(data.as_slice()).is_ok())
}

/// `name` 是否是缓存文件名和回放 ID 里用的哈希值，即 64 位整数的十六进制写法。它不补零，
/// 但几乎不会短到 10 位以内，更短的（如 `2026`）多半是用户自己起的名字。
fn is_hash(name: &str) -> bool {
    (11..=16).contains(&name.len())
        && name
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// 删除旧版本所有账号共用的会话文件 `ua.json`。新版本已不再读取它，但里面可能还有有效的 cookie。
pub fn remove_legacy_session_file(cache_dir: &std::path::Path) {
    let path = cache_dir.join("ua.json");
    if !is_session_file(&path) {
        return;
    }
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

    #[test]
    fn is_cache_file_matches_only_names_pku3b_writes() {
        let bytes = cache_bytes_name("x");
        let tmp = cache_tmp_path(std::path::Path::new(&bytes));
        for name in ["with_cache-9f86d081884c7d65", &bytes, tmp.to_str().unwrap()] {
            assert!(is_cache_file(name.as_ref()), "{name}");
        }
        for name in ["cfg.toml", "ua.txt", "with_cache.rs", "with_cache-notes.md"] {
            assert!(!is_cache_file(name.as_ref()), "{name}");
        }
    }

    #[test]
    fn is_cache_file_tells_sessions_from_other_json_files() {
        let mut store = cookie_store::CookieStore::default();
        let url = "https://course.pku.edu.cn/".parse().unwrap();
        store.parse("id=1; Path=/; HttpOnly", &url).unwrap();
        let mut session = Vec::new();
        cookie_store::serde::json::save_incl_expired_and_nonpersistent(&store, &mut session)
            .unwrap();

        let dir = std::env::temp_dir().join(format!("pku3b-session-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let ua = user_agent_data_path("a.B-1");
        let check = |name: &std::ffi::OsStr, data: &[u8]| {
            let path = dir.join(name);
            std::fs::write(&path, data).unwrap();
            is_cache_file(&path)
        };
        let got = [ua.file_name().unwrap(), "ua.json".as_ref()]
            .map(|name| (check(name, &session), check(name, br#"["Mozilla/5.0"]"#)));
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(got, [(true, false); 2]);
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
        std::fs::write(dir.join("ua.json"), "[]").unwrap();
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

    #[test]
    fn remove_legacy_session_file_keeps_other_ua_json() {
        let dir = std::env::temp_dir().join(format!("pku3b-other-ua-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("ua.json"), r#"["Mozilla/5.0"]"#).unwrap();

        remove_legacy_session_file(&dir);

        let left = dir.join("ua.json").exists();
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(left);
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
