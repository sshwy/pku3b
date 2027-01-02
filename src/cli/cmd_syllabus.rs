use anyhow::Context;

use super::*;

#[derive(clap::Args)]
pub struct CommandSyllabus {
    /// 双学位类型
    #[arg(short = 'd', long)]
    dual: Option<DualDegree>,

    #[command(subcommand)]
    command: SyllabusCommands,
}

#[derive(Subcommand)]
enum SyllabusCommands {
    /// 查看选课结果
    Show,
    /// 选择课程并配置快捷选课
    Set,
    /// 取消课程的快捷选课配置
    Unset,
    /// 启动自动补退选程序
    #[cfg(feature = "autoelect")]
    Launch {
        /// 每轮查询之间的等待间隔（秒）
        #[arg(short = 't', long, default_value = "15")]
        interval: u64,
    },
}

pub async fn run(cmd: CommandSyllabus, ctx: &CommandCtx<'_>) -> anyhow::Result<()> {
    match cmd.command {
        SyllabusCommands::Show => show(ctx, cmd.dual).await?,
        SyllabusCommands::Set => set_autoelective(ctx, cmd.dual).await?,
        SyllabusCommands::Unset => unset_autoelective(ctx).await?,
        #[cfg(feature = "autoelect")]
        SyllabusCommands::Launch { interval } => {
            launch_autoelective(ctx, interval, cmd.dual).await?;
        }
    }
    Ok(())
}

pub async fn show(ctx: &CommandCtx<'_>, dual: Option<DualDegree>) -> anyhow::Result<()> {
    let sp = ctx.spinner();

    sp.set_message("reading config...");
    let cfg = config::read_cfg(&ctx.config_path)
        .await
        .context("read config file")?;

    let c = build_client(false, &cfg.username).await?;

    sp.set_message("logging in to syllabus...");
    let sy = c.syllabus(&cfg.username, &cfg.password, dual).await?;

    sp.set_message("fetching results...");
    let rs = sy.get_results().await?;

    ctx.remove_spinner(sp);

    for c in rs {
        let mut line = String::new();
        use std::fmt::Write;
        let st = if c.status == "已选上" { GR } else { RD };

        write!(
            line,
            "{st}{B}{}{B:#}  {st}{}{st:#}  {D}{}{D:#}  {}班 {BL}[{}]{BL:#}  {}",
            c.status, c.name, c.teacher, c.class_id, c.category, c.department
        )?;

        println!("{line}");
    }

    Ok(())
}

pub async fn set_autoelective(
    ctx: &CommandCtx<'_>,
    dual: Option<DualDegree>,
) -> anyhow::Result<()> {
    let sp = ctx.spinner();

    sp.set_message("reading config...");
    let cfg = config::read_cfg(&ctx.config_path)
        .await
        .context("read config file")?;

    let c = build_client(false, &cfg.username).await?;

    sp.set_message("logging in to syllabus...");
    let sy = c.syllabus(&cfg.username, &cfg.password, dual).await?;

    sp.set_message("fetching total pages...");
    let total = sy.get_supplements_total_and_elected().await?.0;

    let mut items = Vec::new();
    for i in 0..total {
        sp.set_message(format!("fetching page {}/{}...", i + 1, total));
        let data = sy.get_supplements(i).await?;
        items.extend(data);
    }

    ctx.remove_spinner(sp);

    let c = select_supplement_course(items).await?;

    let mut cfg = cfg;
    let items = cfg.auto_supplement.get_or_insert_default();
    items.push(config::SupplementCourseConfig {
        page_id: c.page_id,
        name: c.base.name,
        teacher: c.base.teacher,
        class_id: c.base.class_id,
    });

    let items = items.to_owned();
    config::write_cfg(&ctx.config_path, &cfg).await?;

    println!("\n{GR}{B}添加成功{B:#}，您现在的补退选课程为：");
    for c in items {
        println!(
            "{D}P{}.{D:#} {B}{}{B:#}  {D}{}{D:#}  {}班",
            c.page_id + 1,
            c.name,
            c.teacher,
            c.class_id,
        );
    }

    Ok(())
}

async fn select_supplement_course(
    mut items: Vec<SyllabusSupplementCourseData>,
) -> anyhow::Result<SyllabusSupplementCourseData> {
    if items.is_empty() {
        anyhow::bail!("assignments not found");
    }

    let mut options = Vec::new();

    for c in items.iter() {
        options.push(supplement_course_desc(c));
    }

    let s = inquire::Select::new("请选择补退选课程", options).raw_prompt()?;
    let idx = s.index;
    let r = items.swap_remove(idx);

    Ok(r)
}

