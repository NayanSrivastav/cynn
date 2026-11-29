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

pub fn run_cli() -> anyhow::Result<()> {
    let args = Cli::parse();
    let use_no_color = args.no_color || std::env::var("NO_COLOR").is_ok();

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
        let repo_path = args.repo.as_deref().unwrap_or(Path::new("."));
        let repo = GitRepo::discover(repo_path).map_err(|e| anyhow::anyhow!("{e}"))?;
        let report = run_audit(
            &repo,
            &path,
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

    let target: Target = target_str
        .parse()
        .map_err(|e| anyhow::anyhow!("Invalid target '{e}'"))?;

    let repo_path = args.repo.as_deref().unwrap_or(Path::new("."));
    let repo = GitRepo::discover(repo_path).map_err(|e| anyhow::anyhow!("{e}"))?;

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
