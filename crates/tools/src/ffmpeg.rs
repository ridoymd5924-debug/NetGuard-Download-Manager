//! ffmpeg for merging video and audio (D-011, user 2026-10-30): BtbN's LGPL "shared" Windows
//! build of the newest stable line (`ffmpeg-nX.Y-latest-win64-lgpl-shared-X.Y.zip`), downloaded
//! on first need, checked against the release's `checksums.sha256` and GitHub's own digest of the
//! asset, its `bin/` unpacked into `tools/ffmpeg/<version>/`, switched to atomically, the previous
//! version kept.

use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::{Error, Installed, make_current, mark_downloaded, newer, sum_for};

/// BtbN's newest releases. Not `releases/latest`: BtbN publishes a dated build each day
/// (`autobuild-…`) and then remakes its `latest` release with simpler names, and meanwhile
/// GitHub's "latest" is the dated one, or a release still uploading its files.
const RELEASES: &str = "https://api.github.com/repos/BtbN/FFmpeg-Builds/releases?per_page=5";
/// GitHub web URL that redirects to the newest release tag (no API rate limit).
const LATEST_PAGE: &str = "https://github.com/BtbN/FFmpeg-Builds/releases/latest";

#[derive(Deserialize)]
struct Release {
    published_at: String,
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
    /// `sha256:<hex>` (GitHub's digest of the upload).
    digest: Option<String>,
}

struct ResolvedBuild {
    version: String,
    url: String,
    expected: [u8; 32],
}

/// The stable line of an LGPL shared win64 asset, named as BtbN's `latest` release names it
/// (`ffmpeg-n9.0-latest-win64-lgpl-shared-9.0.zip`) or as a dated build does
/// (`ffmpeg-n9.0.2-47-gb204e94e90-win64-lgpl-shared-9.0.zip`) → `9.0`. Never the development
/// (`master`, `ffmpeg-N-…`) builds.
fn stable_line(name: &str) -> Option<&str> {
    let rest = name.strip_prefix("ffmpeg-n")?.strip_suffix(".zip")?;
    let (head, line) = rest.rsplit_once("-win64-lgpl-shared-")?;
    let numeric = |v: &str| !v.is_empty() && v.split('.').all(|p| p.parse::<u32>().is_ok());
    let (version, build) = head.split_once('-')?;
    let of_line = version == line || version.starts_with(&format!("{line}."));
    let build_ok = build == "latest"
        || build.split_once("-g").is_some_and(|(n, hash)| {
            n.parse::<u32>().is_ok() && hash.chars().all(|c| c.is_ascii_hexdigit())
        });
    (numeric(line) && numeric(version) && of_line && build_ok).then_some(line)
}

/// The release's LGPL shared win64 build of the newest stable line.
fn best_build(release: &Release) -> Option<&Asset> {
    let parts = |v: &str| -> Vec<u32> { v.split('.').filter_map(|p| p.parse().ok()).collect() };
    release
        .assets
        .iter()
        .filter_map(|a| stable_line(&a.name).map(|l| (parts(l), a)))
        .max_by(|(a, _), (b, _)| a.cmp(b))
        .map(|(_, a)| a)
}

/// Pick the newest stable LGPL shared win64 build listed in a `checksums.sha256` file.
fn best_from_sums(sums: &str) -> Option<(String, [u8; 32])> {
    let parts = |v: &str| -> Vec<u32> { v.split('.').filter_map(|p| p.parse().ok()).collect() };
    sums.lines()
        .filter_map(|line| {
            let (hash, file) = line.trim().split_once(char::is_whitespace)?;
            let name = file.trim().trim_start_matches('*');
            let line_ver = stable_line(name)?;
            let expected: [u8; 32] = hex::decode(hash).ok()?.try_into().ok()?;
            Some((parts(line_ver), name.to_owned(), expected))
        })
        .max_by(|(a, _, _), (b, _, _)| a.cmp(b))
        .map(|(_, name, expected)| (name, expected))
}

