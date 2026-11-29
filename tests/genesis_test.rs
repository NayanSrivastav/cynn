use cynn::core::{Confidence, GenesisAnalyzer, Target};
use cynn::git::GitRepo;
use std::fs;
use std::process::Command;
use tempfile::tempdir;

#[test]
fn test_genesis_analyzer_on_fixture_repo() {
    let dir = tempdir().expect("Failed to create tempdir");
    let repo_path = dir.path();

    let run = |args: &[&str]| {
        let status = Command::new("git")
            .args(args)
            .current_dir(repo_path)
            .status()
            .expect("Failed to run git command");
        assert!(status.success(), "Git command failed: {args:?}");
    };

    run(&["init"]);
    run(&["config", "user.name", "Test Author"]);
    run(&["config", "user.email", "author@example.com"]);

    // 1. Commit 1: Genesis commit with tab indentation
    let file_path = repo_path.join("billing.ts");
    fs::write(
        &file_path,
        "export function refund(amount: number) {\n\tif (amount > 1000) return false;\n\treturn true;\n}\n",
    )
    .unwrap();

    run(&["add", "billing.ts"]);
    run(&[
        "commit",
        "-m",
        "feat: introduce refund limits (#42)\n\nPrevents refunds exceeding $1000 without manual approval.",
    ]);

    // 2. Commit 2: Formatting commit (tabs converted to 4 spaces with trailing spaces)
    fs::write(
        &file_path,
        "export function refund(amount: number) {\n    if (amount > 1000) return false;   \n    return true;\n}\n",
    )
    .unwrap();

    run(&["add", "billing.ts"]);
    run(&["commit", "-m", "chore: prettier formatting"]);

    // Verify that raw git blame WITHOUT -w attributes line 2 to Commit 2
    let raw_blame = Command::new("git")
        .args(["blame", "--line-porcelain", "-L2,2", "billing.ts"])
        .current_dir(repo_path)
        .output()
        .expect("git blame failed");
    let raw_out = String::from_utf8_lossy(&raw_blame.stdout);
    assert!(
        raw_out.contains("summary chore: prettier formatting"),
        "Raw blame without -w should point to formatting commit"
    );

    // 3. Run cynn analysis on line 2
    let repo = GitRepo::discover(repo_path).expect("Failed to discover repo");
    let target = Target {
        path: "billing.ts".into(),
        start_line: Some(2),
        end_line: Some(2),
        function_name: None,
    };

    let analyzer = GenesisAnalyzer::new(&repo);
    let dossier = analyzer.analyze(&target).expect("Analysis failed");

    // 4. Verify that cynn correctly bypassed the prettier commit and identified Genesis (#42)
    assert!(dossier.genesis_commit.is_some());
    let genesis = dossier.genesis_commit.unwrap();
    assert_eq!(genesis.author_name, "Test Author");
    assert_eq!(dossier.pr_reference, Some("#42".to_string()));
    assert!(dossier
        .intent_summary
        .contains("Prevents refunds exceeding $1000"));
    assert_eq!(dossier.confidence, Confidence::Medium);
    assert!(!dossier.evidence.is_empty());
}

#[test]
#[allow(clippy::too_many_lines)]
fn test_evolution_milestones_and_multi_origin_block() {
    let dir = tempdir().expect("Failed to create tempdir");
    let repo_path = dir.path();

    let run = |args: &[&str]| {
        let status = Command::new("git")
            .args(args)
            .current_dir(repo_path)
            .status()
            .expect("Failed to run git command");
        assert!(status.success(), "Git command failed: {args:?}");
    };

    run(&["init"]);
    run(&["config", "user.name", "Nayan Srivastava"]);
    run(&["config", "user.email", "nayansrivastav@yahoo.in"]);

    let file_path = repo_path.join("engine.rs");

    // Commit 1: Initial creation of lines 1-3
    fs::write(&file_path, "fn start() {\n    let count = 0;\n}\n").unwrap();
    run(&["add", "engine.rs"]);
    run(&["commit", "-m", "feat: initial engine setup (#1)"]);

    // Commit 2: Line 4 added (multi-origin introduction)
    fs::write(
        &file_path,
        "fn start() {\n    let count = 0;\n    let max = 100;\n}\n",
    )
    .unwrap();
    run(&["add", "engine.rs"]);
    run(&["commit", "-m", "feat: add max limit (#2)"]);

    // Commit 3: Line 2 modified (evolution milestone)
    fs::write(
        &file_path,
        "fn start() {\n    let count = 10;\n    let max = 100;\n}\n",
    )
    .unwrap();
    run(&["add", "engine.rs"]);
    run(&["commit", "-m", "fix: adjust initial count (#3)"]);

    let repo = GitRepo::discover(repo_path).expect("Failed to discover repo");
    let analyzer = GenesisAnalyzer::new(&repo);

    // Test 1: Query line 2 evolution (single-origin line)
    let target_line2 = Target {
        path: "engine.rs".into(),
        start_line: Some(2),
        end_line: Some(2),
        function_name: None,
    };
    let dossier2 = analyzer
        .analyze(&target_line2)
        .expect("Analysis failed for line 2");

    assert!(!dossier2.is_multi_origin);
    assert!(dossier2.genesis_commit.is_some());
    assert_eq!(
        dossier2.genesis_commit.as_ref().unwrap().subject,
        "feat: initial engine setup (#1)"
    );
    assert!(
        dossier2.evolution.len() >= 2,
        "Evolution timeline must preserve multiple historical milestones"
    );
    assert_eq!(dossier2.origins.len(), 1);
    assert!(dossier2.origins[0].history_resolved);
    assert!(
        !dossier2.fallback_used,
        "DAG trace should resolve without fallback"
    );

    // Exactly one genesis marker in single-origin evolution timeline
    let genesis_markers: Vec<_> = dossier2.evolution.iter().filter(|m| m.is_genesis).collect();
    assert_eq!(
        genesis_markers.len(),
        1,
        "Single-origin evolution must have exactly one genesis marker"
    );
    assert_eq!(
        genesis_markers[0].summary,
        "feat: initial engine setup (#1)"
    );

    // Test 2: Query multi-origin range lines 2-3
    let target_range = Target {
        path: "engine.rs".into(),
        start_line: Some(2),
        end_line: Some(3),
        function_name: None,
    };
    let dossier_range = analyzer
        .analyze(&target_range)
        .expect("Analysis failed for range");

    // Multi-origin block: reports oldest introducing genesis commit
    assert!(dossier_range.is_multi_origin);
    assert!(
        dossier_range.genesis_commit.is_some(),
        "Multi-origin block should report oldest introducing genesis commit"
    );
    let gc = dossier_range.genesis_commit.as_ref().unwrap();
    assert_eq!(gc.subject, "feat: add max limit (#2)");
    assert_eq!(dossier_range.origins.len(), 2);
    assert_eq!(dossier_range.origins[0].line_start, 2);
    assert_eq!(dossier_range.origins[0].line_end, 2);
    assert_eq!(dossier_range.origins[1].line_start, 3);
    assert_eq!(dossier_range.origins[1].line_end, 3);
    assert!(dossier_range.origins[1].summary.contains("add max limit"));

    // Multi-origin block marks the introducing commit in evolution timeline
    let multi_genesis_markers: Vec<_> = dossier_range
        .evolution
        .iter()
        .filter(|m| m.is_genesis)
        .collect();
    assert_eq!(
        multi_genesis_markers.len(),
        1,
        "Multi-origin evolution timeline must have the introducing genesis marker"
    );
    assert_eq!(multi_genesis_markers[0].summary, "feat: add max limit (#2)");
    assert_eq!(dossier_range.pr_reference.as_deref(), Some("#2"));
    assert!(!dossier_range.fallback_used);
}

#[test]
fn test_code_moved_down() {
    let dir = tempdir().expect("Failed to create tempdir");
    let repo_path = dir.path();

    let run = |args: &[&str]| {
        let status = Command::new("git")
            .args(args)
            .current_dir(repo_path)
            .status()
            .expect("Failed to run git command");
        assert!(status.success(), "Git command failed: {args:?}");
    };

    run(&["init"]);
    run(&["config", "user.name", "Nayan Srivastava"]);
    run(&["config", "user.email", "nayansrivastav@yahoo.in"]);

    let file_path = repo_path.join("service.rs");

    // Commit 1: Function at the top of file (lines 1-3)
    fs::write(&file_path, "pub fn authenticate() -> bool {\n    true\n}\n").unwrap();
    run(&["add", "service.rs"]);
    run(&["commit", "-m", "feat: add authenticate function (#10)"]);

    // Commit 2: Add 20 lines of header imports and comments above it
    let mut header = String::new();
    for i in 1..=20 {
        header.push_str(&format!("// Header comment line {i}\n"));
    }
    header.push_str("pub fn authenticate() -> bool {\n    true\n}\n");

    fs::write(&file_path, header).unwrap();
    run(&["add", "service.rs"]);
    run(&[
        "commit",
        "-m",
        "chore: add license and architecture comments",
    ]);

    let repo = GitRepo::discover(repo_path).expect("Failed to discover repo");
    let analyzer = GenesisAnalyzer::new(&repo);

    // Query authenticate function at its new position (lines 21-23)
    let target = Target {
        path: "service.rs".into(),
        start_line: Some(21),
        end_line: Some(23),
        function_name: None,
    };
    let dossier = analyzer
        .analyze(&target)
        .expect("Analysis failed for moved code");

    assert!(dossier.genesis_commit.is_some());
    let genesis = dossier.genesis_commit.unwrap();
    assert_eq!(genesis.subject, "feat: add authenticate function (#10)");
    assert_eq!(dossier.pr_reference, Some("#10".to_string()));
}

