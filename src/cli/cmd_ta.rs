use super::*;

use crate::api::blackboard::{AttemptRecord, Blackboard, CourseGroup, CourseMembership};
use anyhow::Context as _;
use compio::fs;
use std::collections::{HashMap, HashSet};
use std::io::Write as _;

#[derive(clap::Args)]
pub struct CommandTa {
    #[command(subcommand)]
    command: TaCommands,
}

#[derive(Subcommand)]
enum TaCommands {
    /// 作业查看/下载
    Hw {
        #[command(subcommand)]
        command: TaHwCommands,
    },
    /// 批改组查看
    Group {
        #[command(subcommand)]
        command: TaGroupCommands,
    },
}

#[derive(Subcommand)]
enum TaHwCommands {
    /// 列出作业（含未评分数）
    Ls {
        #[arg(short, long, default_value = "false")]
        force: bool,
        #[arg(long, default_value = "false")]
        all_term: bool,
        #[arg(long, default_value = "")]
        otp_code: String,
        /// 按批改组筛选统计
        #[arg(short, long)]
        group: Option<usize>,
        /// 课程 ID（如 _98207_1），不填则交互选择
        #[arg(short = 'c', long)]
        course: Option<String>,
    },
    /// 登分（给作业打分）
    Grade {
        /// 作业编号（不填则交互选择）
        #[arg(short = 'i', long = "id")]
        id: Option<usize>,
        #[arg(short, long, default_value = "false")]
        force: bool,
        #[arg(long, default_value = "")]
        otp_code: String,
        #[arg(short, long)]
        group: Option<usize>,
        /// 只给指定学生登分（学号或内部 ID，如 2100012345、_170599_1），不带 -S 时询问分数
        #[arg(short = 's', long, value_name = "STUDENT")]
        student: Option<String>,
        /// 分数（不带 -s 时给全组未评分批量登分）
        #[arg(short = 'S', long, value_name = "SCORE", allow_hyphen_values = true)]
        score: Option<f64>,
        /// 跳过确认（改分、超过满分、批量登分）
        #[arg(short = 'y', long, default_value = "false")]
        yes: bool,
        /// 课程 ID（如 _98207_1），不填则交互选择
        #[arg(short = 'c', long)]
        course: Option<String>,
    },
    /// 下载作业提交文件
    Down {
        /// 作业编号（不填则交互选择）
        #[arg(short = 'i', long = "id")]
        id: Option<usize>,
        #[arg(short, long, default_value = "false")]
        force: bool,
        #[arg(long, default_value = "false")]
        all_term: bool,
        #[arg(long, default_value = "")]
        otp_code: String,
        /// 批改组编号（-s 覆盖此选项）
        #[arg(short, long)]
        group: Option<usize>,
        /// 只下载指定学生的提交文件（覆盖 -g），可填学号或内部 ID（如 _170599_1）
        #[arg(short = 's', long, value_name = "STUDENT")]
        student: Option<String>,
        /// 下载全部（含已评分），默认仅未评分
        #[arg(short = 'a', long, default_value = "false")]
        all: bool,
        /// 下载所有作业的未评分提交（不弹出选择）
        #[arg(long, default_value = "false")]
        all_hw: bool,
        /// 下载到该目录下的 <作业名> 文件夹中 [默认: ~/Downloads]
        #[arg(short, long)]
        dir: Option<std::path::PathBuf>,
        /// 不按学生分文件夹，所有文件直接放在作业文件夹里
        #[arg(long, default_value = "false")]
        no_rename: bool,
        /// 下载全部尝试（默认只取最新一次）
        #[arg(short = 'A', long, default_value = "false")]
        all_attempts: bool,
        /// 课程 ID（如 _98207_1），不填则交互选择
        #[arg(short = 'c', long)]
        course: Option<String>,
    },
}

#[derive(Subcommand)]
enum TaGroupCommands {
    /// 列出批改组
    Ls {
        #[arg(short, long, default_value = "false")]
        force: bool,
        #[arg(long, default_value = "")]
        otp_code: String,
        /// 课程 ID（如 _98207_1），不填则交互选择
        #[arg(short = 'c', long)]
        course: Option<String>,
    },
    /// 查看组成员
    Show {
        id: usize,
        #[arg(short, long, default_value = "false")]
        force: bool,
        #[arg(long, default_value = "")]
        otp_code: String,
        /// 课程 ID（如 _98207_1），不填则交互选择
        #[arg(short = 'c', long)]
        course: Option<String>,
    },
}

pub async fn run(cmd: CommandTa, ctx: &CommandCtx<'_>) -> anyhow::Result<()> {
    match cmd.command {
        TaCommands::Hw { command } => match command {
            TaHwCommands::Ls {
                force,
                all_term,
                otp_code,
                group,
                course,
            } => ta_hw_ls(ctx, force, all_term, otp_code, group, course).await?,
            TaHwCommands::Grade {
                id,
                force,
                otp_code,
                group,
                student,
                score,
                yes,
                course,
            } => ta_grade(ctx, id, force, otp_code, group, student, score, yes, course).await?,
            TaHwCommands::Down {
                id,
                force,
                all_term,
                otp_code,
                group,
                student,
                all,
                all_hw,
                dir,
                no_rename,
                all_attempts,
                course,
            } => {
                ta_hw_down(
                    ctx,
                    id,
                    force,
                    all_term,
                    otp_code,
                    group,
                    student,
                    all,
                    all_hw,
                    dir,
                    no_rename,
                    all_attempts,
                    course,
                )
                .await?
            }
        },
        TaCommands::Group { command } => match command {
            TaGroupCommands::Ls {
                force,
                otp_code,
                course,
            } => ta_group_ls(ctx, force, otp_code, course).await?,
            TaGroupCommands::Show {
                id,
                force,
                otp_code,
                course,
            } => ta_group_show(ctx, id, force, otp_code, course).await?,
        },
    }
    Ok(())
}

// ── Group commands ──

