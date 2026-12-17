//! Whether a newer release is out, read from the `update.json` every published release carries.
//!
//! # What it does
//!
//! At most once a day, `curl` fetches [`MANIFEST_URL`] on a thread of its own. When the version in
//! it is newer than this build's, the pages say so and link to the installer for this platform. The
//! last check and the document it found are kept in [`RECORD`] beside the settings, so a notice found
//! yesterday is on the first page drawn today without touching the network.
//!
//! # Every failure is silent
//!
//! No `curl`, no network, a timeout, a 404 before the first release carries the file, a document
//! that does not parse: each one means *nothing to offer*, and none is worth a message. A notice
//! about a newer version is a convenience, and a program that complained about not being able to
//! deliver one would be worse than one that never offered it.
//!
//! # Why `curl` and not a crate
//!
//! See `A newer release is offered on the page, and curl fetches the manifest` in
//! `docs/decisions.md`. In short: an HTTPS client in Rust brings a TLS stack whose crypto compiles
//! C, and every platform this ships on already has `curl`.

use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use km_video_core::child::without_a_console_window;
use serde::{Deserialize, Serialize};

/// Where the newest published release's manifest is.
///
/// `releases/latest` never points at a draft or a prerelease, so this is the newest version
/// somebody could be offered. Built from the manifest's `repository` so a fork asks its own
/// releases.
pub const MANIFEST_URL: &str = concat!(
    env!("CARGO_PKG_REPOSITORY"),
    "/releases/latest/download/update.json"
);

/// This build's version, as `[workspace.package] version` gives it.
pub const RUNNING: &str = env!("CARGO_PKG_VERSION");

/// The name of the record in the data directory.
pub const RECORD: &str = "update-check.json";

/// How long a check is good for.
const INTERVAL: Duration = Duration::from_secs(24 * 60 * 60);

/// The longest `curl` may take, connecting and reading together, in seconds.
const TIMEOUT_SECONDS: &str = "15";

/// The most of a manifest `curl` will read. A real one is a few kilobytes, most of it release notes.
const MANIFEST_LIMIT: &str = "1048576";

/// The record's own format version, read as a gate the way [`crate::settings`] reads its own.
const RECORD_VERSION: u32 = 1;

/// The parts of `update.json` this program reads.
///
/// **Only those**, and every other field is ignored, so a manifest that gains a field is still
/// read. `version` and `url` are required: a document without them offers nothing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Manifest {
    /// The release's version, without the `v`.
    pub version: String,
    /// Whether the release is a prerelease. A prerelease is never offered.
    #[serde(default)]
    pub prerelease: bool,
    /// The release's page.
    pub url: String,
    /// One installer per platform, keyed `<os>-<arch>` or `<os>`.
    #[serde(default)]
    pub assets: BTreeMap<String, Asset>,
}

/// One installer in the manifest.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Asset {
    /// Where to download it.
    pub url: String,
}

/// What the page offers: a newer version and where to get it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Offer {
    /// The newer version.
    pub version: String,
    /// This build's version, for the sentence beside it.
    pub running: String,
    /// The installer for this platform, or the release page where there is none.
    pub download: String,
    /// The release page, which carries what changed.
    pub page: String,
}

/// Reads a manifest, or nothing.
#[must_use]
pub fn parse(text: &str) -> Option<Manifest> {
    serde_json::from_str(text).ok()
}

/// What to offer, given a manifest and the version running.
///
/// **Nothing unless the manifest names a stable version newer than this one.** A prerelease is left
/// out whichever way it says so, by its flag or by its version: somebody on a release is offered
/// releases. A version that does not parse, on either side, offers nothing.
///
/// The download is the installer for `<os>-<arch>`, then for `<os>`, then the release page. Only an
/// `https://` link is put on the page; anything else falls through to the next choice.
#[must_use]
pub fn offer(manifest: &Manifest, running: &str, os: &str, arch: &str) -> Option<Offer> {
    if manifest.prerelease {
        return None;
    }
    let newest = Version::parse(&manifest.version)?;
    if !newest.pre.is_empty() || newest <= Version::parse(running)? {
        return None;
    }
    let page = Some(manifest.url.trim()).filter(|url| is_https(url))?;
    let download = [format!("{os}-{arch}"), os.to_owned()]
        .iter()
        .filter_map(|key| manifest.assets.get(key))
        .map(|asset| asset.url.trim())
        .find(|url| is_https(url))
        .unwrap_or(page);
    Some(Offer {
        version: manifest.version.trim().to_owned(),
        running: running.to_owned(),
        download: download.to_owned(),
        page: page.to_owned(),
    })
}