#[test]
fn test_merge_commit_provenance() {
    let dir = tempdir().expect("Failed to create tempdir");
    let repo_path = dir.path();

    let run = |args: &[&str]| {
        let status = Command::new("git")
            .args(args)
            .current_dir(repo_path)
            .status()
            .expect("Failed to run git command");
        assert!(status.success(), "Git command failed: {args:?}");
    };

    run(&["init", "-b", "main"]);
    run(&["config", "user.name", "Nayan Srivastava"]);
    run(&["config", "user.email", "nayansrivastav@yahoo.in"]);

    // Initial commit on main
    let readme = repo_path.join("README.md");
    fs::write(&readme, "# Core System\n").unwrap();
    run(&["add", "README.md"]);
    run(&["commit", "-m", "chore: initial commit"]);

    // Feature branch introduces auth module
    run(&["checkout", "-b", "feature/auth"]);
    let auth = repo_path.join("auth.rs");
    fs::write(
        &auth,
        "pub fn verify_token(t: &str) -> bool {\n    !t.is_empty()\n}\n",
    )
    .unwrap();
    run(&["add", "auth.rs"]);
    run(&[
        "commit",
        "-m",
        "feat(auth): implement token verification (#42)",
    ]);

    // Back to main and merge with --no-ff
    run(&["checkout", "main"]);
    run(&[
        "merge",
        "--no-ff",
        "feature/auth",
        "-m",
        "Merge pull request #42 from feature/auth",
    ]);

    let repo = GitRepo::discover(repo_path).expect("Failed to discover repo");
    let analyzer = GenesisAnalyzer::new(&repo);
    let target = Target {
        path: "auth.rs".into(),
        start_line: Some(1),
        end_line: Some(3),
        function_name: None,
    };
    let dossier = analyzer
        .analyze(&target)
        .expect("Failed to analyze auth.rs");

    assert!(dossier.genesis_commit.is_some());
    let genesis = dossier.genesis_commit.unwrap();
    assert_eq!(
        genesis.subject,
        "feat(auth): implement token verification (#42)"
    );
    assert_eq!(dossier.pr_reference, Some("#42".to_string()));
}

#[test]
fn test_squash_merge_provenance() {
    let dir = tempdir().expect("Failed to create tempdir");
    let repo_path = dir.path();

    let run = |args: &[&str]| {
        let status = Command::new("git")
            .args(args)
            .current_dir(repo_path)
            .status()
            .expect("Failed to run git command");
        assert!(status.success(), "Git command failed: {args:?}");
    };

    run(&["init", "-b", "main"]);
    run(&["config", "user.name", "Nayan Srivastava"]);
    run(&["config", "user.email", "nayansrivastav@yahoo.in"]);

    let readme = repo_path.join("README.md");
    fs::write(&readme, "# Base Project\n").unwrap();
    run(&["add", "README.md"]);
    run(&["commit", "-m", "chore: initial commit"]);

    // Feature branch
    run(&["checkout", "-b", "feature/cache"]);
    let cache = repo_path.join("cache.rs");
    fs::write(
        &cache,
        "pub fn get_cache(key: &str) -> Option<String> {\n    Some(key.to_string())\n}\n",
    )
    .unwrap();
    run(&["add", "cache.rs"]);
    run(&["commit", "-m", "feat(cache): implement redis client (#99)"]);

    // Squash merge into main
    run(&["checkout", "main"]);
    run(&["merge", "--squash", "feature/cache"]);
    run(&[
        "commit",
        "-m",
        "feat(cache): squash merge cache module (#99)\n\nSquashed commit of redis caching.",
    ]);

    let repo = GitRepo::discover(repo_path).expect("Failed to discover repo");
    let analyzer = GenesisAnalyzer::new(&repo);
    let target = Target {
        path: "cache.rs".into(),
        start_line: Some(1),
        end_line: Some(3),
        function_name: None,
    };
    let dossier = analyzer
        .analyze(&target)
        .expect("Analysis failed for squash merge");

    assert!(dossier.genesis_commit.is_some());
    assert_eq!(dossier.pr_reference, Some("#99".to_string()));
    assert!(dossier.origins[0].history_resolved);
}

#[test]
fn test_rebased_commit_provenance() {
    let dir = tempdir().expect("Failed to create tempdir");
    let repo_path = dir.path();

    let run = |args: &[&str]| {
        let status = Command::new("git")
            .args(args)
            .current_dir(repo_path)
            .status()
            .expect("Failed to run git command");
        assert!(status.success(), "Git command failed: {args:?}");
    };

    run(&["init", "-b", "main"]);
    run(&["config", "user.name", "Nayan Srivastava"]);
    run(&["config", "user.email", "nayansrivastav@yahoo.in"]);

    let readme = repo_path.join("README.md");
    fs::write(&readme, "# Base\n").unwrap();
    run(&["add", "README.md"]);
    run(&["commit", "-m", "chore: base commit"]);

    // Branch off
    run(&["checkout", "-b", "feature/logger"]);
    let logger = repo_path.join("logger.rs");
    fs::write(
        &logger,
        "pub fn log_event(ev: &str) {\n    println!(\"{ev}\");\n}\n",
    )
    .unwrap();
    run(&["add", "logger.rs"]);
    run(&[
        "commit",
        "-m",
        "feat(logger): introduce structured logger (#55)",
    ]);

    // Advance main
    run(&["checkout", "main"]);
    fs::write(&readme, "# Base Project Advanced\n").unwrap();
    run(&["add", "README.md"]);
    run(&["commit", "-m", "docs: update readme on main"]);

    // Rebase feature/logger on main
    run(&["checkout", "feature/logger"]);
    run(&["rebase", "main"]);

    // Fast-forward merge into main
    run(&["checkout", "main"]);
    run(&["merge", "--ff-only", "feature/logger"]);

    let repo = GitRepo::discover(repo_path).expect("Failed to discover repo");
    let analyzer = GenesisAnalyzer::new(&repo);
    let target = Target {
        path: "logger.rs".into(),
        start_line: Some(1),
        end_line: Some(3),
        function_name: None,
    };
    let dossier = analyzer
        .analyze(&target)
        .expect("Analysis failed for rebased commit");

    assert!(dossier.genesis_commit.is_some());
    assert_eq!(dossier.pr_reference, Some("#55".to_string()));
    assert_eq!(
        dossier.genesis_commit.unwrap().subject,
        "feat(logger): introduce structured logger (#55)"
    );
}

#[test]
fn test_multi_platform_gitlab_and_bitbucket_trailers() {
    let dir = tempdir().expect("Failed to create tempdir");
    let repo_path = dir.path();

    let run = |args: &[&str]| {
        let status = Command::new("git")
            .args(args)
            .current_dir(repo_path)
            .status()
            .expect("Failed to run git command");
        assert!(status.success(), "Git command failed: {args:?}");
    };

    run(&["init"]);
    run(&["config", "user.name", "Nayan Srivastava"]);
    run(&["config", "user.email", "nayansrivastav@yahoo.in"]);

    // Configure a simulated GitLab origin
    run(&[
        "remote",
        "add",
        "origin",
        "git@gitlab.com:acme-org/analytics-service.git",
    ]);

    let file_path = repo_path.join("metrics.rs");
    fs::write(
        &file_path,
        "pub fn calculate_latency() -> u64 {\n    42\n}\n",
    )
    .unwrap();
    run(&["add", "metrics.rs"]);
    run(&[
        "commit",
        "-m",
        "Merge branch 'latency' into 'main'\n\nImplement p99 latency metric calculation\n\nSee merge request !145",
    ]);

    let repo = GitRepo::discover(repo_path).expect("Failed to discover repo");
    let remote_info = repo.get_remote_info().expect("Remote info should exist");
    assert_eq!(remote_info.platform, cynn::git::PlatformKind::GitLab);
    assert_eq!(remote_info.owner_repo, "acme-org/analytics-service");

    let analyzer = GenesisAnalyzer::new(&repo);
    let target = Target {
        path: "metrics.rs".into(),
        start_line: Some(1),
        end_line: Some(3),
        function_name: None,
    };
    let dossier = analyzer
        .analyze(&target)
        .expect("Analysis failed for GitLab repo");

    assert!(dossier.pr_details.is_some());
    let pr = dossier.pr_details.unwrap();
    assert_eq!(pr.number, 145);
    assert!(pr
        .url
        .contains("gitlab.com/acme-org/analytics-service/-/merge_requests/145"));
}

#[test]
fn test_divergent_branch_merge_provenance_and_author_attribution() {
    let dir = tempdir().expect("Failed to create tempdir");
    let repo_path = dir.path();

    let run = |args: &[&str]| {
        let status = Command::new("git")
            .args(args)
            .current_dir(repo_path)
            .status()
            .expect("Failed to run git command");
        assert!(status.success(), "Git command failed: {args:?}");
    };

    run(&["init", "-b", "main"]);
    run(&["config", "user.name", "Merge Master"]);
    run(&["config", "user.email", "master@example.com"]);

    // Initial commit on main
    let base_file = repo_path.join("README.md");
    fs::write(&base_file, "# Main App\n").unwrap();
    run(&["add", "README.md"]);
    run(&["commit", "-m", "chore: initialize repo"]);

    // Create feature branch
    run(&["checkout", "-b", "feature/auth"]);
    run(&["config", "user.name", "Feature Dev"]);
    run(&["config", "user.email", "dev@example.com"]);

    let auth_file = repo_path.join("auth.rs");
    fs::write(
        &auth_file,
        "pub fn verify_jwt(token: &str) -> bool {\n    !token.is_empty()\n}\n",
    )
    .unwrap();
    run(&["add", "auth.rs"]);
    run(&[
        "commit",
        "-m",
        "feat(auth): add JWT verification (#88)\n\nVerifies signature and expiration.",
    ]);

    // Make concurrent commit on main
    run(&["checkout", "main"]);
    run(&["config", "user.name", "Merge Master"]);
    fs::write(&base_file, "# Main App (Updated)\n").unwrap();
    run(&["add", "README.md"]);
    run(&["commit", "-m", "docs: update readme concurrently"]);

    // Non-fast-forward merge
    run(&[
        "merge",
        "--no-ff",
        "feature/auth",
        "-m",
        "Merge pull request #88 from feature/auth",
    ]);

    let repo = GitRepo::discover(repo_path).expect("Failed to discover repo");
    let analyzer = GenesisAnalyzer::new(&repo);
    let target = Target {
        path: "auth.rs".into(),
        start_line: Some(1),
        end_line: Some(3),
        function_name: None,
    };

    let dossier = analyzer
        .analyze(&target)
        .expect("Analysis failed for merge commit");

    assert!(dossier.genesis_commit.is_some());
    let genesis = dossier.genesis_commit.unwrap();
    assert_eq!(genesis.author_name, "Feature Dev");
    assert!(genesis.subject.contains("feat(auth): add JWT verification"));
    assert_eq!(dossier.pr_reference, Some("#88".to_string()));
    assert!(dossier.origins[0].history_resolved);
    assert!(!dossier.origins[0].fallback_used);
}

