use anyhow::Context;
#[cfg(feature = "video-download")]
use futures_util::TryStreamExt as _;

use super::*;

#[derive(clap::Args)]
pub struct CommandVideo {
    /// 强制刷新
    #[arg(short, long, default_value = "false")]
    force: bool,

    #[command(subcommand)]
    command: VideoCommands,

    /// 手机令牌码。当需要使用 OTP 登录，但未提供此参数时，将会从命令行交互式读取 OTP 码。
    #[arg(long, default_value = "")]
    otp_code: String,
}

#[derive(Subcommand)]
enum VideoCommands {
    /// 获取课程回放列表
    #[command(visible_alias("ls"))]
    List {
        /// 显示所有学期的课程回放
        #[arg(long, default_value = "false")]
        all_term: bool,
    },

    /// 下载课程回放视频 (MP4 格式)，HLS 分片支持断点续传
    #[command(visible_alias("down"))]
    #[cfg(feature = "video-download")]
    Download {
        /// 课程回放 ID (形如 `e780808c9eb81f61`, 可通过 `pku3b video list` 查看)
        id: String,

        /// 在所有学期的课程回放范围中查找
        #[arg(long, default_value = "false")]
        all_term: bool,

        /// 文件下载目录 (支持相对路径)
        #[arg(short = 'o', long)]
        outdir: Option<std::path::PathBuf>,

        /// HLS 分片并行下载数
        #[arg(short = 'j', long, default_value_t = 4, value_parser = clap::value_parser!(u64).range(1..=64))]
        jobs: u64,
    },
}

pub async fn run(cmd: CommandVideo, ctx: &CommandCtx<'_>) -> anyhow::Result<()> {
    match cmd.command {
        VideoCommands::List { all_term } => list(ctx, cmd.force, !all_term, cmd.otp_code).await?,
        #[cfg(feature = "video-download")]
        VideoCommands::Download {
            outdir,
            id,
            all_term,
            jobs,
        } => {
            download(
                ctx,
                outdir.as_deref(),
                cmd.force,
                id,
                !all_term,
                cmd.otp_code,
                jobs as usize,
            )
            .await?
        }
    }
    Ok(())
}

#[cfg(all(test, feature = "video-download"))]
mod tests {
    use super::*;
    use std::io::{Read as _, Write as _};

    struct DownloadDir(std::path::PathBuf);

