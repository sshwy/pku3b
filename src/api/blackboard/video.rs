use super::{Client, Course, CourseMeta};
use crate::api::low_level;
use crate::qs;
use crate::utils::with_cache;
#[cfg(feature = "video-download")]
use crate::utils::{refresh_cache_bytes, with_cache_bytes};
use anyhow::Context;
use cyper::IntoUrl;
use scraper::Selector;
use std::{
    hash::{Hash, Hasher},
    str::FromStr,
    sync::Arc,
};

impl Course {
    pub async fn get_video_list(&self) -> anyhow::Result<Vec<CourseVideoHandle>> {
        log::info!("fetching video list for course {}", self.meta.title());

        let videos = with_cache(
            &format!("Course::get_video_list_{}", self.meta.id),
            self.client.cache_ttl(),
            self._get_video_list(),
        )
        .await?;

        let videos = videos
            .into_iter()
            .map(|meta| {
                Ok(CourseVideoHandle {
                    client: self.client.clone(),
                    meta: meta.into(),
                    course: self.meta.clone(),
                })
            })
            .collect::<anyhow::Result<Vec<_>>>()?;

        Ok(videos)
    }

    async fn _get_video_list(&self) -> anyhow::Result<Vec<CourseVideoMeta>> {
        let u = low_level::blackboard::VIDEO_LIST.into_url()?;
        let dom = self.client.bb_course_video_list(&self.meta.id).await?;

        let videos = dom
            .select(&Selector::parse("tbody#listContainer_databody > tr").unwrap())
            .map(|tr| {
                let title = tr
                    .child_elements()
                    .nth(0)
                    .unwrap()
                    .text()
                    .collect::<String>();
                let s = Selector::parse("span.table-data-cell-value").unwrap();
                let mut values = tr.select(&s);
                let time = values
                    .next()
                    .context("time not found")?
                    .text()
                    .collect::<String>();
                let _ = values.next().context("teacher not found")?;
                let link = values.next().context("video link not found")?;
                let a = link
                    .child_elements()
                    .next()
                    .context("video link anchor not found")?;
                let link = a
                    .value()
                    .attr("href")
                    .context("video link not found")?
                    .to_owned();

                Ok(CourseVideoMeta {
                    title,
                    time,
                    url: u.join(&link)?.to_string(),
                })
            })
            .collect::<anyhow::Result<Vec<_>>>()?;

        Ok(videos)
    }
}

#[derive(Debug, serde::Serialize, serde::Deserialize)]
pub struct CourseVideoMeta {
    title: String,
    time: String,
    url: String,
}

impl CourseVideoMeta {
    pub fn title(&self) -> &str {
        &self.title
    }
    pub fn time(&self) -> &str {
        &self.time
    }
}

#[derive(Debug)]
pub struct CourseVideoHandle {
    client: Client,
    meta: Arc<CourseVideoMeta>,
    course: Arc<CourseMeta>,
}

impl CourseVideoHandle {
    /// Course video identifier computed from hash.
    pub fn id(&self) -> String {
        let mut hasher = std::hash::DefaultHasher::new();
        self.course.id.hash(&mut hasher);
        self.meta.title.hash(&mut hasher);
        self.meta.time.hash(&mut hasher);
        let x = hasher.finish();
        format!("{x:x}")
    }
    pub fn meta(&self) -> &CourseVideoMeta {
        &self.meta
    }
    async fn get_iframe_url(&self) -> anyhow::Result<String> {
        let res = self.client.get_by_uri(&self.meta.url).await?;
        anyhow::ensure!(res.status().is_success(), "status not success");
        let rbody = res.text().await?;
        let dom = scraper::Html::parse_document(&rbody);
        let iframe = dom
            .select(&Selector::parse("#content iframe").unwrap())
            .next()
            .context("iframe not found")?;
        let src = iframe
            .value()
            .attr("src")
            .context("src not found")?
            .to_owned();

        let res = self.client.get_by_uri(&src).await?;
        anyhow::ensure!(res.status().as_u16() == 302, "status not 302");
        let loc = res
            .headers()
            .get("location")
            .context("location header not found")?
            .to_str()
            .context("location header not str")?
            .to_owned();

        Ok(loc)
    }

