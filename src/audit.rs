use crate::core::{Confidence, GenesisAnalyzer, Target};
use crate::git::GitRepo;
use owo_colors::OwoColorize;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// Severity tier for an audited code unit
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AuditRiskTier {
    Low,
    Medium,
    High,
    Critical,
}

impl std::fmt::Display for AuditRiskTier {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Low => write!(f, "LOW"),
            Self::Medium => write!(f, "MEDIUM"),
            Self::High => write!(f, "HIGH"),
            Self::Critical => write!(f, "CRITICAL"),
        }
    }
}

/// Audit result for an individual source file or module
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuditItem {
    pub file_path: String,
    pub total_lines: usize,
    pub primary_sha: String,
    pub author: String,
    pub date: String,
    pub confidence: Confidence,
    pub intent: String,
    pub is_multi_origin: bool,
    pub origin_slices_count: usize,
    pub is_dormant: bool,
    pub age_months: u32,
    pub risk_tier: AuditRiskTier,
    pub risk_reasons: Vec<String>,
}

/// Aggregated report from auditing a directory or file
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuditReport {
    pub target_path: String,
    pub scanned_files: usize,
    pub min_dormant_months: u32,
    pub critical_count: usize,
    pub high_risk_count: usize,
    pub medium_risk_count: usize,
    pub low_risk_count: usize,
    pub dormant_count: usize,
    pub unrecorded_intent_count: usize,
    pub items: Vec<AuditItem>,
}

/// Normalize whitespace and cap audit item intent at `max_chars` with an ellipsis
pub fn truncate_intent(intent: &str, max_chars: usize) -> String {
    let single_line = intent.replace(['\r', '\n'], " ");
    let cleaned = single_line.split_whitespace().collect::<Vec<_>>().join(" ");
    if cleaned.chars().count() <= max_chars {
        cleaned
    } else {
        let mut truncated: String = cleaned.chars().take(max_chars.saturating_sub(1)).collect();
        truncated.push('…');
        truncated
    }
}

fn audit_file(
    repo: &GitRepo,
    analyzer: &GenesisAnalyzer,
    file: &Path,
    now: i64,
    min_dormant_months: u32,
    custom_ignore_revs_file: Option<&Path>,
    ignore_revs: &[String],
) -> Option<AuditItem> {
    let file_lines = match repo.read_file_lines(file) {
        Ok(lines) if !lines.is_empty() => lines,
        _ => return None,
    };
    let total_lines = file_lines.len();

    let target = Target {
        path: file.to_path_buf(),
        start_line: Some(1),
        end_line: Some(total_lines.min(30)),
        function_name: None,
    };

    let Ok(dossier) = analyzer.analyze_for_audit(&target, custom_ignore_revs_file, ignore_revs)
    else {
        return None;
    };

    // Determine age and dormancy from the last time the file was modified in git
    let last_modified_time = repo
        .get_file_last_modified_time_with_ignore(file, custom_ignore_revs_file, ignore_revs)
        .unwrap_or(now);

    let age_secs = (now - last_modified_time).max(0);
    let age_months = u32::try_from(age_secs / (30 * 86_400)).unwrap_or(u32::MAX);
    let is_dormant = age_months >= min_dormant_months;

    let has_no_intent = dossier.confidence == Confidence::None
        || dossier.intent_summary.is_empty()
        || dossier.intent_summary.starts_with("[No rationale")
        || dossier.intent_summary.starts_with("[Unverified");

    let mut risk_reasons = Vec::new();
    if is_dormant && has_no_intent {
        risk_reasons.push(format!(
            "Dormant legacy ({age_months} months old) with zero recorded rationale"
        ));
    } else if is_dormant {
        risk_reasons.push(format!("Untouched for {age_months} months"));
    }

    if has_no_intent {
        risk_reasons.push("No PR, issue, or substantive commit rationale recorded".to_string());
    } else if dossier.confidence == Confidence::Low {
        risk_reasons
            .push("Low rationale depth: single-line commit subject or PR title only".to_string());
    }

    if dossier.is_multi_origin {
        risk_reasons.push(format!(
            "High churn composition across {} origin slices",
            dossier.origins.len()
        ));
    }

    if dossier.fallback_used {
        risk_reasons.push("Unverified DAG: history walk fell back to HEAD blame".to_string());
    }

    let risk_tier = if is_dormant && has_no_intent {
        AuditRiskTier::Critical
    } else if is_dormant || has_no_intent || dossier.fallback_used {
        AuditRiskTier::High
    } else if dossier.is_multi_origin || dossier.confidence == Confidence::Low {
        AuditRiskTier::Medium
    } else {
        AuditRiskTier::Low
    };

    let primary_sha = dossier
        .genesis_commit
        .as_ref()
        .map_or_else(|| "multi".to_string(), |c| c.short_sha.clone());
    let author = dossier
        .genesis_commit
        .as_ref()
        .map_or_else(|| "multiple".to_string(), |c| c.author_name.clone());
    let date = dossier
        .genesis_commit
        .as_ref()
        .map_or_else(|| "varied".to_string(), |c| c.author_date.clone());

    Some(AuditItem {
        file_path: file.display().to_string(),
        total_lines,
        primary_sha,
        author,
        date,
        confidence: dossier.confidence,
        intent: truncate_intent(&dossier.intent_summary, 200),
        is_multi_origin: dossier.is_multi_origin,
        origin_slices_count: dossier.origins.len(),
        is_dormant,
        age_months,
        risk_tier,
        risk_reasons,
    })
}

