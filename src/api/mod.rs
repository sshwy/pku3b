pub mod blackboard;
pub mod builder;
#[cfg(feature = "thesislib")]
pub mod drm_lib;
pub mod low_level;
pub mod portal;
pub mod syllabus;
#[cfg(feature = "thesislib")]
pub mod thesis_lib;

use anyhow::Context;
pub use builder::ClientBuilder;
use chrono::TimeZone;
use cyper::IntoUrl;
use itertools::Itertools;
use scraper::Selector;
use std::{
    collections::{HashMap, HashSet},
    hash::{Hash, Hasher},
    sync::Arc,
};

use crate::{
    multipart,
    utils::{with_cache, with_cache_bytes},
};

struct ClientInner {
    http_client: low_level::LowLevelClient,
    username: String,
    cache_ttl: Option<std::time::Duration>,
    download_artifact_ttl: Option<std::time::Duration>,
    cookie_restore_path: Option<std::path::PathBuf>,
}

impl std::fmt::Debug for ClientInner {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ClientInner")
            .field("cache_ttl", &self.cache_ttl)
            .field("download_artifact_ttl", &self.download_artifact_ttl)
            .finish()
    }
}

#[derive(Debug, Clone)]
pub struct Client(Arc<ClientInner>);

impl std::ops::Deref for Client {
    type Target = low_level::LowLevelClient;

    fn deref(&self) -> &Self::Target {
        &self.0.http_client
    }
}

impl Client {
    pub fn builder() -> ClientBuilder {
        ClientBuilder::default()
    }

    /// 读取缓存 `name`，没有或已过期时执行 `fut` 并写入缓存。同一个页面不同账号看到的内容不同，
    /// 所以每个账号各用各的缓存。
    pub async fn with_cache<T, F>(&self, name: &str, fut: F) -> anyhow::Result<T>
    where
        F: Future<Output = anyhow::Result<T>>,
        T: serde::de::DeserializeOwned + serde::Serialize + 'static,
    {
        let name = format!("{}/{name}", self.0.username);
        with_cache(&name, self.0.cache_ttl.as_ref(), fut).await
    }

    pub fn download_artifact_ttl(&self) -> Option<std::time::Duration> {
        self.0.download_artifact_ttl
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[compio::test]
    async fn accounts_do_not_share_cached_data() {
        crate::utils::set_cache_dir(
            std::env::temp_dir().join(format!("pku3b-test-cache-{}", std::process::id())),
        );
        let client = async |username| {
            Client::builder()
                .username(username)
                .cache_ttl(Some(std::time::Duration::from_hours(1)))
                .build()
                .await
                .unwrap()
        };
        let (zhang, li) = (client("zhang").await, client("li").await);
        let courses = async |c: &Client, fetched: &'static str| {
            c.with_cache("courses", async move { Ok(fetched.to_owned()) })
                .await
                .unwrap()
        };

        assert_eq!(courses(&zhang, "力学").await, "力学");
        assert_eq!(courses(&li, "光学").await, "光学");
        // 同一个账号仍然用自己的缓存
        assert_eq!(courses(&zhang, "重新获取").await, "力学");
        assert_eq!(courses(&li, "重新获取").await, "光学");
    }
}
