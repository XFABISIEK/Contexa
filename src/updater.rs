//! Self-update: checks GitHub Releases for a newer `contexa.exe`, downloads
//! it and (optionally) swaps the executable in place.
//!
//! HTTPS is done by the system `curl` (ships with Windows 10/11 and most
//! Unix systems), so building needs no TLS dependency and no C compiler.
//! The downloaded file is verified against the release asset's SHA-256
//! digest when GitHub provides one.

use serde_json::Value;
use std::cmp::Ordering;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::{channel, Receiver};

pub const REPO: &str = "XFABISIEK/Contexa";
pub const ASSET_NAME: &str = "contexa-windows-x64.exe";

/// Release asset file name for an OS/arch pair, matching the Release
/// workflow matrix. Windows builds run under emulation on ARM64, so any
/// Windows arch maps to the x64 asset. `None` for unsupported combos.
pub fn asset_name_for(os: &str, arch: &str) -> Option<&'static str> {
    match (os, arch) {
        ("windows", _) => Some("contexa-windows-x64.exe"),
        ("macos", "aarch64") => Some("contexa-macos-arm64"),
        ("macos", "x86_64") => Some("contexa-macos-x64"),
        ("linux", "x86_64") => Some("contexa-linux-x64"),
        ("linux", "aarch64") => Some("contexa-linux-arm64"),
        _ => None,
    }
}


#[derive(Debug, Clone)]
pub struct ReleaseInfo {
    pub version: String,
    pub tag: String,
    pub url: String,
    pub asset_url: Option<String>,
    pub asset_name: String,
    pub digest: Option<String>,
}

pub fn current_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

fn curl_program() -> &'static str {
    if cfg!(windows) {
        "curl.exe"
    } else {
        "curl"
    }
}

fn run_curl(args: &[&str]) -> Result<std::process::Output, String> {
    Command::new(curl_program())
        .args(args)
        .output()
        .map_err(|err| format!("failed to run {}: {err}", curl_program()))
}

/// Fetches the latest published release from the GitHub API.
pub fn check_latest() -> Result<ReleaseInfo, String> {
    let url = format!("https://api.github.com/repos/{REPO}/releases/latest");
    let output = run_curl(&[
        "-fsSL",
        "--max-time",
        "10",
        "-H",
        "User-Agent: contexa",
        "-H",
        "Accept: application/vnd.github+json",
        &url,
    ])?;
    if !output.status.success() {
        return Err(format!("GitHub API request failed ({})", output.status));
    }
    parse_release(&String::from_utf8_lossy(&output.stdout))
}

pub fn parse_release(text: &str) -> Result<ReleaseInfo, String> {
    parse_release_for(text, std::env::consts::OS, std::env::consts::ARCH)
}

fn parse_release_for(text: &str, os: &str, arch: &str) -> Result<ReleaseInfo, String> {
    let value: Value =
        serde_json::from_str(text).map_err(|err| format!("bad release JSON: {err}"))?;
    let tag = value
        .get("tag_name")
        .and_then(|t| t.as_str())
        .unwrap_or_default()
        .to_string();
    if tag.is_empty() {
        return Err("release has no tag_name".to_string());
    }
    let version = tag.trim_start_matches('v').to_string();
    let url = value
        .get("html_url")
        .and_then(|u| u.as_str())
        .unwrap_or_default()
        .to_string();
    let want = asset_name_for(os, arch).unwrap_or(ASSET_NAME);
    let (asset_name, asset_url, digest) = select_asset(
        value
            .get("assets")
            .cloned()
            .unwrap_or(Value::Null),
        want,
    );
    Ok(ReleaseInfo {
        version,
        tag,
        url,
        asset_url,
        asset_name,
        digest,
    })
}

/// Picks this platform's asset: exact name first. On Windows any `.exe`
/// asset is accepted as a fallback (older releases only ship that).
fn select_asset(assets: Value, want: &str) -> (String, Option<String>, Option<String>) {
    let Some(list) = assets.as_array() else {
        return (want.to_string(), None, None);
    };
    let pick = |predicate: &dyn Fn(&str) -> bool| {
        list.iter().find_map(|asset| {
            let name = asset.get("name").and_then(|n| n.as_str()).unwrap_or("");
            if predicate(name) {
                Some(asset.clone())
            } else {
                None
            }
        })
    };
    let chosen = pick(&|name| name == want)
        .or_else(|| pick(&|name| want.ends_with(".exe") && name.ends_with(".exe")));
    match chosen {
        Some(asset) => (
            asset
                .get("name")
                .and_then(|n| n.as_str())
                .unwrap_or(want)
                .to_string(),
            asset
                .get("browser_download_url")
                .and_then(|u| u.as_str())
                .map(|u| u.to_string()),
            asset
                .get("digest")
                .and_then(|d| d.as_str())
                .map(|d| d.to_string()),
        ),
        None => (want.to_string(), None, None),
    }
}

/// Numeric dotted-version comparison (`1.10` > `1.9`, `v1.2` == `1.2.0`).
pub fn is_newer(current: &str, latest: &str) -> bool {
    compare_versions(current, latest) == Ordering::Less
}