    async fn get_sub_info(&self, loc: &str) -> anyhow::Result<String> {
        let qs = qs::Query::from_str(loc).context("parse loc qs failed")?;
        let course_id = qs
            .get("course_id")
            .context("course_id not found")?
            .to_owned();
        let sub_id = qs.get("sub_id").context("sub_id not found")?.to_owned();
        let app_id = qs.get("app_id").context("app_id not found")?.to_owned();
        let auth_data = qs
            .get("auth_data")
            .context("auth_data not found")?
            .to_owned();

        let body = self
            .client
            .bb_course_video_sub_info(&course_id, &sub_id, &app_id, &auth_data)
            .await?;

        Ok(body)
    }

    fn get_media_path(text: &str) -> anyhow::Result<MediaPath> {
        let sub = serde_json::from_str::<SubInfo>(text).context("parse sub info failed")?;

        #[derive(Debug, serde::Deserialize)]
        struct SubInfo {
            list: Vec<SubItem>,
        }

        #[derive(Debug, serde::Deserialize)]
        struct SubItem {
            sub_content: String,
        }

        #[derive(Debug, serde::Deserialize)]
        struct SubContent {
            save_playback: SavePlayback,
        }

        #[derive(Debug, serde::Deserialize)]
        struct SavePlayback {
            is_m3u8: String,
            contents: String,
        }

        let Some(item) = sub.list.first() else {
            anyhow::bail!("sub list is empty, got {}", text);
        };

        let sub_content = serde_json::from_str::<SubContent>(&item.sub_content)
            .context("parse sub content failed")?;

        let is_m3u8 = sub_content.save_playback.is_m3u8;
        let url = sub_content.save_playback.contents;

        if is_m3u8 == "yes" {
            return Ok(MediaPath::M3u8(url));
        }

        if url::Url::parse(&url)
            .context("parse media URL failed")?
            .path()
            .ends_with(".mp4")
        {
            return Ok(MediaPath::Mp4(url));
        }

        anyhow::bail!("not m3u8 or mp4, got {}", item.sub_content);
    }

    async fn get_m3u8_playlist(&self, url: &str) -> anyhow::Result<bytes::Bytes> {
        let res = self.client.get_by_uri(url).await?;
        anyhow::ensure!(res.status().is_success(), "status not success");
        let rbody = res.bytes().await?;
        Ok(rbody)
    }

    async fn _get(&self) -> anyhow::Result<MediaPath> {
        let loc = self.get_iframe_url().await?;
        let info = self.get_sub_info(&loc).await?;
        Self::get_media_path(&info)
    }

    #[cfg(feature = "m3u8-rs")]
    pub async fn get(&self) -> anyhow::Result<CourseVideoSource> {
        let media = self._get().await.with_context(|| {
            format!(
                "get course video for {} {}",
                self.course.title(),
                self.meta().title()
            )
        })?;

        let pl_url = match media {
            MediaPath::M3u8(url) => url,
            MediaPath::Mp4(url) => {
                let response = self
                    .client
                    .get_by_uri(&url)
                    .await
                    .context("get MP4 source")?;
                anyhow::ensure!(
                    response.status() == http::StatusCode::OK,
                    "get MP4 source returned {}",
                    response.status()
                );
                return Ok(CourseVideoSource::Mp4 {
                    course_name: self.course.name().to_owned(),
                    title: self.meta().title().to_owned(),
                    response,
                });
            }
        };
        let pl_raw = self.get_m3u8_playlist(&pl_url).await?;

        let pl_raw = pl_raw.to_vec();
        let (_, pl) = m3u8_rs::parse_playlist(&pl_raw)
            .map_err(|e| anyhow::anyhow!("{:#}", e))
            .context("parse m3u8 failed")?;

        match pl {
            m3u8_rs::Playlist::MasterPlaylist(_) => {
                anyhow::bail!("master playlist not supported")
            }
            m3u8_rs::Playlist::MediaPlaylist(pl) => Ok(CourseVideoSource::Hls(CourseVideo {
                client: self.client.clone(),
                course: self.course.clone(),
                meta: self.meta.clone(),
                pl_url: pl_url.into_url().context("parse pl_url failed")?,
                pl_raw: pl_raw.into(),
                pl,
            })),
        }
    }
}

