//! A modelled project kept in Git: its folder made a checkout, and each save committed.
//!
//! Docs only reads what Git keeps (`bim_docs::git`); this is the part that writes. It runs the
//! `git` program on this computer in the project's folder: `init` when the folder is no checkout
//! yet, `add` and `commit` of exactly the project's own files (the base file, `options/` and
//! `variants/`), and `log` for its history. Nothing is ever fetched or pushed: sharing the
//! history is up to the person.
//!
//! A computer without `git`, or a Git without a name and an e-mail address to commit under, is told
//! apart ([`GitProblem`]), so the interface can say what to do; the project's files are written
//! before any of this, so a commit that cannot be made costs no work.

use std::path::{Path, PathBuf};
use std::process::Command;

/// Why a project's files could not be committed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GitProblem {
    /// The `git` program is not installed (or not found).
    NotInstalled,
    /// Git has no `user.name` or no `user.email` to commit under.
    NoIdentity,
    /// Git refused, with what it said.
    Failed(String),
}

impl GitProblem {
    /// What went wrong, as a fixed English text (with Git's own words for a refusal).
    pub fn reason(&self) -> String {
        match self {
            GitProblem::NotInstalled => "Git is not installed: the files are saved, not committed.".into(),
            GitProblem::NoIdentity => "Git has no user.name or user.email: set them (git config --global) to commit.".into(),
            GitProblem::Failed(said) => format!("Git: {said}"),
        }
    }
}

/// What `git` answered: whether it succeeded, and what it printed.
struct Answer {
    ok: bool,
    out: String,
    err: String,
}

/// Runs `git` in `folder`.
fn git(folder: &Path, arguments: &[&str]) -> Result<Answer, GitProblem> {
    let mut command = Command::new("git");
    command.arg("-C").arg(folder).args(arguments);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // no console window flashes up
        command.creation_flags(0x0800_0000);
    }
    let output = command.output().map_err(|_| GitProblem::NotInstalled)?;
    Ok(Answer { ok: output.status.success(), out: String::from_utf8_lossy(&output.stdout).trim().to_string(), err: String::from_utf8_lossy(&output.stderr).trim().to_string() })
}

/// As [`git`], a refusal as [`GitProblem::Failed`].
fn run(folder: &Path, arguments: &[&str]) -> Result<String, GitProblem> {
    let answer = git(folder, arguments)?;
    if answer.ok {
        Ok(answer.out)
    } else {
        Err(GitProblem::Failed(if answer.err.is_empty() { answer.out } else { answer.err }))
    }
}

/// Whether the `git` program can be run.
pub fn installed() -> bool {
    let mut command = Command::new("git");
    command.arg("--version");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    command.output().is_ok_and(|o| o.status.success())
}

/// The root of the checkout `folder` is in, if it is in one.
pub fn checkout_of(folder: &Path) -> Option<PathBuf> {
    let answer = git(folder, &["rev-parse", "--show-toplevel"]).ok()?;
    (answer.ok && !answer.out.is_empty()).then(|| PathBuf::from(answer.out))
}

/// Makes `folder` a checkout when it is in none (`git init`); gives the root of the checkout it is
/// in, which may be a folder above it.
pub fn init(folder: &Path) -> Result<PathBuf, GitProblem> {
    if !installed() {
        return Err(GitProblem::NotInstalled);
    }
    if let Some(root) = checkout_of(folder) {
        return Ok(root);
    }
    run(folder, &["init", "-q"])?;
    checkout_of(folder).ok_or_else(|| GitProblem::Failed("no checkout after git init".into()))
}

/// Whether Git has a name and an e-mail address to commit under in `folder`.
pub fn identity(folder: &Path) -> Result<(), GitProblem> {
    for key in ["user.name", "user.email"] {
        let answer = git(folder, &["config", key])?;
        if !answer.ok || answer.out.is_empty() {
            return Err(GitProblem::NoIdentity);
        }
    }
    Ok(())
}

/// Commits files and folders `paths` (relative to `folder`, where they are or were) with
/// `message`, and nothing else that is staged: added, changed and removed files alike. Gives the
/// new version's hash, or `None` when nothing of them changed (no commit is made then).
pub fn commit(folder: &Path, paths: &[&str], message: &str) -> Result<Option<String>, GitProblem> {
    if !installed() {
        return Err(GitProblem::NotInstalled);
    }
    init(folder)?;
    // what is there, or what Git still has of it (a folder emptied)
    let mut named: Vec<&str> = Vec::new();
    for p in paths {
        if folder.join(p).exists() || !run(folder, &["ls-files", "--", p])?.is_empty() {
            named.push(p);
        }
    }
    if named.is_empty() {
        return Ok(None);
    }
    let mut add = vec!["add", "-A", "--"];
    add.extend(&named);
    run(folder, &add)?;
    let mut staged = vec!["diff", "--cached", "--quiet", "--"];
    staged.extend(&named);
    if git(folder, &staged)?.ok {
        return Ok(None);
    }
    identity(folder)?;
    let mut commit = vec!["commit", "-q", "-m", message, "--only", "--"];
    commit.extend(&named);
    run(folder, &commit)?;
    Ok(Some(run(folder, &["rev-parse", "HEAD"])?))
}

