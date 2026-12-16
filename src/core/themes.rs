use super::error::{PoshError, Result};
use super::storage;
use reqwest::{Client, StatusCode, Url};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::Mutex;

const RAW_BASE: &str = "https://raw.githubusercontent.com/JanDeDobbeleer/oh-my-posh/main/themes";
const API_PATH: &str = "repos/JanDeDobbeleer/oh-my-posh/contents/themes";
const THEME_LIMIT: usize = 2 * 1024 * 1024;
const INDEX_LIMIT: usize = 4 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq, Hash, Deserialize, Serialize)]
#[serde(transparent)]
pub struct ThemeId(String);

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Theme {
    pub name: String,
    pub filename: String,
}

impl Theme {
    pub fn from_filename(filename: &str) -> Option<Self> {
        let name = filename.strip_suffix(".omp.json")?;
        if name.is_empty()
            || name == "."
            || name == ".."
            || name.ends_with([' ', '.'])
            || filename.contains(['/', '\\', ':', '<', '>', '|', '*', '?', '"'])
            || name.chars().any(char::is_control)
        {
            return None;
        }
        let stem = name.split('.').next()?.to_ascii_uppercase();
        if matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
            || ((stem.starts_with("COM") || stem.starts_with("LPT"))
                && stem.len() == 4
                && stem.as_bytes()[3].is_ascii_digit())
        {
            return None;
        }
        Some(Self {
            name: name.into(),
            filename: filename.into(),
        })
    }

    pub fn id(&self) -> ThemeId {
        ThemeId(self.filename.clone())
    }
}

pub struct Resolved {
    pub bytes: Vec<u8>,
    pub source: Option<PathBuf>,
}

impl Resolved {
    pub fn digest(&self) -> String {
        storage::digest(&self.bytes)
    }
}

#[derive(Clone)]
pub struct ThemeClient {
    client: Client,
    api: Url,
    raw: Url,
    delay: Duration,
    retry_at: Arc<Mutex<Option<Instant>>>,
    // Coalesce requests for the same cache by checking and filling under one async lock.
    fill: Arc<Mutex<()>>,
}

impl ThemeClient {
    pub fn production() -> Result<Self> {
        let api =
            std::env::var("GITHUB_API_URL").unwrap_or_else(|_| "https://api.github.com".into());
        let raw = std::env::var("POSH_TUI_THEME_BASE").unwrap_or_else(|_| RAW_BASE.into());
        Self::new(&api, &raw, Duration::from_secs(1))
    }

    pub fn new(api: &str, raw: &str, delay: Duration) -> Result<Self> {
        let parse = |input: &str| {
            Url::parse(input).map_err(|e| PoshError::Theme(format!("Invalid URL: {e}")))
        };
        Ok(Self {
            client: Client::builder()
                .user_agent(concat!("posh-tui/", env!("CARGO_PKG_VERSION")))
                .connect_timeout(Duration::from_secs(5))
                .timeout(Duration::from_secs(15))
                .build()?,
            api: parse(api)?,
            raw: parse(raw)?,
            delay,
            retry_at: Arc::default(),
            fill: Arc::default(),
        })
    }

    pub async fn catalogue(&self) -> Result<Vec<Theme>> {
        let url = append(&self.api, API_PATH.split('/'))?;
        if let Some(at) = *self.retry_at.lock().await {
            if let Some(wait) = at.checked_duration_since(Instant::now()) {
                return Err(PoshError::RateLimit(format!(
                    "Retry in {}s",
                    wait.as_secs() + 1
                )));
            }
        }
        for attempt in 1..=3 {
            match self.fetch_list(url.clone()).await {
                Err(PoshError::Http(e))
                    if attempt < 3
                        && (e.is_connect()
                            || e.is_timeout()
                            || e.status()
                                .is_some_and(|s| matches!(s.as_u16(), 500 | 502 | 503 | 504))) =>
                {
                    tokio::time::sleep(self.delay * attempt).await;
                }
                result => return result,
            }
        }
        unreachable!()
    }

