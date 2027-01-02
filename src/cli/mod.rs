mod cmd_announcement;
mod cmd_assignment;
#[cfg(feature = "bark")]
mod cmd_bark;
mod cmd_course_content;
mod cmd_course_table;
mod cmd_grades;
mod cmd_syllabus;
mod cmd_ta;
#[cfg(feature = "thesislib")]
mod cmd_thesis_lib;
#[cfg(feature = "ttshitu")]
mod cmd_ttshitu;
mod cmd_video;
mod pbar;

/// Shared CLI context (global progress group from [`main`]).
pub struct CommandCtx<'a> {
    pub multi: &'a MultiProgress,
    pub config_path: std::path::PathBuf,
}

impl CommandCtx<'_> {
    pub fn spinner(&self) -> AsyncSpinner {
        pbar::new_spinner_on(self.multi)
    }
    pub fn remove_spinner(&self, sp: AsyncSpinner) {
        self.multi.remove(&sp);
    }
}

use crate::api::{blackboard::*, syllabus::*};
use crate::cli::pbar::AsyncSpinner;
use crate::{api, build, config, utils};
use anyhow::Context as _;
use clap::{
    CommandFactory, Parser, Subcommand,
    builder::styling::{AnsiColor, Style},
};
use compio::{buf::buf_try, fs, io::AsyncWriteExt};
use futures_util::future::try_join_all;
use indicatif::MultiProgress;
use std::io::Write as _;
use utils::style::*;

#[derive(Parser)]
#[command(
    version,
    long_version(shadow_rs::formatcp!(
        "{}\nbuild_time: {}\nbuild_env: {}, {}\nbuild_target: {} (on {})",
        build::PKG_VERSION, build::BUILD_TIME, build::RUST_VERSION, build::RUST_CHANNEL,
        build::BUILD_TARGET, build::BUILD_OS
    )),
    author,
    about,
    long_about = "a Better BlackBoard for PKUers. 北京大学教学网命令行工具 (️Win/Linux/Mac), 支持查看/提交作业、查看公告、下载课程回放."
)]
pub struct Cli {
    /// 配置文件路径 (优先级高于 PKU3B_CONFIG)
    #[arg(long, global = true, env = "PKU3B_CONFIG", value_name = "PATH")]
    config: Option<std::path::PathBuf>,

    /// 缓存目录路径 (优先级高于 PKU3B_CACHE_DIR)
    #[arg(long, global = true, env = "PKU3B_CACHE_DIR", value_name = "PATH")]
    cache_dir: Option<std::path::PathBuf>,

    #[command(subcommand)]
    command: Option<Commands>,
}

#[derive(Subcommand)]
enum Commands {
    /// 获取课程作业信息/下载附件/提交作业
    #[command(visible_alias("a"), arg_required_else_help(true))]
    Assignment(cmd_assignment::CommandAssignment),

    /// 获取课程内容
    #[command(visible_alias("cc"))]
    CourseContent(cmd_course_content::CommandCourseContent),

    /// 获取个人课表
    #[command(name = "coursetable", visible_alias("ct"))]
    CourseTable(cmd_course_table::CommandCourseTable),

    /// 获取课程公告
    #[command(
        name = "announcement",
        visible_alias("ann"),
        arg_required_else_help(true)
    )]
    Announcement(cmd_announcement::CommandAnnouncement),

    /// 获取课程回放/下载课程回放
    #[command(visible_alias("v"), arg_required_else_help(true))]
    Video(cmd_video::CommandVideo),

    /// 选课操作
    #[command(visible_alias("s"), arg_required_else_help(true))]
    Syllabus(cmd_syllabus::CommandSyllabus),

    /// 助教功能：查看批改组、下载作业提交、交互式登分
    #[command(name = "ta", arg_required_else_help(true))]
    Ta(cmd_ta::CommandTa),

    /// 图形验证码识别
    #[cfg(feature = "ttshitu")]
    #[command(visible_alias("tt"), arg_required_else_help(true))]
    Ttshitu(cmd_ttshitu::CommandTtshitu),

    /// Bark通知设置
    #[cfg(feature = "bark")]
    #[command(visible_alias("b"), arg_required_else_help(true))]
    Bark(cmd_bark::CommandBark),

    /// 查询课程成绩
    #[command(visible_alias("g"))]
    Grades(cmd_grades::CommandGrades),

    /// 学位论文检索
    #[cfg(feature = "thesislib")]
    #[command(visible_alias("th"), arg_required_else_help(true))]
    ThesisLib(cmd_thesis_lib::CommandThesisLib),

    /// (重新) 初始化用户名/密码
    Init,

    /// 显示或修改配置项
    Config {
        // 属性名称
        attr: Option<config::ConfigAttrs>,
        /// 属性值
        value: Option<String>,
    },

    /// 查看缓存大小/清除缓存
    Cache {
        #[command(subcommand)]
        command: Option<CacheCommands>,
    },

    #[cfg(feature = "dev")]
    #[command(hide(true))]
    Debug,
}