async fn ta_group_ls(
    ctx: &CommandCtx<'_>,
    force: bool,
    otp_code: String,
    course: Option<String>,
) -> anyhow::Result<()> {
    let (b, sp) = load_blackboard(ctx, otp_code, force).await?;

    sp.set_message("fetching courses...");
    let user_id = b.user_info_id().await?;
    let ta_courses = b.get_ta_courses(&user_id).await?;
    let course_id = select_course(&ta_courses, course)?;

    sp.set_message("fetching groups...");
    let groups = b.get_course_groups(&course_id).await?;

    let sub_groups: Vec<&CourseGroup> = groups.iter().filter(|g| !g.is_group_set).collect();

    sp.finish_with_message("done.");

    let mut outbuf = Vec::new();
    writeln!(outbuf, "{D}>{D:#} {B}批改组列表{B:#} {D}<{D:#}\n")?;

    if sub_groups.is_empty() {
        writeln!(outbuf, "  未找到批改组")?;
    } else {
        for (i, g) in sub_groups.iter().enumerate() {
            let count = b
                .get_group_users(&course_id, &g.id)
                .await
                .map(|u| u.len())
                .unwrap_or(0);
            writeln!(
                outbuf,
                "  {B}{}{B:#}  {}  {D}({}人){D:#}",
                i + 1,
                g.name,
                count
            )?;
        }
    }

    buf_try!(@try fs::stdout().write_all(outbuf).await);
    Ok(())
}

async fn ta_group_show(
    ctx: &CommandCtx<'_>,
    id: usize,
    force: bool,
    otp_code: String,
    course: Option<String>,
) -> anyhow::Result<()> {
    let (b, sp) = load_blackboard(ctx, otp_code, force).await?;

    sp.set_message("fetching courses...");
    let user_id = b.user_info_id().await?;
    let ta_courses = b.get_ta_courses(&user_id).await?;
    let course_id = select_course(&ta_courses, course)?;

    sp.set_message("fetching groups...");
    let groups = b.get_course_groups(&course_id).await?;
    let sub_groups: Vec<&CourseGroup> = groups.iter().filter(|g| !g.is_group_set).collect();

    let group = sub_groups
        .get(id.wrapping_sub(1))
        .context("invalid group index")?;

    let members = b.get_group_users(&course_id, &group.id).await?;

    sp.set_message("fetching member names...");
    let mut entries = Vec::new();
    for uid in &members {
        match b.get_user_name(uid).await {
            Ok(name) => entries.push((uid.clone(), name)),
            Err(_) => entries.push((uid.clone(), "?".to_string())),
        }
    }

    sp.finish_with_message("done.");

    let mut outbuf = Vec::new();
    writeln!(
        outbuf,
        "{D}>{D:#} {B}{}{B:#} {D}({}人)<{D:#}\n",
        group.name,
        members.len()
    )?;

    for (i, (uid, name)) in entries.iter().enumerate() {
        writeln!(outbuf, "  {B}{}{B:#}  {}  {D}{}{D:#}", i + 1, name, uid)?;
    }

    buf_try!(@try fs::stdout().write_all(outbuf).await);
    Ok(())
}

// ── HW commands ──

struct HwItem {
    name: String,
    needs_grading: usize,
    total: usize,
}

async fn ta_hw_ls(
    ctx: &CommandCtx<'_>,
    force: bool,
    _all_term: bool,
    otp_code: String,
    group_idx: Option<usize>,
    course: Option<String>,
) -> anyhow::Result<()> {
    let (b, sp) = load_blackboard(ctx, otp_code, force).await?;

    sp.set_message("fetching courses...");
    let user_id = b.user_info_id().await?;
    let ta_courses = b.get_ta_courses(&user_id).await?;
    let course_id = select_course(&ta_courses, course)?;

    let group_users: Option<std::collections::HashSet<String>> = if let Some(gid) = group_idx {
        let groups = b.get_course_groups(&course_id).await?;
        let sub_groups: Vec<&CourseGroup> = groups.iter().filter(|g| !g.is_group_set).collect();
        let group = sub_groups
            .get(gid.wrapping_sub(1))
            .context("invalid group index")?;
        let members = b.get_group_users(&course_id, &group.id).await?;
        Some(members.into_iter().collect())
    } else {
        None
    };

    sp.set_message("fetching assignments...");
    let detail = b.course_detail(&course_id).await?;
    let columns = detail.gradebook_columns().await?;

    let mut hw_items = Vec::new();
    let mut total_ungraded = 0usize;

    for col in &columns {
        let Some(grading) = &col.grading else {
            continue;
        };
        if grading.grading_type != "Attempts" {
            continue;
        }

        let attempts = match detail.get_attempts(&col.id).await {
            Ok(a) => a,
            Err(e) => {
                log::warn!("failed to fetch attempts for {}: {e:#}", col.name);
                continue;
            }
        };

        // Users who actually submitted (have at least one attempt)
        let submitted: std::collections::HashSet<String> =
            attempts.iter().map(|a| a.user_id.clone()).collect();

        let grade_data = match detail.gradedata(&col.id).await {
            Ok(a) => a,
            Err(e) => {
                log::warn!("failed to fetch grade data for {}: {e:#}", col.name);
                continue;
            }
        };

        // Filter: in group AND has submitted AND (NeedsGrading + not exempt)
        let items: Vec<_> = if let Some(ref group_set) = group_users {
            grade_data
                .into_iter()
                .filter(|g| group_set.contains(&g.user_id) && submitted.contains(&g.user_id))
                .collect()
        } else {
            grade_data
                .into_iter()
                .filter(|g| submitted.contains(&g.user_id))
                .collect()
        };

        let needs_grading = items
            .iter()
            .filter(|g| g.status.as_deref() == Some("NeedsGrading") && !g.exempt)
            .count();
        total_ungraded += needs_grading;

        hw_items.push(HwItem {
            name: col.name.clone(),
            needs_grading,
            total: items.len(),
        });
    }

    sp.finish_with_message("done.");

    let mut outbuf = Vec::new();
    writeln!(outbuf, "{D}>{D:#} {B}作业列表{B:#} {D}<{D:#}\n")?;

    let name_max = hw_items
        .iter()
        .map(|h| h.name.chars().count())
        .max()
        .unwrap_or(20);
    for (i, hw) in hw_items.iter().enumerate() {
        let pad = " ".repeat(name_max.saturating_sub(hw.name.chars().count()));
        write!(outbuf, "  {B}{}{B:#}  {}{pad}  ", i + 1, hw.name)?;
        if hw.needs_grading > 0 {
            writeln!(
                outbuf,
                "{D}total:{} {RD}[未评: {}]{D:#}",
                hw.total, hw.needs_grading
            )?;
        } else {
            writeln!(outbuf, "{D}total:{}{D:#}", hw.total)?;
        }
    }

    writeln!(outbuf, "\n{D}合计: {RD}{} 项未评分{D:#}", total_ungraded)?;

    buf_try!(@try fs::stdout().write_all(outbuf).await);
    Ok(())
}