/// Extract `YYYYMMDD` from a dated BtbN tag such as `autobuild-2026-11-04-12-53`.
fn tag_date(tag: &str) -> Option<String> {
    let rest = tag.strip_prefix("autobuild-")?;
    let digits: String = rest
        .chars()
        .take(10)
        .filter(char::is_ascii_digit)
        .collect();
    (digits.len() == 8).then_some(digits)
}

/// Parse an HTTP `Last-Modified` header (`Mon, 07 Dec 2026 12:34:56 GMT`) into `YYYYMMDD`.
fn http_date_yyyymmdd(value: &str) -> Option<String> {
    let parts: Vec<&str> = value.split_whitespace().collect();
    if parts.len() < 4 {
        return None;
    }
    let day: u32 = parts[1].parse().ok()?;
    if !(1..=31).contains(&day) {
        return None;
    }
    let month = match parts[2] {
        "Jan" => "01",
        "Feb" => "02",
        "Mar" => "03",
        "Apr" => "04",
        "May" => "05",
        "Jun" => "06",
        "Jul" => "07",
        "Aug" => "08",
        "Sep" => "09",
        "Oct" => "10",
        "Nov" => "11",
        "Dec" => "12",
        _ => return None,
    };
    let year = parts[3];
    if year.len() != 4 || !year.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    Some(format!("{year}{month}{day:02}"))
}

/// Fetch `checksums.sha256` directly from a BtbN release tag and pick the newest stable LGPL build.
async fn resolve_from_tag(client: &reqwest::Client, tag: &str) -> Option<ResolvedBuild> {
    let base = format!("https://github.com/BtbN/FFmpeg-Builds/releases/download/{tag}");
    let sums_url = format!("{base}/checksums.sha256");
    let resp = client.get(&sums_url).send().await.ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let header_date = resp
        .headers()
        .get(reqwest::header::LAST_MODIFIED)
        .and_then(|v| v.to_str().ok())
        .and_then(http_date_yyyymmdd);
    let body = resp.bytes().await.ok()?;
    let sums = String::from_utf8_lossy(&body);
    let (name, expected) = best_from_sums(&sums)?;
    let line = stable_line(&name)?;
    let date = tag_date(tag).or(header_date).unwrap_or_default();
    let version = if date.is_empty() {
        line.to_owned()
    } else {
        format!("{line}.{date}")
    };
    Some(ResolvedBuild {
        version,
        url: format!("{base}/{name}"),
        expected,
    })
}

/// Resolve the newest stable LGPL build via GitHub's direct release URLs (no API rate limit).
async fn resolve_direct(client: &reqwest::Client) -> Option<ResolvedBuild> {
    if let Some(build) = resolve_from_tag(client, "latest").await {
        return Some(build);
    }
    if let Ok(resp) = client.head(LATEST_PAGE).send().await
        && resp.status().is_success()
        && let Some((_, rest)) = resp.url().as_str().rsplit_once("/releases/tag/")
    {
        let tag = rest.split(['/', '?', '#']).next().unwrap_or_default();
        if !tag.is_empty() && tag != "latest" {
            return resolve_from_tag(client, tag).await;
        }
    }
    None
}