fn supplement_course_desc(c: &SyllabusSupplementCourseData) -> String {
    let mut line = String::new();
    use std::fmt::Write;

    write!(
        line,
        "P{}. {B}{}{B:#}  {D}{}{D:#}  {}班 {BL}[{}]{BL:#}  {} ({})",
        c.page_id + 1,
        c.name,
        c.teacher,
        c.class_id,
        c.category,
        c.department,
        c.status,
    )
    .unwrap();

    line
}

pub async fn unset_autoelective(ctx: &CommandCtx<'_>) -> anyhow::Result<()> {
    let sp = ctx.spinner();

    sp.set_message("reading config...");
    let mut cfg = config::read_cfg(&ctx.config_path)
        .await
        .context("read config file")?;

    ctx.remove_spinner(sp);

    let Some(items) = cfg.auto_supplement.as_mut() else {
        anyhow::bail!("您还没有设置自动补退选课程");
    };

    let idx = select_supplement_course_config(items).await?;

    items.remove(idx);

    config::write_cfg(&ctx.config_path, &cfg).await?;

    println!("{B}移除成功{B:#}");
    Ok(())
}

async fn select_supplement_course_config(
    items: &[config::SupplementCourseConfig],
) -> anyhow::Result<usize> {
    if items.is_empty() {
        anyhow::bail!("assignments not found");
    }

    let mut options = Vec::new();

    for c in items.iter() {
        options.push(format!(
            "P{}. {B}{}{B:#}  {D}{}{D:#}  {}班",
            c.page_id + 1,
            c.name,
            c.teacher,
            c.class_id,
        ));
    }

    let s = inquire::Select::new("请选择要移除的补退选课程", options).raw_prompt()?;
    let idx = s.index;
    Ok(idx)
}

#[cfg(feature = "autoelect")]
pub async fn launch_autoelective(
    ctx: &CommandCtx<'_>,
    interval: u64,
    dual: Option<DualDegree>,
) -> anyhow::Result<()> {
    let sp = ctx.spinner();

    sp.set_message("reading config...");
    let cfg = config::read_cfg(&ctx.config_path)
        .await
        .context("read config file")?;

    let c = build_client(false, &cfg.username).await?;

    let Some(items) = cfg.auto_supplement else {
        anyhow::bail!("您还没有设置自动补退选课程");
    };
    if items.is_empty() {
        anyhow::bail!("您还没有设置自动补退选课程");
    }
    let Some(ttshitu) = &cfg.ttshitu else {
        anyhow::bail!("您还没有设置 TT 识图");
    };
    ctx.remove_spinner(sp);

    let sy_ctor = || c.syllabus(&cfg.username, &cfg.password, dual.clone());

    autoelective_loop(sy_ctor, interval, ttshitu, items, cfg.bark.as_ref()).await
}

/// 发送 Bark 通知（可选），失败只打 warn
#[cfg(feature = "autoelect")]
async fn notify(
    #[allow(unused)] bark_cfg: Option<&config::BarkConfig>,
    #[allow(unused)] title: &str,
    #[allow(unused)] body: &str,
) {
    #[cfg(feature = "bark")]
    if let Some(bark) = bark_cfg
        && let Err(e) = super::cmd_bark::send_bark_notification(&bark.token, title, body).await
    {
        log::warn!("Bark 通知发送失败: {e}");
    }
}

/// 重试也不会好转的错误（见 [`is_persistent_error`]）连续出现这么多次
/// （期间没有完成过一轮查询）后退出，避免无限重新登录触发 IAAA 限频
#[cfg(feature = "autoelect")]
const MAX_CONSECUTIVE_FAILURES: usize = 3;

/// 其它错误（断网、超时、选课网繁忙等）重试时的最长等待（秒）
#[cfg(feature = "autoelect")]
const MAX_RETRY_DELAY: u64 = 300;

/// IAAA 限频（E21）后的等待时间（秒），比它要求的半小时稍长
#[cfg(feature = "autoelect")]
const RATE_LIMIT_DELAY: u64 = 31 * 60;

/// 课程一直找不到时，每隔这么多轮才重新查一遍所有页，避免每轮都请求整个列表
#[cfg(feature = "autoelect")]
const SCAN_ALL_EVERY: usize = 20;

