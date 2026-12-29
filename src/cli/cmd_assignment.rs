use std::sync::Arc;

use anyhow::Context;

use super::*;

#[derive(clap::Args)]
pub struct CommandAssignment {
    /// 强制刷新
    #[arg(short, long, default_value = "false")]
    force: bool,

    #[command(subcommand)]
    command: AssignmentCommands,

    /// 手机令牌码。当需要使用 OTP 登录，但未提供此参数时，将会从命令行交互式读取 OTP 码。
    #[arg(long, default_value = "")]
    otp_code: String,
}

#[derive(Subcommand)]
enum AssignmentCommands {
    /// 查看作业列表，按照截止日期排序
    #[command(visible_alias("ls"))]
    List {
        /// 显示所有作业，包括已完成的
        #[arg(short, long, default_value = "false")]
        all: bool,
        /// 显示所有学期的作业（包括已完成的）
        #[arg(long, default_value = "false")]
        all_term: bool,
    },
    /// 下载作业要求和附件到指定文件夹下
    ///
    /// 如果没有指定作业 ID，则会启用交互式模式，列出所有作业供用户选择
    #[command(visible_alias("down"))]
    Download {
        /// (Optional) 作业 ID (ID 形如 `f4f30444c7485d49`, 可通过 `pku3b assignment list -a` 查看)
        #[arg(group = "download-type")]
        id: Option<String>,
        /// 文件下载目录 (支持相对路径)
        #[arg(short, long, default_value = ".")]
        dir: std::path::PathBuf,
        /// 在所有学期的作业范围中查找
        #[arg(long, default_value = "false")]
        all_term: bool,
    },
    /// 下载本人当前提交中的附件
    #[command(visible_alias("down-sub"))]
    DownloadSubmission {
        /// 作业 ID，可通过 `pku3b assignment list -a` 查看
        id: String,
        /// 文件下载目录 (支持相对路径)
        #[arg(short, long, default_value = ".")]
        dir: std::path::PathBuf,
        /// 在所有学期的作业范围中查找
        #[arg(long)]
        all_term: bool,
    },
    /// 提交课程作业
    ///
    /// 如果没有指定作业 ID，则会启用交互式模式，列出所有作业供用户选择
    ///
    /// 可以指定多个文件，它们会在同一次尝试中一起提交
    ///
    /// 如果没有指定文件路径，则会启用交互式模式，列出当前工作目录下所有文件供用户选择
    ///
    /// 已提交过的作业可以再次提交（需教学网允许多次尝试），提交前会要求确认
    #[command(visible_alias("sb"))]
    Submit {
        /// 作业 ID (形如 `f4f30444c7485d49`, 可通过 `pku3b assignment list -a` 查看)
        id: Option<String>,
        /// 提交文件路径（可指定多个）
        paths: Vec<std::path::PathBuf>,
        /// 交互式选择时也列出已完成的作业
        #[arg(short, long, default_value = "false")]
        all: bool,
        /// 再次提交已提交过的作业时不再确认
        #[arg(short, long, default_value = "false")]
        yes: bool,
    },
}

pub async fn run(cmd: CommandAssignment, ctx: &CommandCtx<'_>) -> anyhow::Result<()> {
    match cmd.command {
        AssignmentCommands::List { all, all_term } => {
            list(ctx, cmd.force, all || all_term, !all_term, cmd.otp_code).await?
        }
        AssignmentCommands::Download { id, dir, all_term } => {
            download(
                ctx,
                id.as_deref(),
                &dir,
                cmd.force,
                all_term,
                !all_term,
                cmd.otp_code,
            )
            .await?
        }
        AssignmentCommands::DownloadSubmission { id, dir, all_term } => {
            download_submission(ctx, &id, &dir, cmd.force, !all_term, cmd.otp_code).await?
        }
        AssignmentCommands::Submit {
            id,
            paths,
            all,
            yes,
        } => submit(ctx, id.as_deref(), paths, cmd.force, all, yes, cmd.otp_code).await?,
    }
    Ok(())
}