#[derive(Debug, PartialEq)]
enum MediaPath {
    M3u8(String),
    Mp4(String),
}

/// An HLS recording or a direct MP4 response ready to stream to disk.
pub enum CourseVideoSource {
    Hls(CourseVideo),
    Mp4 {
        course_name: String,
        title: String,
        response: crate::http::Response,
    },
}

#[derive(Debug)]
pub struct CourseVideo {
    client: Client,
    course: Arc<CourseMeta>,
    meta: Arc<CourseVideoMeta>,
    pl_raw: bytes::Bytes,
    pl_url: url::Url,
    #[cfg(feature = "m3u8-rs")]
    pl: m3u8_rs::MediaPlaylist,
}

impl CourseVideo {
    #[cfg(all(test, feature = "video-download"))]
    pub(crate) fn new_for_test(client: Client, pl_url: url::Url, pl_raw: &str) -> Self {
        let pl_raw = pl_raw.as_bytes().to_vec();
        let (_, playlist) = m3u8_rs::parse_playlist(&pl_raw).unwrap();
        let m3u8_rs::Playlist::MediaPlaylist(pl) = playlist else {
            panic!("test playlist must be a media playlist");
        };
        Self {
            client,
            course: Arc::new(CourseMeta {
                id: "test-course".into(),
                long_title: "Test: Course".into(),
                is_current: true,
            }),
            meta: Arc::new(CourseVideoMeta {
                title: "Test Video".into(),
                time: String::new(),
                url: String::new(),
            }),
            pl_raw: pl_raw.into(),
            pl_url,
            pl,
        }
    }

    pub fn course_name(&self) -> &str {
        self.course.name()
    }

    pub fn meta(&self) -> &CourseVideoMeta {
        &self.meta
    }

    pub fn m3u8_raw(&self) -> bytes::Bytes {
        self.pl_raw.clone()
    }

    #[cfg(feature = "m3u8-rs")]
    pub fn len_segments(&self) -> usize {
        self.pl.segments.len()
    }

    /// Refresh the key for the given segment index. You should call this method before getting the segment data referenced by the index.
    ///
    /// The EXT-X-KEY tag specifies how to decrypt them.  It applies to every Media Segment and to every Media
    /// Initialization Section declared by an EXT-X-MAP tag that appears
    /// between it and the next EXT-X-KEY tag in the Playlist file with the
    /// same KEYFORMAT attribute (or the end of the Playlist file).
    #[cfg(feature = "m3u8-rs")]
    pub fn refresh_key<'a>(
        &'a self,
        index: usize,
        key: Option<&'a m3u8_rs::Key>,
    ) -> Option<&'a m3u8_rs::Key> {
        let seg = &self.pl.segments[index];
        fn fallback_keyformat(key: &m3u8_rs::Key) -> &str {
            key.keyformat.as_deref().unwrap_or("identity")
        }

        if let Some(newkey) = &seg.key
            && key.is_none_or(|k| fallback_keyformat(k) == fallback_keyformat(newkey))
        {
            return Some(newkey);
        }
        key
    }

    #[cfg(feature = "m3u8-rs")]
    pub fn segment(&self, index: usize) -> &m3u8_rs::MediaSegment {
        &self.pl.segments[index]
    }

    /// Fetch the segment data for the given index. If `key` is provided, the segment will be decrypted.
    #[cfg(feature = "video-download")]
    pub async fn get_segment_data<'a>(
        &'a self,
        index: usize,
        key: Option<&'a m3u8_rs::Key>,
    ) -> anyhow::Result<bytes::Bytes> {
        log::info!(
            "downloading segment {}/{} for video {}",
            index,
            self.len_segments(),
            self.meta.title()
        );

        let seg = &self.pl.segments[index];

        // fetch maybe encrypted segment data
        let seg_url: String = self.pl_url.join(&seg.uri).context("join seg url")?.into();
        let segment_cache_key = format!("CourseVideo::download_segment_{seg_url}");
        let mut bytes = with_cache_bytes(
            &segment_cache_key,
            self.client.download_artifact_ttl(),
            self._download_segment(&seg_url),
        )
        .await
        .context("download segment data")?;

        // decrypt it if needed
        if let Some(key) = key {
            // sequence number may be used to construct IV
            let seq = (self.pl.media_sequence as usize + index) as u128;
            if let Some((uri, iv)) = aes128_params(key, seq)? {
                let aes_key = self.get_aes128_key(uri).await?;
                bytes = match decrypt_aes128(&aes_key, &iv, &bytes) {
                    Ok(bytes) => bytes,
                    // the cached segment may be truncated or corrupted
                    Err(e) => {
                        log::warn!("decrypt segment #{index} failed, downloading it again: {e:#}");
                        let fresh_bytes = refresh_cache_bytes(
                            &segment_cache_key,
                            self._download_segment(&seg_url),
                        )
                        .await
                        .context("refresh segment cache")?;
                        decrypt_aes128(&aes_key, &iv, &fresh_bytes)
                            .context("decrypt refreshed segment data")?
                    }
                };
            }
        }

        Ok(bytes)
    }

    async fn _download_segment(&self, seg_url: &str) -> anyhow::Result<bytes::Bytes> {
        let res = self.client.get_by_uri(seg_url).await?;
        anyhow::ensure!(res.status().is_success(), "status not success");

        let bytes = res.bytes().await?;
        Ok(bytes)
    }

    #[cfg(feature = "video-download")]
    async fn get_aes128_key(&self, url: &str) -> anyhow::Result<[u8; 16]> {
        // fetch aes128 key from uri
        let cache_key = format!("CourseVideo::get_aes128_uri_{url}");
        let fetch = || async { Ok(self.client.get_by_uri(url).await?.bytes().await?) };
        let r = with_cache_bytes(&cache_key, self.client.download_artifact_ttl(), fetch()).await?;
        match parse_aes128_key(&r) {
            Ok(key) => Ok(key),
            // the cached key may be truncated or corrupted
            Err(e) => {
                log::warn!("{e:#}, downloading the key again");
                parse_aes128_key(&refresh_cache_bytes(&cache_key, fetch()).await?)
            }
        }
    }
}

