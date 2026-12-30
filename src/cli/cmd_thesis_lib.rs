use std::sync::Arc;

use super::*;
use futures_util::{StreamExt as _, stream};
use itertools::Itertools;

#[derive(clap::Args)]
pub struct CommandThesisLib {
    #[command(subcommand)]
    command: ThesisLibCommands,
}

#[derive(Subcommand)]
enum ThesisLibCommands {
    /// 搜索学位论文
    Search { keyword: String },
    /// 下载学位论文并转换为 PDF 文件
    #[command(visible_alias("down"))]
    Download {
        /// 学位论文 ID (形如 `hU5a4no4tbM1zJIlMBTdy8YGcsX5YalOoY3wPzTosgs%3D`, 可通过 `pku3b th search [keyword]` 查看)
        keyid: String,
        /// 文件下载目录 (支持相对路径)
        #[arg(short = 'o', long)]
        outdir: Option<std::path::PathBuf>,
        /// 并发下载页数
        #[arg(short = 'j', long, default_value = "5")]
        job: u32,
        /// 是否保存每一页的图片
        #[arg(long)]
        save_image: bool,
    },
}

pub async fn run(cmd: CommandThesisLib, ctx: &CommandCtx<'_>) -> anyhow::Result<()> {
    match cmd.command {
        ThesisLibCommands::Search { keyword } => search(ctx, keyword).await?,
        ThesisLibCommands::Download {
            keyid,
            outdir,
            job,
            save_image,
        } => download(ctx, keyid, outdir, job, save_image).await?,
    }
    Ok(())
}

async fn search(ctx: &CommandCtx<'_>, keyword: String) -> anyhow::Result<()> {
    let sp = ctx.spinner();

    sp.set_message("reading config...");
    let cfg = config::read_cfg(&ctx.config_path)
        .await
        .context("read config file")?;

    let c = build_client(true, &cfg.username).await?;

    sp.set_message("logging in to thesis.lib.pku.edu.cn...");
    let c = c.thesis_lib(&cfg.username, &cfg.password).await?;

    sp.set_message("searching for papers...");
    let data = c.search(&keyword).await?;

    sp.finish_and_clear();

    let mut buf = Vec::new();
    for item in data.items() {
        writeln!(
            buf,
            "{B}{}{B:#}  {} {} {} {} {}  {D}{}{D:#}",
            item.title,
            item.author,
            item.department,
            item.teacher_name,
            item.degree_type,
            item.degree_year,
            item.keyid
        )?;
    }

    // write to stdout
    buf_try!(@try fs::stdout().write_all(buf).await);

    Ok(())
}

async fn download(
    ctx: &CommandCtx<'_>,
    keyid: String,
    outdir: Option<std::path::PathBuf>,
    n_job: u32,
    save_image: bool,
) -> anyhow::Result<()> {
    log::info!("save_image: {save_image}");
    #[cfg(not(feature = "thesislib-pdf"))]
    log::warn!("thesislib-pdf feature is not enabled, skipping pdf conversion");

    let sp = ctx.spinner();

    sp.set_message("reading config...");
    let cfg = config::read_cfg(&ctx.config_path)
        .await
        .context("read config file")?;

    let c = build_client(true, &cfg.username).await?;

    sp.set_message("logging in to thesis.lib.pku.edu.cn...");
    let c = c.thesis_lib(&cfg.username, &cfg.password).await?;

    sp.set_message("fetching drm view...");
    let drm = c.drm_view(&keyid).await?;

    sp.set_message("fetching pdf document index...");
    let doc = drm.get_pdf().await?;

    sp.finish_and_clear();
    ctx.remove_spinner(sp);

    let ids = (0..=doc.maxpage()).collect_vec();

    let pb = ctx
        .multi
        .add(pbar::new(ids.len() as u64))
        .with_prefix("PDF pages");

    let outdir = outdir.unwrap_or_else(|| std::path::PathBuf::from("."));
    fs::create_dir_all(&outdir).await?;
    let outdir = Arc::new(outdir);
    let doc = Arc::new(doc);

    let mut page_results = stream::iter(ids)
        .map(|id| {
            let doc = Arc::clone(&doc);
            let outdir = Arc::clone(&outdir);
            let pb = pb.clone();
            async move {
                let data = match doc.get_page_image(id).await {
                    Ok(i) => i,
                    Err(e) => {
                        pb.inc(1);
                        log::warn!("failed to fetch page image {id}: {e:#}");
                        return (id, None);
                    }
                };

                if save_image
                    && let Err(e) = crate::filename::save_new(&outdir, &format!("{id}.jpg"), &data)
                {
                    log::warn!("save image of page {id}: {e}")
                }
                pb.inc(1);
                (id, Some(data))
            }
        })
        .buffer_unordered(n_job as usize)
        .collect::<Vec<_>>()
        .await;

    page_results.sort_by_key(|(id, _)| *id);
    let data: Vec<_> = page_results.into_iter().map(|(_, data)| data).collect();

    pb.finish();
    ctx.multi.remove(&pb);

    #[cfg(feature = "thesislib-pdf")]
    {
        log::info!("converting to pdf...");
        save_pdf(&data, &outdir)?;
    }
    Ok(())
}

#[cfg(feature = "thesislib-pdf")]
fn save_pdf(images: &[Option<bytes::Bytes>], outdir: &std::path::Path) -> anyhow::Result<()> {
    let pdf = crate::pdf::images2pdf(images)?;
    crate::filename::save_new(outdir, "output.pdf", &pdf)?;
    Ok(())
}

#[cfg(all(test, feature = "thesislib-pdf"))]
mod tests {
    use super::*;

    #[test]
    fn second_thesis_does_not_overwrite_the_first() {
        let dir = std::env::temp_dir().join(format!("pku3b-thesis-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let read = |name: &str| std::fs::read(dir.join(name)).unwrap_or_default();

        // 页数不同的两篇（都是空白页）
        save_pdf(&[None], &dir).unwrap();
        let first = read("output.pdf");
        save_pdf(&[None, None], &dir).unwrap();

        let (kept, second) = (read("output.pdf") == first, read("output (1).pdf"));
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(kept, "the first thesis was overwritten");
        assert!(second.starts_with(b"%PDF"));
    }
}