async fn get_contents(
    c: &Course,
    pb: indicatif::ProgressBar,
) -> anyhow::Result<Vec<CourseContent>> {
    let fut = async {
        let mut s = c.content_stream();

        // let pb = pbar::new(s.len() as u64).with_message("search contents");
        pb.set_length(s.len() as u64);
        pb.tick();

        let mut contents = Vec::new();
        while let Some(batch) = s.next_batch().await {
            contents.extend(batch);

            pb.set_length(s.len() as u64);
            pb.set_position(s.num_finished() as u64);
            pb.tick();
        }

        pb.finish_with_message("done.");
        if s.num_failed() > 0 {
            // 不完整的结果不写入缓存
            return Err(IncompleteContents {
                contents,
                num_failed: s.num_failed(),
            }
            .into());
        }
        Ok(contents)
    };

    let data = match utils::with_cache(
        &format!("get_course_contents_{}", c.meta().id()),
        c.client().cache_ttl(),
        fut,
    )
    .await
    {
        Ok(data) => data,
        Err(e) => {
            let r = e.downcast::<IncompleteContents>()?;
            log::warn!("{}: {r}", c.meta().title());
            r.contents
        }
    };

    Ok(data.into_iter().map(|data| c.build_content(data)).collect())
}

async fn get_assignments(
    c: &Course,
    pb: indicatif::ProgressBar,
) -> anyhow::Result<Vec<CourseAssignmentHandle>> {
    let r = get_contents(c, pb)
        .await?
        .into_iter()
        .filter_map(|c| c.into_assignment_opt())
        .collect();
    Ok(r)
}

async fn get_courses_and_assignments(
    ctx: &CommandCtx<'_>,
    force: bool,
    cur_term: bool,
    otp_code: String,
) -> anyhow::Result<Vec<(Course, Vec<(String, CourseAssignment)>)>> {
    let courses = load_courses(ctx, force, cur_term, otp_code).await?;

    // fetch each course concurrently
    let pb = ctx
        .multi
        .add(pbar::new(courses.len() as u64))
        .with_prefix("All");
    let futs = courses.into_iter().map(async |c| -> anyhow::Result<_> {
        let c = c.get().await.context("fetch course")?;
        let assignments = get_assignments(
            &c,
            ctx.multi
                .add(pbar::new(0).with_prefix(c.meta().name().to_owned())),
        )
        .await
        .with_context(|| format!("fetch assignment handles of {}", c.meta().title()))?;

        pb.inc_length(assignments.len() as u64);
        let futs = assignments.into_iter().map(async |a| -> anyhow::Result<_> {
            let id = a.id();
            let r = a.get().await.context("fetch assignment")?;
            pb.inc(1);
            Ok((id, r))
        });
        let assignments = try_join_all(futs).await?;

        pb.inc(1);
        Ok((c, assignments))
    });
    let courses = try_join_all(futs).await?;
    pb.finish_and_clear();
    ctx.multi.remove(&pb);

    Ok(courses)
}

pub async fn list(
    ctx: &CommandCtx<'_>,
    force: bool,
    all: bool,
    cur_term: bool,
    otp_code: String,
) -> anyhow::Result<()> {
    let courses = get_courses_and_assignments(ctx, force, cur_term, otp_code).await?;

    let mut all_assignments = courses
        .iter()
        .flat_map(|(c, assignments)| {
            assignments
                .iter()
                .map(move |(id, a)| (c.to_owned(), id.to_owned(), a))
        })
        // retain only unfinished assignments if not in full mode
        .filter(|(_, _, a)| all || a.last_attempt().is_none())
        .collect::<Vec<_>>();

    // sort by deadline
    log::debug!("sorting assignments...");
    all_assignments.sort_by_cached_key(|(_, _, a)| a.deadline());

    // prepare output statements
    let mut outbuf = Vec::new();
    let title = if all {
        "所有作业 (包括已完成)"
    } else {
        "未完成作业"
    };
    let total = all_assignments.len();
    writeln!(outbuf, "{D}>{D:#} {B}{title} ({total}){B:#} {D}<{D:#}\n")?;

    for (c, id, a) in all_assignments {
        write_course_assignment(&mut outbuf, &id, &c, a).context("io error")?;
    }

    // write to stdout
    buf_try!(@try fs::stdout().write_all(outbuf).await);

    Ok(())
}