/// Fallback: resolve via GitHub's releases API.
async fn resolve_from_api(client: &reqwest::Client) -> Result<ResolvedBuild, Error> {
    let body = crate::get_bytes(client, RELEASES).await?;
    let mut releases: Vec<Release> =
        serde_json::from_slice(&body).map_err(|e| Error::BadRelease(e.to_string()))?;
    // Newest first (RFC 3339 times sort as text); the first with a build and its checksums.
    releases.sort_by(|a, b| b.published_at.cmp(&a.published_at));
    let (release, asset) = releases
        .iter()
        .find_map(|r| {
            let has_sums = r.assets.iter().any(|a| a.name == "checksums.sha256");
            best_build(r).filter(|_| has_sums).map(|a| (r, a))
        })
        .ok_or_else(|| Error::Missing("LGPL Windows build".into()))?;
    let line = stable_line(&asset.name).unwrap_or_default();
    // `9.0.20261028`: the line, then the build date (the release is rebuilt daily).
    let date: String = release
        .published_at
        .chars()
        .take(10)
        .filter(char::is_ascii_digit)
        .collect();
    let version = format!("{line}.{date}");
    let sums = release
        .assets
        .iter()
        .find(|a| a.name == "checksums.sha256")
        .ok_or_else(|| Error::Missing("checksums.sha256".into()))?;
    let sums = crate::get_bytes(client, &sums.browser_download_url).await?;
    let sums = String::from_utf8_lossy(&sums);
    let expected = sum_for(&sums, &asset.name)
        .ok_or_else(|| Error::Missing(format!("checksum for {}", asset.name)))?;
    if let Some(d) = asset
        .digest
        .as_deref()
        .and_then(|d| d.strip_prefix("sha256:"))
        && hex::decode(d).ok().as_deref() != Some(&expected[..])
    {
        return Err(Error::BadChecksum);
    }
    Ok(ResolvedBuild {
        version,
        url: asset.browser_download_url.clone(),
        expected,
    })
}

/// The ffmpeg to use: the person's own (`chosen`, #51), else NetGuard's install in `dir`
/// (`dir/ffmpeg/current.json`), if any and still there; on Linux and macOS, else the system's
/// own. Its `exe` is `ffmpeg(.exe)`; yt-dlp is given its folder.
pub fn installed(dir: &Path) -> Option<Installed> {
    let own = crate::chosen::chosen(dir, crate::chosen::Helper::Ffmpeg).or_else(|| own(dir));
    #[cfg(not(windows))]
    return own.or_else(system);
    #[cfg(windows)]
    own
}

/// NetGuard's own install in `dir`.
fn own(dir: &Path) -> Option<Installed> {
    std::fs::read(dir.join("ffmpeg").join("current.json"))
        .ok()
        .and_then(|text| serde_json::from_slice::<Installed>(&text).ok())
        .filter(|i| i.exe.is_file())
}

/// Linux and macOS: the ffmpeg the package manager or Homebrew installed (BtbN builds only for
/// Windows here). Homebrew's folders are looked in too: an app started from the Dock doesn't
/// get the shell's PATH.
#[cfg(not(windows))]
fn system() -> Option<Installed> {
    let path = std::env::var_os("PATH").unwrap_or_default();
    std::env::split_paths(&path)
        .chain(["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin"].map(PathBuf::from))
        .map(|d| d.join("ffmpeg"))
        .find(|f| f.is_file())
        .map(|exe| Installed {
            version: "system".into(),
            exe,
        })
}

/// Install the newest stable LGPL build into `dir` unless the installed one is as new, the zip
/// downloaded with NetGuard's engine (`net`), counted into `progress`.
pub async fn install_latest(
    dir: &Path,
    net: &mdm_engine::Options,
    progress: Option<&crate::update::Progress>,
) -> Result<Installed, Error> {
    // The person's own copy: theirs to update (#51).
    if let Some(mine) = crate::chosen::chosen(dir, crate::chosen::Helper::Ffmpeg) {
        return Ok(mine);
    }
    if !cfg!(windows) {
        return Err(Error::Missing(
            "ffmpeg build for this system (install ffmpeg)".into(),
        ));
    }
    let builder = mdm_engine::net::client_builder(&net.dns, &net.route, LATEST_PAGE)?;
    let client = crate::release_client(builder)?;
    let build = match resolve_direct(&client).await {
        Some(build) => build,
        None => resolve_from_api(&client).await?,
    };
    if let Some(current) = own(dir)
        && !newer(&build.version, &current.version)
    {
        return Ok(current);
    }

    // Download to a file beside the install (about 80 MB), checked against the checksum.
    let root = dir.join("ffmpeg");
    std::fs::create_dir_all(&root)?;
    // Named by its checksum: one release's cut-off download resumes, never another's.
    let zip_path = root.join(format!("ffmpeg-{}.zip", hex::encode(&build.expected[..8])));
    crate::fetch_verified(&build.url, &zip_path, build.expected, net, progress).await?;
    let res = unpack(&zip_path, &root, &build.version, &build.url);
    let _ = std::fs::remove_file(&zip_path);
    let exe = res?;
    make_current(
        &root,
        Installed {
            version: build.version,
            exe,
        },
    )
}

