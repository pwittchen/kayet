//! Git status of the workspace files, for coloring the file tree (see SPEC.md §6).
//!
//! Runs the `git` command (no library): `git status --porcelain -z` in the repository that holds
//! the workspace, restricted to the workspace. Nothing runs when the workspace isn't in a
//! repository, or when no usable `git` is installed.

use serde::Serialize;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    /// Untracked or added to the index (Zed's "created").
    Added,
    /// Modified, renamed or deleted (folders holding a deleted file count as modified).
    Modified,
    Deleted,
    Conflict,
    Ignored,
}

impl Status {
    /// What a folder shows for a file below it with this status (`None`: nothing).
    fn for_folder(self) -> Option<Status> {
        match self {
            Status::Ignored => None,
            Status::Deleted => Some(Status::Modified),
            s => Some(s),
        }
    }

    /// Which status a folder shows when files below it differ: the most significant one.
    fn rank(self) -> u8 {
        match self {
            Status::Ignored => 0,
            Status::Added => 1,
            Status::Modified | Status::Deleted => 2,
            Status::Conflict => 3,
        }
    }
}

/// The status of the workspace's changed entries, by absolute path.
#[derive(Debug, Default, PartialEq, Eq, Serialize)]
pub struct GitStatus {
    /// Changed files, and the folders holding them (their most significant status).
    pub paths: BTreeMap<String, Status>,
    /// Folders whose whole contents share a status (untracked or ignored folders).
    pub trees: BTreeMap<String, Status>,
    /// The checked-out branch (`None`: detached HEAD).
    pub branch: Option<String>,
}

/// The working tree root of the repository holding `dir`: the nearest folder with a `.git`.
pub fn repo_root(dir: &Path) -> Option<PathBuf> {
    dir.ancestors()
        .find(|d| d.join(".git").exists())
        .map(Path::to_path_buf)
}

/// A `git` binary that can run without side effects. `/usr/bin/git` is a stub that asks to
/// install the Command Line Tools when they are missing, so it is used only when they exist.
fn git_binary() -> Option<&'static Path> {
    static GIT: OnceLock<Option<PathBuf>> = OnceLock::new();
    GIT.get_or_init(|| {
        let installed = ["/opt/homebrew/bin/git", "/usr/local/bin/git"]
            .into_iter()
            .map(PathBuf::from)
            .find(|p| p.is_file());
        installed.or_else(|| {
            let dev = Command::new("/usr/bin/xcode-select")
                .arg("-p")
                .output()
                .ok()?;
            let dir = String::from_utf8(dev.stdout).ok()?;
            let usable =
                dev.status.success() && Path::new(dir.trim()).join("usr/bin/git").is_file();
            usable.then(|| PathBuf::from("/usr/bin/git"))
        })
    })
    .as_deref()
}

/// The git status of the files in `workspace`, or `None` if it isn't in a git repository
/// (or `git` is unavailable or fails).
pub fn status(workspace: &Path) -> Option<GitStatus> {
    let root = repo_root(workspace)?;
    let git = git_binary()?;
    let scope = workspace.strip_prefix(&root).ok()?;
    let output = Command::new(git)
        .current_dir(&root)
        // Read-only: never refresh the index (which would also wake the file watcher).
        .args([
            "--no-optional-locks",
            "status",
            "--porcelain",
            "--branch",
            "-z",
            "--ignored",
        ])
        .arg("--")
        .arg(if scope.as_os_str().is_empty() {
            Path::new(".")
        } else {
            scope
        })
        .env("GIT_LITERAL_PATHSPECS", "1")
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    Some(parse(&output.stdout, &root, workspace))
}

/// The status a porcelain `XY` code stands for.
fn classify(x: u8, y: u8) -> Status {
    match (x, y) {
        (b'!', b'!') => Status::Ignored,
        (b'U', _) | (_, b'U') | (b'A', b'A') | (b'D', b'D') => Status::Conflict,
        (_, b'D') | (b'D', _) => Status::Deleted,
        (b'?', b'?') | (b'A', b' ' | b'M' | b'T') => Status::Added,
        _ => Status::Modified,
    }
}

/// The branch named by the `## ` header of `git status --porcelain --branch`
/// (`main...origin/main [ahead 1]`, `No commits yet on main`, `HEAD (no branch)`).
fn branch_name(header: &str) -> Option<String> {
    if header.starts_with("HEAD (no branch)") {
        return None;
    }
    let header = header
        .strip_prefix("No commits yet on ")
        .or_else(|| header.strip_prefix("Initial commit on "))
        .unwrap_or(header);
    let end = header
        .find("...")
        .or_else(|| header.find(' '))
        .unwrap_or(header.len());
    Some(header[..end].to_string())
}