type AssignmentListItem = (Arc<Course>, String, CourseAssignment);

async fn fetch_assignments(
    ctx: &CommandCtx<'_>,
    force: bool,
    all: bool,
    cur_term: bool,
    otp_code: String,
) -> anyhow::Result<Vec<AssignmentListItem>> {
    let courses = get_courses_and_assignments(ctx, force, cur_term, otp_code).await?;

    let mut all_assignments = courses
        .into_iter()
        .flat_map(|(c, assignments)| {
            let c = Arc::new(c);
            assignments
                .into_iter()
                .map(move |(id, a)| (c.clone(), id, a))
        })
        // retain only unfinished assignments if not in full mode
        .filter(|(_, _, a)| all || a.last_attempt().is_none())
        .collect::<Vec<_>>();

    // sort by deadline
    log::debug!("sorting assignments...");
    all_assignments.sort_by_cached_key(|(_, _, a)| a.deadline());

    Ok(all_assignments)
}

async fn select_assignment(
    mut items: Vec<AssignmentListItem>,
) -> anyhow::Result<AssignmentListItem> {
    if items.is_empty() {
        anyhow::bail!("assignments not found");
    }

    let mut options = Vec::new();

    for (idx, (c, id, a)) in items.iter().enumerate() {
        let mut outbuf = Vec::new();
        write!(outbuf, "[{}] ", idx + 1)?;
        write_assignment_title_ln(&mut outbuf, id, c, a).context("io error")?;
        options.push(String::from_utf8(outbuf).unwrap());
    }

    let s = inquire::Select::new("请选择要下载的作业", options).raw_prompt()?;
    let idx = s.index;
    let r = items.swap_remove(idx);

    Ok(r)
}

pub async fn download(
    ctx: &CommandCtx<'_>,
    id: Option<&str>,
    dir: &std::path::Path,
    force: bool,
    all: bool,
    cur_term: bool,
    otp_code: String,
) -> anyhow::Result<()> {
    // 按 ID 查找时包含已完成的作业
    let items = fetch_assignments(ctx, force, all || id.is_some(), cur_term, otp_code).await?;
    let a = match id {
        Some(id) => match items.into_iter().find(|x| x.1 == id) {
            Some(r) => r,
            None => anyhow::bail!("assignment with id {} not found", id),
        },
        None => select_assignment(items).await?,
    };

    let sp = ctx.spinner();
    download_data(&sp, dir, &a.2).await?;
    ctx.remove_spinner(sp);

    Ok(())
}

async fn download_data(
    sp: &pbar::AsyncSpinner,
    dir: &std::path::Path,
    a: &CourseAssignment,
) -> anyhow::Result<()> {
    if !dir.exists() {
        compio::fs::create_dir_all(dir).await?;
    }

    let atts = a.attachments();
    let tot = atts.len();
    for (id, (name, uri)) in atts.iter().enumerate() {
        sp.set_message(format!(
            "[{}/{tot}] downloading attachment '{name}'...",
            id + 1
        ));
        a.download_attachment(uri, &dir.join(crate::filename::sanitize(name)))
            .await
            .with_context(|| format!("download attachment '{name}'"))?;
    }

    println!("Done.");
    Ok(())
}