#[derive(Subcommand)]
enum CacheCommands {
    /// 查看缓存大小
    Show,
    /// 清除缓存
    Clean,
}

impl clap::ValueEnum for DualDegree {
    fn value_variants<'a>() -> &'a [Self] {
        &[Self::Major, Self::Minor]
    }

    fn to_possible_value(&self) -> Option<clap::builder::PossibleValue> {
        match self {
            Self::Major => Some(clap::builder::PossibleValue::new("major")),
            Self::Minor => Some(clap::builder::PossibleValue::new("minor")),
        }
    }
}

async fn build_client(enable_cache: bool, username: &str) -> anyhow::Result<api::Client> {
    utils::remove_legacy_session_file(&utils::cache_dir());
    let mut builder = api::Client::builder()
        .username(username)
        .cookie_restore_path(Some(utils::user_agent_data_path(username)));
    if enable_cache {
        builder = builder
            .cache_ttl(Some(std::time::Duration::from_hours(1)))
            .download_artifact_ttl(Some(std::time::Duration::from_hours(24)))
    }
    builder.build().await
}

async fn load_blackboard(
    ctx: &CommandCtx<'_>,
    otp_code: String,
    force: bool,
) -> anyhow::Result<(Blackboard, AsyncSpinner)> {
    let sp = ctx.spinner();

    sp.set_message("reading config...");
    let cfg = config::read_cfg(&ctx.config_path)
        .await
        .context("read config file")?;

    let enable_cache = !force;
    let client = build_client(enable_cache, &cfg.username).await?;

    // 会话有效时不会登录，也就不必向 IAAA 查询是否需要 OTP：
    // IAAA 按 IP 限频（E21），每条命令多一次查询都会累积
    let need_login = force || !client.blackboard_session_valid().await;
    let otp_code = if need_login
        && client
            .bb_login_require_otp(&cfg.username)
            .await
            .context("check if OTP is required")?
        && otp_code.is_empty()
    {
        inquire::Text::new("请输入手机令牌（OTP）码: ").prompt()?
    } else {
        otp_code
    };

    sp.set_message("logging in to blackboard...");
    let blackboard = client
        .blackboard(&cfg.username, &cfg.password, &otp_code, need_login)
        .await
        .context("login to blackboard")?;

    Ok((blackboard, sp))
}

/// Blackboard, courses and spinner are returned. Spinner hasn't stopped.
async fn load_client_courses(
    ctx: &CommandCtx<'_>,
    force: bool,
    only_current: bool,
    otp_code: String,
) -> anyhow::Result<(Blackboard, Vec<CourseHandle>, AsyncSpinner)> {
    let (b, sp) = load_blackboard(ctx, otp_code, force).await?;

    sp.set_message("fetching courses...");
    let courses = b
        .get_courses(only_current)
        .await
        .context("fetch course handles")?;

    Ok((b, courses, sp))
}

async fn load_courses(
    ctx: &CommandCtx<'_>,
    force: bool,
    only_current: bool,
    otp_code: String,
) -> anyhow::Result<Vec<CourseHandle>> {
    let (_, r, _) = load_client_courses(ctx, force, only_current, otp_code).await?;
    Ok(r)
}