async fn ta_hw_down(
    ctx: &CommandCtx<'_>,
    hw_id: Option<usize>,
    force: bool,
    _all_term: bool,
    otp_code: String,
    group_idx: Option<usize>,
    student: Option<String>,
    all: bool,
    all_hw: bool,
    dir: Option<std::path::PathBuf>,
    no_rename: bool,
    all_attempts: bool,
    course: Option<String>,
) -> anyhow::Result<()> {
    let (b, sp) = load_blackboard(ctx, otp_code, force).await?;

    sp.set_message("fetching courses...");
    let user_id = b.user_info_id().await?;
    let ta_courses = b.get_ta_courses(&user_id).await?;
    let course_id = select_course(&ta_courses, course)?;

    // Resolve group (skipped when -s is given without -g)
    sp.set_message("fetching groups...");
    let groups = b.get_course_groups(&course_id).await?;
    let sub_groups: Vec<&CourseGroup> = groups.iter().filter(|g| !g.is_group_set).collect();
    let group_name: String;
    let group_members: std::collections::HashSet<String>;
    if student.is_some() && group_idx.is_none() {
        group_name = student.clone().unwrap();
        group_members = std::collections::HashSet::new();
    } else {
        let group = resolve_group(&sub_groups, group_idx)?;
        group_name = group.name.clone();
        sp.set_message(format!("fetching members of {}...", group_name));
        group_members = b
            .get_group_users(&course_id, &group.id)
            .await?
            .into_iter()
            .collect()
    };

    let student = match student {
        Some(s) => Some(resolve_student(&b, &s).await?),
        None => None,
    };

    // Resolve assignment
    let detail = b.course_detail(&course_id).await?;
    let columns = detail.gradebook_columns().await?;
    let hw_cols = filter_hw_columns(&columns);

    if hw_cols.is_empty() {
        anyhow::bail!("no assignment columns found");
    }

    // Get membership map (shared across all HWs)
    sp.set_message("fetching membership data...");
    let memberships = b.get_course_memberships(&course_id).await?;
    let membership_map: std::collections::HashMap<String, &CourseMembership> =
        memberships.iter().map(|m| (m.user_id.clone(), m)).collect();

    // When all_hw, iterate all assignments
    let target_hw: Vec<&crate::api::blackboard::GradebookColumn> = if all_hw {
        sp.finish_and_clear();
        let confirmed = inquire::Confirm::new(&format!(
            "确认下载 {B}全部 {hw_count} 个{B:#} 作业的未评分提交？",
            hw_count = hw_cols.len()
        ))
        .with_default(false)
        .prompt()?;
        if !confirmed {
            return Ok(());
        }
        hw_cols.to_vec()
    } else {
        vec![resolve_hw(&hw_cols, hw_id)?]
    };

    let root = dir.unwrap_or_else(|| {
        dirs::BaseDirs::new()
            .map(|d| d.home_dir().join("Downloads"))
            .unwrap_or_else(|| std::path::PathBuf::from("."))
    });
    // 内部 ID -> 学生文件夹名
    let mut student_dirs = HashMap::<String, String>::new();

    let mp = pbar::new_spinner_on(ctx.multi);
    sp.finish_and_clear();

    let mut total_failed = 0;
    for hw_col in target_hw {
        log::info!("fetching submissions for {}...", hw_col.name);
        let mut attempts = match detail.get_attempts(&hw_col.id).await {
            Ok(attempts) => attempts,
            // 接着下载其它作业
            Err(e) => {
                log::error!("{}: {e:#}", hw_col.name);
                total_failed += 1;
                continue;
            }
        };
        // 在筛选之前编号，这样同一次尝试每次都下载到同一个文件夹
        let attempt_no = number_attempts(&attempts);
        let hw_dir = root.join(crate::filename::sanitize(&hw_col.name));

        // Filter: student (-s) overrides group
        if let Some(ref sid) = student {
            attempts.retain(|a| &a.user_id == sid);
        } else {
            attempts.retain(|a| group_members.contains(&a.user_id));
        }

        // Default to ungraded only; use -a to include already-graded submissions
        if !all {
            attempts.retain(|a| a.status.as_deref() == Some("NeedsGrading") && !a.exempt);
        }

        if attempts.is_empty() {
            log::info!("{}: no matching submissions, skip", hw_col.name);
            continue;
        }

        // Deduplicate: keep only latest per user if configured
        if !all_attempts {
            attempts.sort_by(|a, b| b.attempt_date.cmp(&a.attempt_date));
            let mut seen = std::collections::HashSet::new();
            attempts.retain(|a| seen.insert(a.user_id.clone()));
        }

        let total = attempts.len();

        writeln!(
            std::io::stdout(),
            "{D}>{D:#} {B}下载 {}{B:#} - {}{D} {total} submissions{D:#}",
            group_name,
            hw_col.name,
        )?;

        let (mut downloaded, mut skipped, mut failed) = (0usize, 0usize, 0usize);
        for (i, attempt) in attempts.iter().enumerate() {
            mp.set_message(format!(
                "[{}/{}] processing {}...",
                i + 1,
                total,
                attempt.user_id
            ));

            let membership = match membership_map.get(&attempt.user_id) {
                Some(m) => m,
                None => {
                    log::warn!("no membership for user {}", attempt.user_id);
                    failed += 1;
                    continue;
                }
            };

            let file_ids = match b
                .get_attempt_file_ids(&attempt.id, &course_id, &hw_col.id, &membership.id)
                .await
            {
                Ok(ids) => ids,
                Err(e) => {
                    log::error!("failed to list files of {}: {e:#}", attempt.user_id);
                    failed += 1;
                    continue;
                }
            };
            if file_ids.is_empty() {
                log::warn!("{}: 没有找到提交文件", attempt.user_id);
                continue;
            }

            let mut dest_dir = hw_dir.clone();
            if !no_rename {
                if !student_dirs.contains_key(&attempt.user_id) {
                    let name = fetch_student_dir_name(&b, &attempt.user_id).await;
                    student_dirs.insert(attempt.user_id.clone(), name);
                }
                dest_dir.push(&student_dirs[&attempt.user_id]);
                if all_attempts {
                    dest_dir.push(format!("第{}次", attempt_no[&attempt.id]));
                }
            }

            for file_id in &file_ids {
                match download_attempt_file(&b, file_id, attempt, &course_id, &dest_dir).await {
                    Ok(true) => {
                        downloaded += 1;
                        log::info!("downloaded {file_id} of {}", attempt.user_id);
                    }
                    Ok(false) => skipped += 1,
                    Err(e) => {
                        failed += 1;
                        log::error!("download failed for {}: {e:#}", attempt.user_id);
                    }
                }

                // Rate limit
                compio::time::sleep(std::time::Duration::from_secs(1)).await;
            }
        }

        let mut summary = format!("下载完成: {downloaded} 个文件");
        if skipped > 0 {
            summary += &format!("，跳过 {skipped} 个已下载的");
        }
        if failed > 0 {
            summary += &format!("，{failed} 个失败");
            total_failed += failed;
        }
        writeln!(
            std::io::stdout(),
            "{D}>{D:#} {GR}{summary}{GR:#} {D}{}{D:#}",
            hw_dir.display()
        )?;
    }

    anyhow::ensure!(
        total_failed == 0,
        "有 {total_failed} 个没下载成功，可以重新运行，已下载的会跳过"
    );
    Ok(())
}