#[test]
fn test_multiple_slices_resolving_to_same_genesis_commit() {
    let dir = tempdir().expect("Failed to create tempdir");
    let repo_path = dir.path();

    let run = |args: &[&str]| {
        let status = Command::new("git")
            .args(args)
            .current_dir(repo_path)
            .status()
            .expect("Failed to run git command");
        assert!(status.success(), "Git command failed: {args:?}");
    };

    run(&["init", "-b", "main"]);
    run(&["config", "user.name", "Original Author"]);
    run(&["config", "user.email", "author@example.com"]);

    let file_path = repo_path.join("pipeline.rs");

    // Commit 1: Introduce lines 1-5
    fs::write(
        &file_path,
        "line 1: config\nline 2: input\nline 3: transform\nline 4: validate\nline 5: output\n",
    )
    .unwrap();
    run(&["add", "pipeline.rs"]);
    run(&["commit", "-m", "feat: initial pipeline setup (#10)"]);

    // Commit 2: Re-indent line 2 with whitespace (creates a slice boundary in plain HEAD blame)
    fs::write(
        &file_path,
        "line 1: config\n  line 2: input\nline 3: transform\nline 4: validate\nline 5: output\n",
    )
    .unwrap();
    run(&["add", "pipeline.rs"]);
    run(&["commit", "-m", "style: re-indent input line (#11)"]);

    // Commit 3: Re-indent line 4 with whitespace (creates another slice boundary in plain HEAD blame)
    fs::write(
        &file_path,
        "line 1: config\n  line 2: input\nline 3: transform\n  line 4: validate\nline 5: output\n",
    )
    .unwrap();
    run(&["add", "pipeline.rs"]);
    run(&["commit", "-m", "style: re-indent validate line (#12)"]);

    let repo = GitRepo::discover(repo_path).expect("Failed to discover repo");
    let analyzer = GenesisAnalyzer::new(&repo);

    // Query entire range lines 1-5: blame has 3 distinct slices, but all lines originally originated from Commit 1
    let target = Target {
        path: "pipeline.rs".into(),
        start_line: Some(1),
        end_line: Some(5),
        function_name: None,
    };

    let dossier = analyzer
        .analyze(&target)
        .expect("Analysis failed for pipeline.rs");

    // Must NOT be classified as multi-origin because all slices share the SAME introducing genesis commit!
    assert!(
        !dossier.is_multi_origin,
        "Slices sharing the same introducing commit must not be flagged as multi-origin"
    );
    assert!(dossier.genesis_commit.is_some());
    assert_eq!(
        dossier.genesis_commit.as_ref().unwrap().subject,
        "feat: initial pipeline setup (#10)"
    );
    // Contiguous slices sharing the same introducing commit coalesce into a single unified origin
    assert_eq!(dossier.origins.len(), 1);
    assert_eq!(
        dossier.origins[0].genesis_sha,
        dossier.genesis_commit.as_ref().unwrap().sha
    );
    // Preserves all blame commits that touched lines within this slice
    assert!(dossier.origins[0].blame_commits.len() >= 2);
}

#[test]
fn test_substantive_body_confidence_filtering() {
    let dir = tempdir().expect("Failed to create tempdir");
    let repo_path = dir.path();

    let run = |args: &[&str]| {
        let status = Command::new("git")
            .args(args)
            .current_dir(repo_path)
            .status()
            .expect("Failed to run git command");
        assert!(status.success(), "Git command failed: {args:?}");
    };

    run(&["init"]);
    run(&["config", "user.name", "Nayan Srivastava"]);
    run(&["config", "user.email", "nayansrivastav@yahoo.in"]);

    // Commit 1: Auto-generated merge text (should NOT get Medium confidence)
    std::fs::write(
        repo_path.join("filter.rs"),
        "pub fn filter() -> bool { true }\n",
    )
    .unwrap();
    run(&["add", "filter.rs"]);
    run(&[
        "commit",
        "-m",
        "Merge branch 'hotfix/0.0.61.1.1' into hotfix/0.0.61.2",
    ]);

    let repo = GitRepo::discover(repo_path).expect("Failed to discover repo");
    let analyzer = GenesisAnalyzer::new(&repo);
    let target = Target {
        path: "filter.rs".into(),
        start_line: Some(1),
        end_line: Some(1),
        function_name: None,
    };
    let dossier = analyzer.analyze(&target).unwrap();
    assert_eq!(
        dossier.confidence,
        Confidence::Low,
        "Auto-generated merge message must evaluate to Low confidence"
    );

    // Commit 2: Substantive technical explanation (>20 chars of real content)
    std::fs::write(
        repo_path.join("service.rs"),
        "pub fn serve() -> bool { true }\n",
    )
    .unwrap();
    run(&["add", "service.rs"]);
    run(&[
        "commit",
        "-m",
        "refactor(service): rate limiter added\n\nEnforce request throttling to protect downstream service from burst traffic.\n\nSigned-off-by: Nayan <nayansrivastav@yahoo.in>",
    ]);

    let target2 = Target {
        path: "service.rs".into(),
        start_line: Some(1),
        end_line: Some(1),
        function_name: None,
    };
    let dossier2 = analyzer.analyze(&target2).unwrap();
    assert_eq!(
        dossier2.confidence,
        Confidence::Medium,
        "Substantive technical explanation in commit body must evaluate to Medium confidence"
    );
    assert_eq!(
        dossier2.intent_summary,
        "Enforce request throttling to protect downstream service from burst traffic."
    );
}

#[test]
fn test_function_targeting_and_genesis_diff() {
    let dir = tempdir().expect("Failed to create tempdir");
    let repo_path = dir.path();

    let run = |args: &[&str]| {
        let status = Command::new("git")
            .args(args)
            .current_dir(repo_path)
            .status()
            .expect("Failed to run git command");
        assert!(status.success(), "Git command failed: {args:?}");
    };

    run(&["init"]);
    run(&["config", "user.name", "Nayan Srivastava"]);
    run(&["config", "user.email", "nayansrivastav@yahoo.in"]);

    let calc_file = repo_path.join("calc.rs");
    fs::write(
        &calc_file,
        "pub fn add(a: i32, b: i32) -> i32 {\n    a + b\n}\n\npub fn multiply(a: i32, b: i32) -> i32 {\n    a * b\n}\n",
    )
    .unwrap();
    run(&["add", "calc.rs"]);
    run(&["commit", "-m", "feat: implement add and multiply (#50)"]);

    let repo = GitRepo::discover(repo_path).expect("Failed to discover repo");
    let analyzer = GenesisAnalyzer::new(&repo);

    // 1. Target function by name: calc.rs:multiply
    let target: Target = "calc.rs:multiply".parse().unwrap();
    assert_eq!(target.function_name, Some("multiply".to_string()));

    // Analyze with diff requested
    let dossier = analyzer
        .analyze_with_options(&target, true)
        .expect("Analysis failed for function target");

    assert!(dossier.line_range.contains("multiply"));
    assert!(dossier.genesis_commit.is_some());
    assert_eq!(dossier.pr_reference, Some("#50".to_string()));

    // Verify genesis_diff is present and contains the patch
    assert!(dossier.genesis_diff.is_some());
    let diff = dossier.genesis_diff.unwrap();
    assert!(diff.contains("pub fn multiply"));
    assert!(diff.contains('+'));
}