/// Whether a link may go on the page. The manifest is somebody else's document, and a
/// `javascript:` link in an `href` is a script the page would run.
fn is_https(url: &str) -> bool {
    url.starts_with("https://")
}

/// A version as semver orders it: three numbers, then the prerelease identifiers.
///
/// **Written here rather than taken from the `semver` crate**, because comparing two versions is all
/// this needs, and a release tag here is always the plain `X.Y.Z` or `X.Y.Z-rc.N` the release
/// workflow accepts.
#[derive(Debug, PartialEq, Eq)]
struct Version {
    /// Major, minor and patch.
    core: [u64; 3],
    /// The identifiers after the `-`, empty for a release.
    pre: Vec<Identifier>,
}

/// One dot-separated identifier of a prerelease.
#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Identifier {
    /// All digits, compared as a number. Declared first because semver orders it below text.
    Number(u64),
    /// Anything else, compared as text.
    Text(String),
}

impl Version {
    /// Reads `X.Y.Z`, with an optional `-pre` and an optional `+build`, which is ignored.
    fn parse(text: &str) -> Option<Self> {
        let text = text.trim();
        let text = text
            .split_once('+')
            .map_or(text, |(version, _build)| version);
        let (core, pre) = match text.split_once('-') {
            Some((core, pre)) => (core, Some(pre)),
            None => (text, None),
        };

        let mut numbers = core.split('.').map(number);
        let core = [numbers.next()??, numbers.next()??, numbers.next()??];
        if numbers.next().is_some() {
            return None;
        }

        let pre = match pre {
            None => Vec::new(),
            Some(pre) => {
                pre.split('.')
                    .map(|part| {
                        if part.is_empty() {
                            None
                        } else {
                            Some(number(part).map_or_else(
                                || Identifier::Text(part.to_owned()),
                                Identifier::Number,
                            ))
                        }
                    })
                    .collect::<Option<_>>()?
            }
        };
        Some(Self { core, pre })
    }
}

/// A run of ASCII digits as a number, and nothing for anything else.
fn number(text: &str) -> Option<u64> {
    if text.is_empty() || !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    text.parse().ok()
}

impl Ord for Version {
    fn cmp(&self, other: &Self) -> Ordering {
        self.core
            .cmp(&other.core)
            .then_with(|| match (self.pre.is_empty(), other.pre.is_empty()) {
                // A release is newer than any prerelease of the same numbers.
                (true, true) => Ordering::Equal,
                (true, false) => Ordering::Greater,
                (false, true) => Ordering::Less,
                // Identifier by identifier, and a longer list wins a tie: `Vec`'s own order.
                (false, false) => self.pre.cmp(&other.pre),
            })
    }
}

impl PartialOrd for Version {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// The last check, as kept in [`RECORD`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Record {
    /// The format version. See [`RECORD_VERSION`].
    #[serde(rename = "v", default)]
    pub version: u32,
    /// When the last check was tried, in seconds since the Unix epoch, whether or not it worked.
    #[serde(default)]
    pub checked: u64,
    /// The newest manifest any check found.
    ///
    /// **The document rather than the verdict**, so that after an upgrade the same manifest is read
    /// against the new running version and offers nothing.
    #[serde(default)]
    pub manifest: Option<Manifest>,
}

impl Record {
    /// Whether a day has passed since the last check.
    ///
    /// A record from the future, which a clock set back produces, is due as well; otherwise a clock
    /// corrected by a year would stop the checks for a year.
    #[must_use]
    pub fn is_due(&self, now: u64) -> bool {
        now < self.checked || now - self.checked >= INTERVAL.as_secs()
    }
}

/// Where the record lives, given the data directory.
#[must_use]
pub fn path(data_dir: &Path) -> PathBuf {
    data_dir.join(RECORD)
}

/// The last check, or an empty record. Never fails, for the reason [`crate::settings::load`] gives.
#[must_use]
pub fn load(data_dir: &Path) -> Record {
    std::fs::read_to_string(path(data_dir))
        .ok()
        .and_then(|text| serde_json::from_str::<Record>(&text).ok())
        .filter(|record| record.version <= RECORD_VERSION)
        .unwrap_or_default()
}

/// Writes the record down, and says nothing if it cannot.
pub fn save(data_dir: &Path, record: &Record) {
    let mut record = record.clone();
    record.version = RECORD_VERSION;
    let Ok(text) = serde_json::to_string_pretty(&record) else {
        return;
    };
    let _ = std::fs::create_dir_all(data_dir);
    let final_path = path(data_dir);
    let partial = final_path.with_extension("json.part");
    if std::fs::write(&partial, text).is_ok() && std::fs::rename(&partial, &final_path).is_err() {
        let _ = std::fs::remove_file(&partial);
    }
}