fn compare_versions(a: &str, b: &str) -> Ordering {
    let parse = |text: &str| -> Vec<u64> {
        text.trim_start_matches('v')
            .split(|c: char| !c.is_ascii_digit())
            .filter(|part| !part.is_empty())
            .map(|part| part.parse().unwrap_or(0))
            .collect()
    };
    let (pa, pb) = (parse(a), parse(b));
    for index in 0..pa.len().max(pb.len()) {
        let (x, y) = (
            pa.get(index).copied().unwrap_or(0),
            pb.get(index).copied().unwrap_or(0),
        );
        match x.cmp(&y) {
            Ordering::Equal => continue,
            ordering => return ordering,
        }
    }
    Ordering::Equal
}

/// Runs the release check on a background thread; the receiver gets exactly
/// one result (the event loop polls it after events, never busy-waits).
pub fn spawn_check() -> Receiver<Result<ReleaseInfo, String>> {
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        let _ = tx.send(check_latest());
    });
    rx
}

/// Downloads the release asset, verifies its SHA-256 (when the release
/// provides a digest), swaps it in place of the current executable and —
/// when `respawn` is set — launches the new version. On Windows a running
/// executable cannot be overwritten but can be renamed aside, which is
/// what makes the swap work; the `.old` copy is cleaned up on next start.
pub fn install_update(info: &ReleaseInfo, respawn: bool) -> Result<PathBuf, String> {
    let Some(asset_url) = &info.asset_url else {
        return Err(format!(
            "release {} has no asset for this platform",
            info.tag
        ));
    };
    let exe = std::env::current_exe()
        .map_err(|err| format!("cannot locate current executable: {err}"))?;
    let suffix = if info.asset_name.ends_with(".exe") {
        ".exe"
    } else {
        ""
    };
    let tmp =
        std::env::temp_dir().join(format!("contexa-update-{}{suffix}", info.version));
    let tmp_str = tmp.to_string_lossy().into_owned();
    let output = run_curl(&[
        "-fSL",
        "--retry",
        "2",
        "--connect-timeout",
        "10",
        "--max-time",
        "180",
        "-o",
        &tmp_str,
        asset_url,
    ])?;
    if !output.status.success() {
        let _ = fs::remove_file(&tmp);
        return Err(format!("download failed ({})", output.status));
    }
    if let Some(digest) = &info.digest {
        if let Some(expected) = digest.strip_prefix("sha256:") {
            let actual = sha256_file_hex(&tmp)?;
            if !actual.eq_ignore_ascii_case(expected) {
                let _ = fs::remove_file(&tmp);
                return Err("downloaded file checksum mismatch — update aborted".to_string());
            }
        }
    }

    let old = exe.with_extension("exe.old");
    if old.exists() {
        let _ = fs::remove_file(&old);
    }
    fs::rename(&exe, &old)
        .map_err(|err| format!("cannot set aside current executable: {err}"))?;
    if let Err(err) = fs::copy(&tmp, &exe) {
        let _ = fs::rename(&old, &exe);
        let _ = fs::remove_file(&tmp);
        return Err(format!("cannot install new executable: {err}"));
    }
    let _ = fs::remove_file(&tmp);
    // The downloaded file has no execute bit; the installed binary needs one.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&exe, fs::Permissions::from_mode(0o755));
    }

    if respawn {
        let args: Vec<String> = std::env::args().skip(1).collect();
        Command::new(&exe)
            .args(&args)
            .spawn()
            .map_err(|err| format!("installed but failed to restart: {err}"))?;
    }
    Ok(exe)
}

/// Deletes the previous version's `.old` executable left by an update.
pub fn cleanup_stale_old() {
    if let Ok(exe) = std::env::current_exe() {
        let old = exe.with_extension("exe.old");
        if old.is_file() {
            let _ = fs::remove_file(old);
        }
    }
}

// --- SHA-256 (compact, self-contained; verified against test vectors) -----

const SHA256_K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

struct Sha256 {
    state: [u32; 8],
    buf: [u8; 64],
    buflen: usize,
    total: u64,
}

impl Sha256 {
    fn new() -> Self {
        Sha256 {
            state: [
                0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
                0x5be0cd19,
            ],
            buf: [0; 64],
            buflen: 0,
            total: 0,
        }
    }

    fn update(&mut self, mut data: &[u8]) {
        self.total = self.total.wrapping_add(data.len() as u64);
        if self.buflen > 0 {
            let take = (64 - self.buflen).min(data.len());
            self.buf[self.buflen..self.buflen + take].copy_from_slice(&data[..take]);
            self.buflen += take;
            data = &data[take..];
            if self.buflen == 64 {
                let block = self.buf;
                self.compress(&block);
                self.buflen = 0;
            }
        }
        while data.len() >= 64 {
            let (block, rest) = data.split_at(64);
            let mut chunk = [0u8; 64];
            chunk.copy_from_slice(block);
            self.compress(&chunk);
            data = rest;
        }
        if !data.is_empty() {
            self.buf[..data.len()].copy_from_slice(data);
            self.buflen = data.len();
        }
    }