async fn download_submission(
    ctx: &CommandCtx<'_>,
    id: &str,
    dir: &std::path::Path,
    force: bool,
    cur_term: bool,
    otp_code: String,
) -> anyhow::Result<()> {
    let courses = load_courses(ctx, force, cur_term, otp_code).await?;
    // 只按作业 ID 查找，不访问用于创建新尝试的作业上传页面。
    let assignments = try_join_all(courses.into_iter().map(async |course| {
        let course = course.get().await?;
        let pb = ctx
            .multi
            .add(pbar::new(0).with_prefix(course.meta().name().to_owned()));
        let assignments = get_assignments(&course, pb).await?;
        Ok::<_, anyhow::Error>(
            assignments
                .into_iter()
                .find(|assignment| assignment.id() == id),
        )
    }))
    .await?;
    let assignment = assignments
        .into_iter()
        .flatten()
        .next()
        .with_context(|| format!("未找到 ID 为 {id} 的作业"))?;

    let attachments = assignment.submission_attachments().await?;
    anyhow::ensure!(!attachments.is_empty(), "本次提交没有附件");
    fs::create_dir_all(dir).await?;

    for (name, url) in attachments {
        let name = crate::filename::sanitize(&name);
        let data = assignment
            .download_submission_attachment(&url)
            .await
            .with_context(|| format!("下载提交附件 {name:?}"))?;
        let path = save_submission_attachment(dir, &name, &data)
            .with_context(|| format!("保存提交附件 {name:?} 到 {}", dir.display()))?;
        println!("已下载 {}", path.display());
    }
    Ok(())
}

fn save_submission_attachment(
    dir: &std::path::Path,
    name: &str,
    data: &[u8],
) -> std::io::Result<std::path::PathBuf> {
    let mut path = dir.join(name);
    let mut index = 1;
    loop {
        match std::fs::File::create_new(&path) {
            Ok(mut file) => {
                if let Err(error) = file.write_all(data) {
                    drop(file);
                    let _ = std::fs::remove_file(&path);
                    return Err(error);
                }
                return Ok(path);
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                index += 1;
                path = dir.join(format!("({index}) {name}"));
            }
            Err(error) => return Err(error),
        }
    }
}

pub async fn submit(
    ctx: &CommandCtx<'_>,
    id: Option<&str>,
    mut paths: Vec<std::path::PathBuf>,
    force: bool,
    all: bool,
    yes: bool,
    otp_code: String,
) -> anyhow::Result<()> {
    // 按 ID 查找时包含已完成的作业，以便在截止前重新提交
    let items = fetch_assignments(ctx, force, all || id.is_some(), true, otp_code).await?;

    let (c, _, a) = match id {
        Some(id) => match items.into_iter().find(|x| x.1 == id) {
            Some(r) => r,
            None => anyhow::bail!("assignment with id {} not found", id),
        },
        None => {
            if items.is_empty() && !all {
                anyhow::bail!("没有未完成的作业；如需重新提交已完成的作业，请加上 -a/--all");
            }
            select_assignment(items).await?
        }
    };

    if paths.is_empty() {
        // list the current dir and use inquire::MultiSelect to choose files

        let mut options = Vec::new();
        // fill options with files in the current dir
        let entries = std::fs::read_dir(".")?;
        for entry in entries {
            let Ok(entry) = entry else {
                continue;
            };
            let path = entry.path();
            if path.is_file()
                && let Some(path) = path.to_str()
            {
                options.push(path.to_owned());
            }
        }

        if options.is_empty() {
            anyhow::bail!("no files found in current directory");
        }
        let selected = inquire::MultiSelect::new("请选择要提交的文件", options)
            .with_help_message("空格勾选（可多选），回车确认")
            .with_validator(|a: &[inquire::list_option::ListOption<&String>]| {
                Ok(if a.is_empty() {
                    inquire::validator::Validation::Invalid("请至少用空格勾选一个文件".into())
                } else {
                    inquire::validator::Validation::Valid
                })
            })
            .prompt()?;

        paths = selected.into_iter().map(Into::into).collect();
    }

    for path in &paths {
        if !path.exists() {
            anyhow::bail!("file not found: {:?}", path);
        }
    }

    // 作业列表有缓存，刚提交过的作业在缓存里可能仍显示未提交，这里重新获取
    if !yes && let Some(att) = a.fetch_current_attempt().await? {
        use std::io::IsTerminal as _;
        anyhow::ensure!(
            std::io::stdin().is_terminal(),
            "该作业已提交过（{att}），再次提交会新增一次尝试；如确认提交，请加上 -y/--yes"
        );
        let confirmed = inquire::Confirm::new(&format!(
            "该作业已提交过（{att}），再次提交会新增一次尝试，确认提交吗？"
        ))
        .with_default(false)
        .prompt()?;
        if !confirmed {
            println!("已取消提交");
            return Ok(());
        }
    }

    let sp = ctx.spinner();
    let display = paths
        .iter()
        .map(|p| p.display().to_string())
        .collect::<Vec<_>>()
        .join("、");
    sp.set_message("submit file...");
    a.submit_files(&paths.iter().map(|p| p.as_path()).collect::<Vec<_>>())
        .await
        .with_context(|| format!("submit {display:?} to {:?}", a.title()))?;

    ctx.remove_spinner(sp);

    println!(
        "成功将 {GR}{H2}{display}{H2:#}{GR:#} 提交至 {MG}{H1}{} {}{H1:#}{MG:#} 课程作业",
        c.meta().name(),
        a.title()
    );

    println!("{EM:}tips: 执行 {H2}pku3b a -f ls -a{H2:#} 可强制刷新缓存并查看作业完成状态{EM:#}");
    Ok(())
}