/// 正在监控的课程
#[cfg(feature = "autoelect")]
struct WatchedCourse {
    /// `page_id` 会随课程换页更新（不写回配置）
    course: config::SupplementCourseConfig,
    /// 已经连续多少轮没找到
    misses: usize,
}

/// 要补选的课程在补退选列表中都找不到
#[cfg(feature = "autoelect")]
#[derive(Debug)]
struct CourseNotFound(String);

#[cfg(feature = "autoelect")]
impl std::fmt::Display for CourseNotFound {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "课程 {} 在补退选列表中未找到", self.0)
    }
}

#[cfg(feature = "autoelect")]
impl std::error::Error for CourseNotFound {}

/// 重试也不会好转的错误：IAAA 拒绝登录（密码错误等，限频除外）、课程在补退选列表中
/// 都找不到、验证码连续识别错误（TT 识图按次计费）、TT 识图拒绝请求（账号密码错误、
/// 余额不足等）。其余错误视为暂时性的。
#[cfg(feature = "autoelect")]
fn is_persistent_error(e: &anyhow::Error) -> bool {
    if is_rate_limited(e) {
        return false;
    }
    e.chain().any(|c| {
        c.is::<crate::api::low_level::iaaa::OAuthLoginError>()
            || c.is::<CourseNotFound>()
            || c.is::<crate::api::syllabus::CaptchaRetriesExhausted>()
            || c.is::<crate::ttshitu::ApiError>()
    })
}

/// IAAA 限频（E21），约半小时后自动解除
#[cfg(feature = "autoelect")]
fn is_rate_limited(e: &anyhow::Error) -> bool {
    e.chain()
        .filter_map(|c| c.downcast_ref::<crate::api::low_level::iaaa::OAuthLoginError>())
        .any(|e| e.code == "E21")
}

/// 在补退选列表中查找课程，先查上次所在的页，找不到且 `scan_all` 时再查其余各页。
/// 有一页打不开时跳过它接着查，都没有再报错，因为课程可能就在那一页。
#[cfg(feature = "autoelect")]
async fn find_course<F: Future<Output = anyhow::Result<Vec<SyllabusSupplementCourseData>>>>(
    c: &config::SupplementCourseConfig,
    total: usize,
    scan_all: bool,
    fetch: impl Fn(usize) -> F,
) -> anyhow::Result<Option<SyllabusSupplementCourseData>> {
    let others = (0..total).filter(|&page| scan_all && page != c.page_id);
    let saved = Some(c.page_id).filter(|&page| page < total);
    let mut failed = None;
    for page in saved.into_iter().chain(others) {
        let data = match fetch(page).await {
            Ok(data) => data,
            Err(e) if failed.is_none() => {
                failed = Some(e);
                continue;
            }
            // 不止一页打不开，多半是断网或登录失效，不再往下查
            Err(e) => return Err(e),
        };
        if let Some(d) = data
            .into_iter()
            .find(|d| d.name == c.name && d.teacher == c.teacher && d.class_id == c.class_id)
        {
            return Ok(Some(d));
        }
    }
    failed.map_or(Ok(None), Err)
}

/// 查询一门课，返回它在补退选列表中的信息和名额是否已满，列表中没有时返回 `None`
#[cfg(feature = "autoelect")]
async fn query_course<F: Future<Output = anyhow::Result<Vec<SyllabusSupplementCourseData>>>>(
    w: &mut WatchedCourse,
    total: usize,
    fetch: impl Fn(usize) -> F,
) -> anyhow::Result<Option<(SyllabusSupplementCourseData, bool)>> {
    let scan_all = w.misses.is_multiple_of(SCAN_ALL_EVERY);
    // 查到一半出错也算没找到，否则每轮都会重新查所有页
    w.misses += 1;
    let Some(data) = find_course(&w.course, total, scan_all, fetch).await? else {
        return Ok(None);
    };
    w.misses = 0;
    w.course.page_id = data.page_id;
    let full = data
        .is_full()
        .with_context(|| format!("认不出名额「{}」", data.status))?;
    Ok(Some((data, full)))
}

/// 第 `streak` 次连续出现暂时性错误后的等待时间：从 `interval` 起每次加倍，
/// 最长 [`MAX_RETRY_DELAY`]（`interval` 本身更长时按 `interval`）
#[cfg(feature = "autoelect")]
fn retry_delay(interval: u64, streak: u32) -> u64 {
    let factor = 1u64 << streak.saturating_sub(1).min(16);
    interval
        .saturating_mul(factor)
        .min(MAX_RETRY_DELAY.max(interval))
}