    impl DownloadDir {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!(
                "pku3b-mp4-{}-{}",
                std::process::id(),
                rand::random::<u64>()
            ));
            std::fs::create_dir(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for DownloadDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    struct SegmentServer {
        base_url: String,
        requested: std::sync::Arc<std::sync::Mutex<Vec<String>>>,
        completed: std::sync::Arc<std::sync::Mutex<Vec<String>>>,
        max_active: std::sync::Arc<std::sync::atomic::AtomicUsize>,
        handle: Option<std::thread::JoinHandle<()>>,
    }

    impl SegmentServer {
        fn new(responses: Vec<(&'static str, Vec<u8>, u64)>, expected_requests: usize) -> Self {
            use std::sync::atomic::{AtomicUsize, Ordering};
            use std::sync::{Arc, Mutex};

            let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            listener.set_nonblocking(true).unwrap();
            let base_url = format!("http://{}", listener.local_addr().unwrap());
            let requested = Arc::new(Mutex::new(Vec::new()));
            let completed = Arc::new(Mutex::new(Vec::new()));
            let active = Arc::new(AtomicUsize::new(0));
            let max_active = Arc::new(AtomicUsize::new(0));

            let handle = {
                let requested = requested.clone();
                let completed = completed.clone();
                let max_active = max_active.clone();
                std::thread::spawn(move || {
                    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
                    let mut workers = Vec::new();
                    while workers.len() < expected_requests {
                        assert!(
                            std::time::Instant::now() < deadline,
                            "timed out waiting for segment requests"
                        );
                        match listener.accept() {
                            Ok((mut socket, _)) => {
                                socket.set_nonblocking(false).unwrap();
                                let responses = responses.clone();
                                let requested = requested.clone();
                                let completed = completed.clone();
                                let active = active.clone();
                                let max_active = max_active.clone();
                                workers.push(std::thread::spawn(move || {
                                    socket
                                        .set_read_timeout(Some(std::time::Duration::from_secs(5)))
                                        .unwrap();
                                    let mut request = Vec::new();
                                    let mut buf = [0; 1024];
                                    while !request.windows(4).any(|w| w == b"\r\n\r\n") {
                                        let n = socket.read(&mut buf).unwrap();
                                        assert!(n > 0, "client closed before sending headers");
                                        request.extend_from_slice(&buf[..n]);
                                    }
                                    let request = String::from_utf8(request).unwrap();
                                    let path = request.split_whitespace().nth(1).unwrap().to_owned();
                                    let (_, body, delay_ms) = responses
                                        .iter()
                                        .find(|(candidate, _, _)| *candidate == path)
                                        .unwrap();
                                    requested.lock().unwrap().push(path.clone());

                                    let current = active.fetch_add(1, Ordering::SeqCst) + 1;
                                    max_active.fetch_max(current, Ordering::SeqCst);
                                    std::thread::sleep(std::time::Duration::from_millis(*delay_ms));
                                    write!(
                                        socket,
                                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                                        body.len()
                                    )
                                    .unwrap();
                                    socket.write_all(body).unwrap();
                                    completed.lock().unwrap().push(path);
                                    active.fetch_sub(1, Ordering::SeqCst);
                                }));
                            }
                            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                                std::thread::sleep(std::time::Duration::from_millis(5));
                            }
                            Err(e) => panic!("accept segment request: {e}"),
                        }
                    }
                    for worker in workers {
                        worker.join().unwrap();
                    }
                })
            };

            Self {
                base_url,
                requested,
                completed,
                max_active,
                handle: Some(handle),
            }
        }

        fn playlist_url(&self) -> String {
            format!("{}/playlist.m3u8", self.base_url)
        }

        fn finish(mut self) -> (Vec<String>, Vec<String>, usize) {
            self.handle.take().unwrap().join().unwrap();
            (
                self.requested.lock().unwrap().clone(),
                self.completed.lock().unwrap().clone(),
                self.max_active.load(std::sync::atomic::Ordering::SeqCst),
            )
        }
    }

    async fn test_video(server: &SegmentServer, playlist: String) -> CourseVideo {
        // 下载分片会写缓存，别写进用户真实的缓存目录
        utils::set_cache_dir(
            std::env::temp_dir().join(format!("pku3b-test-cache-{}", std::process::id())),
        );
        let client = api::Client::builder().build().await.unwrap();
        CourseVideo::new_for_test(client, server.playlist_url().parse().unwrap(), &playlist)
    }

    fn media_playlist(segments: &[&str]) -> String {
        let mut playlist = String::from("#EXTM3U\n#EXT-X-TARGETDURATION:1\n");
        for segment in segments {
            playlist.push_str(&format!("#EXTINF:1,\n{segment}\n"));
        }
        playlist.push_str("#EXT-X-ENDLIST\n");
        playlist
    }

    async fn response(status: &str, advertised: usize, body: &[u8]) -> crate::http::Response {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let status = status.to_owned();
        let body = body.to_vec();
        let server = std::thread::spawn(move || {
            let (mut socket, _) = listener.accept().unwrap();
            let mut request = Vec::new();
            let mut buf = [0; 1024];
            while !request.windows(4).any(|w| w == b"\r\n\r\n") {
                let n = socket.read(&mut buf).unwrap();
                assert!(n > 0, "client closed before sending complete headers");
                request.extend_from_slice(&buf[..n]);
            }
            write!(
                socket,
                "HTTP/1.1 {status}\r\nContent-Length: {advertised}\r\nConnection: close\r\n\r\n"
            )
            .unwrap();
            for chunk in body.chunks(4096) {
                socket.write_all(chunk).unwrap();
            }
        });
        let client =
            crate::http::Client::from_cyper(cyper::Client::builder().no_proxy().build().unwrap());
        let result = client
            .get(format!("http://{addr}/video.mp4"))
            .unwrap()
            .send()
            .await
            .unwrap();
        server.join().unwrap();
        result
    }

    #[compio::test]
    async fn downloads_segments_in_parallel_and_preserves_playlist_order() {
        let responses = (0..4)
            .map(|i| {
                (
                    match i {
                        0 => "/0.ts",
                        1 => "/1.ts",
                        2 => "/2.ts",
                        _ => "/3.ts",
                    },
                    format!("segment-{i}").into_bytes(),
                    200,
                )
            })
            .collect();
        let server = SegmentServer::new(responses, 4);
        let video = test_video(&server, media_playlist(&["0.ts", "1.ts", "2.ts", "3.ts"])).await;
        let directory = DownloadDir::new();
        let multi = MultiProgress::new();
        let ctx = CommandCtx {
            multi: &multi,
            config_path: std::path::PathBuf::new(),
        };

        let paths = download_segments(&ctx, &video, &directory.0, 4)
            .await
            .unwrap();
        let (mut requested, mut completed, max_active) = server.finish();
        requested.sort();
        completed.sort();

        assert_eq!(requested, ["/0.ts", "/1.ts", "/2.ts", "/3.ts"]);
        assert_eq!(completed, requested);
        assert_eq!(max_active, 4);
        for (i, path) in paths.iter().enumerate() {
            assert_eq!(
                std::fs::read(path).unwrap(),
                format!("segment-{i}").as_bytes()
            );
        }

        let merged = directory.0.join("merged.ts");
        merge_segments(&ctx, &merged, &paths).await.unwrap();
        assert_eq!(
            std::fs::read(merged).unwrap(),
            b"segment-0segment-1segment-2segment-3"
        );
    }

    #[compio::test]
    async fn segment_download_obeys_concurrency_limit() {
        let responses = (0..6)
            .map(|i| {
                let path = match i {
                    0 => "/0.ts",
                    1 => "/1.ts",
                    2 => "/2.ts",
                    3 => "/3.ts",
                    4 => "/4.ts",
                    _ => "/5.ts",
                };
                (path, vec![i as u8], 50)
            })
            .collect();
        let server = SegmentServer::new(responses, 6);
        let video = test_video(
            &server,
            media_playlist(&["0.ts", "1.ts", "2.ts", "3.ts", "4.ts", "5.ts"]),
        )
        .await;
        let directory = DownloadDir::new();
        let multi = MultiProgress::new();
        let ctx = CommandCtx {
            multi: &multi,
            config_path: std::path::PathBuf::new(),
        };

        download_segments(&ctx, &video, &directory.0, 2)
            .await
            .unwrap();
        let (_, _, max_active) = server.finish();
        assert_eq!(max_active, 2);
    }

    #[compio::test]
    async fn existing_segments_are_not_downloaded_again() {
        let server = SegmentServer::new(
            vec![
                ("/1.ts", b"remote-1".to_vec(), 20),
                ("/3.ts", b"remote-3".to_vec(), 0),
            ],
            2,
        );
        let video = test_video(&server, media_playlist(&["0.ts", "1.ts", "2.ts", "3.ts"])).await;
        let directory = DownloadDir::new();
        std::fs::write(directory.0.join("0.ts"), b"existing-0").unwrap();
        std::fs::write(directory.0.join("2.ts"), b"existing-2").unwrap();
        let multi = MultiProgress::new();
        let ctx = CommandCtx {
            multi: &multi,
            config_path: std::path::PathBuf::new(),
        };

        let paths = download_segments(&ctx, &video, &directory.0, 4)
            .await
            .unwrap();
        let (mut requested, _, _) = server.finish();
        requested.sort();
        assert_eq!(requested, ["/1.ts", "/3.ts"]);
        assert_eq!(std::fs::read(&paths[0]).unwrap(), b"existing-0");
        assert_eq!(std::fs::read(&paths[1]).unwrap(), b"remote-1");
        assert_eq!(std::fs::read(&paths[2]).unwrap(), b"existing-2");
        assert_eq!(std::fs::read(&paths[3]).unwrap(), b"remote-3");
    }

    #[compio::test]
    async fn parallel_download_uses_the_effective_key_for_each_segment() {
        use aes::cipher::{BlockEncryptMut, KeyIvInit, block_padding::Pkcs7};

        let keys = [[3_u8; 16], [4_u8; 16]];
        let ivs = [1_u128.to_be_bytes(), 2_u128.to_be_bytes()];
        let encrypt = |i: usize| {
            let key_index = i / 2;
            cbc::Encryptor::<aes::Aes128>::new(&keys[key_index].into(), &ivs[key_index].into())
                .encrypt_padded_vec_mut::<Pkcs7>(format!("plain-{i}").as_bytes())
        };
        let server = SegmentServer::new(
            vec![
                ("/key-0", keys[0].to_vec(), 0),
                ("/key-1", keys[1].to_vec(), 0),
                ("/0.ts", encrypt(0), 40),
                ("/1.ts", encrypt(1), 30),
                ("/2.ts", encrypt(2), 20),
                ("/3.ts", encrypt(3), 10),
            ],
            8,
        );
        let playlist = format!(
            "#EXTM3U\n\
             #EXT-X-TARGETDURATION:1\n\
             #EXT-X-KEY:METHOD=AES-128,URI=\"{0}/key-0\",IV=0x00000000000000000000000000000001\n\
             #EXTINF:1,\n0.ts\n\
             #EXTINF:1,\n1.ts\n\
             #EXT-X-KEY:METHOD=AES-128,URI=\"{0}/key-1\",IV=0x00000000000000000000000000000002\n\
             #EXTINF:1,\n2.ts\n\
             #EXTINF:1,\n3.ts\n\
             #EXT-X-ENDLIST\n",
            server.base_url
        );
        let video = test_video(&server, playlist).await;
        let directory = DownloadDir::new();
        let multi = MultiProgress::new();
        let ctx = CommandCtx {
            multi: &multi,
            config_path: std::path::PathBuf::new(),
        };

        let paths = download_segments(&ctx, &video, &directory.0, 4)
            .await
            .unwrap();
        let (requested, _, _) = server.finish();
        assert_eq!(requested.len(), 8);
        for (i, path) in paths.iter().enumerate() {
            assert_eq!(
                std::fs::read(path).unwrap(),
                format!("plain-{i}").as_bytes()
            );
        }
    }

    #[compio::test]
    async fn publishes_complete_mp4_response() {
        let directory = DownloadDir::new();
        let dest = directory.0.join("video.mp4");
        let body = vec![42; 65536];
        let response = response("200 OK", body.len(), &body).await;
        download_mp4(response, &dest).await.unwrap();
        assert_eq!(std::fs::read(&dest).unwrap(), body);
        assert!(!dest.with_extension("mp4.part").exists());
    }

    #[compio::test]
    async fn truncated_response_keeps_partial_and_existing_destination() {
        let directory = DownloadDir::new();
        let dest = directory.0.join("video.mp4");
        std::fs::write(&dest, b"existing video").unwrap();
        let response = response("200 OK", 1024, b"short body").await;
        assert!(download_mp4(response, &dest).await.is_err());
        assert_eq!(std::fs::read(&dest).unwrap(), b"existing video");
        assert!(dest.with_extension("mp4.part").exists());
    }

    #[compio::test]
    async fn rejects_http_errors_without_publishing_video() {
        let directory = DownloadDir::new();
        let dest = directory.0.join("video.mp4");
        let response = response("404 Not Found", 0, b"").await;
        assert!(download_mp4(response, &dest).await.is_err());
        assert!(!dest.exists());
        assert!(!dest.with_extension("mp4.part").exists());
    }

    #[compio::test]
    async fn rejects_empty_mp4_response() {
        let directory = DownloadDir::new();
        let dest = directory.0.join("video.mp4");
        let response = response("200 OK", 0, b"").await;
        assert!(download_mp4(response, &dest).await.is_err());
        assert!(!dest.exists());
    }
}

pub async fn list(
    ctx: &CommandCtx<'_>,
    force: bool,
    cur_term: bool,
    otp_code: String,
) -> anyhow::Result<()> {
    let courses = load_courses(ctx, force, cur_term, otp_code).await?;

    let pb = ctx
        .multi
        .add(pbar::new(courses.len() as u64))
        .with_prefix("All");
    let futs = courses.into_iter().map(async |c| -> anyhow::Result<_> {
        let c = c.get().await.context("fetch course")?;
        let vs = c.get_video_list().await.context("fetch video list")?;
        pb.inc(1);
        Ok((c, vs))
    });
    let courses = try_join_all(futs).await?;
    pb.finish_and_clear();
    ctx.multi.remove(&pb);

    let mut outbuf = Vec::new();
    let title = "课程回放";

    writeln!(outbuf, "{D}>{D:#} {B}{title}{B:#} {D}<{D:#}\n")?;

    for (c, vs) in courses {
        if vs.is_empty() {
            continue;
        }

        writeln!(outbuf, "{BL}{H1}[{}]{H1:#}{BL:#}\n", c.meta().title())?;

        for v in vs {
            writeln!(
                outbuf,
                "{D}•{D:#} {} ({}) {D}{}{D:#}",
                v.meta().title(),
                v.meta().time(),
                v.id()
            )?;
        }

        writeln!(outbuf)?;
    }

    buf_try!(@try fs::stdout().write_all(outbuf).await);
    Ok(())
}

#[cfg(feature = "video-download")]
pub async fn download(
    ctx: &CommandCtx<'_>,
    outdir: Option<&std::path::Path>,
    force: bool,
    id: String,
    cur_term: bool,
    otp_code: String,
    jobs: usize,
) -> anyhow::Result<()> {
    let outdir = outdir.unwrap_or(std::path::Path::new("."));
    if !outdir.exists() {
        anyhow::bail!("output directory {:?} not exists", outdir.display());
    }

    let (_, courses, sp) = load_client_courses(ctx, force, cur_term, otp_code).await?;

    sp.set_message("finding video...");
    let mut target_video = None;
    for c in courses {
        let c = c.get().await.context("fetch course")?;

        let vs = c.get_video_list().await?;
        for v in vs {
            if v.id() == id {
                target_video = Some(v);
                break;
            }
        }

        if target_video.is_some() {
            break;
        }
    }
    let Some(v) = target_video else {
        anyhow::bail!("video with id {} not found", id);
    };

    sp.set_message("fetch video metadata...");
    let source = v.get().await?;

    ctx.remove_spinner(sp);

    let v = match source {
        CourseVideoSource::Hls(video) => video,
        CourseVideoSource::Mp4 {
            course_name,
            title,
            response,
        } => {
            println!("下载课程回放：{} ({})", course_name, title);
            let dest = outdir.join(crate::filename::sanitize(&format!(
                "{}_{}.mp4",
                course_name, title
            )));
            let sp = ctx.spinner();
            sp.set_message("Downloading MP4 file...");
            let result = download_mp4(response, &dest).await;
            ctx.remove_spinner(sp);
            result?;
            println!(
                "下载完成, 文件保存为: {GR}{H2}{}{H2:#}{GR:#}",
                dest.display()
            );
            return Ok(());
        }
    };

    println!("下载课程回放：{} ({})", v.course_name(), v.meta().title());

    // prepare download dir
    let dir = utils::cache_dir().join(utils::VIDEO_DOWNLOAD_DIR).join(&id);
    fs::create_dir_all(&dir)
        .await
        .context("create dir failed")?;

    let paths = download_segments(ctx, &v, &dir, jobs)
        .await
        .context("download ts segments")?;

    let m3u8 = dir.join("playlist").with_extension("m3u8");
    buf_try!(@try fs::write(&m3u8, v.m3u8_raw()).await);

    // merge all segments into one file
    let merged = dir.join("merged").with_extension("ts");
    merge_segments(ctx, &merged, &paths).await?;

    let dest = format!("{}_{}.mp4", v.course_name(), v.meta().title());
    let dest = outdir.join(crate::filename::sanitize(&dest));
    log::info!("Merged segments to {}", merged.display());
    log::info!(
        r#"You may execute `ffmpeg -i "{}" -c copy "{}"` to convert it to mp4"#,
        merged.display(),
        dest.display(),
    );

    // convert the merged ts file to mp4. overwrite existing file
    let sp = ctx.spinner();
    sp.set_message("Converting to mp4 file...");
    let c = compio::process::Command::new("ffmpeg")
        .args(["-y", "-hide_banner", "-loglevel", "quiet"])
        .args(["-i", merged.to_string_lossy().as_ref()])
        .args(["-c", "copy"])
        .arg(&dest)
        .output()
        .await
        .context("execute ffmpeg")?;
    ctx.remove_spinner(sp);

    if c.status.success() {
        println!(
            "下载完成, 文件保存为: {GR}{H2}{}{H2:#}{GR:#}",
            dest.display()
        );
    } else {
        anyhow::bail!("ffmpeg failed with exit code {:?}", c.status.code());
    }

    Ok(())
}

#[cfg(feature = "video-download")]
async fn download_mp4(
    mut response: crate::http::Response,
    dest: &std::path::Path,
) -> anyhow::Result<()> {
    anyhow::ensure!(
        response.status() == http::StatusCode::OK,
        "get MP4 source returned {}",
        response.status()
    );
    let expected = response.content_length();
    let partial = dest.with_extension("mp4.part");
    let file = fs::File::create(&partial)
        .await
        .context("create MP4 partial file")?;
    let mut file = std::io::Cursor::new(file);
    let mut downloaded = 0_u64;
    while let Some(chunk) = response.chunk().await.context("read MP4 response")? {
        downloaded += chunk.len() as u64;
        buf_try!(@try file.write_all(chunk).await);
    }
    anyhow::ensure!(downloaded > 0, "MP4 response was empty");
    if let Some(expected) = expected {
        anyhow::ensure!(downloaded == expected, "MP4 response length mismatch");
    }
    drop(file);
    fs::rename(&partial, dest)
        .await
        .context("publish downloaded MP4")?;
    Ok(())
}

#[cfg(feature = "video-download")]
async fn download_segments(
    ctx: &CommandCtx<'_>,
    v: &CourseVideo,
    dir: impl AsRef<std::path::Path>,
    jobs: usize,
) -> anyhow::Result<Vec<std::path::PathBuf>> {
    let dir = dir.as_ref();
    if !dir.exists() {
        anyhow::bail!("dir {} not exists", dir.display());
    }

    let tot = v.len_segments();
    let pb = ctx.multi.add(pbar::new(tot as u64)).with_prefix("download");
    pb.tick();

    let mut key = None;
    let mut segments = Vec::with_capacity(tot);
    for i in 0..tot {
        key = v.refresh_key(i, key);
        let path = dir
            .join(crate::filename::sanitize(&v.segment(i).uri))
            .with_extension("ts");
        segments.push((i, key, path));
    }

    let result = futures_util::stream::iter(segments)
        .map(|(i, key, path)| {
            let pb = pb.clone();
            async move {
                if !path.exists() {
                    log::debug!("key: {key:?}");
                    let seg = v
                        .get_segment_data(i, key)
                        .await
                        .with_context(|| format!("get segment #{i} with key {key:?}"))?;

                    let tmpath = path.with_extension(format!("{i}.tmp"));
                    let write_result = async {
                        buf_try!(@try fs::write(&tmpath, seg).await);
                        fs::rename(&tmpath, &path).await.context("rename tmp file")
                    }
                    .await;
                    if write_result.is_err() {
                        let _ = fs::remove_file(&tmpath).await;
                    }
                    write_result?;
                }

                pb.inc(1);
                anyhow::Ok((i, path))
            }
        })
        .buffer_unordered(jobs)
        .try_collect::<Vec<_>>()
        .await;

    pb.finish_and_clear();
    ctx.multi.remove(&pb);

    let mut paths = result?;
    paths.sort_by_key(|(i, _)| *i);
    Ok(paths.into_iter().map(|(_, path)| path).collect())
}

#[cfg(feature = "video-download")]
async fn merge_segments(
    ctx: &CommandCtx<'_>,
    dest: impl AsRef<std::path::Path>,
    paths: &[std::path::PathBuf],
) -> anyhow::Result<()> {
    let f = fs::File::create(&dest)
        .await
        .context("create merged file failed")?;
    let mut f = std::io::Cursor::new(f);

    let pb = ctx
        .multi
        .add(pbar::new(paths.len() as u64))
        .with_prefix("merge segments");
    pb.tick();
    for p in paths {
        let data = fs::read(p).await.context("read segments failed")?;
        buf_try!(@try f.write(data).await);
        pb.inc(1);
    }
    pb.finish_and_clear();
    ctx.multi.remove(&pb);

    Ok(())
}