#[test]
fn test_distinct_line_origins_not_overwritten_by_older_history() {
    let dir = tempdir().expect("Failed to create tempdir");
    let repo_path = dir.path();

    let run = |args: &[&str]| {
        let status = Command::new("git")
            .args(args)
            .current_dir(repo_path)
            .status()
            .expect("Failed to run git command");
        assert!(status.success(), "Git command failed: {args:?}");
    };

    run(&["init"]);
    run(&["config", "user.name", "Initial Author"]);
    run(&["config", "user.email", "initial@example.com"]);

    let sync_file = repo_path.join("SyncDelegate.java");

    // Commit 0: Ancient initial file commit
    fs::write(
        &sync_file,
        "class SyncDelegate {\n    Config dbEntry = repo.save();\n}\n",
    )
    .unwrap();
    run(&["add", "SyncDelegate.java"]);
    run(&["commit", "-m", "feature/COLL-3031: initial database entry"]);

    // Commit 1: Sanket introduces Jira export block
    run(&["config", "user.name", "Sanket Jain"]);
    fs::write(
        &sync_file,
        "class SyncDelegate {\n    Config dbEntry = repo.save();\n    if (config.isActive() && Service.JIRA) {\n        exportService.handle();\n    }\n}\n",
    )
    .unwrap();
    run(&["add", "SyncDelegate.java"]);
    run(&["commit", "-m", "feature/COLL-3200: handle jira sync"]);

    // Commit 2: Anzar turns if into else if
    run(&["config", "user.name", "Anzar Kasim"]);
    fs::write(
        &sync_file,
        "class SyncDelegate {\n    Config dbEntry = repo.save();\n    } else if (config.isActive() && Service.JIRA) {\n        exportService.handle();\n    }\n}\n",
    )
    .unwrap();
    run(&["add", "SyncDelegate.java"]);
    run(&["commit", "-m", "feature/COLL-4109: convert to else if"]);

    let repo = GitRepo::discover(repo_path).expect("Failed to discover repo");
    let analyzer = GenesisAnalyzer::new(&repo);

    // Target the Jira export block (lines 3-5):
    // Line 3: modified by COLL-4109
    // Lines 4-5: introduced by COLL-3200
    // Neither line was introduced by COLL-3031!
    let target = Target {
        path: "SyncDelegate.java".into(),
        start_line: Some(3),
        end_line: Some(5),
        function_name: None,
    };

    let dossier = analyzer
        .analyze(&target)
        .expect("Analysis failed for SyncDelegate.java");

    assert!(
        dossier.is_multi_origin,
        "Lines 3-5 were introduced by two distinct commits (COLL-4109 and COLL-3200)"
    );
    assert!(
        dossier.genesis_commit.is_some(),
        "Multi-origin block should report oldest introducing genesis commit"
    );
    assert_eq!(
        dossier.genesis_commit.as_ref().unwrap().subject,
        "feature/COLL-3200: handle jira sync"
    );

    assert_eq!(dossier.origins.len(), 2);
    // Slice 1: line 3 introduced by COLL-4109 (Anzar)
    assert_eq!(dossier.origins[0].line_start, 3);
    assert_eq!(dossier.origins[0].line_end, 3);
    assert_eq!(dossier.origins[0].author, "Anzar Kasim");
    assert!(dossier.origins[0].summary.contains("COLL-4109"));

    // Slice 2: lines 4-5 introduced by COLL-3200 (Sanket)
    assert_eq!(dossier.origins[1].line_start, 4);
    assert_eq!(dossier.origins[1].line_end, 5);
    assert_eq!(dossier.origins[1].author, "Sanket Jain");
    assert!(dossier.origins[1].summary.contains("COLL-3200"));

    // CRITICAL: Ancient commit COLL-3031 must NOT be attributed to any line in this range!
    for slice in &dossier.origins {
        assert!(
            !slice.summary.contains("COLL-3031"),
            "COLL-3031 must NOT be attributed to lines it never created"
        );
    }
}

#[test]
fn test_git_blame_ignore_revs() {
    let dir = tempdir().unwrap();
    let repo_path = dir.path();

    let run = |args: &[&str]| {
        let output = std::process::Command::new("git")
            .args(args)
            .current_dir(repo_path)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "git command failed: {:?}\nstderr: {}",
            args,
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8_lossy(&output.stdout).trim().to_string()
    };

    run(&["init", "-b", "main"]);
    run(&["config", "user.name", "Original Author"]);
    run(&["config", "user.email", "orig@example.com"]);

    // 1. Original commit introducing logic
    let file = repo_path.join("calc.rs");
    fs::write(&file, "pub fn add(a: i32, b: i32) -> i32 {\n    a + b\n}\n").unwrap();
    run(&["add", "calc.rs"]);
    run(&["commit", "-m", "feat: implement add logic (#10)"]);

    // 2. Churn / formatting commit by a bot
    run(&["config", "user.name", "Formatting Bot"]);
    run(&["config", "user.email", "bot@example.com"]);
    fs::write(
        &file,
        "// Automated Prettier Format\npub fn add(a: i32, b: i32) -> i32 {\n    a + b\n}\n",
    )
    .unwrap();
    run(&["add", "calc.rs"]);
    run(&[
        "commit",
        "-m",
        "style: format entire codebase with prettier",
    ]);
    let c2_sha = run(&["rev-parse", "HEAD"]);

    // Create .git-blame-ignore-revs containing formatting commit
    let ignore_file = repo_path.join(".git-blame-ignore-revs");
    fs::write(&ignore_file, format!("# Formatting commit\n{c2_sha}\n")).unwrap();

    let repo = GitRepo::discover(repo_path).expect("Failed to discover repo");
    let analyzer = GenesisAnalyzer::new(&repo);
    let target = Target {
        path: "calc.rs".into(),
        start_line: Some(2),
        end_line: Some(4),
        function_name: None,
    };

    // Analyze with ignore revs
    let dossier = analyzer.analyze(&target).expect("Analysis failed");

    // The introducing commit MUST be Original Author, NOT Formatting Bot
    assert_eq!(
        dossier.genesis_commit.as_ref().unwrap().author_name,
        "Original Author"
    );
    assert!(dossier.ignored_revs_file.is_some());
    assert!(dossier
        .evidence
        .iter()
        .any(|e| e.source.contains("--ignore-revs-file")));
}

#[test]
fn test_git_blame_ignore_short_shas() {
    let dir = tempdir().expect("Failed to create tempdir");
    let repo_path = dir.path();

    let run = |args: &[&str]| -> String {
        let output = Command::new("git")
            .args(args)
            .current_dir(repo_path)
            .output()
            .expect("Failed to run git command");
        assert!(output.status.success(), "Git command failed: {args:?}");
        String::from_utf8_lossy(&output.stdout).trim().to_string()
    };

    run(&["init"]);
    run(&["config", "user.name", "Original Dev"]);
    run(&["config", "user.email", "dev@example.com"]);

    let file = repo_path.join("service.rs");
    fs::write(&file, "pub fn run() {\n    println!(\"ok\");\n}\n").unwrap();
    run(&["add", "service.rs"]);
    run(&["commit", "-m", "feat: create service"]);

    // Commit 2: Reformatting with short SHA
    run(&["config", "user.name", "Robot Formatter"]);
    fs::write(
        &file,
        "// Reformat\npub fn run() {\n    println!(\"ok\");\n}\n",
    )
    .unwrap();
    run(&["add", "service.rs"]);
    run(&["commit", "-m", "style: reformat"]);
    let full_sha = run(&["rev-parse", "HEAD"]);
    let short_sha = &full_sha[..7];

    // Write SHORT SHA (7 chars) to .git-blame-ignore-revs
    let ignore_file = repo_path.join(".git-blame-ignore-revs");
    fs::write(&ignore_file, format!("# Comment\n{short_sha}\n")).unwrap();

    let repo = GitRepo::discover(repo_path).expect("Failed to discover repo");
    let analyzer = GenesisAnalyzer::new(&repo);
    let target = Target {
        path: "service.rs".into(),
        start_line: Some(2),
        end_line: Some(3),
        function_name: None,
    };

    // Analyze: should NOT fail with "fatal: invalid object name"
    let dossier = analyzer
        .analyze(&target)
        .expect("Analysis failed with short SHA in ignore file");
    assert_eq!(
        dossier.genesis_commit.as_ref().unwrap().author_name,
        "Original Dev"
    );

    // Also test explicit CLI ignore-rev with short SHA
    let dossier_cli = analyzer
        .analyze_with_config(&target, false, None, &[short_sha.to_string()])
        .expect("Analysis failed with short SHA in --ignore-rev");
    assert_eq!(
        dossier_cli.genesis_commit.as_ref().unwrap().author_name,
        "Original Dev"
    );
}

#[test]
fn test_strip_ansi() {
    let colored = "\x1b[1m\x1b[31mError:\x1b[0m \x1b[32mSuccess\x1b[0m";
    assert_eq!(cynn::output::strip_ansi(colored), "Error: Success");
}

#[test]
fn test_audit_dormancy_and_ignore_revs() {
    let dir = tempdir().expect("Failed to create tempdir");
    let repo_path = dir.path();

    let run_env = |args: &[&str], envs: &[(&str, &str)]| -> String {
        let mut cmd = Command::new("git");
        cmd.args(args).current_dir(repo_path);
        for (k, v) in envs {
            cmd.env(k, v);
        }
        let output = cmd.output().expect("Failed to run git command");
        assert!(output.status.success(), "Git command failed: {args:?}");
        String::from_utf8_lossy(&output.stdout).trim().to_string()
    };

    run_env(&["init"], &[]);
    run_env(&["config", "user.name", "Test Dev"], &[]);
    run_env(&["config", "user.email", "dev@example.com"], &[]);

    // 1. Commit old file 48 months ago
    fs::write(
        repo_path.join("OldService.java"),
        "package com.example;\npublic class OldService {}\n",
    )
    .unwrap();
    run_env(&["add", "OldService.java"], &[]);
    run_env(
        &["commit", "-m", "feat: create old service"],
        &[
            ("GIT_AUTHOR_DATE", "2022-10-01T12:00:00Z"),
            ("GIT_COMMITTER_DATE", "2022-10-01T12:00:00Z"),
        ],
    );

    // 2. Commit active file today (recent)
    fs::write(
        repo_path.join("ActiveService.java"),
        "package com.example;\npublic class ActiveService {}\n",
    )
    .unwrap();
    run_env(&["add", "ActiveService.java"], &[]);
    run_env(&["commit", "-m", "feat: create active service"], &[]);

    let repo = GitRepo::discover(repo_path).expect("Failed to discover repo");

    // Audit with default 24 months dormancy
    let report = cynn::audit::run_audit(&repo, std::path::Path::new("."), 24, None, &[])
        .expect("Audit failed");

    assert_eq!(report.scanned_files, 2);

    let old_item = report
        .items
        .iter()
        .find(|i| i.file_path.contains("OldService"))
        .expect("OldService missing");
    let active_item = report
        .items
        .iter()
        .find(|i| i.file_path.contains("ActiveService"))
        .expect("ActiveService missing");

    // Old file MUST be dormant (>24 months)
    assert!(old_item.is_dormant);
    assert!(old_item.age_months >= 24);

    // Active file MUST NOT be dormant (0-1 month)
    assert!(!active_item.is_dormant);
    assert_eq!(active_item.age_months, 0);

    // High threshold (100 months) clears dormant flag for old file
    let report_100 = cynn::audit::run_audit(&repo, std::path::Path::new("."), 100, None, &[])
        .expect("Audit failed");
    assert_eq!(report_100.dormant_count, 0);
}