async fn command_config(
    ctx: &CommandCtx<'_>,
    attr: Option<config::ConfigAttrs>,
    value: Option<String>,
) -> anyhow::Result<()> {
    log::info!("Config path: '{}'", ctx.config_path.display());
    let mut cfg = match config::read_cfg(&ctx.config_path).await {
        Ok(r) => r,
        Err(e) => {
            anyhow::bail!("fail to read config: {e} (hint: run `pku3b init` to initialize it)")
        }
    };

    let Some(attr) = attr else {
        let s = toml::to_string_pretty(&cfg.redacted())?;
        println!("{s}");
        return Ok(());
    };

    if let Some(value) = value {
        cfg.update(attr, value)?;
        config::write_cfg(&ctx.config_path, &cfg).await?;
    } else {
        let mut buf = Vec::new();
        cfg.display(attr, &mut buf)?;
        buf_try!(@try fs::stdout().write_all(buf).await);
    }
    Ok(())
}

/// Build the config written by `pku3b init`: only the IAAA credentials change, other
/// settings (TT 识图, Bark, 补选列表, secret backend) are kept from `existing`.
fn init_config(
    existing: Option<config::Config>,
    username: String,
    password: String,
) -> config::Config {
    match existing {
        Some(cfg) => config::Config {
            username,
            password,
            ..cfg
        },
        None => config::Config {
            username,
            password,
            ttshitu: None,
            bark: None,
            secret_backend: config::SecretBackend::Plaintext,
            auto_supplement: None,
        },
    }
}

async fn command_init(ctx: &CommandCtx<'_>) -> anyhow::Result<()> {
    let existing = if ctx.config_path.exists() {
        match config::read_cfg(&ctx.config_path).await {
            Ok(cfg) => Some(cfg),
            Err(e) => {
                // 例如 keyring 未解锁或条目丢失：继续会丢掉 TT 识图、Bark、补选列表等配置
                use std::io::IsTerminal as _;
                let msg = format!("读取现有配置失败（{e:#}），继续将重置全部配置");
                anyhow::ensure!(std::io::stdin().is_terminal(), "{msg}");
                let confirmed = inquire::Confirm::new(&format!("{msg}，是否继续？"))
                    .with_default(false)
                    .prompt()?;
                if !confirmed {
                    return Ok(());
                }
                None
            }
        }
    } else {
        None
    };

    let username = inquire::Text::new("输入 PKU IAAA 学号:").prompt()?;
    let password = inquire::Password::new("输入 PKU IAAA 密码:")
        .with_custom_confirmation_message("再次输入密码:")
        .with_custom_confirmation_error_message("两次输入的密码不一致")
        .prompt()?;

    let cfg = init_config(existing, username, password);
    config::write_cfg(&ctx.config_path, &cfg).await?;

    println!("Configuration initialized.");
    Ok(())
}

/// 列出 `dir` 中类型为 `kind`、符合 `is_ours` 的条目，`dir` 不是目录时返回空。
/// 符号链接既不算文件也不算目录，会跳过。
fn list_entries(
    dir: &std::path::Path,
    kind: fn(&std::fs::FileType) -> bool,
    is_ours: fn(&std::path::Path) -> bool,
) -> std::io::Result<Vec<std::path::PathBuf>> {
    let mut paths = vec![];
    if dir.is_dir() {
        for entry in std::fs::read_dir(dir)? {
            let entry = entry?;
            let path = entry.path();
            if kind(&entry.file_type()?) && is_ours(&path) {
                paths.push(path);
            }
        }
    }
    Ok(paths)
}