    fn finalize(mut self) -> [u8; 32] {
        let bitlen = self.total.wrapping_mul(8);
        self.update(&[0x80]);
        while self.buflen != 56 {
            self.update(&[0]);
        }
        self.buf[56..64].copy_from_slice(&bitlen.to_be_bytes());
        let block = self.buf;
        self.compress(&block);
        let mut out = [0u8; 32];
        for (index, word) in self.state.iter().enumerate() {
            out[index * 4..index * 4 + 4].copy_from_slice(&word.to_be_bytes());
        }
        out
    }

    fn compress(&mut self, block: &[u8; 64]) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                block[i * 4],
                block[i * 4 + 1],
                block[i * 4 + 2],
                block[i * 4 + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let (mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h) = (
            self.state[0], self.state[1], self.state[2], self.state[3], self.state[4],
            self.state[5], self.state[6], self.state[7],
        );
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ (!e & g);
            let t1 = h
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(SHA256_K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            h = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        self.state[0] = self.state[0].wrapping_add(a);
        self.state[1] = self.state[1].wrapping_add(b);
        self.state[2] = self.state[2].wrapping_add(c);
        self.state[3] = self.state[3].wrapping_add(d);
        self.state[4] = self.state[4].wrapping_add(e);
        self.state[5] = self.state[5].wrapping_add(f);
        self.state[6] = self.state[6].wrapping_add(g);
        self.state[7] = self.state[7].wrapping_add(h);
    }
}

fn to_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// SHA-256 hex digest of in-memory data (used by the skill installer to
/// recognise untouched v1 `contexa-control` installs).
pub fn sha256_hex(data: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(data);
    to_hex(&hasher.finalize())
}

fn sha256_file_hex(path: &Path) -> Result<String, String> {
    use std::io::Read;
    let mut file = fs::File::open(path)
        .map_err(|err| format!("cannot open downloaded file: {err}"))?;
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; 8192];
    loop {
        let read = file
            .read(&mut buffer)
            .map_err(|err| format!("cannot read downloaded file: {err}"))?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(to_hex(&hasher.finalize()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn sha256_matches_known_vectors() {
        let digest = |data: &[u8]| {
            let mut hasher = Sha256::new();
            hasher.update(data);
            to_hex(&hasher.finalize())
        };
        assert_eq!(
            digest(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            digest(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            digest(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
    }

    #[test]
    fn version_comparison_is_numeric() {
        assert!(is_newer("1.0.0", "1.0.1"));
        assert!(is_newer("1.9", "1.10"));
        assert!(!is_newer("v1.2", "1.2.0"));
        assert!(!is_newer("2.0", "1.9.9"));
    }

    #[test]
    fn parse_release_picks_windows_asset_and_digest() {
        let body = json!({
            "tag_name": "v1.2.3",
            "html_url": "https://github.com/XFABISIEK/Contexa/releases/tag/v1.2.3",
            "assets": [
                {"name": "notes.txt", "browser_download_url": "https://example/notes.txt"},
                {"name": "contexa-windows-x64.exe", "browser_download_url": "https://example/contexa.exe", "digest": "sha256:deadbeef"},
            ],
        })
        .to_string();
        let info = parse_release_for(&body, "windows", "x86_64").unwrap();
        assert_eq!(info.version, "1.2.3");
        assert_eq!(info.asset_name, "contexa-windows-x64.exe");
        assert_eq!(info.asset_url.as_deref(), Some("https://example/contexa.exe"));
        assert_eq!(info.digest.as_deref(), Some("sha256:deadbeef"));
    }

    #[test]
    fn parse_release_picks_platform_asset() {
        let body = json!({
            "tag_name": "v2.0.0",
            "html_url": "https://example/v2.0.0",
            "assets": [
                {"name": "contexa-windows-x64.exe", "browser_download_url": "https://example/win.exe"},
                {"name": "contexa-linux-x64", "browser_download_url": "https://example/linux"},
                {"name": "contexa-macos-arm64", "browser_download_url": "https://example/mac"},
            ],
        })
        .to_string();
        assert_eq!(
            parse_release_for(&body, "linux", "x86_64")
                .unwrap()
                .asset_name,
            "contexa-linux-x64"
        );
        assert_eq!(
            parse_release_for(&body, "macos", "aarch64")
                .unwrap()
                .asset_name,
            "contexa-macos-arm64"
        );
        // Missing platform asset: name falls back, url stays None so the
        // installer reports it instead of downloading the wrong binary.
        let info = parse_release_for(&body, "macos", "x86_64").unwrap();
        assert_eq!(info.asset_name, "contexa-macos-x64");
        assert_eq!(info.asset_url, None);
        assert_eq!(
            asset_name_for("windows", "aarch64"),
            Some("contexa-windows-x64.exe")
        );
        assert_eq!(asset_name_for("plan9", "x86_64"), None);
    }
}
