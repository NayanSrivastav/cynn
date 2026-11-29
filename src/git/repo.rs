use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::process::Command;

/// Commit metadata extracted from git history
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommitInfo {
    pub sha: String,
    pub short_sha: String,
    pub author_name: String,
    pub author_email: String,
    pub author_date: String,
    pub subject: String,
    pub body: String,
}

/// A line blame entry from git blame --line-porcelain
#[derive(Debug, Clone)]
pub struct BlameEntry {
    pub sha: String,
    pub original_line: usize,
    pub final_line: usize,
    pub author: String,
    pub author_mail: String,
    pub author_time: i64,
    pub summary: String,
    pub code: String,
    pub filename: String,
}

/// Remote platform classification
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PlatformKind {
    GitHub,
    GitLab,
    Bitbucket,
    Generic,
}

impl std::fmt::Display for PlatformKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::GitHub => write!(f, "GitHub"),
            Self::GitLab => write!(f, "GitLab"),
            Self::Bitbucket => write!(f, "Bitbucket"),
            Self::Generic => write!(f, "Generic Git"),
        }
    }
}

/// Structured metadata about a remote origin repository
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemoteInfo {
    pub platform: PlatformKind,
    pub host: String,
    pub owner_repo: String,
    pub raw_url: String,
}

static WARNED_UNKNOWN_SHAS: std::sync::Mutex<Option<std::collections::HashSet<String>>> =
    std::sync::Mutex::new(None);

fn warn_unknown_sha(sha: &str) {
    let msg = format!("Warning: skipping unknown commit in ignore revs: {sha}");
    if let Ok(mut guard) = WARNED_UNKNOWN_SHAS.lock() {
        let set = guard.get_or_insert_with(std::collections::HashSet::new);
        if set.insert(sha.to_string()) {
            eprintln!("{msg}");
        }
    } else {
        eprintln!("{msg}");
    }
}

/// Prepared ignore-rev options for git blame traversal
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PreparedIgnoreArgs {
    pub ignore_file: Option<PathBuf>,
    pub cli_revs: Vec<String>,
    pub all_ignored_revs: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct IgnoreCacheKey {
    repo_root: PathBuf,
    custom_file: Option<PathBuf>,
    file_mtime: Option<std::time::SystemTime>,
    ignore_revs: Vec<String>,
}

static IGNORE_ARGS_CACHE: std::sync::Mutex<
    Option<std::collections::HashMap<IgnoreCacheKey, PreparedIgnoreArgs>>,
> = std::sync::Mutex::new(None);

/// Check if a string represents a remote Git repository URL
pub fn is_remote_repo_url(s: &str) -> bool {
    let trimmed = s.trim();
    trimmed.starts_with("https://")
        || trimmed.starts_with("http://")
        || trimmed.starts_with("git@")
        || trimmed.starts_with("ssh://")
        || trimmed.starts_with("git://")
        || trimmed.starts_with("file://")
}

/// Determine the root cache directory for remote clones
pub fn get_remotes_cache_dir() -> PathBuf {
    if let Ok(dir) = std::env::var("CYNN_CACHE_DIR") {
        return PathBuf::from(dir).join("remotes");
    }
    if let Ok(xdg) = std::env::var("XDG_CACHE_HOME") {
        return PathBuf::from(xdg).join("cynn").join("remotes");
    }
    if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
        return home.join(".cache").join("cynn").join("remotes");
    }
    if let Some(profile) = std::env::var_os("USERPROFILE").map(PathBuf::from) {
        return profile.join(".cache").join("cynn").join("remotes");
    }
    std::env::temp_dir().join("cynn").join("remotes")
}

/// Compute a deterministic, collision-safe cache directory path for a remote repository URL
pub fn cache_dir_for_remote_url(cache_dir: &Path, url: &str) -> PathBuf {
    use std::collections::hash_map::DefaultHasher;
    use std::hash::{Hash, Hasher};

    let trimmed = url.trim().trim_end_matches(".git");
    let parts: Vec<&str> = trimmed
        .split(['/', ':', '@'])
        .filter(|s| {
            !s.is_empty()
                && *s != "https"
                && *s != "http"
                && *s != "ssh"
                && *s != "git"
                && !s.contains('.')
        })
        .collect();

    let prefix = if parts.len() >= 2 {
        format!("{}-{}", parts[parts.len() - 2], parts[parts.len() - 1])
    } else if let Some(last) = parts.last() {
        (*last).to_string()
    } else {
        "repo".to_string()
    };

    let mut hasher = DefaultHasher::new();
    trimmed.to_lowercase().hash(&mut hasher);
    let hash = format!("{:012x}", hasher.finish());

    cache_dir.join(format!("{prefix}-{hash}"))
}