async fn ta_grade(
    ctx: &CommandCtx<'_>,
    hw_id: Option<usize>,
    force: bool,
    otp_code: String,
    group_idx: Option<usize>,
    student: Option<String>,
    score_arg: Option<f64>,
    yes: bool,
    course: Option<String>,
) -> anyhow::Result<()> {
    let (b, sp) = load_blackboard(ctx, otp_code, force).await?;
    sp.set_message("fetching courses...");
    let user_id = b.user_info_id().await?;
    let ta_courses = b.get_ta_courses(&user_id).await?;
    let course_id = select_course(&ta_courses, course)?;

    // Resolve HW
    let detail = b.course_detail(&course_id).await?;
    let columns = detail.gradebook_columns().await?;
    let hw_cols = filter_hw_columns(&columns);
    let hw_col = resolve_hw(&hw_cols, hw_id)?;
    let possible = hw_col.score.as_ref().map(|s| s.possible).unwrap_or(100.0);

    sp.set_message(format!("fetching grading data for {}...", hw_col.name));
    let data = b
        .load_reconcile_data(&course_id, &hw_col.id)
        .await
        .context("fetch reconcile data")?;

    // Direct grading mode: -s <student> — no group needed
    if let Some(s) = &student {
        let sid = resolve_student(&b, s).await?;
        let attempts: Vec<&ReconcileAttempt> = data
            .attempts
            .iter()
            .filter(|a| a.student_user_id == sid)
            .collect();
        // 全部已评分时才需要提交时间来判断哪次是最新的
        let records = if attempts.iter().any(|a| is_ungraded(a)) {
            Vec::new()
        } else {
            sp.set_message(format!("fetching attempts for {s}..."));
            detail
                .get_attempts(&hw_col.id)
                .await
                .context("fetch attempts")?
        };
        let targets =
            plan_grade(&attempts, &records).with_context(|| format!("{s} 在这个作业里没有提交"))?;
        let (target_ids, regrade, old_score) = match targets {
            GradeTargets::Ungraded(list) => (list, false, None),
            GradeTargets::Regrade(a) => (vec![a], true, current_score(a)),
        };
        let name = b.get_user_name(&sid).await.unwrap_or_else(|_| sid.clone());

        let (score_val, over_max) = match score_arg {
            Some(s) => (s, validate_score(s, possible)?),
            None => {
                let prompt = match (old_score, target_ids.len()) {
                    (Some(old), _) => format!("{name} (当前: {old}，满分 {possible:.0}):"),
                    (None, n) if n > 1 => {
                        format!("{name} (未评分 {n} 次，满分 {possible:.0}):")
                    }
                    (None, _) => format!("{name} (满分 {possible:.0}):"),
                };
                sp.finish_and_clear();
                match prompt_score(&prompt, possible, false)? {
                    ScoreChoice::Score { score, over_max } => (score, over_max),
                    ScoreChoice::Skip | ScoreChoice::Exit => return Ok(()),
                }
            }
        };

        if over_max {
            log::warn!("{score_val} 超过满分 {possible:.0}");
        }
        if regrade || over_max {
            sp.finish_and_clear();
            let over = if over_max {
                format!("（超过满分 {possible:.0}）")
            } else {
                String::new()
            };
            let msg = if regrade {
                match old_score {
                    Some(old) => format!(
                        "{name} 当前分数 {old}，确认改为 {score_val}？只改最新一次尝试{over}"
                    ),
                    None => {
                        format!("{name} 已经评过分，确认改为 {score_val}？只改最新一次尝试{over}")
                    }
                }
            } else {
                format!("{name} 的分数 {score_val} 超过满分 {possible:.0}，确认登分？")
            };
            if !confirm(&msg, yes)? {
                println!("已取消");
                return Ok(());
            }
        }

        sp.set_message("grading...");
        let nonce = b
            .get_reconcile_nonce(&course_id, &hw_col.id)
            .await
            .context("get nonce")?;
        for a in &target_ids {
            b.save_grade(
                &a.attempt_id,
                &hw_col.id,
                score_val,
                &course_id,
                &nonce,
                None,
            )
            .await?;
        }
        let msg = match (regrade, old_score) {
            (true, Some(old)) => {
                format!("  {GR}✓{GR:#} {name}: {old} -> {score_val}  ({D}改分{D:#})")
            }
            _ => format!(
                "  {GR}✓{GR:#} {name} = {score_val}  ({D}{} attempts{D:#})",
                target_ids.len()
            ),
        };
        sp.finish_with_message(msg);
        return Ok(());
    }

    // Resolve group
    let groups = b.get_course_groups(&course_id).await?;
    let sub_groups: Vec<&CourseGroup> = groups.iter().filter(|g| !g.is_group_set).collect();
    let group = resolve_group(&sub_groups, group_idx)?;

    // Get group members
    let group_members: HashSet<String> = b
        .get_group_users(&course_id, &group.id)
        .await?
        .into_iter()
        .collect();
    let students = pending_by_student(&data.attempts, &group_members);

    if students.is_empty() {
        sp.finish_with_message("all submissions are already graded!");
        return Ok(());
    }

    // Batch grading mode: -S <score> without -s — grade all pending
    if let Some(score_val) = score_arg {
        let over_max = validate_score(score_val, possible)?;
        if over_max {
            log::warn!("{score_val} 超过满分 {possible:.0}");
        }
        let people = students.len();
        let total: usize = students.iter().map(|(_, list)| list.len()).sum();
        sp.finish_and_clear();
        let times = if total > people {
            format!("（{total} 次未评分）")
        } else {
            String::new()
        };
        let over = if over_max {
            format!("（超过满分 {possible:.0}）")
        } else {
            String::new()
        };
        let msg = format!(
            "确认给 {B}{}{B:#} 全组 {people} 人{times}打 {RD}{score_val}{RD:#} 分？{over}",
            group.name
        );
        if !confirm(&msg, yes)? {
            println!("已取消");
            return Ok(());
        }
        sp.set_message("preparing grading session...");
        let nonce = b
            .get_reconcile_nonce(&course_id, &hw_col.id)
            .await
            .context("get nonce")?;
        sp.set_message("batch grading...");
        let mut graded = 0usize;
        for (_, list) in &students {
            for a in list {
                b.save_grade(
                    &a.attempt_id,
                    &hw_col.id,
                    score_val,
                    &course_id,
                    &nonce,
                    None,
                )
                .await?;
                graded += 1;
                sp.set_message(format!("batch grading [{graded}/{total}]"));
            }
        }
        sp.finish_with_message(format!(
            "  {GR}✓{GR:#} {graded}/{total} graded = {score_val}"
        ));
        return Ok(());
    }

    sp.set_message("preparing grading session...");
    let nonce = b
        .get_reconcile_nonce(&course_id, &hw_col.id)
        .await
        .context("get nonce")?;
    sp.finish_and_clear();

    let mp = pbar::new_spinner_on(ctx.multi);
    let mut graded = 0usize;
    let total_students = students.len();
    let total_attempts: usize = students.iter().map(|(_, list)| list.len()).sum();

    'students: for (i, (sid, attempts)) in students.iter().enumerate() {
        let name = b
            .get_user_name(sid)
            .await
            .unwrap_or_else(|_| sid.to_string());
        let n = attempts.len();
        let prompt = format!(
            "[{}/{}] {} (未评分 {n} 次，满分 {:.0}):",
            i + 1,
            total_students,
            name,
            possible
        );

        let score = loop {
            match prompt_score(&prompt, possible, true)? {
                ScoreChoice::Skip => continue 'students,
                ScoreChoice::Exit => break 'students,
                ScoreChoice::Score { score, over_max } => {
                    if over_max {
                        println!("  {RD}注意: {score} 超过满分 {possible:.0}{RD:#}");
                        if !confirm(&format!("确认给 {name} 登 {score} 分？"), yes)? {
                            continue;
                        }
                    }
                    break score;
                }
            }
        };

        let feedback_prompt = format!(
            "[{}/{}] {} 评语（可选，回车跳过）:",
            i + 1,
            total_students,
            name
        );
        let feedback: String = inquire::Text::new(&feedback_prompt)
            .with_help_message("输入评语，回车跳过")
            .prompt()?;
        let feedback_opt = if feedback.trim().is_empty() {
            None
        } else {
            Some(feedback.trim().to_owned())
        };

        mp.set_message(format!(
            "[{}/{}] saving grade {}={}...",
            i + 1,
            total_students,
            name,
            score
        ));

        let mut saved = 0usize;
        for a in attempts {
            match b
                .save_grade(
                    &a.attempt_id,
                    &hw_col.id,
                    score,
                    &course_id,
                    &nonce,
                    feedback_opt.as_deref(),
                )
                .await
            {
                Ok(_) => {
                    saved += 1;
                    graded += 1;
                }
                Err(e) => {
                    println!("  {RD}✗ 保存失败: {e:#}{RD:#}");
                }
            }
        }
        if saved > 0 {
            let fb_info = feedback_opt
                .as_ref()
                .map(|f| format!(" [评语: {}]", f))
                .unwrap_or_default();
            let times = if n > 1 {
                format!("（{saved}/{n} 次尝试）")
            } else {
                String::new()
            };
            println!("  {GR}✓ 已保存: {}={}{fb_info}{times}{GR:#}", name, score);
        }
    }

    mp.finish_and_clear();

    writeln!(
        std::io::stdout(),
        "{D}>{D:#} {GR}完成: {graded}/{total_attempts} 个评分已提交{GR:#}{D}<{D:#}"
    )?;

    Ok(())
}