fn write_assignment_title_ln(
    buf: &mut Vec<u8>,
    id: &str,
    c: &Course,
    a: &CourseAssignment,
) -> std::io::Result<()> {
    write!(buf, "{BL}{B}{}{B:#}{BL:#} {D}>{D:#} ", c.meta().name())?;
    write!(buf, "{BL}{B}{}{B:#}{BL:#}", a.title())?;
    if let Some(att) = a.last_attempt() {
        write!(buf, " ({GR}已完成: {att}{GR:#})")?;
    } else if let Some(t) = a.deadline() {
        let delta = t - chrono::Local::now();
        write!(buf, " ({})", fmt_time_delta(delta))?;
    } else if let Some(raw) = a.deadline_raw() {
        write!(buf, " ({raw})")?;
    } else {
        write!(buf, " (无截止时间)")?;
    }
    writeln!(buf, " {D}{id}{D:#}")?;
    Ok(())
}

fn write_course_assignment(
    buf: &mut Vec<u8>,
    id: &str,
    c: &Course,
    a: &CourseAssignment,
) -> std::io::Result<()> {
    write_assignment_title_ln(buf, id, c, a)?;

    if !a.descriptions().is_empty() {
        writeln!(buf)?;
        for p in a.descriptions() {
            writeln!(buf, "{p}")?;
        }
    }
    if !a.attachments().is_empty() {
        writeln!(buf)?;
        for (name, _) in a.attachments() {
            writeln!(buf, "{D}[附件]{D:#} {UL}{name}{UL:#}")?;
        }
    }
    writeln!(buf)?;

    Ok(())
}

pub fn fmt_time_delta(delta: chrono::TimeDelta) -> String {
    use utils::style::*;
    if delta < chrono::TimeDelta::zero() {
        return format!("{RD}due{RD:#}");
    }

    let s = if delta > chrono::TimeDelta::days(1) {
        Style::new().fg_color(Some(AnsiColor::Yellow.into()))
    } else {
        Style::new().fg_color(Some(AnsiColor::Red.into()))
    };

    let mut delta = delta.to_std().unwrap();
    let mut res = String::new();
    res.push_str("in ");
    if delta.as_secs() >= 86400 {
        res.push_str(&format!("{}d ", delta.as_secs() / 86400));
        delta = std::time::Duration::from_secs(delta.as_secs() % 86400);
    }
    if delta.as_secs() >= 3600 {
        res.push_str(&format!("{}h ", delta.as_secs() / 3600));
        delta = std::time::Duration::from_secs(delta.as_secs() % 3600);
    }
    if delta.as_secs() >= 60 {
        res.push_str(&format!("{}m ", delta.as_secs() / 60));
        delta = std::time::Duration::from_secs(delta.as_secs() % 60);
    }
    res.push_str(&format!("{}s", delta.as_secs()));
    format!("{s}{res}{s:#}")
}