/// 统计缓存占用的字节数，`dry_run` 为 false 时同时删除。第二个返回值是没有标记、因此跳过的回放目录。
///
/// 缓存目录可以由用户指定，里面别的文件可能碰巧和缓存同名，所以只处理 pku3b 会写的那几种文件，
/// 从不递归删除，回放目录还要有标记才算。`dedicated` 表示这是默认的缓存目录，整个都归 pku3b，
/// 里面没有标记的回放目录是旧版本留下的，可以删。
fn clean_cache(
    cache_dir: &std::path::Path,
    dedicated: bool,
    dry_run: bool,
) -> anyhow::Result<(u64, Vec<std::path::PathBuf>)> {
    use std::fs::FileType;

    // 先列完再删，有的文件系统一边遍历一边删会漏
    let mut files = list_entries(cache_dir, FileType::is_file, utils::is_cache_file)?;
    let video_dir = cache_dir.join(utils::VIDEO_DOWNLOAD_DIR);
    // 是链接的话，里面就不一定都归 pku3b 了
    let dedicated = dedicated && !cache_dir.is_symlink() && !video_dir.is_symlink();
    let mut dirs = vec![];
    let mut skipped = vec![];
    for dir in list_entries(&video_dir, FileType::is_dir, utils::is_video_dir)? {
        let video_files = list_entries(&dir, FileType::is_file, utils::is_video_file)?;
        if dedicated || utils::has_cache_tag(&dir) {
            files.extend(video_files);
            dirs.push(dir);
        } else if !video_files.is_empty() {
            skipped.push(dir);
        }
    }
    dirs.push(video_dir);
    // 标记最后删，中途被打断的话，剩下的文件下次还认得
    files.sort_by_key(|f| f.ends_with(utils::CACHE_TAG_NAME));

    let mut total_bytes = 0;
    for file in files {
        total_bytes += file.metadata()?.len();
        if !dry_run {
            std::fs::remove_file(file)?;
        }
    }
    if !dry_run {
        for dir in dirs {
            // 只能删掉空目录，里面还有用户的文件时会失败，留着就好
            let _ = std::fs::remove_dir(dir);
        }
    }
    Ok((total_bytes, skipped))
}

async fn command_cache_clean(dry_run: bool) -> anyhow::Result<()> {
    let cache_dir = utils::cache_dir();
    log::info!("Cache dir: '{}'", cache_dir.display());
    let dedicated = cache_dir == utils::projectdir().cache_dir();
    let sp = pbar::new_spinner();
    sp.set_message("scanning cache dir...");
    let (total_bytes, skipped) = clean_cache(&cache_dir, dedicated, dry_run)?;
    drop(sp);

    for dir in skipped {
        log::warn!(
            "{} 没有 pku3b 的标记，已跳过；如果是旧版本下载回放时留下的，请手动删除",
            dir.display()
        );
    }
    let sizenum = total_bytes as f64 / 1024.0f64.powi(3);
    if dry_run {
        println!("缓存大小: {B}{sizenum:.2}GB{B:#}");
    } else {
        println!("缓存已清空 (释放 {B}{sizenum:.2}GB{B:#})");
    }
    Ok(())
}

pub async fn start(cli: Cli, m: &MultiProgress) -> anyhow::Result<()> {
    if let Some(cache_dir) = cli.cache_dir.clone() {
        utils::set_cache_dir(cache_dir);
    }

    let config_path = cli
        .config
        .clone()
        .unwrap_or_else(utils::default_config_path);
    let ctx = CommandCtx {
        multi: m,
        config_path,
    };

    if let Some(command) = cli.command {
        match command {
            Commands::Config { attr, value } => command_config(&ctx, attr, value).await?,
            Commands::Init => command_init(&ctx).await?,
            Commands::Cache { command } => {
                if let Some(command) = command {
                    match command {
                        CacheCommands::Clean => command_cache_clean(false).await?,
                        CacheCommands::Show => command_cache_clean(true).await?,
                    }
                } else {
                    command_cache_clean(true).await?
                }
            }
            Commands::Assignment(cmd) => cmd_assignment::run(cmd, &ctx).await?,
            Commands::CourseContent(cmd) => cmd_course_content::run(cmd, &ctx).await?,
            Commands::CourseTable(cmd) => cmd_course_table::run(cmd, &ctx).await?,
            Commands::Announcement(cmd) => cmd_announcement::run(cmd, &ctx).await?,
            Commands::Video(cmd) => cmd_video::run(cmd, &ctx).await?,
            Commands::Grades(cmd) => cmd_grades::run(cmd, &ctx).await?,
            Commands::Syllabus(cmd) => cmd_syllabus::run(cmd, &ctx).await?,
            Commands::Ta(cmd) => cmd_ta::run(cmd, &ctx).await?,

            #[cfg(feature = "ttshitu")]
            Commands::Ttshitu(cmd) => cmd_ttshitu::run(cmd, &ctx).await?,

            #[cfg(feature = "bark")]
            Commands::Bark(cmd) => cmd_bark::run(cmd, &ctx).await?,

            #[cfg(feature = "thesislib")]
            Commands::ThesisLib(cmd) => cmd_thesis_lib::run(cmd, &ctx).await?,

            #[cfg(feature = "dev")]
            Commands::Debug => command_debug().await?,
        }
    } else {
        Cli::command().print_help()?;
    }

    Ok(())
}