/// Unpack the zip's `bin/` (ffmpeg.exe, ffprobe.exe and their DLLs) into `root/<version>/`.
fn unpack(zip_path: &Path, root: &Path, version: &str, from: &str) -> Result<PathBuf, Error> {
    if version.is_empty() || version.contains(['/', '\\', ':']) || version.starts_with('.') {
        return Err(Error::BadRelease(format!("version {version:?}")));
    }
    let folder = root.join(version);
    std::fs::create_dir_all(&folder)?;
    let mut zip = zip::ZipArchive::new(std::fs::File::open(zip_path)?)
        .map_err(|e| Error::BadRelease(e.to_string()))?;
    for i in 0..zip.len() {
        let mut entry = zip
            .by_index(i)
            .map_err(|e| Error::BadRelease(e.to_string()))?;
        // Only plain files directly in a `bin` folder, by their own name (nothing can climb out).
        let Some(path) = entry.enclosed_name() else {
            continue;
        };
        let in_bin = path
            .parent()
            .and_then(Path::file_name)
            .is_some_and(|p| p == "bin");
        let Some(name) = path.file_name().map(|n| n.to_owned()) else {
            continue;
        };
        if !entry.is_file() || !in_bin {
            continue;
        }
        let dest = folder.join(&name);
        let mut out = std::fs::File::create(&dest)?;
        std::io::copy(&mut entry, &mut out)?;
        if Path::new(&name).extension().is_some_and(|e| e == "exe") {
            mark_downloaded(&dest, from);
        }
    }
    let exe = folder.join("ffmpeg.exe");
    if !exe.is_file() {
        return Err(Error::Missing("ffmpeg.exe in the build".into()));
    }
    Ok(exe)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_stable_lgpl_shared_builds_only() {
        assert_eq!(
            stable_line("ffmpeg-n9.0-latest-win64-lgpl-shared-9.0.zip"),
            Some("9.0")
        );
        assert_eq!(stable_line("ffmpeg-n9.0-latest-win64-lgpl-9.0.zip"), None);
        assert_eq!(
            stable_line("ffmpeg-master-latest-win64-lgpl-shared.zip"),
            None
        );
        assert_eq!(
            stable_line("ffmpeg-n9.0-latest-win64-gpl-shared-9.0.zip"),
            None
        );
        assert_eq!(
            stable_line("ffmpeg-n8.1-latest-win64-lgpl-shared-9.0.zip"),
            None
        );
        // A dated build's names (what GitHub calls "latest" while BtbN remakes its own).
        assert_eq!(
            stable_line("ffmpeg-n9.0.2-47-gb204e94e90-win64-lgpl-shared-9.0.zip"),
            Some("9.0")
        );
        assert_eq!(
            stable_line("ffmpeg-n8.1.3-34-ga35157abb9-win64-lgpl-shared-8.1.zip"),
            Some("8.1")
        );
        for other in [
            "ffmpeg-N-128406-g1fe6854fd9-win64-lgpl-shared.zip",
            "ffmpeg-n9.0.2-47-gb204e94e90-win64-lgpl-9.0.zip",
            "ffmpeg-n9.0.2-47-gb204e94e90-win64-gpl-shared-9.0.zip",
            "ffmpeg-n9.0.2-47-gb204e94e90-linux64-lgpl-shared-9.0.tar.xz",
            "ffmpeg-n8.1.3-34-ga35157abb9-win64-lgpl-shared-9.0.zip",
            "ffmpeg-n9.0.2-x-gzz-win64-lgpl-shared-9.0.zip",
        ] {
            assert_eq!(stable_line(other), None, "{other}");
        }
    }

    #[test]
    fn picks_newest_stable_build_from_checksums_and_parses_dates() {
        let h1 = "11".repeat(32);
        let h2 = "22".repeat(32);
        let h3 = "33".repeat(32);
        let sums = format!(
            "{h1}  ffmpeg-n8.1-latest-win64-lgpl-shared-8.1.zip\n\
             {h2}  ffmpeg-n9.0-latest-win64-lgpl-shared-9.0.zip\n\
             {h3}  ffmpeg-master-latest-win64-lgpl-shared.zip\n"
        );
        let (name, hash) = best_from_sums(&sums).unwrap();
        assert_eq!(name, "ffmpeg-n9.0-latest-win64-lgpl-shared-9.0.zip");
        assert_eq!(hex::encode(hash), h2);
        assert_eq!(
            tag_date("autobuild-2026-11-04-12-53").as_deref(),
            Some("20261104")
        );
        assert_eq!(tag_date("latest"), None);
        assert_eq!(
            http_date_yyyymmdd("Mon, 07 Dec 2026 12:34:56 GMT").as_deref(),
            Some("20261207")
        );
    }

    /// Today's case: the newest release is a dated build; and a release still uploading (no
    /// checksums yet) is passed over for the one before.
    #[test]
    fn the_newest_release_with_a_build_and_its_checksums() {
        let asset = |name: &str| Asset {
            name: name.into(),
            browser_download_url: format!("https://x/{name}"),
            digest: None,
        };
        let dated = Release {
            published_at: "2026-11-04T12:53:43Z".into(),
            assets: vec![
                asset("ffmpeg-n8.1.3-34-ga35157abb9-win64-lgpl-shared-8.1.zip"),
                asset("ffmpeg-n9.0.2-47-gb204e94e90-win64-lgpl-shared-9.0.zip"),
                asset("checksums.sha256"),
            ],
        };
        assert_eq!(
            best_build(&dated).map(|a| a.name.as_str()),
            Some("ffmpeg-n9.0.2-47-gb204e94e90-win64-lgpl-shared-9.0.zip")
        );
        let uploading = Release {
            published_at: "2026-11-05T12:50:00Z".into(),
            assets: vec![asset("ffmpeg-n9.0-latest-win64-lgpl-shared-9.0.zip")],
        };
        let mut releases = [dated, uploading];
        releases.sort_by(|a, b| b.published_at.cmp(&a.published_at));
        let pick = releases.iter().find_map(|r| {
            let has_sums = r.assets.iter().any(|a| a.name == "checksums.sha256");
            best_build(r).filter(|_| has_sums).map(|a| a.name.clone())
        });
        assert_eq!(
            pick.as_deref(),
            Some("ffmpeg-n9.0.2-47-gb204e94e90-win64-lgpl-shared-9.0.zip")
        );
    }

    #[test]
    fn unpacks_only_bin_files() {
        let dir = tempfile::tempdir().unwrap();
        let zip_path = dir.path().join("b.zip");
        {
            use std::io::Write;
            let mut w = zip::ZipWriter::new(std::fs::File::create(&zip_path).unwrap());
            let opts = zip::write::SimpleFileOptions::default();
            for (name, data) in [
                ("ffmpeg-n9.0/bin/ffmpeg.exe", "exe"),
                ("ffmpeg-n9.0/bin/avcodec-62.dll", "dll"),
                ("ffmpeg-n9.0/doc/readme.txt", "doc"),
                ("ffmpeg-n9.0/LICENSE.txt", "lic"),
            ] {
                w.start_file(name, opts).unwrap();
                w.write_all(data.as_bytes()).unwrap();
            }
            w.finish().unwrap();
        }
        let exe = unpack(&zip_path, dir.path(), "9.0.20261028", "https://x/").unwrap();
        let folder = exe.parent().unwrap();
        assert_eq!(std::fs::read_to_string(&exe).unwrap(), "exe");
        assert!(folder.join("avcodec-62.dll").is_file());
        assert!(!folder.join("readme.txt").exists());
        assert!(!folder.join("LICENSE.txt").exists());
    }
}