// ── Helpers ──

fn resolve_group<'a>(
    groups: &[&'a CourseGroup],
    idx: Option<usize>,
) -> anyhow::Result<&'a CourseGroup> {
    if groups.is_empty() {
        anyhow::bail!("no groups found in this course");
    }
    if let Some(gid) = idx {
        groups
            .get(gid.wrapping_sub(1))
            .copied()
            .context("invalid group index")
    } else {
        select_group_interactive(groups)
    }
}

fn resolve_hw<'a>(
    hw_cols: &[&'a crate::api::blackboard::GradebookColumn],
    id: Option<usize>,
) -> anyhow::Result<&'a crate::api::blackboard::GradebookColumn> {
    if hw_cols.is_empty() {
        anyhow::bail!("no assignment columns found");
    }
    if let Some(hid) = id {
        hw_cols
            .get(hid.wrapping_sub(1))
            .copied()
            .context("invalid assignment index")
    } else {
        let items: Vec<String> = hw_cols.iter().map(|c| c.name.clone()).collect();
        let selection = inquire::Select::new("选择作业:", items).prompt()?;
        let idx = hw_cols.iter().position(|c| c.name == selection).unwrap();
        Ok(hw_cols[idx])
    }
}

fn select_course(
    enrollments: &[crate::api::blackboard::CourseEnrollment],
    preferred: Option<String>,
) -> anyhow::Result<String> {
    if enrollments.is_empty() {
        anyhow::bail!("no TeachingAssistant courses found (hint: check your account permissions)");
    }
    if enrollments.len() == 1 {
        return Ok(enrollments[0].course_id.clone());
    }
    if let Some(ref cid) = preferred {
        if enrollments.iter().any(|e| e.course_id == *cid) {
            return Ok(cid.clone());
        }
        anyhow::bail!("course '{cid}' not found in your TA enrollments");
    }
    let items: Vec<String> = enrollments
        .iter()
        .map(|e| {
            let name = e.course.as_ref().map(|c| c.name.as_str()).unwrap_or("?");
            let term = e
                .course
                .as_ref()
                .and_then(|c| c.term.as_ref())
                .map(|t| t.name.as_str())
                .unwrap_or("");
            format!("{name}  {term}  ({})", e.course_id)
        })
        .collect();
    let selection = inquire::Select::new("选择课程:", items.clone()).prompt()?;
    // Extract course_id from the selected item
    let idx = items.iter().position(|i| *i == selection).unwrap();
    Ok(enrollments[idx].course_id.clone())
}

