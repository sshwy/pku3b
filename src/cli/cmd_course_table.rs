use super::*;
use crate::config;
use anyhow::Context;
use compio::buf::buf_try;
use compio::fs;
use compio::io::AsyncWriteExt;
use std::io::Write;

#[derive(clap::Args)]
pub struct CommandCourseTable {
    /// 强制刷新
    #[arg(short, long, default_value = "false")]
    force: bool,

    /// 显示原始 JSON 数据（用于调试）
    #[arg(short, long, default_value = "false")]
    raw: bool,

    /// 手机令牌码。当需要使用 OTP 登录，但未提供此参数时，将会从命令行交互式读取 OTP 码。
    #[arg(long, default_value = "")]
    otp_code: String,
}

/// 获取个人课表
pub async fn run(cmd: CommandCourseTable, ctx: &CommandCtx<'_>) -> anyhow::Result<()> {
    let CommandCourseTable {
        force,
        raw,
        otp_code,
    } = cmd;

    let sp = ctx.spinner();
    sp.set_message("reading config...");
    let cfg = config::read_cfg(&ctx.config_path)
        .await
        .context("read config file")?;

    let client = build_client(!force, &cfg.username).await?;

    sp.set_message("logging in to portal...");

    let otp_code = if client
        .portal_login_require_otp(&cfg.username)
        .await
        .context("check if OTP is required")?
        && otp_code.is_empty()
    {
        inquire::Text::new("请输入手机令牌（OTP）码: ").prompt()?
    } else {
        otp_code
    };

    let portal = client
        .portal(&cfg.username, &cfg.password, &otp_code)
        .await
        .context("login to portal")?;

    sp.set_message("fetching course table...");

    let raw_data = portal.get_my_course_table().await?;

    sp.finish_and_clear();

    // 输出结果
    let mut outbuf = Vec::new();
    if raw {
        writeln!(outbuf, "{}", raw_data)?;
    } else {
        let json: serde_json::Value = serde_json::from_str(&raw_data)?;
        if let Some(courses) = json.get("course").and_then(|c| c.as_array()) {
            if courses.is_empty() {
                writeln!(outbuf, "暂无课表数据")?;
            } else {
                writeln!(outbuf, "个人课表\n")?;

                let days = [
                    ("mon", "周一"),
                    ("tue", "周二"),
                    ("wed", "周三"),
                    ("thu", "周四"),
                    ("fri", "周五"),
                    ("sat", "周六"),
                    ("sun", "周日"),
                ];

                for (day_key, day_name) in days.iter() {
                    let mut day_slots: Vec<(usize, String)> = Vec::new();

                    for (idx, slot) in courses.iter().enumerate() {
                        let slot_num = idx + 1;

                        if let Some(course) = slot.get(day_key)
                            && let Some(name) = course.get("courseName").and_then(|n| n.as_str())
                            && !name.is_empty()
                        {
                            let clean_info = format_course_info(name);
                            day_slots.push((slot_num, clean_info));
                        }
                    }

                    if !day_slots.is_empty() {
                        writeln!(outbuf, "[{}]", day_name)?;

                        for (start_slot, end_slot, info) in merge_slots(&day_slots) {
                            if start_slot == end_slot {
                                writeln!(outbuf, "  第{}节: {}", start_slot, info)?;
                            } else {
                                writeln!(outbuf, "  第{}-{}节: {}", start_slot, end_slot, info)?;
                            }
                        }

                        writeln!(outbuf)?;
                    }
                }
            }
        } else {
            writeln!(outbuf, "{}", raw_data)?;
        }
    }
    buf_try!(@try fs::stdout().write_all(outbuf).await);

    Ok(())
}

/// 把相邻且内容相同的节次合并成一段，返回 `(起始节, 结束节, 课程信息)`
fn merge_slots(slots: &[(usize, String)]) -> Vec<(usize, usize, &str)> {
    let mut merged: Vec<(usize, usize, &str)> = Vec::new();
    for (slot, info) in slots {
        match merged.last_mut() {
            Some((_, end, last)) if last == info && *end + 1 == *slot => *end = *slot,
            _ => merged.push((*slot, *slot, info)),
        }
    }
    merged
}

fn format_course_info(info: &str) -> String {
    let course_name = info.split("(主)").next().unwrap_or(info).trim();

    let mut result = course_name.to_string();

    if let Some(class_idx) = info.find("上课信息：") {
        let class_start = class_idx + 15;
        let rest = &info[class_start..];
        let class_end = rest.find("教师：").unwrap_or(rest.len());
        let class_info = rest[..class_end].trim();
        if !class_info.is_empty() {
            result.push_str(" | ");
            result.push_str(class_info);
        }

        if let Some(teacher_idx) = rest.find("教师：") {
            let teacher_start = teacher_idx + 9;
            let teacher_rest = &rest[teacher_start..];
            let teacher_end = teacher_rest
                .find(' ')
                .or_else(|| teacher_rest.find("\u{003c}"))
                .unwrap_or(teacher_rest.len());
            let teacher = teacher_rest[..teacher_end].trim();
            if !teacher.is_empty() {
                result.push_str(" | 教师：");
                result.push_str(teacher);
            }
        }
    }

    if let Some(exam_idx) = info.find("考试信息：") {
        let exam_start = exam_idx + 15;
        let rest = &info[exam_start..];
        let exam_end = rest.find("\u{003c}").unwrap_or(rest.len());
        let exam_info = rest[..exam_end].trim();
        if !exam_info.is_empty() {
            result.push_str(" | 考试：");
            result.push_str(exam_info);
        }
    }

    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merges_only_adjacent_slots() {
        // 力学一天上两段：3-4 节和 7-8 节，中间 5-6 节没有课
        let slots = [
            (3, "力学"),
            (4, "力学"),
            (7, "力学"),
            (8, "力学"),
            (9, "英语"),
            (10, "力学"),
        ]
        .map(|(slot, info)| (slot, info.to_owned()));

        assert_eq!(
            merge_slots(&slots),
            [
                (3, 4, "力学"),
                (7, 8, "力学"),
                (9, 9, "英语"),
                (10, 10, "力学"),
            ]
        );
    }
}