/// Check if a directory is a valid Git repository with a functional worktree
pub fn is_valid_git_repo(path: &Path) -> bool {
    if !path.is_dir() {
        return false;
    }
    Command::new("git")
        .args(["rev-parse", "--is-inside-work-tree"])
        .current_dir(path)
        .output()
        .is_ok_and(|out| {
            out.status.success() && String::from_utf8_lossy(&out.stdout).trim() == "true"
        })
}

/// Check if a Git repository was cloned with partial/blobless settings
pub fn is_partial_or_promisor_repo(repo_dir: &Path) -> bool {
    Command::new("git")
        .args(["config", "--bool", "remote.origin.promisor"])
        .current_dir(repo_dir)
        .output()
        .is_ok_and(|out| {
            out.status.success() && String::from_utf8_lossy(&out.stdout).trim() == "true"
        })
}

/// Check out a branch, tag, or commit in the repository directory
fn checkout_ref(repo_dir: &Path, git_ref: &str) {
    let trimmed = git_ref.trim();
    if trimmed.is_empty() {
        return;
    }

    // Check if HEAD is already pointing to the requested ref
    let current_head = Command::new("git")
        .args(["rev-parse", "--abbrev-ref", "HEAD"])
        .current_dir(repo_dir)
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string());

    if let Some(ref head) = current_head {
        if head == trimmed {
            return;
        }
    }

    let status = Command::new("git")
        .args(["checkout", trimmed])
        .current_dir(repo_dir)
        .status();

    if let Ok(s) = status {
        if !s.success() {
            // Attempt tracking checkout for remote branch
            let _ = Command::new("git")
                .args(["checkout", "-B", trimmed, &format!("origin/{trimmed}")])
                .current_dir(repo_dir)
                .status();
        }
    }
}

/// Clone a remote repository into cache or open it if already cached
pub fn clone_or_open_remote(url: &str, git_ref: Option<&str>) -> Result<PathBuf, String> {
    let cache_dir = get_remotes_cache_dir();
    let dest_dir = cache_dir_for_remote_url(&cache_dir, url);

    if is_valid_git_repo(&dest_dir) {
        // If the cached repo is an old blobless/partial clone, remove it so it can be cloned fully
        if is_partial_or_promisor_repo(&dest_dir) {
            if !crate::enrich::provider::is_non_interactive() {
                eprintln!("Cached repository is a partial/blobless clone; upgrading to a full clone for archaeology...");
            }
            let _ = std::fs::remove_dir_all(&dest_dir);
        } else {
            if let Some(r) = git_ref {
                checkout_ref(&dest_dir, r);
            }
            return Ok(dest_dir);
        }
    }

    if dest_dir.exists() {
        let _ = std::fs::remove_dir_all(&dest_dir);
    }

    std::fs::create_dir_all(&cache_dir).map_err(|e| {
        format!(
            "Failed to create cache directory '{}': {e}",
            cache_dir.display()
        )
    })?;

    if !crate::enrich::provider::is_non_interactive() {
        eprintln!("Cloning remote repository '{url}' into cache...");
    }

    // Direct standard full clone to store all blobs locally in packfiles for local-speed archaeology
    let clone_status = Command::new("git")
        .args(["clone", url])
        .arg(&dest_dir)
        .status();

    match clone_status {
        Ok(s) if s.success() && is_valid_git_repo(&dest_dir) => {}
        Ok(s) => {
            if dest_dir.exists() {
                let _ = std::fs::remove_dir_all(&dest_dir);
            }
            return Err(format!("git clone failed with exit status {s}"));
        }
        Err(e) => {
            if dest_dir.exists() {
                let _ = std::fs::remove_dir_all(&dest_dir);
            }
            return Err(format!("Failed to execute git clone: {e}"));
        }
    }

    if let Some(r) = git_ref {
        checkout_ref(&dest_dir, r);
    }

    Ok(dest_dir)
}

pub struct GitRepo {
    pub root: PathBuf,
}

impl GitRepo {
    /// Discover local Git repository or clone remote repository URL into cache
    pub fn discover_or_clone(path_or_url: &Path, git_ref: Option<&str>) -> Result<Self, String> {
        let s = path_or_url.to_string_lossy();
        if is_remote_repo_url(&s) {
            let root = clone_or_open_remote(&s, git_ref)?;
            return Ok(Self { root });
        }
        Self::discover(path_or_url)
    }