fn filter_hw_columns(
    columns: &[crate::api::blackboard::GradebookColumn],
) -> Vec<&crate::api::blackboard::GradebookColumn> {
    columns
        .iter()
        .filter(|c| {
            c.grading
                .as_ref()
                .is_some_and(|g| g.grading_type == "Attempts")
        })
        .collect()
}

fn select_group_interactive<'a>(groups: &[&'a CourseGroup]) -> anyhow::Result<&'a CourseGroup> {
    let items: Vec<String> = groups.iter().map(|g| g.name.clone()).collect();
    let selection = inquire::Select::new("选择批改组:", items).prompt()?;
    let idx = groups.iter().position(|g| g.name == selection).unwrap();
    Ok(groups[idx])
}

/// `-s` 的参数可以是学号或内部 ID，统一转成内部 ID
async fn resolve_student(b: &Blackboard, student: &str) -> anyhow::Result<String> {
    if student.starts_with('_') {
        return Ok(student.to_owned());
    }
    anyhow::ensure!(
        !student.is_empty() && student.chars().all(|c| c.is_ascii_alphanumeric()),
        "'{student}' 不是学号或内部 ID"
    );
    let user = b
        .get_user(&format!("userName:{student}"))
        .await
        .with_context(|| {
            format!("找不到学号为 {student} 的学生，可以改用 `pku3b ta group show` 列出的内部 ID")
        })?;
    Ok(user.id)
}

async fn fetch_student_dir_name(b: &Blackboard, user_id: &str) -> String {
    let user = b
        .get_user(user_id)
        .await
        .inspect_err(|e| log::warn!("failed to fetch user {user_id}: {e:#}"))
        .ok();
    let student_no = user.as_ref().and_then(|u| u.student_no());
    let name = user.as_ref().and_then(|u| u.name());
    let dir = student_dir_name(user_id, student_no, name);
    if student_no.is_none() || name.is_none() {
        log::warn!("取不到 {user_id} 的学号或姓名，文件夹名里改用内部 ID");
    }
    dir
}

/// 学生文件夹名：`学号_姓名`，缺学号或姓名时改用内部 ID
fn student_dir_name(user_id: &str, student_no: Option<&str>, name: Option<&str>) -> String {
    crate::filename::sanitize(&match (student_no, name) {
        (Some(no), Some(name)) => format!("{no}_{name}"),
        (None, Some(name)) => format!("{user_id}_{name}"),
        (_, None) => user_id.to_owned(),
    })
}

/// 每次尝试是该学生的第几次（按提交时间）
fn number_attempts(attempts: &[AttemptRecord]) -> HashMap<String, usize> {
    let mut sorted = attempts.iter().collect::<Vec<_>>();
    sorted.sort_by_key(|a| (a.attempt_date.is_none(), &a.attempt_date));
    let mut counts = HashMap::new();
    sorted
        .into_iter()
        .map(|a| {
            let n = counts.entry(&a.user_id).or_insert(0);
            *n += 1;
            (a.id.clone(), *n)
        })
        .collect()
}

/// 下载一个提交文件到 `dir`，已经下载过时返回 `false`。
/// 文件名和路径里有学生的学号和姓名，提示和报错里都不写。
async fn download_attempt_file(
    b: &Blackboard,
    file_id: &str,
    attempt: &AttemptRecord,
    course_id: &str,
    dir: &std::path::Path,
) -> anyhow::Result<bool> {
    let file = b.get_attempt_file(file_id, &attempt.id, course_id).await?;
    let name = crate::filename::sanitize(&file.file_name);
    let data = b.download_attempt_file(&file.download_url).await?;
    fs::create_dir_all(dir).await?;
    let (path, is_new) =
        crate::filename::save_without_hint(dir, &name, &data).context("save file")?;
    if is_new && path != dir.join(&name) {
        log::warn!(
            "学生 {} 的文件 {file_id} 和已有的同名文件内容不同，已另存，文件名后加了编号",
            attempt.user_id
        );
    }
    Ok(is_new)
}

#[derive(Debug, PartialEq, Eq)]
enum ScoreCheck {
    Ok,
    OverMax,
}

fn check_score(score: f64, possible: f64) -> Result<ScoreCheck, &'static str> {
    if score.is_nan() {
        Err("分数不是有效数字")
    } else if score.is_infinite() {
        Err("分数不能是无穷大")
    } else if score < 0.0 {
        Err("分数不能是负数")
    } else if score > possible {
        Ok(ScoreCheck::OverMax)
    } else {
        Ok(ScoreCheck::Ok)
    }
}

/// 校验命令行传入的分数，返回是否超过满分
fn validate_score(score: f64, possible: f64) -> anyhow::Result<bool> {
    match check_score(score, possible) {
        Ok(check) => Ok(check == ScoreCheck::OverMax),
        Err(reason) => anyhow::bail!("{reason}"),
    }
}