/// Audit a file or directory for dormant legacy code, unrecorded rationale, and risk hot spots
pub fn run_audit(
    repo: &GitRepo,
    target_path: &Path,
    min_dormant_months: u32,
    custom_ignore_revs_file: Option<&Path>,
    ignore_revs: &[String],
) -> Result<AuditReport, String> {
    crate::enrich::provider::disable_interactive_prompt();

    let files = collect_audit_files(repo, target_path)?;
    if files.is_empty() {
        return Err(format!(
            "No auditable source files found under '{}'",
            target_path.display()
        ));
    }

    let analyzer = GenesisAnalyzer::new(repo);
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX));

    let items_mutex = std::sync::Mutex::new(Vec::with_capacity(files.len()));
    let analyzer_ref = &analyzer;
    let items_ref = &items_mutex;
    let num_threads = std::thread::available_parallelism()
        .map_or(4, std::num::NonZero::get)
        .clamp(2, 8);
    let chunk_size = files.len().div_ceil(num_threads);

    std::thread::scope(|s| {
        for chunk in files.chunks(chunk_size.max(1)) {
            s.spawn(move || {
                let mut local = Vec::new();
                for file in chunk {
                    if let Some(item) = audit_file(
                        repo,
                        analyzer_ref,
                        file,
                        now,
                        min_dormant_months,
                        custom_ignore_revs_file,
                        ignore_revs,
                    ) {
                        local.push(item);
                    }
                }
                if let Ok(mut guard) = items_ref.lock() {
                    guard.extend(local);
                }
            });
        }
    });

    let mut items = items_mutex.into_inner().unwrap_or_default();

    if items.is_empty() && !files.is_empty() {
        return Err(format!(
            "Failed to audit {} file(s) under '{}': git analysis could not produce results (ensure target contains valid source files with git history)",
            files.len(),
            target_path.display()
        ));
    }

    // Sort items by risk severity descending, then file path ascending for stable, deterministic output
    items.sort_by(|a, b| {
        b.risk_tier
            .cmp(&a.risk_tier)
            .then_with(|| a.file_path.cmp(&b.file_path))
    });

    let critical_count = items
        .iter()
        .filter(|i| i.risk_tier == AuditRiskTier::Critical)
        .count();
    let high_risk_count = items
        .iter()
        .filter(|i| i.risk_tier == AuditRiskTier::High)
        .count();
    let medium_risk_count = items
        .iter()
        .filter(|i| i.risk_tier == AuditRiskTier::Medium)
        .count();
    let low_risk_count = items
        .iter()
        .filter(|i| i.risk_tier == AuditRiskTier::Low)
        .count();
    let dormant_count = items.iter().filter(|i| i.is_dormant).count();
    let unrecorded_intent_count = items
        .iter()
        .filter(|i| i.confidence == Confidence::None)
        .count();

    Ok(AuditReport {
        target_path: target_path.display().to_string(),
        scanned_files: items.len(),
        min_dormant_months,
        critical_count,
        high_risk_count,
        medium_risk_count,
        low_risk_count,
        dormant_count,
        unrecorded_intent_count,
        items,
    })
}

/// Recursively collect candidate source code files to audit
fn collect_audit_files(repo: &GitRepo, target: &Path) -> Result<Vec<PathBuf>, String> {
    let canonical_root = repo
        .root
        .canonicalize()
        .unwrap_or_else(|_| repo.root.clone());
    let abs_target = if target.is_absolute() {
        target
            .canonicalize()
            .unwrap_or_else(|_| target.to_path_buf())
    } else {
        canonical_root.join(target)
    };

    if abs_target.is_file() {
        let rel = abs_target
            .strip_prefix(&canonical_root)
            .or_else(|_| abs_target.strip_prefix(&repo.root))
            .map_err(|e| e.to_string())?
            .to_path_buf();
        return Ok(vec![rel]);
    }

    if !abs_target.is_dir() {
        return Err(format!("Path not found: {}", abs_target.display()));
    }

    let mut out = Vec::new();
    walk_dir_recursive(&abs_target, &canonical_root, &mut out, 0);
    out.sort();
    Ok(out)
}