    async fn fetch_list(&self, url: Url) -> Result<Vec<Theme>> {
        let response = self.client.get(url).send().await?;
        let status = response.status();
        let headers = response.headers();
        let numeric = |name: &'static str| {
            headers
                .get(name)
                .and_then(|v| v.to_str().ok())
                .and_then(|s| s.parse::<u64>().ok())
        };
        let retry = numeric("retry-after");
        if status == StatusCode::TOO_MANY_REQUESTS
            || (status == StatusCode::FORBIDDEN
                && (numeric("x-ratelimit-remaining") == Some(0) || retry.is_some()))
        {
            let wait = retry
                .or_else(|| {
                    let epoch = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .ok()?
                        .as_secs();
                    Some(numeric("x-ratelimit-reset")?.saturating_sub(epoch))
                })
                .unwrap_or(60)
                .clamp(1, 7 * 24 * 3600);
            *self.retry_at.lock().await = Some(Instant::now() + Duration::from_secs(wait));
            return Err(PoshError::RateLimit(format!(
                "GitHub asked us to wait {wait}s. Press r after that to retry."
            )));
        }
        #[derive(Deserialize)]
        struct Entry {
            name: String,
        }
        let data = response_bytes(response, INDEX_LIMIT).await?;
        let entries: Vec<Entry> = serde_json::from_slice(&data)?;
        Ok(unique(
            entries
                .iter()
                .filter_map(|entry| Theme::from_filename(&entry.name)),
        ))
    }

    pub async fn resolve(
        &self,
        theme: &Theme,
        cache: &Path,
        data: &Path,
        persistent: bool,
    ) -> Result<Resolved> {
        let valid = Theme::from_filename(&theme.filename)
            .ok_or_else(|| PoshError::Theme("Invalid theme filename".into()))?;
        let _guard = self.fill.lock().await;
        let custom = data.join("custom").join(&valid.filename);
        let legacy = cache.join(&valid.filename);
        let verified = cache.join("verified").join(&valid.filename);
        let recovered = cache.join("recovered").join(&valid.filename);
        let mut preserved = None;
        for path in [&custom, &legacy, &verified, &recovered] {
            if data.as_os_str().is_empty() && path == &custom {
                continue;
            }
            match read_theme(path) {
                Ok(bytes) => {
                    return Ok(Resolved {
                        bytes,
                        source: Some(path.clone()),
                    })
                }
                Err(PoshError::Io(e)) if e.kind() == io::ErrorKind::NotFound => {}
                Err(error) if path == &custom => {
                    return Err(PoshError::Theme(format!(
                        "Local edit {}: {error}",
                        path.display()
                    )));
                }
                Err(_) => preserved = Some(path),
            }
        }
        let url = append(&self.raw, [&*valid.filename])?;
        let download = async {
            let response = self.client.get(url).send().await?;
            let bytes = response_bytes(response, THEME_LIMIT).await?;
            validate(&bytes)?;
            Ok::<_, PoshError>(bytes)
        }
        .await;
        let bytes = match (download, preserved) {
            (Err(e), Some(path)) => {
                return Err(PoshError::Theme(format!(
                    "{e}. Existing file preserved: {}",
                    path.display()
                )))
            }
            (result, _) => result?,
        };
        if persistent {
            let path = if verified.exists() {
                recovered
            } else {
                verified
            };
            if !path.exists() {
                match storage::stage(&path, &bytes, None)?.persist_noclobber(&path) {
                    Ok(_) => {}
                    Err(e)
                        if e.error.kind() == io::ErrorKind::AlreadyExists
                            && fs::read(&path)? == bytes => {}
                    Err(e) => return Err(e.error.into()),
                }
            }
            if read_theme(&path)? == bytes {
                return Ok(Resolved {
                    bytes,
                    source: Some(path),
                });
            }
        }
        Ok(Resolved {
            bytes,
            source: None,
        })
    }
}

fn append<'a>(base: &Url, segments: impl IntoIterator<Item = &'a str>) -> Result<Url> {
    let mut result = base.clone();
    result
        .path_segments_mut()
        .map_err(|_| PoshError::Theme("Theme URL cannot be a base".into()))?
        .pop_if_empty()
        .extend(segments);
    Ok(result)
}