fn is_ungraded(attempt: &ReconcileAttempt) -> bool {
    attempt.status == "NEEDS_GRADING"
}

/// 学生存了但还没提交的草稿
fn is_draft(attempt: &ReconcileAttempt) -> bool {
    attempt.status == "IN_PROGRESS"
}

fn current_score(attempt: &ReconcileAttempt) -> Option<f64> {
    attempt
        ._reconciled_score
        .or_else(|| attempt.provisional_grades.first().and_then(|pg| pg.score))
}

#[derive(Debug)]
enum GradeTargets<'a> {
    Ungraded(Vec<&'a ReconcileAttempt>),
    Regrade(&'a ReconcileAttempt),
}

fn plan_grade<'a>(
    attempts: &[&'a ReconcileAttempt],
    records: &[AttemptRecord],
) -> Option<GradeTargets<'a>> {
    let ungraded: Vec<_> = attempts
        .iter()
        .copied()
        .filter(|a| is_ungraded(a))
        .collect();
    if !ungraded.is_empty() {
        return Some(GradeTargets::Ungraded(ungraded));
    }
    let graded: Vec<_> = attempts.iter().copied().filter(|a| !is_draft(a)).collect();
    latest_attempt(&graded, records).map(GradeTargets::Regrade)
}

fn latest_attempt<'a>(
    attempts: &[&'a ReconcileAttempt],
    records: &[AttemptRecord],
) -> Option<&'a ReconcileAttempt> {
    let dates: HashMap<&str, &str> = records
        .iter()
        .filter_map(|r| r.attempt_date.as_deref().map(|d| (r.id.as_str(), d)))
        .collect();
    let date = |a: &ReconcileAttempt| dates.get(a.attempt_id.as_str());
    // 有一次查不到提交时间，就没法按时间比，都改按 id
    let all_dated = attempts.iter().all(|a| date(a).is_some());
    attempts
        .iter()
        .copied()
        .max_by_key(|a| (date(a).filter(|_| all_dated), attempt_pk(&a.attempt_id)))
}

/// attempt id 形如 `_170599_1`，中间的数字随创建顺序递增，提交时间不全时用来判断先后
fn attempt_pk(attempt_id: &str) -> u64 {
    attempt_id
        .strip_prefix('_')
        .and_then(|s| s.rsplit('_').nth(1))
        .and_then(|s| s.parse().ok())
        .unwrap_or(0)
}

fn pending_by_student<'a>(
    attempts: &'a [ReconcileAttempt],
    group_members: &HashSet<String>,
) -> Vec<(&'a str, Vec<&'a ReconcileAttempt>)> {
    let mut by_student: HashMap<&str, Vec<&ReconcileAttempt>> = HashMap::new();
    for a in attempts {
        if group_members.contains(&a.student_user_id) && is_ungraded(a) {
            by_student
                .entry(a.student_user_id.as_str())
                .or_default()
                .push(a);
        }
    }
    let mut students: Vec<_> = by_student.into_iter().collect();
    students.sort_by_key(|(uid, _)| *uid);
    students
}

/// 需要确认时调用；`yes` 为 true 时直接通过，没有交互终端时报错说明要确认什么、提示加 -y
fn confirm(prompt: &str, yes: bool) -> anyhow::Result<bool> {
    if yes {
        return Ok(true);
    }
    use std::io::IsTerminal as _;
    anyhow::ensure!(
        std::io::stdin().is_terminal(),
        "{prompt}（当前不是交互终端，确认请加上 -y/--yes）"
    );
    Ok(inquire::Confirm::new(prompt).with_default(false).prompt()?)
}

enum ScoreChoice {
    Score { score: f64, over_max: bool },
    Skip,
    Exit,
}