#[cfg(feature = "dev")]
async fn command_debug() -> anyhow::Result<()> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn init_config_keeps_other_settings() {
        let existing = config::Config {
            username: "old".into(),
            password: "old-pass".into(),
            ttshitu: Some(config::TTShiTuConfig {
                username: "tt".into(),
                password: "tt-pass".into(),
            }),
            bark: Some(config::BarkConfig {
                token: "bark".into(),
            }),
            secret_backend: config::SecretBackend::Keyring,
            auto_supplement: Some(Vec::new()),
        };

        let cfg = init_config(Some(existing), "new".into(), "new-pass".into());

        assert_eq!(cfg.username, "new");
        assert_eq!(cfg.password, "new-pass");
        assert_eq!(cfg.ttshitu.unwrap().username, "tt");
        assert_eq!(cfg.bark.unwrap().token, "bark");
        assert!(matches!(cfg.secret_backend, config::SecretBackend::Keyring));
        assert!(cfg.auto_supplement.is_some());
    }

    #[test]
    fn init_config_without_existing_uses_defaults() {
        let cfg = init_config(None, "new".into(), "new-pass".into());

        assert_eq!(cfg.username, "new");
        assert_eq!(cfg.password, "new-pass");
        assert!(cfg.ttshitu.is_none());
        assert!(cfg.bark.is_none());
        assert!(matches!(
            cfg.secret_backend,
            config::SecretBackend::Plaintext
        ));
        assert!(cfg.auto_supplement.is_none());
    }

    fn cache_test_dir(name: &str, files: &[&str]) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("pku3b-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for f in files {
            let path = dir.join(f);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, "data").unwrap();
        }
        dir
    }

    #[test]
    fn clean_cache_keeps_files_pku3b_did_not_write() {
        let files = [
            "with_cache-9f86d081884c7d65",
            "ua-2300012345.json",
            "video_download/e3b0c44298fc1c1/0.ts",
            "thesis.pdf",
            "photos/1.jpg",
            "with_cache-notes.md",
            "video_download/旅行.mp4",
            "video_download/2026/1.ts",
            "video_download/e3b0c44298fc1c1/旅行.mp4",
            "video_download/e3b0c44298fc1c1/照片/1.ts",
        ];
        let dir = cache_test_dir("clean-cache", &files);
        std::fs::write(dir.join("ua-2300012345.json"), "[]").unwrap();
        utils::create_video_dir(&dir, "e3b0c44298fc1c1").unwrap();

        let r = clean_cache(&dir, false, false);

        let left = files.map(|f| dir.join(f).exists());
        let _ = std::fs::remove_dir_all(&dir);
        assert!(r.unwrap().1.is_empty());
        assert_eq!(left[..3], [false; 3]);
        assert_eq!(left[3..], [true; 7]);
    }

    #[test]
    fn clean_cache_keeps_files_of_the_user_with_names_like_ours() {
        let files = [
            // pku3b 在这一层只写文件，不会建目录
            "with_cache-9f86d081884c7d65/plan.md",
            "ua-notes.json/draft.md",
            // 名字像登录状态，内容不是
            "ua-list.json",
            // 时间戳也是十几位数字，和回放 ID 分不清
            "video_download/20261230123456/旅行.mp4",
            "video_download/20261230123456/照片/1.jpg",
            "video_download/20261230123456/直播.ts",
            // 别的程序的标记
            "video_download/20261230123456/CACHEDIR.TAG",
            "video_download/202612301234",
        ];
        let dir = cache_test_dir("clean-cache-same-name", &files);

        let r = clean_cache(&dir, false, false);

        let left = files.map(|f| dir.join(f).exists());
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(r.unwrap().1, [dir.join("video_download/20261230123456")]);
        assert_eq!(left, [true; 8]);
    }

    #[cfg(unix)]
    #[test]
    fn clean_cache_does_not_follow_links() {
        let files = ["photos/1.ts", "cache/video_download/README"];
        let dir = cache_test_dir("clean-cache-link", &files);
        let cache_dir = dir.join("cache");
        let link = cache_dir.join("video_download/e3b0c44298fc1c1");
        std::os::unix::fs::symlink(dir.join("photos"), &link).unwrap();

        let r = clean_cache(&cache_dir, true, false);

        let left = (link.exists(), dir.join("photos/1.ts").exists());
        let _ = std::fs::remove_dir_all(&dir);
        r.unwrap();
        assert_eq!(left, (true, true));
    }

    #[cfg(unix)]
    #[test]
    fn clean_cache_removes_only_tagged_videos_behind_links() {
        use std::os::unix::fs::symlink;

        // 用户把回放目录、整个缓存目录挪到了别处，那里还有自己的文件
        let files = [
            "disk/20261230123456/直播.ts",
            "real/video_download/20261230123456/直播.ts",
            "cache/README",
            "disk/e3b0c44298fc1c1/0.ts",
        ];
        let dir = cache_test_dir("clean-cache-behind-link", &files);
        let (cache_dir, link) = (dir.join("cache"), dir.join("link"));
        symlink(dir.join("disk"), cache_dir.join("video_download")).unwrap();
        symlink(dir.join("real"), &link).unwrap();
        utils::create_video_dir(&cache_dir, "e3b0c44298fc1c1").unwrap();

        let skipped = [&cache_dir, &link].map(|d| clean_cache(d, true, false).map(|r| r.1));

        let left = files.map(|f| dir.join(f).exists());
        let _ = std::fs::remove_dir_all(&dir);
        let untagged = |d: &std::path::Path| vec![d.join("video_download/20261230123456")];
        assert_eq!(
            skipped.map(|r| r.unwrap()),
            [untagged(&cache_dir), untagged(&link)]
        );
        assert_eq!(left, [true, true, true, false]);
    }

    #[test]
    fn clean_cache_removes_untagged_videos_only_from_the_default_dir() {
        let files = ["video_download/e3b0c44298fc1c1/0.ts"];
        let dir = cache_test_dir("clean-cache-untagged", &files);
        let video = dir.join(files[0]);

        let custom = clean_cache(&dir, false, false).map(|r| (r, video.exists()));
        let default = clean_cache(&dir, true, false).map(|r| (r, video.exists()));

        let _ = std::fs::remove_dir_all(&dir);
        let video_dir = video.parent().unwrap().to_owned();
        assert_eq!(custom.unwrap(), ((0, vec![video_dir]), true));
        assert_eq!(default.unwrap(), ((4, vec![]), false));
    }

    #[test]
    fn clean_cache_leaves_nothing_of_pku3b_behind() {
        let files = [
            "with_cache-9f86d081884c7d65",
            "video_download/e3b0c44298fc1c1/0.ts",
            "video_download/e3b0c44298fc1c1/1.1.tmp",
            "video_download/e3b0c44298fc1c1/merged.ts",
            "video_download/e3b0c44298fc1c1/playlist.m3u8",
        ];
        let dir = cache_test_dir("clean-cache-all", &files);
        utils::create_video_dir(&dir, "e3b0c44298fc1c1").unwrap();

        let r = clean_cache(&dir, false, false);

        let left = std::fs::read_dir(&dir).unwrap().count();
        let _ = std::fs::remove_dir_all(&dir);
        r.unwrap();
        assert_eq!(left, 0);
    }

    #[test]
    fn cache_size_ignores_files_pku3b_did_not_write() {
        let files = [
            "with_cache-9f86d081884c7d65",
            "thesis.pdf",
            // 不是目录，不该报错
            "video_download",
        ];
        let dir = cache_test_dir("cache-size", &files);

        let r = clean_cache(&dir, false, true);

        let left = files.map(|f| dir.join(f).exists());
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(r.unwrap().0, 4);
        assert_eq!(left, [true; 3]);
    }
}