#[test]
fn test_git_blame_ignore_unknown_shas() {
    let dir = tempdir().expect("Failed to create tempdir");
    let repo_path = dir.path();

    let run = |args: &[&str]| -> String {
        let output = Command::new("git")
            .args(args)
            .current_dir(repo_path)
            .output()
            .expect("Failed to run git command");
        assert!(output.status.success(), "Git command failed: {args:?}");
        String::from_utf8_lossy(&output.stdout).trim().to_string()
    };

    run(&["init"]);
    run(&["config", "user.name", "Original Dev"]);
    run(&["config", "user.email", "dev@example.com"]);

    // Commit 1: Initial feature
    let file = repo_path.join("calc.rs");
    fs::write(&file, "pub fn add(a: i32, b: i32) -> i32 {\n    a + b\n}\n").unwrap();
    run(&["add", "calc.rs"]);
    run(&["commit", "-m", "feat: create calc service"]);

    // Commit 2: Reformatting
    run(&["config", "user.name", "Robot Formatter"]);
    fs::write(
        &file,
        "// Reformat header\npub fn add(a: i32, b: i32) -> i32 {\n    a + b\n}\n",
    )
    .unwrap();
    run(&["add", "calc.rs"]);
    run(&["commit", "-m", "style: reformat"]);
    let full_sha = run(&["rev-parse", "HEAD"]);
    let short_sha = &full_sha[..7];

    // Write file with unknown short SHAs, unknown 40-char SHA, and valid short SHA
    let ignore_file = repo_path.join(".git-blame-ignore-revs");
    fs::write(
        &ignore_file,
        format!(
            "# Comment line\ndeadbeef # squashed away short sha\n0123456789abcdef0123456789abcdef01234567\n{short_sha}\ncafebabe\n"
        ),
    )
    .unwrap();

    let repo = GitRepo::discover(repo_path).expect("Failed to discover repo");
    let analyzer = GenesisAnalyzer::new(&repo);
    let target = Target {
        path: "calc.rs".into(),
        start_line: Some(2),
        end_line: Some(3),
        function_name: None,
    };

    // Analyze: should skip deadbeef, 01234..., and cafebabe, expanding short_sha
    // and successfully resolving to "Original Dev" without crashing
    let dossier = analyzer
        .analyze(&target)
        .expect("Analysis failed with unknown SHAs in ignore file");
    assert_eq!(
        dossier.genesis_commit.as_ref().unwrap().author_name,
        "Original Dev"
    );

    // Also test CLI ignore-rev with unknown SHA alongside valid short SHA
    let dossier_cli = analyzer
        .analyze_with_config(
            &target,
            false,
            None,
            &["deadbeef".to_string(), short_sha.to_string()],
        )
        .expect("Analysis failed with unknown SHA in --ignore-rev");
    assert_eq!(
        dossier_cli.genesis_commit.as_ref().unwrap().author_name,
        "Original Dev"
    );

    // Also test when ignore file has ONLY unknown SHAs
    fs::write(&ignore_file, "deadbeef\ncafebabe\n").unwrap();
    let dossier_only_unknown = analyzer
        .analyze(&target)
        .expect("Analysis failed when ignore file only has unknown SHAs");
    // Since only unknown SHAs were present, they were skipped and analysis completed without crashing
    assert!(dossier_only_unknown.genesis_commit.is_some());
}

#[test]
fn test_multi_origin_function_reports_oldest_origin_mr() {
    let dir = tempdir().expect("Failed to create tempdir");
    let repo_path = dir.path();

    let run = |args: &[&str]| {
        let output = std::process::Command::new("git")
            .args(args)
            .current_dir(repo_path)
            .output()
            .expect("Failed to execute git command");
        assert!(
            output.status.success(),
            "Git command {:?} failed: {}",
            args,
            String::from_utf8_lossy(&output.stderr)
        );
    };

    run(&["init"]);
    run(&["config", "user.name", "Test Author"]);
    run(&["config", "user.email", "author@example.com"]);

    let service_file = repo_path.join("MessageSyncHistoryCleanupService.java");

    // Commit 1: Introduce cleanup method (lines 1-7) with GitLab MR trailer !1075
    fs::write(
        &service_file,
        "public class MessageSyncHistoryCleanupService {\n    public void cleanup() {\n        logger.info(\"Starting cleanup\");\n        syncRepo.deleteOld();\n        metrics.record();\n    }\n}\n",
    )
    .unwrap();
    run(&["add", "MessageSyncHistoryCleanupService.java"]);
    run(&[
        "commit",
        "-m",
        "COLL-7221: Clean up message sync history\n\nSee merge request !1075\nDetailed review rationale here.",
    ]);

    // Commit 2: Modify the logger line (line 3)
    fs::write(
        &service_file,
        "public class MessageSyncHistoryCleanupService {\n    public void cleanup() {\n        logger.info(\"Starting message cleanup v2\");\n        syncRepo.deleteOld();\n        metrics.record();\n    }\n}\n",
    )
    .unwrap();
    run(&["add", "MessageSyncHistoryCleanupService.java"]);
    run(&["commit", "-m", "chore: tweak logging output"]);

    let repo = GitRepo::discover(repo_path).expect("Failed to discover repo");
    let analyzer = GenesisAnalyzer::new(&repo);

    // Target the full method cleanup (lines 2-6)
    let target = Target {
        path: "MessageSyncHistoryCleanupService.java".into(),
        start_line: Some(2),
        end_line: Some(6),
        function_name: None,
    };

    let dossier = analyzer
        .analyze(&target)
        .expect("Analysis failed for cleanup method");

    assert!(
        dossier.is_multi_origin,
        "cleanup method spans multiple commits"
    );
    assert!(
        dossier.genesis_commit.is_some(),
        "Must report oldest introducing origin commit"
    );
    let genesis = dossier.genesis_commit.as_ref().unwrap();
    assert!(
        genesis.subject.contains("COLL-7221"),
        "Genesis commit must be the introducing commit COLL-7221"
    );

    assert_eq!(
        dossier.pr_reference.as_deref(),
        Some("!1075"),
        "Must report the MR of the oldest introducing origin"
    );

    // Check that introducing slice has the MR reference
    let introducing_slice = dossier
        .origins
        .iter()
        .find(|s| s.genesis_sha == genesis.sha)
        .expect("Must find introducing slice");
    assert_eq!(introducing_slice.pr_reference.as_deref(), Some("!1075"));

    // Evolution timeline has genesis marker on introducing commit
    let genesis_milestones: Vec<_> = dossier.evolution.iter().filter(|m| m.is_genesis).collect();
    assert_eq!(genesis_milestones.len(), 1);
    assert!(genesis_milestones[0].summary.contains("COLL-7221"));
}

#[test]
fn test_copy_detected_origins_do_not_win_oldest_origin() {
    let dir = tempdir().expect("Failed to create tempdir");
    let repo_path = dir.path();

    let run = |args: &[&str]| {
        let output = std::process::Command::new("git")
            .args(args)
            .current_dir(repo_path)
            .output()
            .expect("Failed to execute git command");
        assert!(
            output.status.success(),
            "Git command {:?} failed: {}",
            args,
            String::from_utf8_lossy(&output.stderr)
        );
    };

    run(&["init"]);
    run(&["config", "user.name", "Test Author"]);
    run(&["config", "user.email", "author@example.com"]);

    // 2022: OldService.java with 40 lines of logging boilerplate
    let boiler: Vec<String> = (0..40)
        .map(|i| {
            format!("        log.info(SimpleMapMessage.create(\"disc_event_key_{i}\", \"val\"));")
        })
        .collect();
    let mut lines_old = vec![
        "public class OldService {".to_string(),
        "    public void oldMethod() {".to_string(),
    ];
    lines_old.extend(boiler.clone());
    lines_old.push("    }".to_string());
    lines_old.push("}".to_string());

    let old_file = repo_path.join("OldService.java");
    fs::write(&old_file, lines_old.join("\n") + "\n").unwrap();
    run(&["add", "OldService.java"]);
    run(&["commit", "-m", "DISC-1863: legacy service (#381)"]);

    // 2026: MessageSyncHistoryCleanupService.java introduces cleanup method,
    // copying the logging boilerplate from OldService.java
    let mut lines_new = vec![
        "public class MessageSyncHistoryCleanupService {".to_string(),
        "    public void cleanup() {".to_string(),
        "        repo.deleteOld();".to_string(),
    ];
    lines_new.extend(boiler);
    lines_new.push("        metrics.record();".to_string());
    lines_new.push("    }".to_string());
    lines_new.push("}".to_string());

    let cleanup_file = repo_path.join("MessageSyncHistoryCleanupService.java");
    fs::write(&cleanup_file, lines_new.join("\n") + "\n").unwrap();
    run(&["add", "MessageSyncHistoryCleanupService.java"]);
    run(&[
        "commit",
        "-m",
        "COLL-7221: Clean up message sync history\n\nSee merge request !1075\nTechnical rationale.",
    ]);

    // Later: minor modification to line 3
    lines_new[2] = "        repo.deleteOldV2();".to_string();
    fs::write(&cleanup_file, lines_new.join("\n") + "\n").unwrap();
    run(&["add", "MessageSyncHistoryCleanupService.java"]);
    run(&["commit", "-m", "chore: update deleteOld"]);

    let repo = GitRepo::discover(repo_path).expect("Failed to discover repo");
    let analyzer = GenesisAnalyzer::new(&repo);

    // Query cleanup method (lines 2 to 45)
    let target = Target {
        path: "MessageSyncHistoryCleanupService.java".into(),
        start_line: Some(2),
        end_line: Some(45),
        function_name: None,
    };

    let dossier = analyzer
        .analyze(&target)
        .expect("Analysis failed for cleanup method");

    assert!(
        dossier.is_multi_origin,
        "cleanup method spans multiple commits"
    );
    assert!(
        dossier.genesis_commit.is_some(),
        "Must report introducing genesis commit"
    );

    let genesis = dossier.genesis_commit.as_ref().unwrap();
    // CRITICAL: The headline genesis must be COLL-7221 (2026, MR !1075), NOT DISC-1863 (2022, MR #381)!
    assert!(
        genesis.subject.contains("COLL-7221"),
        "Genesis commit must be the in-file method introducing commit COLL-7221, got: {}",
        genesis.subject
    );
    assert_eq!(
        dossier.pr_reference.as_deref(),
        Some("!1075"),
        "Headline PR reference must be !1075, not the copied logging origin #381"
    );

    // Verify that the copied boilerplate slice is detected as is_copy = true
    let copy_slice = dossier.origins.iter().find(|s| s.is_copy);
    assert!(
        copy_slice.is_some(),
        "Must detect the copied logging boilerplate slice as is_copy"
    );
    assert!(copy_slice.unwrap().summary.contains("DISC-1863"));

    // Verify in-file slices are not marked as copy
    let in_file_slice = dossier.origins.iter().find(|s| !s.is_copy);
    assert!(in_file_slice.is_some());
}