/// 询问分数直到格式和范围合法；q 跳过，allow_exit 时 e 退出
fn prompt_score(prompt: &str, possible: f64, allow_exit: bool) -> anyhow::Result<ScoreChoice> {
    let help = if allow_exit {
        "输入分数，q 跳过，e 退出"
    } else {
        "输入分数，q 取消"
    };
    loop {
        let input: String = inquire::Text::new(prompt)
            .with_help_message(help)
            .prompt()?;
        let input = input.trim();
        if input.eq_ignore_ascii_case("q") {
            return Ok(ScoreChoice::Skip);
        }
        if allow_exit && input.eq_ignore_ascii_case("e") {
            return Ok(ScoreChoice::Exit);
        }
        let score: f64 = match input.parse() {
            Ok(s) => s,
            Err(_) => {
                println!("  {RD}请输入数字{RD:#}");
                continue;
            }
        };
        match check_score(score, possible) {
            Err(reason) => println!("  {RD}{reason}{RD:#}"),
            Ok(check) => {
                return Ok(ScoreChoice::Score {
                    score,
                    over_max: check == ScoreCheck::OverMax,
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::blackboard::ProvisionalGrade;

    fn attempt(id: &str, user: &str, status: &str) -> ReconcileAttempt {
        ReconcileAttempt {
            attempt_id: id.to_owned(),
            student_user_id: user.to_owned(),
            status: status.to_owned(),
            _reconciled_score: None,
            provisional_grades: Vec::new(),
        }
    }

    fn record(id: &str, date: Option<&str>) -> AttemptRecord {
        AttemptRecord {
            id: id.to_owned(),
            user_id: "u".to_owned(),
            status: None,
            attempt_date: date.map(str::to_owned),
            exempt: false,
        }
    }

    #[test]
    fn score_validation_rejects_invalid_and_flags_over_max() {
        assert_eq!(check_score(0.0, 100.0), Ok(ScoreCheck::Ok));
        assert_eq!(check_score(85.5, 100.0), Ok(ScoreCheck::Ok));
        assert_eq!(check_score(100.0, 100.0), Ok(ScoreCheck::Ok));
        assert_eq!(check_score(100.5, 100.0), Ok(ScoreCheck::OverMax));
        assert!(check_score(f64::NAN, 100.0).is_err());
        assert!(check_score(f64::INFINITY, 100.0).is_err());
        assert!(check_score(f64::NEG_INFINITY, 100.0).is_err());
        assert!(check_score(-0.5, 100.0).is_err());
    }

    #[test]
    fn current_score_prefers_reconciled_score() {
        let mut a = attempt("_1_1", "u1", "COMPLETED");
        a._reconciled_score = Some(85.0);
        a.provisional_grades.push(ProvisionalGrade {
            _grader_user_id: None,
            score: Some(80.0),
            _status: "x".to_owned(),
        });
        assert_eq!(current_score(&a), Some(85.0));
        a._reconciled_score = None;
        assert_eq!(current_score(&a), Some(80.0));
    }

    #[test]
    fn grade_plan_only_uses_ungraded_attempts() {
        let a1 = attempt("_1_1", "u1", "NEEDS_GRADING");
        let a2 = attempt("_2_1", "u1", "COMPLETED");
        let a3 = attempt("_3_1", "u1", "NEEDS_GRADING");
        let attempts = [&a1, &a2, &a3];
        let records = [
            record("_1_1", Some("2026-12-01T00:00:00Z")),
            record("_3_1", Some("2026-12-03T00:00:00Z")),
        ];
        match plan_grade(&attempts, &records) {
            Some(GradeTargets::Ungraded(targets)) => {
                let ids: Vec<_> = targets.iter().map(|a| a.attempt_id.as_str()).collect();
                assert_eq!(ids, ["_1_1", "_3_1"]);
            }
            other => panic!("expected ungraded targets, got {other:?}"),
        }
    }

    #[test]
    fn grade_plan_regrades_only_latest_graded_attempt() {
        // 有提交时间的按时间算最新，和输入顺序、id 里的序号无关
        let newer = attempt("_100_1", "u1", "COMPLETED");
        let older = attempt("_200_1", "u1", "COMPLETED");
        let attempts = [&older, &newer];
        let records = [
            record("_100_1", Some("2026-12-03T00:00:00Z")),
            record("_200_1", Some("2026-12-01T00:00:00Z")),
        ];
        match plan_grade(&attempts, &records) {
            Some(GradeTargets::Regrade(a)) => assert_eq!(a.attempt_id, "_100_1"),
            other => panic!("expected regrade of latest attempt, got {other:?}"),
        }
        assert!(plan_grade(&[], &[]).is_none());
    }

    #[test]
    fn grade_plan_skips_drafts_when_regrading() {
        let graded = attempt("_100_1", "u1", "COMPLETED");
        let draft = attempt("_200_1", "u1", "IN_PROGRESS");
        let records = [
            record("_100_1", Some("2026-12-01T00:00:00Z")),
            record("_200_1", Some("2026-12-03T00:00:00Z")),
        ];
        match plan_grade(&[&graded, &draft], &records) {
            Some(GradeTargets::Regrade(a)) => assert_eq!(a.attempt_id, "_100_1"),
            other => panic!("expected regrade, got {other:?}"),
        }
        assert!(plan_grade(&[&draft], &records).is_none());
    }

    #[test]
    fn grade_plan_latest_falls_back_to_attempt_id_without_dates() {
        let a1 = attempt("_100_1", "u1", "COMPLETED");
        let a2 = attempt("_200_1", "u1", "COMPLETED");
        let attempts = [&a1, &a2];
        let old = || record("_100_1", Some("2026-12-01T00:00:00Z"));
        // 只有旧的一次有提交时间时也不能当它是最新的
        for records in [vec![], vec![old()], vec![old(), record("_200_1", None)]] {
            match plan_grade(&attempts, &records) {
                Some(GradeTargets::Regrade(a)) => assert_eq!(a.attempt_id, "_200_1"),
                other => panic!("expected regrade, got {other:?}"),
            }
        }
    }

    #[test]
    fn pending_by_student_groups_ungraded_group_members() {
        let attempts = [
            attempt("_1_1", "u2", "NEEDS_GRADING"),
            attempt("_2_1", "u1", "NEEDS_GRADING"),
            attempt("_3_1", "u1", "NEEDS_GRADING"),
            attempt("_4_1", "u1", "COMPLETED"),
            attempt("_5_1", "u3", "NEEDS_GRADING"),
        ];
        let members: std::collections::HashSet<String> =
            ["u1", "u2"].iter().map(|s| s.to_string()).collect();
        let grouped = pending_by_student(&attempts, &members);
        let summary: Vec<(&str, Vec<&str>)> = grouped
            .iter()
            .map(|(uid, list)| (*uid, list.iter().map(|a| a.attempt_id.as_str()).collect()))
            .collect();
        assert_eq!(
            summary,
            vec![("u1", vec!["_2_1", "_3_1"]), ("u2", vec!["_1_1"])]
        );
    }

    #[test]
    fn student_dir_falls_back_to_internal_id() {
        let dir = |no, name| student_dir_name("_170599_1", no, name);
        assert_eq!(dir(Some("2100012345"), Some("张三")), "2100012345_张三");
        assert_eq!(dir(None, Some("张三")), "_170599_1_张三");
        assert_eq!(dir(Some("2100012345"), None), "_170599_1");
        assert_eq!(dir(None, None), "_170599_1");
        // 不会跳出作业目录
        assert_eq!(dir(Some("21"), Some("../张三")), "21_.._张三");
    }

    #[test]
    fn attempts_are_numbered_per_student_by_date() {
        let attempt = |id: &str, user: &str, date: &str| AttemptRecord {
            id: id.to_owned(),
            user_id: user.to_owned(),
            status: None,
            attempt_date: (!date.is_empty()).then(|| date.to_owned()),
            exempt: false,
        };
        let no = number_attempts(&[
            // 没有提交时间的（如草稿）排在最后，不影响其他尝试的编号
            attempt("draft", "u1", ""),
            attempt("a3", "u1", "2026-12-03T00:00:00.000Z"),
            attempt("b1", "u2", "2026-12-02T00:00:00.000Z"),
            attempt("a1", "u1", "2026-12-01T00:00:00.000Z"),
            attempt("a2", "u1", "2026-12-02T00:00:00.000Z"),
        ]);
        assert_eq!((no["a1"], no["a2"], no["a3"], no["b1"]), (1, 2, 3, 1));
        assert_eq!(no["draft"], 4);
    }
}