#[cfg(feature = "autoelect")]
async fn autoelective_loop<R: Future<Output = anyhow::Result<Syllabus>>>(
    sy_ctor: impl Fn() -> R,
    interval: u64,
    ttshitu: &config::TTShiTuConfig,
    items: Vec<config::SupplementCourseConfig>,
    bark_cfg: Option<&config::BarkConfig>,
) -> anyhow::Result<()> {
    /// 查询并尝试补选 `items` 中的课程，已选上的课程从 `items` 中移除（重新登录后不再监控）。
    /// 全部选上后返回；每完成一轮查询，`rounds` 加一。
    async fn run_loop(
        sy: &Syllabus,
        interval: u64,
        ttshitu: &config::TTShiTuConfig,
        bark_cfg: Option<&config::BarkConfig>,
        items: &mut Vec<WatchedCourse>,
        rounds: &mut usize,
    ) -> anyhow::Result<()> {
        notify(
            bark_cfg,
            "PKU3B 自动选课",
            &format!("开始监控 {} 门课程", items.len()),
        )
        .await;

        while !items.is_empty() {
            let time = chrono::Local::now();
            println!("\n\n{BL}{B}共 {} 个课程{B:#} {D}{}{D:#}", items.len(), time);
            let mut discards = Vec::new();

            let r = async {
                let (total, elected) = sy.get_supplements_total_and_elected().await?;
                let count = items.len();
                let mut found_any = false;
                let mut missing = Vec::new();
                let mut query_err = None;

                for (cidx, w) in items.iter_mut().enumerate() {
                    let c = w.course.clone();
                    if elected.iter().any(|e| {
                        e.name == c.name && e.teacher == c.teacher && e.class_id == c.class_id
                    }) {
                        println!(
                            "{D}[{D:#}{}{D}/{D:#}{}{D}]{D:#} {GR}已选上课程 {B}{} {} {}班{B:#}",
                            cidx + 1,
                            count,
                            c.name,
                            c.teacher,
                            c.class_id
                        );

                        notify(
                            bark_cfg,
                            "PKU3B 选课成功",
                            &format!("已成功选上课程: {} {} {}班", c.name, c.teacher, c.class_id),
                        )
                        .await;

                        discards.push(cidx);
                        continue;
                    }

                    println!(
                        "{D}[{D:#}{}{D}/{D:#}{}{D}]{D:#} 查询课程 {B}{} {} {}班{B:#}...",
                        cidx + 1,
                        count,
                        c.name,
                        c.teacher,
                        c.class_id
                    );
                    // 找不到或查询出错时只跳过这一门，继续查其它课程
                    let (data, full) = match query_course(w, total, |p| sy.get_supplements(p)).await
                    {
                        Ok(Some(found)) => found,
                        Ok(None) => {
                            log::warn!(
                                "课程 {} {} {}班 在补退选列表中未找到，跳过",
                                c.name,
                                c.teacher,
                                c.class_id
                            );
                            missing.push(format!("{} - {} - {}", c.name, c.teacher, c.class_id));
                            continue;
                        }
                        Err(e) => {
                            log::warn!(
                                "课程 {} {} {}班 查询失败，跳过: {e:#}",
                                c.name,
                                c.teacher,
                                c.class_id
                            );
                            query_err.get_or_insert(e);
                            continue;
                        }
                    };
                    found_any = true;

                    if !full {
                        println!("{GR}有名额，正在尝试选课...{GR:#}");
                        sy.elect(&data, ttshitu.username.clone(), ttshitu.password.clone())
                            .await?;
                    }
                }
                if !found_any && (query_err.is_some() || !missing.is_empty()) {
                    // 连续几轮都找不到就会退出，所以接下来每轮都查遍所有页
                    items.iter_mut().for_each(|w| w.misses = 0);
                    return Err(
                        query_err.unwrap_or_else(|| CourseNotFound(missing.join("、")).into())
                    );
                }
                anyhow::Ok(())
            }
            .await;

            // 即使本轮中途出错，也移除已选上的课程，避免重新登录后重复通知
            discards.sort();
            discards.dedup();
            discards.reverse();
            for i in discards {
                items.remove(i);
            }
            r?;
            *rounds += 1;

            if !items.is_empty() {
                println!("{D}等待 {interval} 秒后继续...{D:#}");
                compio::time::sleep(std::time::Duration::from_secs(interval)).await;
            }
        }
        Ok(())
    }

    let mut items: Vec<_> = items
        .into_iter()
        .map(|course| WatchedCourse { course, misses: 0 })
        .collect();
    let mut rounds = 0;
    // 连续的「重试也不会好转」的错误次数，与连续的暂时性错误次数
    let mut failures = 0;
    let mut transient_streak = 0;
    loop {
        let rounds_before = rounds;
        let (err, title, body) = match sy_ctor().await {
            Ok(sy) => {
                match run_loop(&sy, interval, ttshitu, bark_cfg, &mut items, &mut rounds).await {
                    Ok(()) => {
                        println!("{GR}所有课程均已选上，自动选课结束{GR:#}");
                        notify(bark_cfg, "PKU3B 自动选课结束", "所有课程均已选上").await;
                        return Ok(());
                    }
                    Err(e) => {
                        log::error!("自动选课循环异常: {e}");
                        let body = format!("选课循环出现异常，正在重新登录: {e}");
                        (e, "PKU3B 选课循环中断", body)
                    }
                }
            }
            Err(e) => {
                log::error!("登录选课网失败: {e:#}");
                let body = format!("登录选课网失败，正在重试: {e:#}");
                (e, "PKU3B 选课登录失败", body)
            }
        };

        if rounds > rounds_before {
            failures = 0;
            transient_streak = 0;
        }
        let delay = if is_rate_limited(&err) {
            RATE_LIMIT_DELAY
        } else if is_persistent_error(&err) {
            failures += 1;
            if failures >= MAX_CONSECUTIVE_FAILURES {
                let msg = format!("连续 {failures} 次出错，自动选课已退出");
                notify(bark_cfg, "PKU3B 自动选课退出", &format!("{msg}: {err}")).await;
                return Err(err.context(msg));
            }
            interval
        } else {
            // 断网、超时等暂时性错误不计入退出次数，逐次延长等待
            transient_streak += 1;
            retry_delay(interval, transient_streak)
        };

        notify(bark_cfg, title, &body).await;
        log::warn!("正在重新登录...");
        println!("{D}等待 {delay} 秒后继续...{D:#}");
        compio::time::sleep(std::time::Duration::from_secs(delay)).await;
    }
}