#[test]
fn test_origin_slice_pr_reference_populated_in_single_and_multi_origin() {
    let dir = tempdir().expect("Failed to create tempdir");
    let repo_path = dir.path();

    let run = |args: &[&str]| {
        let output = std::process::Command::new("git")
            .args(args)
            .current_dir(repo_path)
            .output()
            .expect("Failed to run git command");
        assert!(output.status.success(), "Git command failed: {args:?}");
    };

    run(&["init"]);
    run(&["config", "user.name", "Test User"]);
    run(&["config", "user.email", "test@example.com"]);

    // Commit with GitLab trailer
    fs::write(
        repo_path.join("SingleService.java"),
        "public class SingleService {\n    public void doWork() {}\n}\n",
    )
    .unwrap();
    run(&["add", "SingleService.java"]);
    run(&[
        "commit",
        "-m",
        "Merge branch 'feat/work' into 'main'\n\nSee merge request !500",
    ]);

    let repo = GitRepo::discover(repo_path).expect("Failed to discover repo");
    let analyzer = GenesisAnalyzer::new(&repo);

    let target_single = Target {
        path: repo_path.join("SingleService.java"),
        start_line: Some(1),
        end_line: Some(3),
        function_name: None,
    };

    let dossier_single = analyzer
        .analyze(&target_single)
        .expect("Analysis failed for single-origin");

    assert_eq!(dossier_single.pr_reference.as_deref(), Some("!500"));
    assert_eq!(dossier_single.origins.len(), 1);
    // Crucial check: origin_slices[0].pr_reference must match dossier.pr_reference!
    assert_eq!(
        dossier_single.origins[0].pr_reference.as_deref(),
        Some("!500"),
        "Single-origin slice must have pr_reference populated matching dossier"
    );

    // Audit analysis must also populate origin slice pr_reference
    let audit_dossier = analyzer
        .analyze_for_audit(&target_single, None, &[])
        .expect("Audit analysis failed");
    assert_eq!(audit_dossier.pr_reference.as_deref(), Some("!500"));
    assert_eq!(
        audit_dossier.origins[0].pr_reference.as_deref(),
        Some("!500"),
        "Audit dossier slice must also have pr_reference populated"
    );
}

#[test]
fn test_audit_risk_rules_and_low_confidence_classification() {
    let dir = tempdir().expect("Failed to create tempdir");
    let repo_path = dir.path();

    let run = |args: &[&str]| {
        let output = std::process::Command::new("git")
            .args(args)
            .current_dir(repo_path)
            .output()
            .expect("Failed to run git command");
        assert!(output.status.success(), "Git command failed: {args:?}");
    };

    run(&["init"]);
    run(&["config", "user.name", "Test User"]);
    run(&["config", "user.email", "test@example.com"]);

    // 1. File with single-line commit subject only -> Confidence::Low -> Medium risk
    fs::write(
        repo_path.join("RecentLowConf.java"),
        "public class RecentLowConf {}\n",
    )
    .unwrap();
    run(&["add", "RecentLowConf.java"]);
    run(&["commit", "-m", "fix: adjust timing"]);

    // 2. File with zero rationale -> Confidence::None -> High risk
    fs::write(
        repo_path.join("ZeroRationale.java"),
        "public class ZeroRationale {}\n",
    )
    .unwrap();
    run(&["add", "ZeroRationale.java"]);
    run(&["commit", "--allow-empty-message", "-m", ""]);

    let repo = GitRepo::discover(repo_path).expect("Failed to discover repo");
    let report = cynn::audit::run_audit(&repo, std::path::Path::new("."), 24, None, &[])
        .expect("Audit failed");

    let low_conf_item = report
        .items
        .iter()
        .find(|i| i.file_path.contains("RecentLowConf"))
        .expect("RecentLowConf missing");

    assert_eq!(low_conf_item.confidence, cynn::core::Confidence::Low);
    assert_eq!(
        low_conf_item.risk_tier,
        cynn::audit::AuditRiskTier::Medium,
        "Recent file with Confidence::Low must be Medium risk, not High"
    );
    assert!(
        low_conf_item
            .risk_reasons
            .iter()
            .any(|r| r.contains("Low rationale depth")),
        "Must include low rationale depth risk reason"
    );

    let zero_rat_item = report
        .items
        .iter()
        .find(|i| i.file_path.contains("ZeroRationale"))
        .expect("ZeroRationale missing");

    assert_eq!(zero_rat_item.confidence, cynn::core::Confidence::None);
    assert_eq!(
        zero_rat_item.risk_tier,
        cynn::audit::AuditRiskTier::High,
        "File with zero rationale must be High risk"
    );
    assert!(
        zero_rat_item
            .risk_reasons
            .iter()
            .any(|r| r.contains("No PR, issue, or substantive commit rationale")),
        "Must include no rationale recorded risk reason"
    );
}

#[test]
fn test_disk_backed_enrich_cache_persistence() {
    let dir = tempdir().expect("Failed to create tempdir");
    let repo_path = dir.path();

    let run = |args: &[&str]| {
        let output = std::process::Command::new("git")
            .args(args)
            .current_dir(repo_path)
            .output()
            .expect("Failed to run git command");
        assert!(output.status.success(), "Git command failed: {args:?}");
    };

    run(&["init"]);
    run(&["config", "user.name", "Test User"]);
    run(&["config", "user.email", "test@example.com"]);

    fs::write(
        repo_path.join("CachedService.java"),
        "public class CachedService {}\n",
    )
    .unwrap();
    run(&["add", "CachedService.java"]);
    run(&["commit", "-m", "feat: cached service (#999)"]);

    let repo = GitRepo::discover(repo_path).expect("Failed to discover repo");
    let analyzer = GenesisAnalyzer::new(&repo);

    let target = Target {
        path: repo_path.join("CachedService.java"),
        start_line: Some(1),
        end_line: Some(1),
        function_name: None,
    };

    let dossier = analyzer.analyze_for_audit(&target, None, &[]).unwrap();
    assert_eq!(dossier.pr_reference.as_deref(), Some("#999"));

    // Verify cache file was written into .git/cynn/enrich_cache.json
    let cache_file = repo_path
        .join(".git")
        .join("cynn")
        .join("enrich_cache.json");
    assert!(
        cache_file.exists(),
        "Cache file must be persisted to .git/cynn/enrich_cache.json"
    );

    let content = fs::read_to_string(&cache_file).unwrap();
    assert!(content.contains("999"), "Cache file must contain PR #999");
}

#[test]
fn test_audit_output_order_is_stable_and_deterministic() {
    let dir = tempdir().expect("Failed to create tempdir");
    let repo_path = dir.path();

    let run = |args: &[&str]| {
        let output = std::process::Command::new("git")
            .args(args)
            .current_dir(repo_path)
            .output()
            .expect("Failed to run git command");
        assert!(output.status.success(), "Git command failed: {args:?}");
    };

    run(&["init"]);
    run(&["config", "user.name", "Test User"]);
    run(&["config", "user.email", "test@example.com"]);

    // Create 12 files across different letters
    let filenames = [
        "ZetaService.java",
        "AlphaService.java",
        "BetaService.java",
        "GammaService.java",
        "DeltaService.java",
        "EpsilonService.java",
        "ThetaService.java",
        "IotaService.java",
        "KappaService.java",
        "LambdaService.java",
        "MuService.java",
        "NuService.java",
    ];

    for (i, name) in filenames.iter().enumerate() {
        fs::write(repo_path.join(name), format!("public class {name} {{}}\n")).unwrap();
        run(&["add", name]);
        // Alternating commit rationale: even indices have subject (Medium risk), odd indices have zero rationale (High risk)
        if i % 2 == 0 {
            run(&["commit", "-m", &format!("feat: add {name}")]);
        } else {
            run(&["commit", "--allow-empty-message", "-m", ""]);
        }
    }

    let repo = GitRepo::discover(repo_path).expect("Failed to discover repo");

    // Run audit multiple times and ensure exact identical, stable ordering
    let mut previous_order: Option<Vec<(cynn::audit::AuditRiskTier, String)>> = None;
    for _ in 0..5 {
        let report = cynn::audit::run_audit(&repo, std::path::Path::new("."), 24, None, &[])
            .expect("Audit failed");

        let current_order: Vec<_> = report
            .items
            .iter()
            .map(|item| (item.risk_tier, item.file_path.clone()))
            .collect();

        // 1. Verify ordering: non-increasing risk tier, then ascending file path
        for window in report.items.windows(2) {
            let a = &window[0];
            let b = &window[1];
            assert!(
                a.risk_tier >= b.risk_tier,
                "Risk tiers must be sorted descending: {:?} vs {:?}",
                a.risk_tier,
                b.risk_tier
            );
            if a.risk_tier == b.risk_tier {
                assert!(
                    a.file_path <= b.file_path,
                    "Within same risk tier, file paths must be sorted ascending: {} vs {}",
                    a.file_path,
                    b.file_path
                );
            }
        }

        // 2. Verify all runs match the exact same order
        if let Some(ref prev) = previous_order {
            assert_eq!(
                prev, &current_order,
                "Audit items output order must be strictly deterministic across runs"
            );
        } else {
            previous_order = Some(current_order);
        }
    }
}