/// Read the AES-128 key URI and IV of a segment from its `EXT-X-KEY`, or `None` if the
/// segment is not encrypted.
///
/// ref: https://datatracker.ietf.org/doc/html/rfc8216#section-4.3.2.4
#[cfg(feature = "video-download")]
fn aes128_params(key: &m3u8_rs::Key, seq: u128) -> anyhow::Result<Option<(&str, [u8; 16])>> {
    match &key.method {
        // An encryption method of AES-128 signals that Media Segments are
        // completely encrypted using [AES_128] with a 128-bit key, Cipher
        // Block Chaining, and PKCS7 padding [RFC5652].  CBC is restarted
        // on each segment boundary, using either the IV attribute value
        // or the Media Sequence Number as the IV; see Section 5.2.  The
        // URI attribute is REQUIRED for this METHOD.
        m3u8_rs::KeyMethod::AES128 => {
            let uri = key.uri.as_deref().context("key uri not found")?;
            let iv = if let Some(iv) = &key.iv {
                parse_iv(iv)?
            } else {
                seq
            };
            Ok(Some((uri, iv.to_be_bytes())))
        }
        // An encryption method of NONE means that Media Segments are not
        // encrypted.
        m3u8_rs::KeyMethod::None => Ok(None),
        r => anyhow::bail!("unsupported m3u8 key method: {r:?}"),
    }
}

#[cfg(feature = "video-download")]
fn parse_aes128_key(bytes: &[u8]) -> anyhow::Result<[u8; 16]> {
    bytes
        .try_into()
        .map_err(|_| anyhow::anyhow!("key length not 16: {:?}", String::from_utf8_lossy(bytes)))
}

#[cfg(feature = "video-download")]
fn decrypt_aes128(key: &[u8; 16], iv: &[u8; 16], bytes: &[u8]) -> anyhow::Result<bytes::Bytes> {
    use aes::cipher::{BlockDecryptMut, KeyIvInit, block_padding::Pkcs7};
    let de = cbc::Decryptor::<aes::Aes128>::new(key.into(), iv.into())
        .decrypt_padded_vec_mut::<Pkcs7>(bytes)
        .context("decrypt failed")?;
    Ok(de.into())
}