fn walk_dir_recursive(dir: &Path, root: &Path, out: &mut Vec<PathBuf>, depth: usize) {
    if depth > 32 || out.len() >= 2000 {
        return;
    }

    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };

    for entry in entries.flatten() {
        let path = entry.path();
        let file_name = entry.file_name();
        let name_str = file_name.to_string_lossy();

        if name_str.starts_with('.')
            || name_str == "target"
            || name_str == "node_modules"
            || name_str == "dist"
            || name_str == "build"
            || name_str == "vendor"
        {
            continue;
        }

        if path.is_dir() {
            walk_dir_recursive(&path, root, out, depth + 1);
        } else if path.is_file() && is_source_code_file(&path) {
            let rel: Option<PathBuf> =
                path.strip_prefix(root)
                    .map(Path::to_path_buf)
                    .ok()
                    .or_else(|| {
                        if let (Ok(cp), Ok(cr)) = (path.canonicalize(), root.canonicalize()) {
                            cp.strip_prefix(&cr).map(Path::to_path_buf).ok()
                        } else {
                            None
                        }
                    });
            if let Some(r) = rel {
                out.push(r);
            }
        }
    }
}

fn is_source_code_file(path: &Path) -> bool {
    let ext = match path.extension().and_then(|s| s.to_str()) {
        Some(e) => e.to_lowercase(),
        None => return false,
    };

    matches!(
        ext.as_str(),
        "rs" | "ts"
            | "js"
            | "tsx"
            | "jsx"
            | "py"
            | "go"
            | "java"
            | "groovy"
            | "gvy"
            | "gy"
            | "gsh"
            | "c"
            | "cpp"
            | "cc"
            | "cxx"
            | "h"
            | "hpp"
            | "hh"
            | "hxx"
            | "cs"
            | "rb"
            | "php"
            | "swift"
            | "kt"
            | "kts"
            | "scala"
            | "dart"
            | "lua"
            | "zig"
            | "m"
            | "mm"
            | "ex"
            | "exs"
            | "erl"
            | "hrl"
            | "clj"
            | "cljs"
            | "cljc"
            | "fs"
            | "fsi"
            | "fsx"
            | "ml"
            | "mli"
            | "hs"
            | "lhs"
            | "sh"
            | "bash"
            | "zsh"
            | "sql"
            | "r"
            | "pl"
            | "pm"
            | "proto"
            | "graphql"
            | "gql"
            | "sol"
            | "vue"
            | "svelte"
            | "yaml"
            | "yml"
            | "toml"
            | "json"
    )
}

/// Render the audit report in high-contrast ANSI colors for terminal output
pub fn render_audit_ansi(report: &AuditReport) -> String {
    let mut out = String::new();

    out.push_str(&format!(
        "{}\n",
        format!("🛡️  Codebase Archaeology Audit: '{}'", report.target_path)
            .bold()
            .cyan()
    ));

    out.push_str(&format!(
        "   Scanned: {} files | {} Critical | {} High | {} Medium | {} Low\n",
        report.scanned_files,
        report.critical_count.to_string().bold().red(),
        report.high_risk_count.to_string().bold().yellow(),
        report.medium_risk_count.to_string().blue(),
        report.low_risk_count.to_string().green(),
    ));

    if report.dormant_count > 0 || report.unrecorded_intent_count > 0 {
        out.push_str(&format!(
            "   Flags:   {} dormant (>{}m) | {} missing rationale\n\n",
            report.dormant_count.to_string().yellow(),
            report.min_dormant_months,
            report.unrecorded_intent_count.to_string().red()
        ));
    } else {
        out.push('\n');
    }

    out.push_str(&format!(
        "{:<10} {:<36} {:<10} {:<18} {:<12}\n",
        "RISK".bold(),
        "FILE".bold(),
        "GENESIS".bold(),
        "AUTHOR".bold(),
        "CONFIDENCE".bold()
    ));
    out.push_str(&format!("{}\n", "─".repeat(90).dimmed()));

    for item in &report.items {
        let risk_badge = match item.risk_tier {
            AuditRiskTier::Critical => "CRITICAL".bold().red().to_string(),
            AuditRiskTier::High => "HIGH".bold().yellow().to_string(),
            AuditRiskTier::Medium => "MEDIUM".blue().to_string(),
            AuditRiskTier::Low => "LOW".green().to_string(),
        };

        let conf_str = match item.confidence {
            Confidence::High => "High".green().to_string(),
            Confidence::Medium => "Medium".blue().to_string(),
            Confidence::Low => "Low".yellow().to_string(),
            Confidence::None => "None".red().to_string(),
        };

        let truncated_file = if item.file_path.len() > 34 {
            format!("…{}", &item.file_path[item.file_path.len() - 33..])
        } else {
            item.file_path.clone()
        };

        let truncated_author = if item.author.len() > 16 {
            format!("{}…", &item.author[..15])
        } else {
            item.author.clone()
        };

        out.push_str(&format!(
            "{:<19} {:<36} {:<10} {:<18} {:<12}\n",
            risk_badge,
            truncated_file,
            item.primary_sha.yellow(),
            truncated_author,
            conf_str
        ));

        if !item.risk_reasons.is_empty() {
            for reason in &item.risk_reasons {
                out.push_str(&format!("  ↳ {}\n", reason.italic().dimmed()));
            }
        }
    }

    out
}

/// Render the audit report as machine-readable JSON
pub fn render_audit_json(report: &AuditReport) -> Result<String, String> {
    serde_json::to_string_pretty(report).map_err(|e| format!("JSON serialization failed: {e}"))
}