/// Seconds since the Unix epoch, or 0 on a clock set before it.
#[must_use]
pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
}

/// Brings the record up to date, fetching only where a day has passed, and returns it.
///
/// **The time is written whether or not the fetch worked**, so a machine with no network tries once
/// a day rather than at every start. A failed fetch keeps the manifest found before it.
pub fn refresh(data_dir: &Path, now: u64, fetch: impl FnOnce() -> Option<String>) -> Record {
    let mut record = load(data_dir);
    if !record.is_due(now) {
        return record;
    }
    record.checked = now;
    if let Some(manifest) = fetch().as_deref().and_then(parse) {
        record.manifest = Some(manifest);
    }
    save(data_dir, &record);
    record
}

/// Fetches the manifest through `curl`, or nothing.
///
/// `--fail` turns an HTTP error into an exit code, `--location` follows GitHub's redirect to the
/// asset's storage, and `--proto =https` refuses anything but HTTPS on every hop, the redirect
/// included.
#[must_use]
pub fn download() -> Option<String> {
    let output = without_a_console_window(&mut Command::new("curl"))
        .args([
            "--silent",
            "--fail",
            "--location",
            "--proto",
            "=https",
            "--proto-redir",
            "=https",
            "--max-time",
            TIMEOUT_SECONDS,
            "--max-filesize",
            MANIFEST_LIMIT,
            MANIFEST_URL,
        ])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    String::from_utf8(output.stdout).ok()
}

/// What to offer this build on this platform, from a record.
#[must_use]
pub fn offer_from(record: &Record) -> Option<Offer> {
    offer(
        record.manifest.as_ref()?,
        RUNNING,
        std::env::consts::OS,
        std::env::consts::ARCH,
    )
}

