//! Website blocking for Hard Mode sessions.
//!
//! Mechanism: the Windows `hosts` file. While a Hard Mode session is
//! active, every configured site (plus its `www.` variant, plus any
//! companion domains such as YouTube's short links and embeds) is mapped
//! to `127.0.0.1` inside a marked block, so no browser on the machine can
//! reach it. When the session ends — or the app quits, panics, or starts
//! up again — the marked block is removed, so a site can never stay
//! blocked after Focus Lock is gone.
//!
//! One honest limitation: a hosts file has no wildcards, so it cannot
//! cover subdomains such as `*.googlevideo.com` — the stream of a YouTube
//! video that is *already playing* when the session starts keeps flowing
//! until its tab is closed. The block does stop any *new* YouTube page,
//! short link, or embed from opening during the session.
//!
//! Writing the hosts file needs administrator rights. If the app was not
//! started with "Run as administrator", applying the block fails and the
//! caller must surface that (a Hard session with sites configured refuses
//! to start in that case, instead of silently not blocking anything).
//!
//! Only the marked block is ever touched: the rest of the hosts file is
//! preserved byte-for-byte, and an already-applied block is replaced, not
//! duplicated.

use std::path::PathBuf;

/// Maximum number of blocked sites (each also blocks its `www.` variant).
pub const MAX_BLOCKED_SITES: usize = 10;

const BLOCK_START: &str = "# FocusLock block start - do not edit manually";
const BLOCK_END: &str = "# FocusLock block end";

/// Normalizes one user-entered site to its bare host, e.g.
/// `"https://www.instagram.com/reels"` -> `Some("instagram.com")`.
/// Returns `None` for empty or invalid input.
pub fn normalize_site(raw: &str) -> Option<String> {
    let mut host = raw.trim().to_lowercase();
    if host.is_empty() {
        return None;
    }
    for prefix in ["https://", "http://"] {
        if let Some(rest) = host.strip_prefix(prefix) {
            host = rest.to_string();
            break;
        }
    }
    // Drop any path, query, fragment or port: keep only the host part.
    let host = host
        .split(|c: char| matches!(c, '/' | '?' | '#' | ':'))
        .next()
        .unwrap_or("")
        .trim()
        .trim_end_matches('.');
    let host = host.strip_prefix("www.").unwrap_or(host);
    if host.is_empty()
        || host == "localhost"
        || !host.contains('.')
        || host.len() > 253
        || host.starts_with('-')
        || host.starts_with('.')
        || host.ends_with('-')
        || host.ends_with('.')
        || host.contains("..")
        || !host
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '.')
    {
        return None;
    }
    Some(host.to_string())
}

/// Parses free-form user input (comma, semicolon, space or newline
/// separated) into a deduplicated list of bare hosts, capped at
/// [`MAX_BLOCKED_SITES`]. Invalid entries are skipped silently.
pub fn parse_blocked_sites(raw: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for part in raw.split(|c: char| c == ',' || c == ';' || c.is_whitespace()) {
        if let Some(site) = normalize_site(part) {
            if !out.contains(&site) {
                out.push(site);
            }
            if out.len() >= MAX_BLOCKED_SITES {
                break;
            }
        }
    }
    out
}

/// Both hostnames blocked for one configured site: the bare host and its
/// `www.` variant.
fn blocked_hosts(site: &str) -> Vec<String> {
    vec![site.to_string(), format!("www.{site}")]
}

/// Extra exact hostnames blocked together with a site, e.g. YouTube's
/// short links and privacy-enhanced embeds. Only exact hosts: a hosts
/// file has no wildcards, so this cannot cover `*.googlevideo.com`
/// subdomains (see the module docs). These companions are expanded only
/// when the block is written; the user's configured list is unchanged.
fn companion_domains(site: &str) -> &'static [&'static str] {
    match site {
        "youtube.com" | "youtu.be" => &["youtube.com", "youtu.be", "youtube-nocookie.com"],
        _ => &[],
    }
}