    /// Discover the git repository root containing the given path
    pub fn discover(start_path: &Path) -> Result<Self, String> {
        let s = start_path.to_string_lossy();
        if is_remote_repo_url(&s) {
            let root = clone_or_open_remote(&s, None)?;
            return Ok(Self { root });
        }

        let output = Command::new("git")
            .arg("rev-parse")
            .arg("--show-toplevel")
            .current_dir(if start_path.is_dir() {
                start_path
            } else {
                start_path.parent().unwrap_or(Path::new("."))
            })
            .output()
            .map_err(|e| format!("Failed to execute git: {e}"))?;

        if !output.status.success() {
            return Err("Not inside a Git repository".to_string());
        }

        let root_str = String::from_utf8_lossy(&output.stdout).trim().to_string();
        Ok(Self {
            root: PathBuf::from(root_str),
        })
    }

    /// Extract structured remote repository information from the origin URL
    pub fn get_remote_info(&self) -> Option<RemoteInfo> {
        let output = Command::new("git")
            .args(["remote", "get-url", "origin"])
            .current_dir(&self.root)
            .output()
            .ok()?;

        if !output.status.success() {
            return None;
        }

        let raw = String::from_utf8_lossy(&output.stdout).trim().to_string();
        Self::parse_remote_url(&raw)
    }

    /// Extract the remote owner/repo identifier if origin is configured
    pub fn get_remote_repo(&self) -> Option<String> {
        self.get_remote_info().map(|r| r.owner_repo)
    }

    /// Parse a remote Git URL into structured platform, host, and owner/repo metadata
    #[allow(clippy::too_many_lines)]
    pub fn parse_remote_url(raw: &str) -> Option<RemoteInfo> {
        if raw.is_empty() {
            return None;
        }

        let mut cleaned = raw.trim();
        if let Some(idx) = cleaned.find('?') {
            cleaned = &cleaned[..idx];
        }
        if let Some(idx) = cleaned.find('#') {
            cleaned = &cleaned[..idx];
        }
        let trimmed = cleaned.trim_end_matches(".git");

        let (platform, host, owner_repo) =
            if let Some(rest) = trimmed.strip_prefix("git@github.com:") {
                (
                    PlatformKind::GitHub,
                    "github.com".to_string(),
                    clean_owner_repo(PlatformKind::GitHub, rest),
                )
            } else if let Some(rest) = trimmed.strip_prefix("https://github.com/") {
                (
                    PlatformKind::GitHub,
                    "github.com".to_string(),
                    clean_owner_repo(PlatformKind::GitHub, rest),
                )
            } else if let Some(rest) = trimmed.strip_prefix("ssh://git@github.com/") {
                (
                    PlatformKind::GitHub,
                    "github.com".to_string(),
                    clean_owner_repo(PlatformKind::GitHub, rest),
                )
            } else if let Some(rest) = trimmed.strip_prefix("git@gitlab.com:") {
                (
                    PlatformKind::GitLab,
                    "gitlab.com".to_string(),
                    clean_owner_repo(PlatformKind::GitLab, rest),
                )
            } else if let Some(rest) = trimmed.strip_prefix("https://gitlab.com/") {
                (
                    PlatformKind::GitLab,
                    "gitlab.com".to_string(),
                    clean_owner_repo(PlatformKind::GitLab, rest),
                )
            } else if let Some(rest) = trimmed.strip_prefix("ssh://git@gitlab.com/") {
                (
                    PlatformKind::GitLab,
                    "gitlab.com".to_string(),
                    clean_owner_repo(PlatformKind::GitLab, rest),
                )
            } else if let Some(rest) = trimmed.strip_prefix("git@bitbucket.org:") {
                (
                    PlatformKind::Bitbucket,
                    "bitbucket.org".to_string(),
                    clean_owner_repo(PlatformKind::Bitbucket, rest),
                )
            } else if let Some(rest) = trimmed.strip_prefix("https://bitbucket.org/") {
                (
                    PlatformKind::Bitbucket,
                    "bitbucket.org".to_string(),
                    clean_owner_repo(PlatformKind::Bitbucket, rest),
                )
            } else if let Some(idx) = trimmed.find("bitbucket.org/") {
                let rest = &trimmed[idx + "bitbucket.org/".len()..];
                (
                    PlatformKind::Bitbucket,
                    "bitbucket.org".to_string(),
                    clean_owner_repo(PlatformKind::Bitbucket, rest),
                )
            } else if trimmed.contains("gitlab") {
                let parts: Vec<&str> = trimmed
                    .split(['/', ':'])
                    .filter(|s| {
                        !s.is_empty() && *s != "https" && *s != "http" && *s != "ssh" && *s != "git"
                    })
                    .collect();
                if parts.len() >= 3 {
                    let host = parts[0].to_string();
                    let owner_repo = parts[1..].join("/");
                    (
                        PlatformKind::GitLab,
                        host,
                        clean_owner_repo(PlatformKind::GitLab, &owner_repo),
                    )
                } else {
                    (
                        PlatformKind::Generic,
                        "unknown".to_string(),
                        trimmed.to_string(),
                    )
                }
            } else {
                (
                    PlatformKind::Generic,
                    "generic".to_string(),
                    trimmed.to_string(),
                )
            };

        Some(RemoteInfo {
            platform,
            host,
            owner_repo: owner_repo.trim_matches('/').to_string(),
            raw_url: raw.trim().to_string(),
        })
    }

