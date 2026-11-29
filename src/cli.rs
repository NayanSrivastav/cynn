use crate::{
    audit::{render_audit_ansi, render_audit_json, run_audit},
    core::{GenesisAnalyzer, Target},
    git::GitRepo,
    mcp::run_stdio_server,
    output::{render_ansi, render_json, render_markdown, strip_ansi},
};
use clap::{Parser, Subcommand};
use std::path::Path;

#[derive(Parser, Debug)]
#[command(name = "cynn")]
#[command(
    author = "Nayan Srivastava <nayansrivastav@yahoo.in>",
    version,
    about = "The Codebase Archaeology CLI & AI Agent Forensic Primitive",
    long_about = "cynn: Reconstruct the true lineage, rationale, and evolution of any line of code.\n\n\
MULTI-PLATFORM SUPPORT:\n  \
• GitHub: Deep PR extraction via gh CLI & GraphQL/REST API (merged PRs, discussions, inline reviews, linked issues).\n  \
• GitLab: Merge Request resolution via glab CLI and commit trailers ('See merge request !123').\n  \
• Bitbucket: Pull Request extraction via merge trailers ('Merged in ... (pull request #123)').\n  \
• Generic Git: Universal offline commit trailer resolution for air-gapped or self-hosted servers.\n\n\
AUTHENTICATION & TOKENS:\n  \
• GitHub: export GITHUB_TOKEN=\"<token>\" (or GH_TOKEN), or log in via 'gh auth login'\n  \
• GitLab: export GITLAB_TOKEN=\"<token>\" (or GL_TOKEN), or log in via 'glab auth login'\n  \
• Bitbucket: export BITBUCKET_TOKEN=\"<token>\"\n  \
• If no token or CLI is configured, cynn seamlessly falls back to offline Git trailers.\n\n\
CONFIDENCE TIERS & VERIFICATION:\n  \
• High: Substantive PR/MR body (>20 chars) or verified technical reviewer decision.\n  \
• Medium: Substantive commit description (>20 chars) or verified multi-origin composition.\n  \
• Low: PR/MR title or single-line commit subject only (no extended rationale recorded).\n  \
• None: Zero rationale recorded in history (strictly unhallucinated).\n  \
• Reference: https://nayansrivastav.github.io/cynn/#confidence-tiers\n\n\
AGENT FORENSIC ENGINE:\n  \
• Separates objective historical facts (introducing commit, blame, citations) from inferred intent.\n  \
• Model Context Protocol (MCP) server stdio adapter for Cursor, Claude, and Cline (`cynn --mcp`).\n  \
• Outputs structured, hallucination-resistant JSON schema for autonomous coding agents.\n  \
• Multi-origin dissection traces each sub-slice of a block to its exact introducing commit."
)]
pub struct Cli {
    /// Target file and line or function (e.g., path/to/file.rs:42, file.rs:40-60, file.rs:functionName, or -L :func:file)
    #[arg(value_name = "TARGET")]
    pub target: Option<String>,

    /// Run as a Model Context Protocol (MCP) stdio server for AI coding agents
    #[arg(long, global = true)]
    pub mcp: bool,

    /// Working directory / repository root path (defaults to current directory)
    #[arg(short = 'C', long = "repo", value_name = "PATH", global = true)]
    pub repo: Option<std::path::PathBuf>,

    /// Output clean GitHub-flavored Markdown
    #[arg(long, global = true)]
    pub md: bool,

    /// Output structured JSON for AI agents and tooling
    #[arg(long, global = true)]
    pub json: bool,

    /// Disable ANSI colored output
    #[arg(long = "no-color", global = true)]
    pub no_color: bool,

    /// Include the unified diff patch from the introducing genesis commit
    #[arg(short = 'p', long = "diff")]
    pub diff: bool,

    /// Ignore revisions listed in file (defaults to auto-detecting .git-blame-ignore-revs)
    #[arg(long, value_name = "FILE", global = true)]
    pub ignore_revs_file: Option<std::path::PathBuf>,

    /// Ignore specific revision during blame traversal
    #[arg(long, value_name = "REV", global = true)]
    pub ignore_rev: Vec<String>,

    #[command(subcommand)]
    pub command: Option<Commands>,
}

#[derive(Subcommand, Debug)]
pub enum Commands {
    /// Audit a file or directory for dormant legacy code, unrecorded rationale, and risk hot spots
    Audit {
        /// File or directory path to audit (defaults to current directory)
        #[arg(value_name = "PATH", default_value = ".")]
        path: std::path::PathBuf,

        /// Output structured JSON for AI agents and tooling
        #[arg(long)]
        json: bool,

        /// Minimum dormancy in months to flag as dormant legacy (default: 24)
        #[arg(long, default_value_t = 24)]
        min_dormant_months: u32,
    },
    /// Run as a Model Context Protocol (MCP) stdio server for AI coding agents
    Mcp,
}