#[test]
#[allow(clippy::too_many_lines)]
fn test_audit_intent_capped_at_200_chars_while_lineage_keeps_full_text() {
    let dir = tempdir().expect("Failed to create tempdir");
    let repo_path = dir.path();

    let run = |args: &[&str]| {
        let output = Command::new("git")
            .args(args)
            .current_dir(repo_path)
            .output()
            .expect("Failed to execute git command");
        assert!(
            output.status.success(),
            "Git command {:?} failed: {}",
            args,
            String::from_utf8_lossy(&output.stderr)
        );
    };

    run(&["init"]);
    run(&["config", "user.name", "Compiler Dev"]);
    run(&["config", "user.email", "dev@example.com"]);

    // Create a 2KB multi-paragraph commit message (typical of large GitHub PR bodies like closure packing in apache/groovy)
    let long_pr_body = "\
Fix memory leak in closure packing mechanism (#3343)

Paragraph 1: When closures are deeply nested inside dynamic dispatch loops, the closure
packing engine retains strong references to surrounding outer scope variables.
This leads to severe heap pressure and eventual OutOfMemoryError in long-running services.

Paragraph 2: Detailed architecture overhaul:
- Decouple variable lookup from activation records
- Introduce weak reference handles for immutable enclosing primitives
- Enforce cleanup pass during stack frame detachment
- Add comprehensive regression benchmarks verifying garbage collection behavior.

Paragraph 3: Extensive benchmark measurements show a 42% reduction in allocated heap space
over 100,000 iterations without measurable overhead on invocation throughput.";

    assert!(
        long_pr_body.chars().count() > 600,
        "Commit body must be large"
    );

    let file_path = repo_path.join("PackedClosure.java");
    fs::write(
        &file_path,
        "public class PackedClosure {\n    public void pack() {}\n}\n",
    )
    .unwrap();
    run(&["add", "PackedClosure.java"]);
    run(&["commit", "-m", long_pr_body]);

    let repo = GitRepo::discover(repo_path).expect("Failed to discover repo");
    let analyzer = GenesisAnalyzer::new(&repo);

    // 1. Audit check: intent MUST be capped at 200 characters and have single-line normalized whitespace
    let audit_report = cynn::audit::run_audit(
        &repo,
        std::path::Path::new("PackedClosure.java"),
        24,
        None,
        &[],
    )
    .expect("Audit failed");

    assert_eq!(audit_report.items.len(), 1);
    let audit_item = &audit_report.items[0];

    assert!(
        audit_item.intent.chars().count() <= 200,
        "Audit intent must be capped at 200 chars, got length: {}",
        audit_item.intent.chars().count()
    );
    assert!(
        audit_item.intent.ends_with('…'),
        "Truncated audit intent must end with an ellipsis '…', got: '{}'",
        audit_item.intent
    );
    assert!(
        !audit_item.intent.contains('\n') && !audit_item.intent.contains('\r'),
        "Audit intent must have newlines normalized to single-line whitespace"
    );
    assert!(
        audit_item
            .intent
            .starts_with("Paragraph 1: When closures are deeply nested"),
        "Audit intent must retain substantive body content, got: '{}'",
        audit_item.intent
    );

    // 2. Lineage check: cynn_lineage MUST retain the full, unabridged text!
    let target = Target {
        path: "PackedClosure.java".into(),
        start_line: Some(1),
        end_line: Some(3),
        function_name: None,
    };
    let dossier = analyzer.analyze(&target).expect("Lineage analysis failed");

    assert!(
        dossier.intent_summary.chars().count() > 500,
        "cynn_lineage must preserve full intent text (>500 chars), got: {}",
        dossier.intent_summary.chars().count()
    );
    assert!(
        dossier
            .intent_summary
            .contains("Paragraph 2: Detailed architecture overhaul"),
        "cynn_lineage must retain detailed body paragraphs"
    );

    // 3. Helper unit check
    let short_text = "feat: add simple check";
    assert_eq!(
        cynn::audit::truncate_intent(short_text, 200),
        "feat: add simple check"
    );

    let multiline_short = "feat: add check\n\nwith extra details   and spaces\n";
    assert_eq!(
        cynn::audit::truncate_intent(multiline_short, 200),
        "feat: add check with extra details and spaces"
    );
}

#[test]
#[allow(clippy::too_many_lines)]
fn test_offline_trailers_all_platforms_and_generic_git() {
    let dir = tempdir().expect("Failed to create tempdir");
    let repo_path = dir.path();

    let run = |args: &[&str]| {
        let status = Command::new("git")
            .args(args)
            .current_dir(repo_path)
            .status()
            .expect("Failed to run git command");
        assert!(status.success(), "Git command failed: {args:?}");
    };

    run(&["init"]);
    run(&["config", "user.name", "Trailer Tester"]);
    run(&["config", "user.email", "tester@example.com"]);

    // Case 1: GitLab MR trailer '!1075'
    fs::write(repo_path.join("gitlab.rs"), "pub fn gitlab_code() {}\n").unwrap();
    run(&["add", "gitlab.rs"]);
    run(&[
        "commit",
        "-m",
        "COLL-7221: Clean up message sync history\n\nSee merge request !1075\nTechnical rationale.",
    ]);

    // Case 2: Bitbucket PR trailer 'Merged in ... (pull request #42)'
    fs::write(
        repo_path.join("bitbucket.rs"),
        "pub fn bitbucket_code() {}\n",
    )
    .unwrap();
    run(&["add", "bitbucket.rs"]);
    run(&[
        "commit",
        "-m",
        "Merged in feature-sync (pull request #42)\n\nSynchronize state across clusters\nFixes #101",
    ]);

    // Case 3: GitHub squash trailer '(#3343)'
    fs::write(repo_path.join("github.rs"), "pub fn github_code() {}\n").unwrap();
    run(&["add", "github.rs"]);
    run(&[
        "commit",
        "-m",
        "feat(core): closure packing overhaul (#3343)\n\nResolve memory leak during closure evaluation.",
    ]);

    // Case 4: Generic offline Git repository (no remote) with '#789' and linked issues
    fs::write(repo_path.join("generic.rs"), "pub fn generic_code() {}\n").unwrap();
    run(&["add", "generic.rs"]);
    run(&[
        "commit",
        "-m",
        "fix(cache): resolve cache invalidation race condition (#789)\n\nCloses #50 and fixes #51.",
    ]);

    // Case 5: Generic offline Git with GitLab-style '!999' without remote
    fs::write(
        repo_path.join("generic_gl.rs"),
        "pub fn generic_gl_code() {}\n",
    )
    .unwrap();
    run(&["add", "generic_gl.rs"]);
    run(&[
        "commit",
        "-m",
        "feat(audit): add offline trailer extraction\n\nSee merge request !999\nRationale.",
    ]);

    let repo = GitRepo::discover(repo_path).expect("Failed to discover repo");
    let analyzer = GenesisAnalyzer::new(&repo);

    // Verify Case 1: GitLab '!1075'
    let dossier_gitlab = analyzer
        .analyze(&Target {
            path: "gitlab.rs".into(),
            start_line: Some(1),
            end_line: Some(1),
            function_name: None,
        })
        .expect("GitLab analysis failed");
    assert_eq!(dossier_gitlab.pr_reference.as_deref(), Some("!1075"));
    assert!(dossier_gitlab.pr_details.is_some());
    assert_eq!(dossier_gitlab.pr_details.as_ref().unwrap().number, 1075);

    // Verify Case 2: Bitbucket '#42'
    let dossier_bitbucket = analyzer
        .analyze(&Target {
            path: "bitbucket.rs".into(),
            start_line: Some(1),
            end_line: Some(1),
            function_name: None,
        })
        .expect("Bitbucket analysis failed");
    assert_eq!(dossier_bitbucket.pr_reference.as_deref(), Some("#42"));
    assert!(dossier_bitbucket.pr_details.is_some());
    let bb_pr = dossier_bitbucket.pr_details.as_ref().unwrap();
    assert_eq!(bb_pr.number, 42);
    assert!(bb_pr.linked_issues.contains(&"#101".to_string()));

    // Verify Case 3: GitHub squash '(#3343)'
    let dossier_github = analyzer
        .analyze(&Target {
            path: "github.rs".into(),
            start_line: Some(1),
            end_line: Some(1),
            function_name: None,
        })
        .expect("GitHub analysis failed");
    assert_eq!(dossier_github.pr_reference.as_deref(), Some("#3343"));
    assert!(dossier_github.pr_details.is_some());
    assert_eq!(dossier_github.pr_details.as_ref().unwrap().number, 3343);

    // Verify Case 4: Generic '#789' with linked issues
    let dossier_generic = analyzer
        .analyze(&Target {
            path: "generic.rs".into(),
            start_line: Some(1),
            end_line: Some(1),
            function_name: None,
        })
        .expect("Generic analysis failed");
    assert_eq!(dossier_generic.pr_reference.as_deref(), Some("#789"));
    assert!(dossier_generic.pr_details.is_some());
    let gen_pr = dossier_generic.pr_details.as_ref().unwrap();
    assert_eq!(gen_pr.number, 789);
    assert!(gen_pr.linked_issues.contains(&"#50".to_string()));
    assert!(gen_pr.linked_issues.contains(&"#51".to_string()));

    // Verify Case 5: Generic '!999'
    let dossier_generic_gl = analyzer
        .analyze(&Target {
            path: "generic_gl.rs".into(),
            start_line: Some(1),
            end_line: Some(1),
            function_name: None,
        })
        .expect("Generic GL analysis failed");
    assert_eq!(dossier_generic_gl.pr_reference.as_deref(), Some("!999"));
    assert!(dossier_generic_gl.pr_details.is_some());
    assert_eq!(dossier_generic_gl.pr_details.as_ref().unwrap().number, 999);

    // Verify audit on all files runs offline and captures all trailers with 0 missing rationale
    let report = cynn::audit::run_audit(&repo, std::path::Path::new("."), 24, None, &[])
        .expect("Audit failed");
    assert_eq!(report.scanned_files, 5);
    assert_eq!(report.dormant_count, 0);
    assert_eq!(report.unrecorded_intent_count, 0);
}