/// The last `limit` versions of files and folders `paths` (relative to `folder`), newest first.
pub fn history(folder: &Path, paths: &[&str], limit: usize) -> Result<Vec<bim_docs::git::Commit>, GitProblem> {
    // the fields as the log of Docs reads them (`bim_docs::git::commits`)
    let format = "--format=%H\u{1f}%an\u{1f}%ad\u{1f}%s";
    let limit = limit.to_string();
    let mut arguments = vec!["log", "-n", &limit, "--date=iso-strict", format, "--"];
    arguments.extend(paths);
    let answer = git(folder, &arguments)?;
    // a checkout without any commit yet has no history
    Ok(if answer.ok { bim_docs::git::commits(&answer.out) } else { Vec::new() })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A temporary folder that is a checkout with a name and an address of its own (so the
    /// computer's own settings play no part); `None` on a computer without `git`.
    fn checkout() -> Option<tempfile::TempDir> {
        if !installed() {
            return None;
        }
        let dir = tempfile::tempdir().unwrap();
        init(dir.path()).unwrap();
        for (key, value) in [("user.name", "An"), ("user.email", "an@firm.example"), ("commit.gpgsign", "false")] {
            run(dir.path(), &["config", key, value]).unwrap();
        }
        Some(dir)
    }

    #[test]
    fn a_save_is_a_commit_of_the_projects_files_only_and_the_same_files_none() {
        let Some(dir) = checkout() else { return };
        let root = dir.path();
        std::fs::create_dir_all(root.join("options")).unwrap();
        std::fs::write(root.join("huis.ifcx"), "base").unwrap();
        std::fs::write(root.join("options/dormer.ifcx"), "dormer").unwrap();
        // a file of someone else in the folder, staged even: not part of the project's commit
        std::fs::write(root.join("notes.txt"), "mine").unwrap();
        run(root, &["add", "notes.txt"]).unwrap();
        let first = commit(root, &["huis.ifcx", "options", "variants"], "Save: option 'Dormer' added").unwrap();
        assert!(first.is_some());
        let log = history(root, &["huis.ifcx", "options", "variants"], 10).unwrap();
        assert_eq!(log.iter().map(|c| c.subject.as_str()).collect::<Vec<_>>(), ["Save: option 'Dormer' added"]);
        assert_eq!(log[0].by, "An");
        let in_it = run(root, &["show", "--name-only", "--format=", "HEAD"]).unwrap();
        assert_eq!(in_it.lines().collect::<Vec<_>>(), ["huis.ifcx", "options/dormer.ifcx"]);
        assert!(run(root, &["diff", "--cached", "--name-only"]).unwrap().contains("notes.txt"), "still staged, not committed");
        // nothing changed: no commit
        assert_eq!(commit(root, &["huis.ifcx", "options", "variants"], "Save").unwrap(), None);
        // an option removed: its file's removal is committed
        std::fs::remove_file(root.join("options/dormer.ifcx")).unwrap();
        std::fs::write(root.join("huis.ifcx"), "base 2").unwrap();
        assert!(commit(root, &["huis.ifcx", "options", "variants"], "Save: option 'Dormer' removed").unwrap().is_some());
        assert_eq!(history(root, &["huis.ifcx", "options"], 10).unwrap().len(), 2);
        assert!(run(root, &["ls-files", "options"]).unwrap().is_empty());
    }

    #[test]
    fn a_folder_in_a_checkout_uses_it_and_a_folder_in_none_becomes_one() {
        let Some(dir) = checkout() else { return };
        let inner = dir.path().join("project");
        std::fs::create_dir_all(&inner).unwrap();
        let root = init(&inner).unwrap();
        assert!(!inner.join(".git").exists(), "the checkout above is used");
        assert_eq!(std::fs::canonicalize(root).unwrap(), std::fs::canonicalize(dir.path()).unwrap());
        // a commit from the inner folder names its files relative to it
        std::fs::write(inner.join("huis.ifcx"), "base").unwrap();
        assert!(commit(&inner, &["huis.ifcx", "options", "variants"], "Save").unwrap().is_some());
        let alone = tempfile::tempdir().unwrap();
        if checkout_of(alone.path()).is_none() {
            init(alone.path()).unwrap();
            assert!(alone.path().join(".git").is_dir());
        }
    }

    #[test]
    fn the_problems_say_what_to_do() {
        assert!(GitProblem::NotInstalled.reason().contains("not installed"));
        assert!(GitProblem::NoIdentity.reason().contains("user.email"));
        assert_eq!(GitProblem::Failed("refused".into()).reason(), "Git: refused");
    }
}