#[allow(clippy::too_many_lines)]
pub fn run_cli() -> anyhow::Result<()> {
    let args = Cli::parse();
    let use_no_color = args.no_color || std::env::var("NO_COLOR").is_ok();

    if args.json {
        crate::enrich::provider::disable_interactive_prompt();
    }

    // 1. Handle MCP mode via flag --mcp or subcommand 'cynn mcp'
    if args.mcp || matches!(args.command, Some(Commands::Mcp)) {
        run_stdio_server().map_err(|e| anyhow::anyhow!("MCP server error: {e}"))?;
        return Ok(());
    }

    // 2. Handle Audit subcommand
    if let Some(Commands::Audit {
        path,
        json,
        min_dormant_months,
    }) = args.command
    {
        if json {
            crate::enrich::provider::disable_interactive_prompt();
        }

        let path_str = path.to_string_lossy();
        let repo_arg_str = args.repo.as_ref().map(|p| p.to_string_lossy().to_string());

        let (repo_str, mut audit_rel_path, git_ref) = if let Some(ref r) = repo_arg_str {
            if crate::git::is_remote_repo_url(r) {
                (r.clone(), path, None)
            } else if crate::git::is_remote_repo_url(&path_str) {
                let remote_target = Target::parse_remote_url(&path_str);
                let (r_url, r_path, r_ref) = if let Some(rt) = remote_target {
                    let sub = rt
                        .file_path
                        .unwrap_or_else(|| std::path::PathBuf::from("."));
                    (rt.repo_url, sub, rt.git_ref)
                } else {
                    (path_str.to_string(), std::path::PathBuf::from("."), None)
                };
                (r_url, r_path, r_ref)
            } else {
                (r.clone(), path, None)
            }
        } else if crate::git::is_remote_repo_url(&path_str) {
            let remote_target = Target::parse_remote_url(&path_str);
            let (r_url, r_path, r_ref) = if let Some(rt) = remote_target {
                let sub = rt
                    .file_path
                    .unwrap_or_else(|| std::path::PathBuf::from("."));
                (rt.repo_url, sub, rt.git_ref)
            } else {
                (path_str.to_string(), std::path::PathBuf::from("."), None)
            };
            (r_url, r_path, r_ref)
        } else {
            let repo_path = if path.exists() {
                path.clone()
            } else {
                std::path::PathBuf::from(".")
            };
            (repo_path.to_string_lossy().to_string(), path, None)
        };

        let repo = GitRepo::discover_or_clone(Path::new(&repo_str), git_ref.as_deref())
            .map_err(|e| anyhow::anyhow!("{e}"))?;

        if audit_rel_path.is_absolute() {
            if let Ok(rel) = audit_rel_path.strip_prefix(&repo.root) {
                audit_rel_path = rel.to_path_buf();
            }
        }
        let report = run_audit(
            &repo,
            &audit_rel_path,
            min_dormant_months,
            args.ignore_revs_file.as_deref(),
            &args.ignore_rev,
        )
        .map_err(|e| anyhow::anyhow!("Audit failed: {e}"))?;

        if json || args.json {
            let json_out = render_audit_json(&report).map_err(|e| anyhow::anyhow!("{e}"))?;
            println!("{json_out}");
        } else {
            let raw_ansi = render_audit_ansi(&report);
            let final_output = if use_no_color {
                strip_ansi(&raw_ansi)
            } else {
                raw_ansi
            };
            print!("{final_output}");
        }
        return Ok(());
    }

    // 3. Otherwise, target is required for standard lineage query
    let Some(target_str) = args.target else {
        eprintln!("Error: Target file & line required (e.g. 'cynn src/main.rs:1'). Run 'cynn --help' for usage.");
        std::process::exit(1);
    };

    let parsed_remote = Target::parse_remote_url(&target_str);
    let (repo_str, target, git_ref) = if let Some(rt) = parsed_remote {
        let r_url = args
            .repo
            .as_ref()
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or(rt.repo_url);
        let Some(file_path) = rt.file_path else {
            eprintln!(
                "Error: Target specifies remote repository '{r_url}' without a file path.\n\
                 To audit this repository, run: cynn audit {r_url}\n\
                 Or specify a target file: cynn {r_url}/blob/main/path/to/file.ext#L1"
            );
            std::process::exit(1);
        };
        let t = Target {
            path: file_path,
            start_line: rt.start_line,
            end_line: rt.end_line,
            function_name: rt.function_name,
        };
        (r_url, t, rt.git_ref)
    } else {
        let repo_arg = args
            .repo
            .as_ref()
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_else(|| ".".to_string());
        let t: Target = target_str
            .parse()
            .map_err(|e| anyhow::anyhow!("Invalid target '{e}'"))?;
        (repo_arg, t, None)
    };

    let repo = GitRepo::discover_or_clone(Path::new(&repo_str), git_ref.as_deref())
        .map_err(|e| anyhow::anyhow!("{e}"))?;

    let analyzer = GenesisAnalyzer::new(&repo);
    let dossier = analyzer
        .analyze_with_config(
            &target,
            args.diff,
            args.ignore_revs_file.as_deref(),
            &args.ignore_rev,
        )
        .map_err(|e| anyhow::anyhow!("Analysis failed: {e}"))?;

    if args.json {
        let json_out = render_json(&dossier).map_err(|e| anyhow::anyhow!("{e}"))?;
        println!("{json_out}");
    } else if args.md {
        let md_out = render_markdown(&dossier);
        println!("{md_out}");
    } else {
        let raw_ansi = render_ansi(&dossier);
        let final_output = if use_no_color {
            strip_ansi(&raw_ansi)
        } else {
            raw_ansi
        };
        print!("{final_output}");
    }

    Ok(())
}