    /// Check for .git-blame-ignore-revs in repo root, git config blame.ignoreRevsFile, or custom path
    pub fn find_ignore_revs_file(&self, custom: Option<&Path>) -> Option<PathBuf> {
        if let Some(p) = custom {
            let full = if p.is_absolute() {
                p.to_path_buf()
            } else {
                self.root.join(p)
            };
            if full.is_file() {
                return Some(full);
            }
        }
        // 1. Direct file in repo root
        let default_file = self.root.join(".git-blame-ignore-revs");
        if default_file.is_file() {
            return Some(default_file);
        }
        // 2. Git config blame.ignoreRevsFile
        let output = Command::new("git")
            .arg("config")
            .arg("--get")
            .arg("blame.ignoreRevsFile")
            .current_dir(&self.root)
            .output()
            .ok()?;
        if output.status.success() {
            let path_str = String::from_utf8_lossy(&output.stdout).trim().to_string();
            if !path_str.is_empty() {
                let p = PathBuf::from(&path_str);
                let full_path = if p.is_absolute() {
                    p
                } else {
                    self.root.join(p)
                };
                if full_path.is_file() {
                    return Some(full_path);
                }
            }
        }
        None
    }

    /// Expand a short or full SHA (4+ characters) to its full 40/64 character hex commit SHA,
    /// verifying that it actually exists as a commit in this repository.
    pub fn expand_sha(&self, sha: &str) -> Option<String> {
        let trimmed = sha.trim();
        if trimmed.is_empty() || trimmed.len() < 4 {
            return None;
        }

        let output = Command::new("git")
            .args(["rev-parse", "--verify", "--quiet"])
            .arg(format!("{trimmed}^{{commit}}"))
            .current_dir(&self.root)
            .output()
            .ok()?;

        if output.status.success() {
            let full = String::from_utf8_lossy(&output.stdout).trim().to_string();
            if !full.is_empty() {
                return Some(full);
            }
        }

        None
    }

    fn sanitize_ignore_file(
        &self,
        file_path: &Path,
        all_ignored_revs: &mut Vec<String>,
    ) -> Option<PathBuf> {
        let content = std::fs::read_to_string(file_path).ok()?;
        let mut needs_sanitization = false;
        let mut expanded_lines = Vec::new();
        let mut valid_file_revs_count = 0;

        for line in content.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                expanded_lines.push(line.to_string());
                continue;
            }

            let (sha_part, comment_part) = if let Some(idx) = trimmed.find('#') {
                (trimmed[..idx].trim(), Some(&trimmed[idx..]))
            } else {
                (trimmed, None)
            };

            if sha_part.is_empty() {
                expanded_lines.push(line.to_string());
                continue;
            }