#[cfg(all(test, feature = "autoelect"))]
mod tests {
    use super::*;
    use crate::api::syllabus::SyllabusBaseCourseData;

    fn iaaa_error(code: &str) -> anyhow::Error {
        anyhow::Error::new(crate::api::low_level::iaaa::OAuthLoginError {
            code: code.into(),
            msg: String::new(),
        })
        .context("login to syllabus")
    }

    fn listed(name: &str, page_id: usize, status: &str) -> SyllabusSupplementCourseData {
        SyllabusSupplementCourseData {
            base: SyllabusBaseCourseData {
                name: name.into(),
                category: String::new(),
                score: String::new(),
                hours_per_week: String::new(),
                teacher: String::new(),
                class_id: "1".into(),
                department: String::new(),
                classroom: String::new(),
                custom_n_or_np: String::new(),
                status: status.into(),
            },
            supplement_url: String::new(),
            page_id,
        }
    }

    /// 在 `pages`（每页若干课程名）中查找课程 `name`，返回所在页与依次请求过的页
    async fn find_in(
        pages: &[&[&str]],
        name: &str,
        page_id: usize,
        scan_all: bool,
    ) -> (Option<usize>, Vec<usize>) {
        let course = config::SupplementCourseConfig {
            page_id,
            name: name.into(),
            teacher: String::new(),
            class_id: "1".into(),
        };
        let fetched = std::cell::RefCell::new(Vec::new());
        let found = find_course(&course, pages.len(), scan_all, |page| {
            fetched.borrow_mut().push(page);
            let data = pages[page].iter().map(|n| listed(n, page, "")).collect();
            async move { Ok(data) }
        })
        .await
        .unwrap();
        (found.map(|d| d.page_id), fetched.into_inner())
    }

    #[compio::test]
    async fn find_course_follows_a_course_that_moved_to_another_page() {
        let pages: &[&[&str]] = &[&["A", "B"], &["C"], &["D"]];
        // 还在原来的页：只请求一页
        assert_eq!(find_in(pages, "C", 1, true).await, (Some(1), vec![1]));
        // 换到了别的页
        assert_eq!(find_in(pages, "B", 1, true).await, (Some(0), vec![1, 0]));
        // 列表变短，原来的页已经不存在
        assert_eq!(find_in(pages, "D", 3, true).await, (Some(2), vec![0, 1, 2]));
    }