/// Puts the last check's answer on the pages at once, and checks again on a thread of its own where
/// a day has passed.
///
/// **Nothing here waits on the network.** Reading the record is one small file; the fetch is a
/// blocking task the server never waits for, and its answer reaches the next page drawn.
pub fn start(runtime: &tokio::runtime::Runtime, state: &crate::server::State) {
    let record = load(state.data_dir());
    state.set_update(offer_from(&record));
    if !record.is_due(now()) {
        return;
    }
    let state = state.clone();
    runtime.spawn_blocking(move || {
        let record = refresh(state.data_dir(), now(), download);
        state.set_update(offer_from(&record));
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A newer release with both installers, in the shape `update-manifest.yml` writes.
    const NEWER: &str = r#"{
  "schema": 1,
  "version": "1.13.0",
  "tag": "v1.13.0",
  "published": "2027-01-10T12:00:00Z",
  "prerelease": false,
  "notes": "- Something new.",
  "url": "https://github.com/example/km-video-tools/releases/tag/v1.13.0",
  "assets": {
    "macos-aarch64": {
      "name": "km-video-tools-setup-1.13.0-aarch64.pkg",
      "url": "https://github.com/example/km-video-tools/releases/download/v1.13.0/km-video-tools-setup-1.13.0-aarch64.pkg",
      "sha256": "0000000000000000000000000000000000000000000000000000000000000000",
      "size": 31457280
    },
    "windows-x86_64": {
      "name": "km-video-tools-setup-1.13.0-x86_64.exe",
      "url": "https://github.com/example/km-video-tools/releases/download/v1.13.0/km-video-tools-setup-1.13.0-x86_64.exe",
      "sha256": "1111111111111111111111111111111111111111111111111111111111111111",
      "size": 20971520
    }
  }
}"#;

    /// The release that is running.
    const EQUAL: &str = r#"{
  "schema": 1,
  "version": "1.12.0",
  "tag": "v1.12.0",
  "published": "2026-12-01T12:00:00Z",
  "prerelease": false,
  "notes": "",
  "url": "https://github.com/example/km-video-tools/releases/tag/v1.12.0",
  "assets": {
    "windows-x86_64": {
      "name": "km-video-tools-setup-1.12.0-x86_64.exe",
      "url": "https://github.com/example/km-video-tools/releases/download/v1.12.0/km-video-tools-setup-1.12.0-x86_64.exe",
      "sha256": "2222222222222222222222222222222222222222222222222222222222222222",
      "size": 20971520
    }
  }
}"#;

    /// An older release, which a build from a branch ahead of the last release meets.
    const OLDER: &str = r#"{
  "schema": 1,
  "version": "1.11.2",
  "tag": "v1.11.2",
  "published": "2026-11-01T12:00:00Z",
  "prerelease": false,
  "notes": "",
  "url": "https://github.com/example/km-video-tools/releases/tag/v1.11.2",
  "assets": {}
}"#;

    /// A release candidate. `releases/latest` never points at one, but the file says what it is.
    const PRERELEASE: &str = r#"{
  "schema": 1,
  "version": "1.13.0-rc.1",
  "tag": "v1.13.0-rc.1",
  "published": "2027-01-05T12:00:00Z",
  "prerelease": true,
  "notes": "",
  "url": "https://github.com/example/km-video-tools/releases/tag/v1.13.0-rc.1",
  "assets": {
    "windows-x86_64": {
      "name": "km-video-tools-setup-1.13.0-rc.1-x86_64.exe",
      "url": "https://github.com/example/km-video-tools/releases/download/v1.13.0-rc.1/km-video-tools-setup-1.13.0-rc.1-x86_64.exe",
      "sha256": "3333333333333333333333333333333333333333333333333333333333333333",
      "size": 20971520
    }
  }
}"#;

    /// A download cut short.
    const MALFORMED: &str = r#"{
  "schema": 1,
  "version": "1.13.0",
  "tag": "v1.13.0",
  "url": "https://github.com/exa"#;

    fn offered(sample: &str, os: &str, arch: &str) -> Option<Offer> {
        offer(
            &parse(sample).expect("the sample parses"),
            "1.12.0",
            os,
            arch,
        )
    }

    #[test]
    fn a_newer_release_is_offered_with_this_platforms_installer() {
        let windows = offered(NEWER, "windows", "x86_64").expect("1.13.0 is newer");
        assert_eq!(windows.version, "1.13.0");
        assert_eq!(windows.running, "1.12.0");
        assert!(windows.download.ends_with("-x86_64.exe"), "{windows:?}");
        assert!(windows.page.ends_with("/tag/v1.13.0"), "{windows:?}");

        let mac = offered(NEWER, "macos", "aarch64").expect("1.13.0 is newer");
        assert!(mac.download.ends_with("-aarch64.pkg"), "{mac:?}");
    }

    /// No installer for this platform is still a newer version, and the page is where to get it.
    #[test]
    fn a_platform_without_an_installer_is_sent_to_the_release_page() {
        let linux = offered(NEWER, "linux", "x86_64").expect("1.13.0 is newer");
        assert_eq!(linux.download, linux.page);

        let intel_mac = offered(NEWER, "macos", "x86_64").expect("1.13.0 is newer");
        assert_eq!(
            intel_mac.download, intel_mac.page,
            "an arm package is no use"
        );
    }

    #[test]
    fn an_installer_keyed_by_the_system_alone_serves_every_architecture() {
        let mut manifest = parse(NEWER).expect("parses");
        let universal = "https://github.com/example/km-video-tools/releases/download/v1.13.0/u.pkg";
        manifest.assets.insert(
            "macos".to_owned(),
            Asset {
                url: universal.to_owned(),
            },
        );
        let intel = offer(&manifest, "1.12.0", "macos", "x86_64").expect("newer");
        assert_eq!(intel.download, universal);
        let arm = offer(&manifest, "1.12.0", "macos", "aarch64").expect("newer");
        assert!(
            arm.download.ends_with("-aarch64.pkg"),
            "the exact key wins over the system alone"
        );
    }

    #[test]
    fn the_running_version_and_an_older_one_offer_nothing() {
        assert_eq!(offered(EQUAL, "windows", "x86_64"), None);
        assert_eq!(offered(OLDER, "windows", "x86_64"), None);
    }

    #[test]
    fn a_prerelease_is_never_offered() {
        assert_eq!(offered(PRERELEASE, "windows", "x86_64"), None);

        // Nor when only the version says so.
        let mut manifest = parse(PRERELEASE).expect("parses");
        manifest.prerelease = false;
        assert_eq!(offer(&manifest, "1.12.0", "windows", "x86_64"), None);
    }

    /// Somebody running a release candidate is offered the release it led to.
    #[test]
    fn a_release_is_offered_over_its_own_candidate() {
        let manifest = parse(NEWER).expect("parses");
        assert!(offer(&manifest, "1.13.0-rc.2", "windows", "x86_64").is_some());
        assert_eq!(offer(&manifest, "1.13.0", "windows", "x86_64"), None);
    }

    #[test]
    fn a_malformed_document_offers_nothing() {
        assert_eq!(parse(MALFORMED), None);
        assert_eq!(parse(""), None);
        assert_eq!(parse("<html>Not Found</html>"), None);
        assert_eq!(
            parse(r#"{"schema":1,"tag":"v1.13.0","url":"https://example.invalid/"}"#),
            None,
            "no version"
        );

        // A version that is not one parses as a document and still offers nothing.
        for version in ["latest", "1.13", "1.13.0.1", "v1.13.0", "1.13.0-", "1.x.0"] {
            let mut manifest = parse(NEWER).expect("parses");
            manifest.version = version.to_owned();
            assert_eq!(
                offer(&manifest, "1.12.0", "windows", "x86_64"),
                None,
                "{version}"
            );
        }
    }

    /// The manifest is somebody else's document, and a link from it goes into an `href`.
    #[test]
    fn only_an_https_link_reaches_the_page() {
        let mut manifest = parse(NEWER).expect("parses");
        manifest
            .assets
            .get_mut("windows-x86_64")
            .expect("the sample has one")
            .url = "javascript:alert(1)".to_owned();
        let offer_ = offer(&manifest, "1.12.0", "windows", "x86_64").expect("newer");
        assert_eq!(
            offer_.download, offer_.page,
            "the bad installer link is passed over"
        );

        manifest.url = "http://github.com/example".to_owned();
        assert_eq!(
            offer(&manifest, "1.12.0", "windows", "x86_64"),
            None,
            "a release page that is not https offers nothing"
        );
    }

    #[test]
    fn versions_are_ordered_as_semver_orders_them() {
        let ordered = [
            "0.9.10",
            "1.0.0-alpha",
            "1.0.0-alpha.1",
            "1.0.0-alpha.beta",
            "1.0.0-beta",
            "1.0.0-beta.2",
            "1.0.0-beta.11",
            "1.0.0-rc.1",
            "1.0.0",
            "1.2.0",
            "1.10.0",
            "2.0.0",
        ];
        for pair in ordered.windows(2) {
            let (low, high) = (
                Version::parse(pair[0]).expect(pair[0]),
                Version::parse(pair[1]).expect(pair[1]),
            );
            assert!(low < high, "{} < {}", pair[0], pair[1]);
        }
        assert_eq!(
            Version::parse("1.2.3+build.7").expect("parses"),
            Version::parse("1.2.3").expect("parses"),
            "build metadata does not order"
        );
    }

    #[test]
    fn a_check_is_due_once_a_day() {
        let day = INTERVAL.as_secs();
        let record = Record {
            checked: 10 * day,
            ..Record::default()
        };
        assert!(!record.is_due(10 * day));
        assert!(!record.is_due(11 * day - 1));
        assert!(record.is_due(11 * day));
        assert!(record.is_due(9 * day), "a clock set back");
        assert!(Record::default().is_due(now()), "never checked");
    }

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "km-video-downloader-update-{name}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("a scratch directory");
        dir
    }

    /// The network is asked once a day, a failure keeps what was found before, and the record
    /// survives a restart.
    #[test]
    fn a_refresh_fetches_once_a_day_and_keeps_what_it_found() {
        let dir = scratch("refresh");
        let day = INTERVAL.as_secs();
        let start = 100 * day;

        let record = refresh(&dir, start, || Some(NEWER.to_owned()));
        assert_eq!(record.checked, start);
        assert_eq!(record.manifest, parse(NEWER));
        assert_eq!(
            load(&dir),
            Record {
                version: RECORD_VERSION,
                ..record.clone()
            }
        );

        let record = refresh(&dir, start + 60, || panic!("not due, so not fetched"));
        assert_eq!(record.manifest, parse(NEWER));

        let record = refresh(&dir, start + day, || None);
        assert_eq!(record.checked, start + day, "a failed try still counts");
        assert_eq!(record.manifest, parse(NEWER), "and keeps what was found");

        let record = refresh(&dir, start + 2 * day, || Some(MALFORMED.to_owned()));
        assert_eq!(
            record.manifest,
            parse(NEWER),
            "a bad document replaces nothing"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_unreadable_record_is_no_record() {
        let dir = scratch("unreadable");
        assert_eq!(load(&dir), Record::default());
        std::fs::write(path(&dir), "{broken").expect("write");
        assert_eq!(load(&dir), Record::default());
        std::fs::write(path(&dir), r#"{"v":99,"checked":5}"#).expect("write");
        assert_eq!(load(&dir), Record::default(), "a record from a later build");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_manifest_is_the_one_this_repository_publishes() {
        assert!(MANIFEST_URL.starts_with("https://github.com/"));
        assert!(MANIFEST_URL.ends_with("/releases/latest/download/update.json"));
        assert!(Version::parse(RUNNING).is_some(), "{RUNNING}");
    }
}