            if let Some(full) = self.expand_sha(sha_part) {
                if full != sha_part {
                    needs_sanitization = true;
                }
                all_ignored_revs.push(full.clone());
                valid_file_revs_count += 1;
                if let Some(comment) = comment_part {
                    expanded_lines.push(format!("{full} {comment}"));
                } else {
                    expanded_lines.push(full);
                }
            } else {
                needs_sanitization = true;
                warn_unknown_sha(sha_part);
            }
        }

        if !needs_sanitization {
            return Some(file_path.to_path_buf());
        }

        if valid_file_revs_count == 0 {
            return None;
        }

        let temp_path = std::env::temp_dir().join(format!(
            "cynn_ignore_revs_{}_{}.txt",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos())
        ));

        if std::fs::write(&temp_path, expanded_lines.join("\n") + "\n").is_ok() {
            Some(temp_path)
        } else {
            Some(file_path.to_path_buf())
        }
    }

    /// Prepare ignore-rev options, expanding any short SHAs into full hashes and
    /// skipping unknown commits (with a warning) so git blame never fails with "invalid object name".
    pub fn prepare_ignore_args(
        &self,
        custom: Option<&Path>,
        ignore_revs: &[String],
    ) -> PreparedIgnoreArgs {
        let ignore_file = self.find_ignore_revs_file(custom);
        let file_mtime = ignore_file
            .as_ref()
            .and_then(|f| std::fs::metadata(f).and_then(|m| m.modified()).ok());

        let cache_key = IgnoreCacheKey {
            repo_root: self.root.clone(),
            custom_file: custom.map(Path::to_path_buf),
            file_mtime,
            ignore_revs: ignore_revs.to_vec(),
        };

        if let Ok(mut guard) = IGNORE_ARGS_CACHE.lock() {
            let map = guard.get_or_insert_with(std::collections::HashMap::new);
            if let Some(cached) = map.get(&cache_key) {
                return cached.clone();
            }
        }

        let mut cli_revs = Vec::new();
        let mut all_ignored_revs = Vec::new();

        for rev in ignore_revs {
            let trimmed = rev.trim();
            if trimmed.is_empty() {
                continue;
            }
            if let Some(full) = self.expand_sha(trimmed) {
                cli_revs.push(full.clone());
                all_ignored_revs.push(full);
            } else {
                warn_unknown_sha(trimmed);
            }
        }

        let resolved_file = if let Some(ref file_path) = ignore_file {
            self.sanitize_ignore_file(file_path, &mut all_ignored_revs)
        } else {
            None
        };

        let result = PreparedIgnoreArgs {
            ignore_file: resolved_file,
            cli_revs,
            all_ignored_revs,
        };

        if let Ok(mut guard) = IGNORE_ARGS_CACHE.lock() {
            let map = guard.get_or_insert_with(std::collections::HashMap::new);
            map.insert(cache_key, result.clone());
        }

        result
    }

    /// Run git blame on a specific line or range with whitespace/noise filtering, ignore-revs, and movement detection
    pub fn blame_lines_with_options(
        &self,
        rel_path: &Path,
        start_line: usize,
        end_line: usize,
        ignore_whitespace: bool,
        custom_ignore_revs_file: Option<&Path>,
        ignore_revs: &[String],
    ) -> Result<Vec<BlameEntry>, String> {
        let mut cmd = Command::new("git");
        cmd.arg("blame")
            .arg("--line-porcelain")
            .arg(format!("-L{start_line},{end_line}"));

        if ignore_whitespace {
            cmd.arg("-w").arg("-C").arg("-C").arg("-M");
        }

        let prep = self.prepare_ignore_args(custom_ignore_revs_file, ignore_revs);

        if let Some(ref ignore_file) = prep.ignore_file {
            cmd.arg("--ignore-revs-file").arg(ignore_file);
        }

        for rev in &prep.cli_revs {
            cmd.arg("--ignore-rev").arg(rev);
        }

        cmd.arg("--").arg(rel_path).current_dir(&self.root);

        let output = cmd
            .output()
            .map_err(|e| format!("Failed to run git blame: {e}"))?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(format!("git blame failed: {stderr}"));
        }

        Ok(Self::parse_porcelain_blame(&String::from_utf8_lossy(
            &output.stdout,
        )))
    }

    /// Run git blame on a specific line or range with whitespace/noise filtering and movement detection
    pub fn blame_lines(
        &self,
        rel_path: &Path,
        start_line: usize,
        end_line: usize,
        ignore_whitespace: bool,
    ) -> Result<Vec<BlameEntry>, String> {
        self.blame_lines_with_options(rel_path, start_line, end_line, ignore_whitespace, None, &[])
    }

    /// Run both deep genesis blame (-w -C -C -M) and plain HEAD blame for comparison with ignore-rev options
    pub fn blame_lines_with_head_options(
        &self,
        rel_path: &Path,
        start_line: usize,
        end_line: usize,
        custom_ignore_revs_file: Option<&Path>,
        ignore_revs: &[String],
    ) -> Result<(Vec<BlameEntry>, Vec<BlameEntry>), String> {
        let genesis_blame = self.blame_lines_with_options(
            rel_path,
            start_line,
            end_line,
            true,
            custom_ignore_revs_file,
            ignore_revs,
        )?;

        let mut cmd = Command::new("git");
        cmd.arg("blame")
            .arg("--line-porcelain")
            .arg(format!("-L{start_line},{end_line}"));

        let prep = self.prepare_ignore_args(custom_ignore_revs_file, ignore_revs);

        if let Some(ref ignore_file) = prep.ignore_file {
            cmd.arg("--ignore-revs-file").arg(ignore_file);
        }

        for rev in &prep.cli_revs {
            cmd.arg("--ignore-rev").arg(rev);
        }

        cmd.arg("--").arg(rel_path).current_dir(&self.root);

        let output = cmd
            .output()
            .map_err(|e| format!("Failed to run HEAD git blame: {e}"))?;

        let head_blame = if output.status.success() {
            Self::parse_porcelain_blame(&String::from_utf8_lossy(&output.stdout))
        } else {
            genesis_blame.clone()
        };

        Ok((genesis_blame, head_blame))
    }

    /// Run both deep genesis blame (-w -C -C -M) and plain HEAD blame for comparison
    pub fn blame_lines_with_head(
        &self,
        rel_path: &Path,
        start_line: usize,
        end_line: usize,
    ) -> Result<(Vec<BlameEntry>, Vec<BlameEntry>), String> {
        self.blame_lines_with_head_options(rel_path, start_line, end_line, None, &[])
    }

    /// Get the unix timestamp of the most recent commit touching a file, skipping any ignored revisions
    pub fn get_file_last_modified_time_with_ignore(
        &self,
        rel_path: &Path,
        custom_ignore_revs_file: Option<&Path>,
        ignore_revs: &[String],
    ) -> Option<i64> {
        let git_path = rel_path.to_string_lossy().replace('\\', "/");
        let prep = self.prepare_ignore_args(custom_ignore_revs_file, ignore_revs);

        let output = Command::new("git")
            .args(["log", "-n", "10", "--format=%H %ct", "--"])
            .arg(&git_path)
            .current_dir(&self.root)
            .output()
            .ok()?;

        if !output.status.success() {
            return None;
        }

        let stdout = String::from_utf8_lossy(&output.stdout);
        for line in stdout.lines() {
            let mut parts = line.split_whitespace();
            let sha = parts.next()?;
            let ts_str = parts.next()?;
            let is_ignored = prep
                .all_ignored_revs
                .iter()
                .any(|r| sha.starts_with(r) || r.starts_with(sha));
            if !is_ignored {
                return ts_str.parse::<i64>().ok();
            }
        }
        None
    }

    /// Read lines of a file from the repository worktree, falling back to git show HEAD:<path>
    pub fn read_file_lines(&self, rel_path: &Path) -> Result<Vec<String>, String> {
        let abs_path = self.root.join(rel_path);
        if abs_path.is_file() {
            if let Ok(content) = std::fs::read_to_string(&abs_path) {
                return Ok(content.lines().map(String::from).collect());
            }
        }

        // Cross-platform normalization: git expects forward slashes
        let git_path = rel_path.to_string_lossy().replace('\\', "/");
        let output = Command::new("git")
            .arg("show")
            .arg(format!("HEAD:{git_path}"))
            .current_dir(&self.root)
            .output()
            .map_err(|e| format!("Failed to read file from git: {e}"))?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(format!("Could not read file '{git_path}': {stderr}"));
        }

        let content = String::from_utf8_lossy(&output.stdout);
        Ok(content.lines().map(String::from).collect())
    }

    /// Retrieve full commit metadata for a specific SHA
    pub fn get_commit(&self, sha: &str) -> Result<CommitInfo, String> {
        // Format: %H%x00%h%x00%an%x00%ae%x00%ad%x00%s%x00%b
        let output = Command::new("git")
            .arg("show")
            .arg("-s")
            .arg("--format=%H%x00%h%x00%an%x00%ae%x00%ad%x00%s%x00%b")
            .arg(sha)
            .current_dir(&self.root)
            .output()
            .map_err(|e| format!("Failed to execute git show: {e}"))?;

        if !output.status.success() {
            return Err(format!("Commit '{sha}' not found"));
        }

        let stdout = String::from_utf8_lossy(&output.stdout);
        let parts: Vec<&str> = stdout.split('\0').collect();

        if parts.len() < 7 {
            return Err(format!("Unexpected git show output format for '{sha}'"));
        }

        Ok(CommitInfo {
            sha: parts[0].to_string(),
            short_sha: parts[1].to_string(),
            author_name: parts[2].to_string(),
            author_email: parts[3].to_string(),
            author_date: parts[4].to_string(),
            subject: parts[5].to_string(),
            body: parts[6].trim().to_string(),
        })
    }

    /// Retrieve the unified diff patch for a given commit affecting a file.
    pub fn get_commit_diff(&self, sha: &str, rel_path: &Path) -> Result<String, String> {
        let output = Command::new("git")
            .arg("show")
            .arg("--format=format:")
            .arg("--no-prefix")
            .arg("--color=never")
            .arg(sha)
            .arg("--")
            .arg(rel_path)
            .current_dir(&self.root)
            .output()
            .map_err(|e| format!("Failed to execute git show diff: {e}"))?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(format!("git show diff failed: {stderr}"));
        }

        let diff = String::from_utf8_lossy(&output.stdout).trim().to_string();
        Ok(diff)
    }

    /// Trace the evolutionary history of a line range backward through the Git DAG.
    /// Returns the commits that touched this range, ordered from most recent to oldest.
    /// The last commit in this list is the True Genesis Commit where the lines were born.
    pub fn trace_line_evolution(
        &self,
        rel_path: &Path,
        start_line: usize,
        end_line: usize,
        ignore_whitespace: bool,
    ) -> Result<Vec<CommitInfo>, String> {
        let mut cmd = Command::new("git");
        cmd.arg("log")
            .arg(format!("-L{start_line},{end_line}:{}", rel_path.display()))
            .arg("-C")
            .arg("-C")
            .arg("-M")
            .arg("--no-patch")
            .arg("--format=%H%x00%h%x00%an%x00%ae%x00%ad%x00%s%x00%b%x1f");

        if ignore_whitespace {
            cmd.arg("-w");
        }

        cmd.current_dir(&self.root);

        let output = cmd
            .output()
            .map_err(|e| format!("Failed to run git log -L: {e}"))?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(format!("git log -L failed: {stderr}"));
        }

        let stdout = String::from_utf8_lossy(&output.stdout);
        let mut commits = Vec::new();

        for chunk in stdout.split('\x1f') {
            let trimmed = chunk.trim();
            if trimmed.is_empty() {
                continue;
            }
            let parts: Vec<&str> = trimmed.split('\0').collect();
            if parts.len() >= 7 {
                commits.push(CommitInfo {
                    sha: parts[0].to_string(),
                    short_sha: parts[1].to_string(),
                    author_name: parts[2].to_string(),
                    author_email: parts[3].to_string(),
                    author_date: parts[4].to_string(),
                    subject: parts[5].to_string(),
                    body: parts[6].trim().to_string(),
                });
            }
        }

        Ok(commits)
    }

    /// Parse output of git blame --line-porcelain
    fn parse_porcelain_blame(content: &str) -> Vec<BlameEntry> {
        let mut entries = Vec::new();
        let mut current_sha = String::new();
        let mut orig_line = 0;
        let mut final_line = 0;
        let mut author = String::new();
        let mut author_mail = String::new();
        let mut author_time = 0;
        let mut summary = String::new();
        let mut filename = String::new();

        for line in content.lines() {
            if let Some(rest) = line.strip_prefix('\t') {
                // The code line itself finishes a porcelain block
                entries.push(BlameEntry {
                    sha: current_sha.clone(),
                    original_line: orig_line,
                    final_line,
                    author: author.clone(),
                    author_mail: author_mail.clone(),
                    author_time,
                    summary: summary.clone(),
                    code: rest.to_string(),
                    filename: filename.clone(),
                });
            } else if line.len() >= 40 && line.chars().take(40).all(|c| c.is_ascii_hexdigit()) {
                let parts: Vec<&str> = line.split_whitespace().collect();
                if parts.len() >= 3 {
                    current_sha = parts[0].to_string();
                    orig_line = parts[1].parse().unwrap_or(0);
                    final_line = parts[2].parse().unwrap_or(0);
                }
            } else if let Some(val) = line.strip_prefix("author ") {
                author = val.to_string();
            } else if let Some(val) = line.strip_prefix("author-mail ") {
                author_mail = val.trim_matches(|c| c == '<' || c == '>').to_string();
            } else if let Some(val) = line.strip_prefix("author-time ") {
                author_time = val.parse().unwrap_or(0);
            } else if let Some(val) = line.strip_prefix("summary ") {
                summary = val.to_string();
            } else if let Some(val) = line.strip_prefix("filename ") {
                filename = val.to_string();
            }
        }

        entries
    }
}