async fn response_bytes(response: reqwest::Response, limit: usize) -> Result<Vec<u8>> {
    let mut response = response.error_for_status()?;
    if !response.status().is_success() {
        return Err(PoshError::Theme(format!(
            "Unexpected HTTP status {}",
            response.status()
        )));
    }
    if response
        .content_length()
        .is_some_and(|length| length > limit as u64)
    {
        return Err(too_large());
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await? {
        if chunk.len() > limit - bytes.len() {
            return Err(too_large());
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}

fn too_large() -> PoshError {
    PoshError::Theme("Response exceeds size limit".into())
}

pub fn validate(bytes: &[u8]) -> Result<()> {
    let json: serde_json::Value = serde_json::from_slice(bytes)?;
    let object = json
        .as_object()
        .ok_or_else(|| PoshError::Theme("Theme must be a JSON object".into()))?;
    if object.contains_key("message") && !object.contains_key("blocks") {
        return Err(PoshError::Theme("Theme contains an API error".into()));
    }
    if !object
        .get("blocks")
        .is_some_and(serde_json::Value::is_array)
    {
        return Err(PoshError::Theme("Theme requires a blocks array".into()));
    }
    Ok(())
}

// A snapshot lives outside its source directory. Reject relative file resources
// which would resolve differently after installation.
pub fn validate_portable(bytes: &[u8]) -> Result<()> {
    validate(bytes)?;
    fn inspect(value: &serde_json::Value, key: &str) -> bool {
        match value {
            serde_json::Value::Object(map) => map.iter().any(|(key, value)| inspect(value, key)),
            serde_json::Value::Array(list) => list.iter().any(|value| inspect(value, key)),
            serde_json::Value::String(text) => {
                let file_field = matches!(
                    key,
                    "path" | "file" | "config" | "source" | "fetch" | "image"
                );
                (file_field
                    && (text.starts_with("./")
                        || text.starts_with("../")
                        || text.starts_with(".\\")
                        || text.starts_with("..\\")))
                    || (key == "template"
                        && (text.contains("readFile") || text.contains("include")))
            }
            _ => false,
        }
    }
    if inspect(&serde_json::from_slice(bytes)?, "") {
        return Err(PoshError::Theme(
            "Theme uses a relative resource. Use explicit resource paths before applying.".into(),
        ));
    }
    Ok(())
}

fn limited_read(path: &Path, limit: usize) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    if !fs::metadata(path)?.is_file() {
        return Err(io::Error::other("Expected a regular file").into());
    }
    fs::File::open(path)?
        .take(limit as u64 + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() > limit {
        return Err(too_large());
    }
    Ok(bytes)
}

pub fn read_theme(path: &Path) -> Result<Vec<u8>> {
    let bytes = limited_read(path, THEME_LIMIT)?;
    validate(&bytes)?;
    Ok(bytes)
}

fn index_path(cache: &Path) -> PathBuf {
    cache.with_file_name("themes_cache.json")
}

fn unique(themes: impl IntoIterator<Item = Theme>) -> Vec<Theme> {
    let mut seen = HashSet::new();
    themes
        .into_iter()
        .filter(|theme| seen.insert(theme.filename.to_ascii_lowercase()))
        .collect()
}

#[derive(Deserialize)]
struct CachedEntry {
    filename: String,
}

pub fn cached_catalogue(cache: &Path, data: &Path) -> (Vec<Theme>, Option<String>) {
    let mut warning = None;
    let cached = match limited_read(&index_path(cache), INDEX_LIMIT)
        .and_then(|bytes| Ok(serde_json::from_slice::<Vec<CachedEntry>>(&bytes)?))
    {
        Ok(rows) => rows
            .iter()
            .filter_map(|row| Theme::from_filename(&row.filename))
            .collect(),
        Err(PoshError::Io(e)) if e.kind() == io::ErrorKind::NotFound => Vec::new(),
        Err(e) => {
            warning = Some(format!("Cached catalogue preserved: {e}"));
            Vec::new()
        }
    };
    (
        unique(cached.into_iter().chain(local_themes(cache, data))),
        warning,
    )
}

pub fn local_themes(cache: &Path, data: &Path) -> Vec<Theme> {
    let mut roots = vec![
        cache.to_owned(),
        cache.join("verified"),
        cache.join("recovered"),
    ];
    if !data.as_os_str().is_empty() {
        roots.push(data.join("custom"));
    }
    roots
        .into_iter()
        .filter_map(|root| fs::read_dir(root).ok())
        .flatten()
        .filter_map(|entry| entry.ok())
        .filter_map(|entry| {
            let theme = Theme::from_filename(entry.file_name().to_str()?)?;
            read_theme(&entry.path()).ok()?;
            Some(theme)
        })
        .collect()
}

pub fn save_catalogue(cache: &Path, themes: &[Theme]) -> Result<()> {
    let path = index_path(cache);
    match limited_read(&path, INDEX_LIMIT) {
        Ok(existing) if serde_json::from_slice::<Vec<CachedEntry>>(&existing).is_err() => {
            let backup = path.with_extension(format!("invalid-{}", storage::digest(&existing)));
            if !backup.exists() {
                storage::stage(&backup, &existing, None)?
                    .persist_noclobber(&backup)
                    .map_err(|e| e.error)?;
            }
        }
        Ok(_) => {}
        Err(PoshError::Io(e)) if e.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }
    storage::atomic_write(&path, &serde_json::to_vec_pretty(themes)?)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use wiremock::{matchers::path, Mock, MockServer, ResponseTemplate};
    const GOOD: &str = r#"{"version":3,"blocks":[],"unknown":{"keep":true}}"#;

    #[tokio::test]
    async fn transient_failures_retry_thrice() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        for succeeds in [true, false] {
            let server = MockServer::start().await;
            let client = ThemeClient::new(&server.uri(), &server.uri(), Duration::ZERO).unwrap();
            let hits = AtomicUsize::new(0);
            Mock::given(path(format!("/{API_PATH}")))
                .respond_with(move |_: &wiremock::Request| {
                    if hits.fetch_add(1, Ordering::SeqCst) == 2 && succeeds {
                        ResponseTemplate::new(200)
                            .set_body_raw(r#"[{"name":"test.omp.json"}]"#, "application/json")
                    } else {
                        ResponseTemplate::new(500)
                    }
                })
                .expect(3)
                .mount(&server)
                .await;
            assert_eq!(client.catalogue().await.is_ok(), succeeds);
        }
    }

    #[tokio::test]
    async fn unsuccessful_body_does_not_poison_cache() {
        let server = MockServer::start().await;
        let client = ThemeClient::new(&server.uri(), &server.uri(), Duration::ZERO).unwrap();
        let root = tempfile::tempdir().unwrap();
        let cache = root.path().join("themes");
        let data = root.path().join("data");
        let theme = Theme::from_filename("example.omp.json").unwrap();
        Mock::given(path("/example.omp.json"))
            .respond_with(ResponseTemplate::new(404))
            .expect(1)
            .mount(&server)
            .await;
        assert!(client.resolve(&theme, &cache, &data, true).await.is_err());
        assert!(!cache.exists());
        server.verify().await;
        server.reset().await;
        Mock::given(path("/example.omp.json"))
            .respond_with(ResponseTemplate::new(200).set_body_string(GOOD))
            .expect(1)
            .mount(&server)
            .await;
        storage::atomic_write(&cache.join(&theme.filename), b"old invalid copy").unwrap();
        let (a, b) = tokio::join!(
            client.resolve(&theme, &cache, &data, true),
            client.resolve(&theme, &cache, &data, true)
        );
        assert_eq!(a.unwrap().bytes, GOOD.as_bytes());
        assert_eq!(b.unwrap().bytes, GOOD.as_bytes());
        assert_eq!(
            fs::read(cache.join(&theme.filename)).unwrap(),
            b"old invalid copy"
        );
    }

    #[tokio::test]
    async fn rate_limit_does_not_retry_and_ordinary_forbidden_is_distinct() {
        for (status, rate_limited) in [(429, true), (403, false)] {
            let server = MockServer::start().await;
            let client = ThemeClient::new(&server.uri(), &server.uri(), Duration::ZERO).unwrap();
            Mock::given(path(format!("/{API_PATH}")))
                .respond_with(ResponseTemplate::new(status))
                .expect(1)
                .mount(&server)
                .await;
            let error = client.catalogue().await.unwrap_err();
            assert_eq!(matches!(error, PoshError::RateLimit(_)), rate_limited);
            if rate_limited {
                assert!(matches!(
                    client.catalogue().await,
                    Err(PoshError::RateLimit(_))
                ));
            }
        }
    }

    #[tokio::test]
    async fn rejects_incomplete_oversized_and_unsuccessful_theme_responses() {
        for (status, body) in [
            (200, r#"{"blocks":["#.to_owned()),
            (200, "x".repeat(THEME_LIMIT + 1)),
            (500, GOOD.to_owned()),
        ] {
            let server = MockServer::start().await;
            let client = ThemeClient::new(&server.uri(), &server.uri(), Duration::ZERO).unwrap();
            let root = tempfile::tempdir().unwrap();
            let cache = root.path().join("themes");
            Mock::given(path("/example.omp.json"))
                .respond_with(ResponseTemplate::new(status).set_body_string(body))
                .expect(1)
                .mount(&server)
                .await;
            let theme = Theme::from_filename("example.omp.json").unwrap();
            assert!(client
                .resolve(&theme, &cache, root.path(), true)
                .await
                .is_err());
            assert!(!cache.exists());
        }
    }

    #[test]
    fn rejects_unsuitable_filenames_and_relative_assets() {
        for name in [
            "../a.omp.json",
            "dir/a.omp.json",
            ".omp.json",
            "con.omp.json",
        ] {
            assert!(Theme::from_filename(name).is_none());
        }
        assert_eq!(
            Theme::from_filename("a.omp.json.omp.json").unwrap().name,
            "a.omp.json"
        );
        assert!(validate_portable(br#"{"blocks":[],"image":"./icon.png"}"#).is_err());
        assert!(validate_portable(GOOD.as_bytes()).is_ok());
    }
}