/// Parses `git status --porcelain -z` output (paths relative to `root`) into statuses of
/// absolute paths; folders up to `workspace` take the most significant status below them.
fn parse(out: &[u8], root: &Path, workspace: &Path) -> GitStatus {
    let mut result = GitStatus::default();
    let mut records = out.split(|&b| b == 0);
    while let Some(record) = records.next() {
        if let Some(header) = record.strip_prefix(b"## ") {
            result.branch = branch_name(&String::from_utf8_lossy(header));
            continue;
        }
        let [x, y, b' ', path @ ..] = record else {
            continue;
        };
        if matches!(x, b'R' | b'C') {
            records.next(); // the original path of a rename / copy
        }
        let status = classify(*x, *y);
        let path = String::from_utf8_lossy(path);
        let is_tree = path.ends_with('/');
        let abs = root.join(path.trim_end_matches('/'));
        if is_tree {
            result
                .trees
                .insert(abs.to_string_lossy().into_owned(), status);
        }
        result
            .paths
            .insert(abs.to_string_lossy().into_owned(), status);
        let Some(folder) = status.for_folder() else {
            continue;
        };
        for dir in abs.ancestors().skip(1) {
            if !dir.starts_with(workspace) || dir == workspace {
                break;
            }
            let current = result
                .paths
                .entry(dir.to_string_lossy().into_owned())
                .or_insert(folder);
            if current.rank() < folder.rank() {
                *current = folder;
            }
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parsed(out: &str) -> GitStatus {
        parse(out.as_bytes(), Path::new("/r"), Path::new("/r"))
    }

    fn get<'a>(map: &'a BTreeMap<String, Status>, path: &str) -> Option<&'a Status> {
        map.get(path)
    }

    #[test]
    fn classifies_porcelain_codes() {
        assert_eq!(classify(b'?', b'?'), Status::Added);
        assert_eq!(classify(b'A', b' '), Status::Added);
        assert_eq!(classify(b'A', b'M'), Status::Added);
        assert_eq!(classify(b'M', b' '), Status::Modified);
        assert_eq!(classify(b' ', b'M'), Status::Modified);
        assert_eq!(classify(b'M', b'M'), Status::Modified);
        assert_eq!(classify(b'R', b' '), Status::Modified);
        assert_eq!(classify(b' ', b'D'), Status::Deleted);
        assert_eq!(classify(b'D', b' '), Status::Deleted);
        assert_eq!(classify(b'U', b'U'), Status::Conflict);
        assert_eq!(classify(b'A', b'A'), Status::Conflict);
        assert_eq!(classify(b'!', b'!'), Status::Ignored);
    }

    #[test]
    fn parses_files_and_propagates_to_folders() {
        let s = parsed(" M a/b/c.md\0?? a/new.md\0UU x/y.md\0 D a/gone.md\0");
        assert_eq!(get(&s.paths, "/r/a/b/c.md"), Some(&Status::Modified));
        assert_eq!(get(&s.paths, "/r/a/new.md"), Some(&Status::Added));
        assert_eq!(get(&s.paths, "/r/a/b"), Some(&Status::Modified));
        // Modified outranks added.
        assert_eq!(get(&s.paths, "/r/a"), Some(&Status::Modified));
        assert_eq!(get(&s.paths, "/r/x"), Some(&Status::Conflict));
        assert!(get(&s.paths, "/r").is_none());
        assert!(s.trees.is_empty());
    }

    #[test]
    fn whole_folders_and_ignored_entries() {
        let s = parsed("?? notes/\0!! target/\0!! a/x.log\0");
        assert_eq!(get(&s.trees, "/r/notes"), Some(&Status::Added));
        assert_eq!(get(&s.trees, "/r/target"), Some(&Status::Ignored));
        assert_eq!(get(&s.paths, "/r/a/x.log"), Some(&Status::Ignored));
        // Ignored files don't color the folders holding them.
        assert!(get(&s.paths, "/r/a").is_none());
    }

    #[test]
    fn reads_the_branch() {
        let s = parsed("## main...origin/main [ahead 1]\0 M a.md\0");
        assert_eq!(s.branch.as_deref(), Some("main"));
        assert_eq!(get(&s.paths, "/r/a.md"), Some(&Status::Modified));
        assert_eq!(s.paths.len(), 1);
        assert_eq!(branch_name("feature/x"), Some("feature/x".into()));
        assert_eq!(branch_name("No commits yet on main"), Some("main".into()));
        assert_eq!(branch_name("HEAD (no branch)"), None);
    }

    #[test]
    fn skips_the_original_path_of_renames() {
        let s = parsed("R  new.md\0old.md\0 M other.md\0");
        assert_eq!(get(&s.paths, "/r/new.md"), Some(&Status::Modified));
        assert!(get(&s.paths, "/r/old.md").is_none());
        assert_eq!(get(&s.paths, "/r/other.md"), Some(&Status::Modified));
    }

    #[test]
    fn folders_stop_at_the_workspace() {
        let s = parse(b" M ws/a/b.md\0", Path::new("/r"), Path::new("/r/ws"));
        assert_eq!(get(&s.paths, "/r/ws/a"), Some(&Status::Modified));
        assert!(get(&s.paths, "/r/ws").is_none());
    }

    #[test]
    fn finds_the_repository_root() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join(".git")).unwrap();
        std::fs::create_dir_all(root.join("a/b")).unwrap();
        assert_eq!(repo_root(&root.join("a/b")), Some(root.to_path_buf()));
    }

    #[test]
    fn reads_a_real_repository() {
        let Some(git) = git_binary() else { return };
        let dir = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(dir.path()).unwrap();
        let run = |args: &[&str]| {
            Command::new(git)
                .current_dir(&root)
                .args(args)
                .output()
                .unwrap()
        };
        run(&["init", "-q"]);
        std::fs::write(root.join(".gitignore"), "*.log\n").unwrap();
        std::fs::write(root.join("new.md"), "x").unwrap();
        std::fs::write(root.join("x.log"), "x").unwrap();
        let s = status(&root).unwrap();
        let at = |name: &str| {
            s.paths
                .get(&root.join(name).to_string_lossy().into_owned())
                .copied()
        };
        assert_eq!(at("new.md"), Some(Status::Added));
        assert_eq!(at("x.log"), Some(Status::Ignored));
        assert!(s.branch.is_some());
    }
}