fn clean_owner_repo(platform: PlatformKind, path: &str) -> String {
    let without_git = path.trim_end_matches(".git").trim_matches('/');
    match platform {
        PlatformKind::GitHub => {
            let s = without_git.split("/blob/").next().unwrap_or(without_git);
            s.split("/tree/")
                .next()
                .unwrap_or(s)
                .trim_matches('/')
                .to_string()
        }
        PlatformKind::GitLab => without_git
            .split("/-/")
            .next()
            .unwrap_or(without_git)
            .trim_matches('/')
            .to_string(),
        PlatformKind::Bitbucket => {
            let s = without_git.split("/src/").next().unwrap_or(without_git);
            let s = s.split("/commits/").next().unwrap_or(s);
            s.split("/pull-requests/")
                .next()
                .unwrap_or(s)
                .trim_matches('/')
                .to_string()
        }
        PlatformKind::Generic => without_git.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_remote_url_github() {
        let ssh = GitRepo::parse_remote_url("git@github.com:NayanSrivastav/cynn.git").unwrap();
        assert_eq!(ssh.platform, PlatformKind::GitHub);
        assert_eq!(ssh.host, "github.com");
        assert_eq!(ssh.owner_repo, "NayanSrivastav/cynn");

        let https = GitRepo::parse_remote_url("https://github.com/NayanSrivastav/cynn").unwrap();
        assert_eq!(https.platform, PlatformKind::GitHub);
        assert_eq!(https.owner_repo, "NayanSrivastav/cynn");
    }

    #[test]
    fn test_parse_remote_url_gitlab() {
        let web = GitRepo::parse_remote_url("https://gitlab.com/kbutu-group/postgre").unwrap();
        assert_eq!(web.platform, PlatformKind::GitLab);
        assert_eq!(web.host, "gitlab.com");
        assert_eq!(web.owner_repo, "kbutu-group/postgre");

        let web_file = GitRepo::parse_remote_url(
            "https://gitlab.com/kbutu-group/postgre/-/blob/main/README.md",
        )
        .unwrap();
        assert_eq!(web_file.platform, PlatformKind::GitLab);
        assert_eq!(web_file.owner_repo, "kbutu-group/postgre");

        let ssh = GitRepo::parse_remote_url("git@gitlab.com:kbutu-group/postgre.git").unwrap();
        assert_eq!(ssh.platform, PlatformKind::GitLab);
        assert_eq!(ssh.owner_repo, "kbutu-group/postgre");
    }

    #[test]
    fn test_parse_remote_url_bitbucket() {
        let web_with_query = GitRepo::parse_remote_url(
            "https://bitbucket.org/fargo3d/public/src/2f230c6334a85fbee3818bdf9ad9b3367c9f778b/?at=release%2Fpublic",
        )
        .unwrap();
        assert_eq!(web_with_query.platform, PlatformKind::Bitbucket);
        assert_eq!(web_with_query.host, "bitbucket.org");
        assert_eq!(web_with_query.owner_repo, "fargo3d/public");

        let ssh = GitRepo::parse_remote_url("git@bitbucket.org:fargo3d/public.git").unwrap();
        assert_eq!(ssh.platform, PlatformKind::Bitbucket);
        assert_eq!(ssh.owner_repo, "fargo3d/public");
    }

    #[test]
    fn test_is_remote_repo_url() {
        assert!(is_remote_repo_url("https://github.com/apache/groovy.git"));
        assert!(is_remote_repo_url("http://gitlab.com/group/project"));
        assert!(is_remote_repo_url("git@github.com:owner/repo.git"));
        assert!(is_remote_repo_url("ssh://git@host.com/repo.git"));
        assert!(is_remote_repo_url("git://host.com/repo.git"));

        assert!(!is_remote_repo_url("."));
        assert!(!is_remote_repo_url("./src/main.rs"));
        assert!(!is_remote_repo_url("/path/to/repo"));
        assert!(!is_remote_repo_url("C:\\path\\to\\repo"));
    }

    #[test]
    fn test_cache_dir_for_remote_url() {
        let base = PathBuf::from("/tmp/cache");
        let path1 = cache_dir_for_remote_url(&base, "https://github.com/apache/groovy.git");
        let path2 = cache_dir_for_remote_url(&base, "https://github.com/apache/groovy");
        let path3 = cache_dir_for_remote_url(&base, "git@github.com:apache/groovy.git");

        // Normalized paths for apache/groovy should share the same slug
        let name1 = path1.file_name().unwrap().to_string_lossy();
        assert!(name1.starts_with("apache-groovy-"));
        let name2 = path2.file_name().unwrap().to_string_lossy();
        assert!(name2.starts_with("apache-groovy-"));
        let name3 = path3.file_name().unwrap().to_string_lossy();
        assert!(name3.starts_with("apache-groovy-"));

        // Different repository should have a different folder
        let other = cache_dir_for_remote_url(&base, "https://github.com/NayanSrivastav/cynn.git");
        let other_name = other.file_name().unwrap().to_string_lossy();
        assert!(other_name.starts_with("NayanSrivastav-cynn-"));
        assert_ne!(name1, other_name);
    }
}