#[test]
fn test_remote_only_repository_cloning_and_audit() {
    use assert_cmd::Command as AssertCmd;

    let origin_dir = tempdir().expect("Failed to create origin tempdir");
    let origin_path = origin_dir.path();

    let run_origin = |args: &[&str]| {
        let status = Command::new("git")
            .args(args)
            .current_dir(origin_path)
            .status()
            .expect("Failed to run git command");
        assert!(status.success(), "Git command failed: {args:?}");
    };

    run_origin(&["init", "-b", "main"]);
    run_origin(&["config", "user.name", "Remote Author"]);
    run_origin(&["config", "user.email", "remote@example.com"]);

    let lib_path = origin_path.join("remote_lib.rs");
    fs::write(
        &lib_path,
        "pub fn connect_remote() -> bool {\n    true\n}\n",
    )
    .unwrap();
    run_origin(&["add", "remote_lib.rs"]);
    run_origin(&[
        "commit",
        "-m",
        "feat(remote): introduce remote parser (#100)\n\nDetailed rationale for remote parsing.",
    ]);

    // Use a fresh isolated cache dir
    let cache_dir = tempdir().expect("Failed to create cache tempdir");
    std::env::set_var("CYNN_CACHE_DIR", cache_dir.path());

    let remote_url = format!("file://{}", origin_path.display());

    // 1. Verify GitRepo::discover_or_clone
    let repo = GitRepo::discover_or_clone(std::path::Path::new(&remote_url), None)
        .expect("Failed to clone remote repo");
    assert!(repo.root.exists());
    assert!(cynn::git::is_valid_git_repo(&repo.root));

    // 2. Verify GenesisAnalyzer on cloned repository
    let analyzer = GenesisAnalyzer::new(&repo);
    let target = Target {
        path: "remote_lib.rs".into(),
        start_line: Some(1),
        end_line: Some(1),
        function_name: None,
    };
    let dossier = analyzer.analyze(&target).expect("Analysis failed");
    assert_eq!(dossier.pr_reference.as_deref(), Some("#100"));
    assert!(dossier.genesis_commit.is_some());
    assert!(dossier
        .genesis_commit
        .as_ref()
        .unwrap()
        .subject
        .contains("feat(remote)"));

    // 3. Verify audit on cloned remote repository
    let report = cynn::audit::run_audit(&repo, std::path::Path::new("."), 24, None, &[])
        .expect("Audit failed on remote repo");
    assert_eq!(report.scanned_files, 1);

    // 4. Verify CLI execution against remote repo with --repo
    let mut cmd = AssertCmd::cargo_bin("cynn").expect("Failed to find cynn binary");
    cmd.env("CYNN_CACHE_DIR", cache_dir.path())
        .args(["--repo", &remote_url, "remote_lib.rs:1", "--json"])
        .assert()
        .success();

    // 5. Verify CLI audit against remote repo URL
    let mut audit_cmd = AssertCmd::cargo_bin("cynn").expect("Failed to find cynn binary");
    audit_cmd
        .env("CYNN_CACHE_DIR", cache_dir.path())
        .args(["audit", "--repo", &remote_url, "--json"])
        .assert()
        .success();
}

#[test]
fn test_deep_directory_structure_and_groovy_file_audit() {
    use assert_cmd::Command as AssertCmd;

    let repo_dir = tempdir().expect("Failed to create tempdir");
    let repo_path = repo_dir.path();

    Command::new("git")
        .args(["init"])
        .current_dir(repo_path)
        .output()
        .unwrap();
    Command::new("git")
        .args(["config", "user.name", "Test Committer"])
        .current_dir(repo_path)
        .output()
        .unwrap();
    Command::new("git")
        .args(["config", "user.email", "test@example.com"])
        .current_dir(repo_path)
        .output()
        .unwrap();

    // Create 10 levels deep directory: src/main/java/org/codehaus/groovy/runtime/typehandling
    let deep_dir = repo_path.join("src/main/java/org/codehaus/groovy/runtime/typehandling");
    std::fs::create_dir_all(&deep_dir).expect("Failed to create deep dir");

    // Create Java and Groovy files
    let java_file = deep_dir.join("BigDecimalMath.java");
    std::fs::write(
        &java_file,
        "package org.codehaus.groovy.runtime.typehandling;\npublic class BigDecimalMath {}\n",
    )
    .unwrap();

    let groovy_file = deep_dir.join("DynamicHelper.groovy");
    std::fs::write(
        &groovy_file,
        "package org.codehaus.groovy.runtime.typehandling\nclass DynamicHelper {}\n",
    )
    .unwrap();

    let html_file = deep_dir.join("package.html");
    std::fs::write(&html_file, "<html><body>package doc</body></html>\n").unwrap();

    Command::new("git")
        .args(["add", "."])
        .current_dir(repo_path)
        .output()
        .unwrap();
    Command::new("git")
        .args([
            "commit",
            "-m",
            "feat(typehandling): implement BigDecimalMath and dynamic helper (#500)",
        ])
        .current_dir(repo_path)
        .output()
        .unwrap();

    let repo = GitRepo::discover(repo_path).expect("Git discovery failed");

    // 1. Audit deep_dir directly via relative path
    let rel_sub = std::path::Path::new("src/main/java/org/codehaus/groovy/runtime/typehandling");
    let report =
        cynn::audit::run_audit(&repo, rel_sub, 24, None, &[]).expect("Audit failed on subfolder");
    assert_eq!(report.scanned_files, 2); // BigDecimalMath.java and DynamicHelper.groovy
    assert!(report
        .items
        .iter()
        .any(|i| i.file_path.ends_with("BigDecimalMath.java")));
    assert!(report
        .items
        .iter()
        .any(|i| i.file_path.ends_with("DynamicHelper.groovy")));

    // 2. Audit deep_dir via absolute path from outside repo using CLI
    let other_temp = tempdir().expect("Failed to create other tempdir");
    let mut cmd = AssertCmd::cargo_bin("cynn").expect("Failed to find cynn binary");
    let output = cmd
        .current_dir(other_temp.path())
        .args(["audit", deep_dir.to_str().unwrap(), "--json"])
        .output()
        .expect("Failed to run cynn audit on absolute path");
    assert!(
        output.status.success(),
        "CLI stderr: {}, stdout: {}",
        String::from_utf8_lossy(&output.stderr),
        String::from_utf8_lossy(&output.stdout)
    );
    let json_str = String::from_utf8_lossy(&output.stdout);
    assert!(json_str.contains("\"scanned_files\": 2"));
    assert!(json_str.contains("BigDecimalMath.java"));
    assert!(json_str.contains("DynamicHelper.groovy"));
}

#[test]
fn test_blobless_cache_auto_upgrade_to_full_clone() {
    let origin_dir = tempdir().expect("Failed to create origin tempdir");
    let origin_path = origin_dir.path();

    Command::new("git")
        .args(["init", "--bare"])
        .current_dir(origin_path)
        .output()
        .unwrap();

    // Populate origin with a commit
    let work_dir = tempdir().expect("Failed to create work tempdir");
    Command::new("git")
        .args([
            "clone",
            origin_path.to_str().unwrap(),
            work_dir.path().to_str().unwrap(),
        ])
        .output()
        .unwrap();
    Command::new("git")
        .args(["config", "user.name", "Test Committer"])
        .current_dir(work_dir.path())
        .output()
        .unwrap();
    Command::new("git")
        .args(["config", "user.email", "test@example.com"])
        .current_dir(work_dir.path())
        .output()
        .unwrap();

    std::fs::write(work_dir.path().join("main.rs"), "fn main() {}\n").unwrap();
    Command::new("git")
        .args(["add", "."])
        .current_dir(work_dir.path())
        .output()
        .unwrap();
    Command::new("git")
        .args(["commit", "-m", "init"])
        .current_dir(work_dir.path())
        .output()
        .unwrap();
    Command::new("git")
        .args(["push", "origin", "HEAD"])
        .current_dir(work_dir.path())
        .output()
        .unwrap();

    let cache_dir = tempdir().expect("Failed to create cache tempdir");
    let remote_url = format!("file://{}", origin_path.display());

    // Compute expected cache path (get_remotes_cache_dir joins "remotes")
    let remotes_dir = cache_dir.path().join("remotes");
    let cached_repo_path = cynn::git::cache_dir_for_remote_url(&remotes_dir, &remote_url);

    // Initial clone
    std::env::set_var("CYNN_CACHE_DIR", cache_dir.path());
    let initial_path =
        cynn::git::clone_or_open_remote(&remote_url, None).expect("Initial clone failed");
    assert_eq!(initial_path, cached_repo_path);
    assert!(!cynn::git::is_partial_or_promisor_repo(&cached_repo_path));

    // Simulate an existing legacy blobless clone by setting promisor config
    Command::new("git")
        .args(["config", "remote.origin.promisor", "true"])
        .current_dir(&cached_repo_path)
        .output()
        .unwrap();
    assert!(cynn::git::is_partial_or_promisor_repo(&cached_repo_path));

    // Calling clone_or_open_remote again must detect partial clone and upgrade to full clone
    let upgraded_path =
        cynn::git::clone_or_open_remote(&remote_url, None).expect("Upgraded clone failed");
    assert_eq!(upgraded_path, cached_repo_path);
    assert!(!cynn::git::is_partial_or_promisor_repo(&cached_repo_path));
}

#[test]
fn test_bad_repo_clone_no_duplicate_output() {
    let cache_dir = tempdir().expect("Failed to create cache tempdir");
    std::env::set_var("CYNN_CACHE_DIR", cache_dir.path());

    // Use a nonexistent file:// URL
    let bad_url = "file:///nonexistent/repo/path/definitely_not_here.git";
    let res = cynn::git::clone_or_open_remote(bad_url, None);
    assert!(res.is_err());
}