/// 解析 EXT-X-KEY 的 IV 属性（`0x` 或 `0X` 开头的十六进制数）
#[cfg(feature = "video-download")]
fn parse_iv(iv: &str) -> anyhow::Result<u128> {
    let hx = iv
        .strip_prefix("0x")
        .or_else(|| iv.strip_prefix("0X"))
        .context("iv not start with 0x")?;
    u128::from_str_radix(hx, 16).context("parse iv failed")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn playback_info(is_m3u8: &str, contents: &str) -> String {
        serde_json::json!({"list": [{"sub_content": serde_json::json!({
            "save_playback": {"is_m3u8": is_m3u8, "contents": contents}
        }).to_string()}]})
        .to_string()
    }

    #[test]
    fn identifies_hls_from_playback_flag() {
        let url = "https://example.invalid/video.m3u8";
        let info = playback_info("yes", url);
        assert_eq!(
            CourseVideoHandle::get_media_path(&info).unwrap(),
            MediaPath::M3u8(url.into())
        );
    }

    #[test]
    fn identifies_direct_mp4_with_query_parameters() {
        for url in [
            "https://example.invalid/video.mp4",
            "https://example.invalid/video.mp4?token=test",
        ] {
            let info = playback_info("no", url);
            assert_eq!(
                CourseVideoHandle::get_media_path(&info).unwrap(),
                MediaPath::Mp4(url.into())
            );
        }
    }

    #[test]
    fn rejects_unsupported_media() {
        let info = playback_info("no", "https://example.invalid/video.webm");
        assert!(CourseVideoHandle::get_media_path(&info).is_err());
    }

    #[test]
    #[cfg(feature = "video-download")]
    fn parses_hex_iv() {
        assert_eq!(parse_iv("0x00000000000000000000000000000001").unwrap(), 1);
        assert_eq!(
            parse_iv("0X0123456789abcdef0123456789ABCDEF").unwrap(),
            0x0123456789abcdef0123456789abcdef
        );
        assert!(parse_iv("0123").is_err());
    }

    #[test]
    #[cfg(feature = "video-download")]
    fn reads_aes128_params_from_key() {
        use m3u8_rs::KeyMethod;
        let key = |method, uri: Option<&str>, iv: Option<&str>| m3u8_rs::Key {
            method,
            uri: uri.map(Into::into),
            iv: iv.map(Into::into),
            keyformat: None,
            keyformatversions: None,
        };

        let none = key(KeyMethod::None, None, None);
        assert_eq!(aes128_params(&none, 7).unwrap(), None);

        let by_seq = key(KeyMethod::AES128, Some("k"), None);
        assert_eq!(
            aes128_params(&by_seq, 7).unwrap(),
            Some(("k", 7u128.to_be_bytes()))
        );

        let explicit = key(KeyMethod::AES128, Some("k"), Some("0x01"));
        assert_eq!(
            aes128_params(&explicit, 7).unwrap(),
            Some(("k", 1u128.to_be_bytes()))
        );

        assert!(aes128_params(&key(KeyMethod::AES128, None, None), 7).is_err());
        assert!(aes128_params(&key(KeyMethod::SampleAES, Some("k"), None), 7).is_err());
    }

    #[test]
    #[cfg(feature = "video-download")]
    fn requires_16_byte_aes128_key() {
        assert_eq!(parse_aes128_key(&[7; 16]).unwrap(), [7; 16]);
        assert!(parse_aes128_key(&[7; 15]).is_err());
        assert!(parse_aes128_key(b"<html>expired</html>").is_err());
    }

    #[test]
    #[cfg(feature = "video-download")]
    fn decrypts_aes128_segment() {
        use aes::cipher::{BlockEncryptMut, KeyIvInit, block_padding::Pkcs7};
        let (key, iv) = ([1; 16], [2; 16]);
        let plain = b"an mpeg-ts segment".to_vec();
        let enc = cbc::Encryptor::<aes::Aes128>::new(&key.into(), &iv.into())
            .encrypt_padded_vec_mut::<Pkcs7>(&plain);

        assert_eq!(decrypt_aes128(&key, &iv, &enc).unwrap(), plain);
        // a truncated (e.g. partially cached) segment fails to decrypt
        assert!(decrypt_aes128(&key, &iv, &enc[..enc.len() - 1]).is_err());
    }
}