    #[compio::test]
    async fn find_course_scans_other_pages_only_when_asked() {
        let pages: &[&[&str]] = &[&["A", "B"], &["C"]];
        assert_eq!(find_in(pages, "B", 1, false).await, (None, vec![1]));
        assert_eq!(find_in(pages, "X", 1, true).await, (None, vec![1, 0]));
    }

    #[compio::test]
    async fn query_course_reports_what_it_cannot_read() {
        let mut w = WatchedCourse {
            course: config::SupplementCourseConfig {
                page_id: 0,
                name: "A".into(),
                teacher: String::new(),
                class_id: "1".into(),
            },
            misses: 0,
        };
        // 名额那一栏认不出来
        let unreadable = |_| async { Ok(vec![listed("A", 0, "暂停")]) };
        assert!(query_course(&mut w, 1, unreadable).await.is_err());

        // 不在原来那页，查其它页时有一页打不开
        let broken = |page| async move {
            anyhow::ensure!(page == 0, "status not success");
            Ok(Vec::new())
        };
        assert!(query_course(&mut w, 2, broken).await.is_err());
        // 下一轮不再查所有页，只报告没找到
        assert!(query_course(&mut w, 2, broken).await.unwrap().is_none());

        // 换到了后面的页，中间有一页打不开：跳过那一页接着查
        let fetched = std::cell::RefCell::new(Vec::new());
        let broken = |bad: &'static [usize]| {
            let fetched = &fetched;
            move |page| async move {
                fetched.borrow_mut().push(page);
                anyhow::ensure!(!bad.contains(&page), "status not success");
                Ok(vec![listed(["B", "C", "D", "A"][page], page, "30/29")])
            }
        };
        w.misses = 0;
        let found = query_course(&mut w, 4, broken(&[1])).await.unwrap();
        assert_eq!(found.map(|(data, _)| data.page_id), Some(3));
        // 不止一页打不开，多半是断网或登录失效，不再往下查
        (w.misses, w.course.page_id) = (0, 0);
        fetched.borrow_mut().clear();
        assert!(query_course(&mut w, 4, broken(&[1, 2])).await.is_err());
        assert_eq!(*fetched.borrow(), [0, 1, 2]);

        let moved = |page| async move { Ok(vec![listed(["B", "A"][page], page, "30/29")]) };
        w.misses = 0;
        let (data, full) = query_course(&mut w, 2, moved).await.unwrap().unwrap();
        assert_eq!((data.page_id, full), (1, false));
        assert_eq!((w.course.page_id, w.misses), (1, 0));
    }

    #[test]
    fn rate_limit_is_waited_out_instead_of_counted() {
        let e = iaaa_error("E21");
        assert!(is_rate_limited(&e));
        assert!(!is_persistent_error(&e));
    }

    #[test]
    fn persistent_errors_are_recognized_through_context() {
        let iaaa = iaaa_error("E01");
        assert!(is_persistent_error(&iaaa));
        assert!(!is_rate_limited(&iaaa));

        let not_found = anyhow::Error::new(CourseNotFound("课程".into())).context("round");
        assert!(is_persistent_error(&not_found));

        let captcha = anyhow::Error::new(crate::api::syllabus::CaptchaRetriesExhausted);
        assert!(is_persistent_error(&captcha));

        let tt = anyhow::Error::new(crate::ttshitu::ApiError("余额不足".into()));
        assert!(is_persistent_error(&tt));
    }

    #[test]
    fn other_errors_are_transient() {
        let io = anyhow::Error::new(std::io::Error::from(std::io::ErrorKind::TimedOut))
            .context("fetch supplements");
        assert!(!is_persistent_error(&io));
        assert!(!is_persistent_error(&anyhow::anyhow!("error status 502")));
    }

    #[test]
    fn retry_delay_doubles_up_to_cap() {
        assert_eq!(retry_delay(15, 1), 15);
        assert_eq!(retry_delay(15, 2), 30);
        assert_eq!(retry_delay(15, 5), 240);
        assert_eq!(retry_delay(15, 6), MAX_RETRY_DELAY);
        assert_eq!(retry_delay(15, 100), MAX_RETRY_DELAY);
        // 间隔本身超过上限时按间隔等待
        assert_eq!(retry_delay(600, 3), 600);
    }
}
