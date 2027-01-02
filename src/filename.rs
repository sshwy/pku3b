//! 处理教学网（服务端）给出的文件名，再用于本地路径。

use std::io::Write as _;
use std::path::{Path, PathBuf};

/// 把服务端给出的名字（附件名、学生上传的文件名、课程或作业标题等）变成一个安全的
/// 文件名：路径分隔符、Windows 不允许的字符和控制字符替换为 `_`，因此结果不会跳出
/// 目标目录；空名、`.`、`..` 变为 `_`。
pub fn sanitize(name: &str) -> String {
    let s: String = name
        .chars()
        .map(|c| match c {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
            c if c.is_control() => '_',
            c => c,
        })
        .collect();
    // Windows 不允许文件名以点或空格结尾；`.` 和 `..` 也因此变为空
    let s = s.trim_start().trim_end_matches(['.', ' ']);
    if s.is_empty() {
        "_".to_owned()
    } else if is_windows_device_name(s) {
        format!("_{s}")
    } else {
        s.to_owned()
    }
}

/// Windows 保留的设备名（`CON`、`NUL`、`COM1` 等，不区分大小写、可带扩展名）不能用作文件名
fn is_windows_device_name(name: &str) -> bool {
    let stem = name
        .split('.')
        .next()
        .unwrap_or(name)
        .trim_end()
        .to_ascii_uppercase();
    matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (stem.len() == 4
            && (stem.starts_with("COM") || stem.starts_with("LPT"))
            && matches!(stem.as_bytes()[3], b'1'..=b'9'))
}

/// 把 `data` 以 `name` 为名存到 `dir`，不覆盖已有文件（见 [`save_without_hint`]），
/// 用了别的名字时提示用户文件在哪。
pub fn save_new(dir: &Path, name: &str, data: &[u8]) -> std::io::Result<()> {
    let (path, is_new) = save_without_hint(dir, name, data)?;
    if path != dir.join(name) {
        let saved = if is_new {
            "另存为"
        } else {
            "之前已另存为"
        };
        log::warn!("已有同名但内容不同的文件，{saved} {}", path.display());
    }
    Ok(())
}

/// 把 `data` 以 `name` 为名存到 `dir`，不覆盖已有文件，返回文件的路径和是否是这次写入的：
///
/// - 同名文件已存在且内容相同时不再写入；
/// - 内容不同时依次改用 `name (1).ext`、`name (2).ext`……
pub fn save_without_hint(dir: &Path, name: &str, data: &[u8]) -> std::io::Result<(PathBuf, bool)> {
    let (stem, ext) = match name.rfind('.') {
        Some(i) if i > 0 => name.split_at(i),
        _ => (name, ""),
    };
    let mut path = dir.join(name);
    let mut index = 0;
    loop {
        match std::fs::File::create_new(&path) {
            Ok(mut file) => {
                if let Err(e) = file.write_all(data) {
                    drop(file);
                    let _ = std::fs::remove_file(&path);
                    return Err(e);
                }
                return Ok((path, true));
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                // 先看大小，免得把不相干的大文件整个读进内存；也不去读管道之类的
                let same_size = std::fs::metadata(&path)
                    .is_ok_and(|m| m.is_file() && m.len() == data.len() as u64);
                if same_size && std::fs::read(&path).is_ok_and(|existing| existing == data) {
                    return Ok((path, false));
                }
                index += 1;
                path = dir.join(format!("{stem} ({index}){ext}"));
            }
            Err(e) => return Err(e),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn save_new_skips_same_content_and_never_overwrites() {
        let dir = std::env::temp_dir().join(format!("pku3b-save-new-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let save = |name: &str, data: &[u8]| save_without_hint(&dir, name, data).unwrap();

        assert_eq!(save("a.pdf", b"v1"), (dir.join("a.pdf"), true));
        // 重复下载：内容相同，跳过
        assert_eq!(save("a.pdf", b"v1"), (dir.join("a.pdf"), false));
        // 同名但内容不同：另存，原文件不变
        assert_eq!(save("a.pdf", b"v2"), (dir.join("a (1).pdf"), true));
        assert_eq!(save("a.pdf", b"v2"), (dir.join("a (1).pdf"), false));
        assert_eq!(save("a.pdf", b"v3"), (dir.join("a (2).pdf"), true));
        assert_eq!(std::fs::read(dir.join("a.pdf")).unwrap(), b"v1");
        assert_eq!(std::fs::read(dir.join("a (1).pdf")).unwrap(), b"v2");

        assert_eq!(save("noext", b"x"), (dir.join("noext"), true));
        assert_eq!(save("noext", b"y"), (dir.join("noext (1)"), true));
        assert_eq!(save(".rc", b"x"), (dir.join(".rc"), true));
        assert_eq!(save(".rc", b"y"), (dir.join(".rc (1)"), true));

        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn save_does_not_read_a_pipe() {
        let dir = std::env::temp_dir().join(format!("pku3b-save-pipe-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        // 同名的是个管道，去读它会一直等下去
        let made = std::process::Command::new("mkfifo")
            .arg(dir.join("a.pdf"))
            .status();

        let (tx, rx) = std::sync::mpsc::channel();
        let target = dir.clone();
        std::thread::spawn(move || tx.send(save_without_hint(&target, "a.pdf", b"").unwrap()));
        let saved = rx.recv_timeout(std::time::Duration::from_secs(5));

        std::fs::remove_dir_all(&dir).unwrap();
        assert!(made.unwrap().success());
        assert_eq!(saved, Ok((dir.join("a (1).pdf"), true)));
    }

    #[test]
    fn sanitize_removes_path_separators() {
        assert_eq!(sanitize("../../etc/passwd"), ".._.._etc_passwd");
        assert_eq!(sanitize(r"a\b"), "a_b");
        assert_eq!(sanitize("/abs/report.pdf"), "_abs_report.pdf");
    }

    #[test]
    fn sanitize_replaces_characters_invalid_on_windows() {
        assert_eq!(sanitize("a:b*c?d\"e<f>g|h"), "a_b_c_d_e_f_g_h");
        assert_eq!(sanitize("tab\there"), "tab_here");
    }

    #[test]
    fn sanitize_keeps_normal_names() {
        assert_eq!(sanitize("实验报告 v2.pdf"), "实验报告 v2.pdf");
        assert_eq!(sanitize(".hidden"), ".hidden");
    }

    #[test]
    fn sanitize_never_returns_special_names() {
        assert_eq!(sanitize(""), "_");
        assert_eq!(sanitize("  "), "_");
        assert_eq!(sanitize("."), "_");
        assert_eq!(sanitize(".."), "_");
        // Windows 不允许结尾的点和空格
        assert_eq!(sanitize("name. "), "name");
        assert_eq!(sanitize("con"), "_con");
        assert_eq!(sanitize("NUL.txt"), "_NUL.txt");
        assert_eq!(sanitize("com1.tar.gz"), "_com1.tar.gz");
        assert_eq!(sanitize("console.log"), "console.log");
    }
}