/// The marked hosts-file block for the given sites.
fn build_block(sites: &[String]) -> String {
    let mut block = String::from(BLOCK_START);
    block.push('\n');
    let mut hosts: Vec<String> = Vec::new();
    for site in sites {
        for host in blocked_hosts(site) {
            if !hosts.contains(&host) {
                hosts.push(host);
            }
        }
        for companion in companion_domains(site) {
            for host in blocked_hosts(companion) {
                if !hosts.contains(&host) {
                    hosts.push(host);
                }
            }
        }
    }
    for host in hosts {
        block.push_str(&format!("127.0.0.1 {host}\n"));
    }
    block.push_str(BLOCK_END);
    block.push('\n');
    block
}

/// Removes the FocusLock block from hosts-file content, if present.
fn strip_block(content: &str) -> String {
    let mut out = String::new();
    let mut inside = false;
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed == BLOCK_START {
            inside = true;
            continue;
        }
        if trimmed == BLOCK_END {
            inside = false;
            continue;
        }
        if !inside {
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

/// Path of the Windows hosts file.
pub fn hosts_path() -> PathBuf {
    if let Some(root) = std::env::var_os("SystemRoot") {
        PathBuf::from(root)
            .join("System32")
            .join("drivers")
            .join("etc")
            .join("hosts")
    } else {
        PathBuf::from(r"C:\Windows\System32\drivers\etc\hosts")
    }
}

fn flush_dns() {
    // Best effort only: a stale resolver cache would keep serving the
    // site for a while after the hosts file changes. Never fails the call.
    #[cfg(target_os = "windows")]
    {
        let _ = std::process::Command::new("ipconfig")
            .args(["/flushdns"])
            .output();
    }
}

fn write_hosts(path: &PathBuf, content: &str) -> Result<(), String> {
    std::fs::write(path, content).map_err(|_| {
        "نتوانستم فایل hosts ویندوز را بنویسم. برنامه را با «Run as administrator» اجرا کن تا بلاک سایت کار کند."
            .to_string()
    })
}

/// Applies the block for `sites` to the hosts file at `path`, replacing
/// any previous FocusLock block. An empty list just removes the block.
pub fn apply_block_to(path: &PathBuf, sites: &[String]) -> Result<(), String> {
    let content = std::fs::read_to_string(path).map_err(|_| {
        "فایل hosts ویندوز پیدا نشد.".to_string()
    })?;
    let mut stripped = strip_block(&content);
    if !sites.is_empty() {
        if !stripped.is_empty() && !stripped.ends_with('\n') {
            stripped.push('\n');
        }
        stripped.push_str(&build_block(sites));
    }
    if stripped != content {
        write_hosts(path, &stripped)?;
    }
    Ok(())
}

/// Removes the FocusLock block from the hosts file at `path`, if present.
pub fn remove_block_from(path: &PathBuf) -> Result<(), String> {
    let Ok(content) = std::fs::read_to_string(path) else {
        // No hosts file to clean up; nothing to do.
        return Ok(());
    };
    let stripped = strip_block(&content);
    if stripped != content {
        write_hosts(path, &stripped)?;
    }
    Ok(())
}

/// Applies the block for `sites` to the real Windows hosts file.
pub fn apply_block(sites: &[String]) -> Result<(), String> {
    let path = hosts_path();
    apply_block_to(&path, sites)?;
    flush_dns();
    Ok(())
}

/// Removes the FocusLock block from the real Windows hosts file, if present.
pub fn remove_block() -> Result<(), String> {
    let path = hosts_path();
    remove_block_from(&path)?;
    flush_dns();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{apply_block_to, build_block, normalize_site, parse_blocked_sites, remove_block_from, strip_block};
    use std::io::Write;

    fn temp_hosts(content: &str) -> std::path::PathBuf {
        let path = std::env::temp_dir().join(format!(
            "focuslock-hosts-test-{}.txt",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let mut f = std::fs::File::create(&path).unwrap();
        f.write_all(content.as_bytes()).unwrap();
        path
    }

    #[test]
    fn normalize_site_strips_scheme_www_and_path() {
        assert_eq!(
            normalize_site("https://www.instagram.com/reels"),
            Some("instagram.com".to_string())
        );
        assert_eq!(
            normalize_site("  YouTube.com:443/watch "),
            Some("youtube.com".to_string())
        );
        assert_eq!(normalize_site("example.com"), Some("example.com".to_string()));
        assert_eq!(normalize_site(""), None);
        assert_eq!(normalize_site("localhost"), None);
        assert_eq!(normalize_site("no-dot"), None);
        assert_eq!(normalize_site("exa mple.com"), None);
        assert_eq!(normalize_site("http://"), None);
    }

    #[test]
    fn parse_blocked_sites_dedupes_and_caps() {
        let sites = parse_blocked_sites("instagram.com, https://www.youtube.com, instagram.com bad..host, x.com");
        assert_eq!(sites, vec!["instagram.com", "youtube.com", "x.com"]);
        let many = (0..20).map(|i| format!("site{i}.com")).collect::<Vec<_>>().join(",");
        assert_eq!(parse_blocked_sites(&many).len(), super::MAX_BLOCKED_SITES);
    }

    #[test]
    fn block_roundtrip_keeps_other_lines() {
        let path = temp_hosts("# Copyright\n127.0.0.1 localhost\n");
        let sites = vec!["instagram.com".to_string()];
        apply_block_to(&path, &sites).unwrap();
        let after = std::fs::read_to_string(&path).unwrap();
        assert!(after.contains("# Copyright"));
        assert!(after.contains("127.0.0.1 localhost"));
        assert!(after.contains("127.0.0.1 instagram.com"));
        assert!(after.contains("127.0.0.1 www.instagram.com"));
        assert!(after.contains("# FocusLock block start"));

        // Applying again must not duplicate the block.
        apply_block_to(&path, &sites).unwrap();
        let again = std::fs::read_to_string(&path).unwrap();
        assert_eq!(again.matches("# FocusLock block start").count(), 1);

        remove_block_from(&path).unwrap();
        let cleaned = std::fs::read_to_string(&path).unwrap();
        assert!(!cleaned.contains("instagram.com"));
        assert!(cleaned.contains("# Copyright"));
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn youtube_block_includes_short_links_and_embeds() {
        let block = build_block(&["youtube.com".to_string()]);
        assert!(block.contains("127.0.0.1 youtube.com\n"));
        assert!(block.contains("127.0.0.1 www.youtube.com\n"));
        assert!(block.contains("127.0.0.1 youtu.be\n"));
        assert!(block.contains("127.0.0.1 www.youtube-nocookie.com\n"));
        // No duplicate lines for the configured site itself.
        assert_eq!(block.matches("127.0.0.1 youtube.com\n").count(), 1);
        // Entering the short link implies the main site too.
        let short = build_block(&["youtu.be".to_string()]);
        assert!(short.contains("127.0.0.1 youtube.com\n"));
        // A plain site gets no companions.
        let plain = build_block(&["example.com".to_string()]);
        assert!(!plain.contains("youtu.be"));
        assert!(!plain.contains("youtube-nocookie.com"));
    }

    #[test]
    fn strip_block_removes_only_the_marked_lines() {
        let content = "127.0.0.1 localhost\n# FocusLock block start - do not edit manually\n127.0.0.1 a.com\n# FocusLock block end\n10.0.0.1 other\n";
        let stripped = strip_block(content);
        assert_eq!(stripped, "127.0.0.1 localhost\n10.0.0.1 other\n");
        assert_eq!(build_block(&["a.com".to_string()]).lines().count(), 4);
    }
}
