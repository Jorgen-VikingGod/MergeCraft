//! Data the git layer hands to its callers. Serialised names match the original JSON contract.

use serde::{Deserialize, Serialize};

use crate::graph::GraphRow;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RefLabel {
    pub name: String,
    pub kind: String,
    pub current: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Commit {
    pub sha: String,
    pub parents: Vec<String>,
    pub author: String,
    pub email: String,
    pub time: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refs: Option<Vec<RefLabel>>,
    pub subject: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub graph: Option<GraphRow>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<FileChange>,
    /// For a stash shown in the history: its `stash@{n}`. Its parents are then only the
    /// commit it was made on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stash: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LogPage {
    pub commits: Vec<Commit>,
    pub has_more: bool,
    /// Read in git's plain order in place of keeping each branch's commits together, as the
    /// repository has no commit-graph file yet (see `LogOptions::quick_first`): worth reading
    /// again once it has one.
    #[serde(default)]
    pub provisional: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommitDetail {
    pub sha: String,
    pub parents: Vec<String>,
    pub author: String,
    pub email: String,
    pub time: i64,
    pub committer: String,
    pub committer_email: String,
    pub commit_time: i64,
    pub refs: Vec<RefLabel>,
    pub message: String,
    pub subject: String,
    pub files: Vec<FileChange>,
    /// `None` for a commit without a signature.
    pub signature: Option<Signature>,
}

/// A commit's signature as git checked it (`%G?`): `G` good, `U` good but of unknown trust,
/// `X` good but expired, `Y` made by an expired key, `R` by a revoked key, `B` bad, `E` can't
/// be checked (no key, or no gpg).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Signature {
    pub status: char,
    pub signer: String,
    pub key: String,
}

/// A diff or merge tool git can start (`git difftool` / `git mergetool`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExternalTool {
    /// What git calls it: `kdiff3`, `bc`, or a name from `difftool.<name>.cmd`.
    pub name: String,
    /// For people: "KDiff3", "Beyond Compare".
    pub label: String,
}

/// Which two versions of a file an external diff tool compares.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ToolTarget {
    /// The working tree against the index, or with `staged` the index against HEAD.
    Working { staged: bool },
    /// A commit against its first parent.
    Commit { sha: String },
    /// One commit against another.
    Compare { base: String, target: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileChange {
    pub path: String,
    pub status: String,
    pub orig_path: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConflictFile {
    pub path: String,
    pub status: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BranchStatus {
    pub head: Option<String>,
    pub oid: Option<String>,
    pub upstream: Option<String>,
    pub ahead: i64,
    pub behind: i64,
    pub detached: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind")]
pub enum Operation {
    #[serde(rename = "am")]
    Am,
    #[serde(rename = "rebase", rename_all = "camelCase")]
    Rebase {
        branch: Option<String>,
        onto: Option<String>,
        step: Option<i64>,
        total: Option<i64>,
        stopped_sha: Option<String>,
        /// Stopped at an `edit` step, for the commit to be amended (not at a conflict).
        #[serde(default)]
        editing: bool,
    },
    #[serde(rename = "merge")]
    Merge { head: String },
    #[serde(rename = "cherry-pick")]
    CherryPick { head: String },
    #[serde(rename = "revert")]
    Revert { head: String },
}

impl Operation {
    /// The git command that continues, skips or aborts this operation.
    pub fn command(&self) -> &'static str {
        match self {
            Self::Am => "am",
            Self::Rebase { .. } => "rebase",
            Self::Merge { .. } => "merge",
            Self::CherryPick { .. } => "cherry-pick",
            Self::Revert { .. } => "revert",
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Status {
    pub branch: BranchStatus,
    pub staged: Vec<FileChange>,
    pub unstaged: Vec<FileChange>,
    pub conflicts: Vec<ConflictFile>,
    pub operation: Option<Operation>,
    /// Who the two sides of the operation in progress are.
    #[serde(default)]
    pub sides: Option<OperationSides>,
}

/// The two sides of a merge, rebase, cherry-pick or revert, by name: a branch (or tag) that
/// points there, else the short sha; a commit being replayed, picked or reverted also with
/// its subject.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct OperationSides {
    /// The current branch; for a rebase, what it is rebased onto.
    pub ours: String,
    /// The branch being merged, or the commit being replayed, picked or reverted. Empty while
    /// patches are applied.
    pub theirs: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalBranch {
    pub name: String,
    pub sha: String,
    pub upstream: Option<String>,
    pub ahead: i64,
    pub behind: i64,
    pub upstream_gone: bool,
    pub current: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemoteBranch {
    pub name: String,
    pub remote: String,
    pub branch: String,
    pub sha: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tag {
    pub name: String,
    pub sha: String,
    pub annotated: bool,
    pub message: String,
    pub time: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Remote {
    pub name: String,
    pub fetch_url: String,
    pub push_url: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stash {
    pub name: String,
    pub sha: String,
    pub time: i64,
    pub message: String,
}

/// One working tree of the repository, as listed by `git worktree list`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Worktree {
    pub path: String,
    pub sha: String,
    /// The checked-out branch, without `refs/heads/`; `None` when detached or bare.
    pub branch: Option<String>,
    pub detached: bool,
    pub bare: bool,
    pub locked: bool,
    pub prunable: bool,
    /// The first entry: the working tree that holds the repository itself.
    pub main: bool,
    /// The working tree of the repository this query was run on.
    pub current: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Submodule {
    pub sha: String,
    pub path: String,
    pub state: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Refs {
    pub local: Vec<LocalBranch>,
    pub remote: Vec<RemoteBranch>,
    pub tags: Vec<Tag>,
    pub remotes: Vec<Remote>,
    pub stashes: Vec<Stash>,
    pub worktrees: Vec<Worktree>,
    pub submodules: Vec<Submodule>,
    pub head: Option<String>,
    /// A shallow clone: older history wasn't downloaded.
    #[serde(default)]
    pub shallow: bool,
    /// Where a shallow clone's history stops: the commits in `.git/shallow`, whose parents
    /// weren't downloaded. A deeper fetch moves it without moving any ref.
    #[serde(default)]
    pub shallow_boundary: Vec<String>,
    /// A partial clone: some files' contents are downloaded only when needed.
    #[serde(default)]
    pub partial: bool,
    /// Git LFS as this repository sees it; `None` when git-lfs isn't installed.
    #[serde(default)]
    pub lfs: Option<Lfs>,
    /// Git flow's branches and prefixes; `None` until it is set up here.
    #[serde(default)]
    pub gitflow: Option<GitFlow>,
}

/// The kinds of branch git flow starts and finishes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FlowKind {
    Feature,
    Release,
    Hotfix,
}

impl FlowKind {
    pub const ALL: [Self; 3] = [Self::Feature, Self::Release, Self::Hotfix];
}

/// Git flow's branch names and prefixes, kept where `git flow init` keeps them
/// (`gitflow.branch.master`, `gitflow.branch.develop`, `gitflow.prefix.*`), so the command-line
/// tool and MergeCraft agree.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GitFlow {
    /// The branch releases go to.
    pub main: String,
    /// The branch work is collected on.
    pub develop: String,
    pub feature: String,
    pub release: String,
    pub hotfix: String,
    /// Put before a release's name in its tag, such as `v`.
    pub version_tag: String,
}

impl Default for GitFlow {
    fn default() -> Self {
        Self {
            main: "main".to_owned(),
            develop: "develop".to_owned(),
            feature: "feature/".to_owned(),
            release: "release/".to_owned(),
            hotfix: "hotfix/".to_owned(),
            version_tag: String::new(),
        }
    }
}

impl GitFlow {
    /// The config keys and the values to give them.
    pub fn config(&self) -> [(&'static str, &str); 6] {
        [
            ("gitflow.branch.master", &self.main),
            ("gitflow.branch.develop", &self.develop),
            ("gitflow.prefix.feature", &self.feature),
            ("gitflow.prefix.release", &self.release),
            ("gitflow.prefix.hotfix", &self.hotfix),
            ("gitflow.prefix.versiontag", &self.version_tag),
        ]
    }

    /// Read from config values; `None` when git flow isn't set up (no develop branch named).
    pub fn from_config<'a>(value: impl Fn(&str) -> Option<&'a str>) -> Option<Self> {
        let develop = value("gitflow.branch.develop").filter(|name| !name.is_empty())?;
        let defaults = Self::default();
        let or = |key: &str, default: String| value(key).map_or(default, str::to_owned);
        Some(Self {
            main: or("gitflow.branch.master", defaults.main),
            develop: develop.to_owned(),
            feature: or("gitflow.prefix.feature", defaults.feature),
            release: or("gitflow.prefix.release", defaults.release),
            hotfix: or("gitflow.prefix.hotfix", defaults.hotfix),
            version_tag: or("gitflow.prefix.versiontag", defaults.version_tag),
        })
    }

    pub fn prefix(&self, kind: FlowKind) -> &str {
        match kind {
            FlowKind::Feature => &self.feature,
            FlowKind::Release => &self.release,
            FlowKind::Hotfix => &self.hotfix,
        }
    }

    /// What a branch is to git flow: its kind and its name after the prefix.
    pub fn kind_of<'b>(&self, branch: &'b str) -> Option<(FlowKind, &'b str)> {
        FlowKind::ALL.into_iter().find_map(|kind| {
            let prefix = self.prefix(kind);
            let name = branch.strip_prefix(prefix).filter(|_| !prefix.is_empty())?;
            (!name.is_empty()).then_some((kind, name))
        })
    }

    /// The branch a kind starts from: hotfixes from the released branch, the rest from develop.
    pub fn base(&self, kind: FlowKind) -> &str {
        match kind {
            FlowKind::Hotfix => &self.main,
            FlowKind::Feature | FlowKind::Release => &self.develop,
        }
    }

    /// The branches a kind is merged into when finished, in order.
    pub fn targets(&self, kind: FlowKind) -> Vec<&str> {
        match kind {
            FlowKind::Feature => vec![&self.develop],
            FlowKind::Release | FlowKind::Hotfix => vec![&self.main, &self.develop],
        }
    }
}

/// Git LFS in one repository.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Lfs {
    /// Its filters are set up and its hooks are in this repository, so files are stored in LFS
    /// and pushed with it.
    pub installed: bool,
    /// The patterns `.gitattributes` hands to LFS.
    pub patterns: Vec<LfsPattern>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LfsPattern {
    pub pattern: String,
    /// The attributes file that says so, such as `.gitattributes` or `docs/.gitattributes`.
    pub source: String,
    /// Matching files are checked out read-only until someone locks them.
    pub lockable: bool,
}

/// A file locked on the LFS server.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LfsLock {
    pub id: String,
    pub path: String,
    pub owner: String,
    pub locked_at: String,
    /// Locked by you; `false` also when the server couldn't say.
    pub ours: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiffLine {
    pub t: char,
    pub text: String,
    pub old: Option<u32>,
    pub new: Option<u32>,
    /// The original bytes, when they are not valid UTF-8 and `text` is therefore lossy.
    #[serde(skip)]
    pub raw: Option<Vec<u8>>,
}

impl DiffLine {
    pub fn bytes(&self) -> &[u8] {
        self.raw.as_deref().unwrap_or(self.text.as_bytes())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Hunk {
    pub header: String,
    pub old_start: u32,
    pub old_lines: u32,
    pub new_start: u32,
    pub new_lines: u32,
    pub context: String,
    pub lines: Vec<DiffLine>,
}

/// What a diff leaves out of whitespace changes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Whitespace {
    /// Every change shows.
    #[default]
    Show,
    /// Changes at the ends of lines are left out (`--ignore-space-at-eol`).
    AtLineEnd,
    /// Changes in the amount of whitespace are left out (`-b`).
    Amount,
    /// Lines that differ only in whitespace are the same (`-w`).
    All,
}

/// How git matches the lines of two versions (`--diff-algorithm`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DiffAlgorithm {
    /// Whatever git is set up to use (`diff.algorithm`), Myers if nothing.
    #[default]
    Default,
    Myers,
    Minimal,
    Patience,
    Histogram,
}

impl DiffAlgorithm {
    /// The value of `--diff-algorithm`; `None` leaves it to git.
    pub fn flag(self) -> Option<&'static str> {
        match self {
            Self::Default => None,
            Self::Myers => Some("myers"),
            Self::Minimal => Some("minimal"),
            Self::Patience => Some("patience"),
            Self::Histogram => Some("histogram"),
        }
    }
}

/// How a diff is read: lines of context, whitespace and the line-matching algorithm.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DiffOptions {
    pub context: i64,
    pub whitespace: Whitespace,
    /// Changes made only of empty or whitespace-only lines are left out (`--ignore-blank-lines`).
    pub ignore_blank_lines: bool,
    pub algorithm: DiffAlgorithm,
}

impl Default for DiffOptions {
    fn default() -> Self {
        Self::with_context(3)
    }
}

impl DiffOptions {
    /// Git's diff with this many lines of context and nothing else changed.
    pub fn with_context(context: i64) -> Self {
        Self {
            context,
            whitespace: Whitespace::Show,
            ignore_blank_lines: false,
            algorithm: DiffAlgorithm::Default,
        }
    }

    /// Whether the diff shows every change, so its lines can be staged or discarded: a diff
    /// that leaves changes out doesn't match the file.
    pub fn exact(&self) -> bool {
        self.whitespace == Whitespace::Show && !self.ignore_blank_lines
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileDiff {
    pub header: Vec<String>,
    pub old_path: Option<String>,
    pub new_path: Option<String>,
    pub status: String,
    pub binary: bool,
    pub truncated: bool,
    pub hunks: Vec<Hunk>,
    /// `header` as bytes, for rebuilding patches.
    #[serde(skip)]
    pub raw_header: Vec<Vec<u8>>,
}

impl FileDiff {
    /// The object names of both versions, as the diff's `index` line gives them; `None` within
    /// for a side without the file. The line is missing when the content didn't change.
    pub fn blobs(&self) -> Option<(Option<&str>, Option<&str>)> {
        let line = self
            .header
            .iter()
            .find_map(|line| line.strip_prefix("index "))?;
        let (old, new) = line.split(' ').next()?.split_once("..")?;
        let name = |id: &'_ str| id.bytes().any(|byte| byte != b'0');
        Some((
            Some(old).filter(|id| name(id)),
            Some(new).filter(|id| name(id)),
        ))
    }
}

/// One side of a diff.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiffSide {
    Old,
    New,
}

/// A whole file on one side of a diff.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileVersion {
    /// The file doesn't exist on this side: it was added or deleted.
    Absent,
    Bytes(Vec<u8>),
    /// Too large to read for a preview, with its size in bytes.
    TooLarge(u64),
    /// Git named it, but it couldn't be found.
    Unavailable,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlameLine {
    pub sha: String,
    pub line: u32,
    pub text: String,
    pub author: String,
    pub time: i64,
    pub summary: String,
}

/// What a new repository starts with.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct InitOptions {
    /// The first branch's name; git's default (`init.defaultBranch`) when `None`.
    pub branch: Option<String>,
    /// A `.gitignore` for this language (see `gitignore::LANGUAGES`).
    pub gitignore: Option<String>,
    /// Also ignore editor settings and operating-system clutter.
    pub ignore_editors: bool,
    /// A README.md with the folder's name as its title.
    pub readme: bool,
    /// Commit what was created (or an empty commit) as "Initial commit".
    pub commit: bool,
}

/// How much of a repository a clone downloads, and which branch it checks out.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CloneOptions {
    /// The branch to check out instead of the remote's default.
    pub branch: Option<String>,
    /// Only the newest commits (a shallow clone)…
    pub depth: Option<u32>,
    /// …or only those since a date, such as `2024-01-01`.
    pub since: Option<String>,
    pub submodules: bool,
    /// Files' contents are downloaded only when needed (`--filter=blob:none`).
    pub blobless: bool,
    /// Only these folders or patterns are checked out (sparse checkout); empty for all.
    pub sparse: Vec<String>,
}

impl Default for CloneOptions {
    fn default() -> Self {
        Self {
            branch: None,
            depth: None,
            since: None,
            submodules: true,
            blobless: false,
            sparse: Vec::new(),
        }
    }
}

/// How a commit is made, besides its message and whether it amends.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommitOptions {
    /// Adds a `Signed-off-by` line for the committer.
    pub sign_off: bool,
    /// Skips the pre-commit and commit-msg hooks.
    pub no_verify: bool,
    /// Stages every change first, including new and deleted files.
    pub stage_all: bool,
    /// Trailers such as `Co-authored-by: Name <mail>`.
    pub trailers: Vec<String>,
}

/// What the history shows only: commits by an author, touching a path, or adding or removing
/// some text. Empty parts don't filter.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LogFilter {
    /// Part of the author's name or address, any case.
    pub author: String,
    /// A file or folder, relative to the repository.
    pub path: String,
    /// Text a commit adds or removes (`-S`), or a regular expression its changed lines match
    /// (`-G`) when `regex` is set.
    pub text: String,
    pub regex: bool,
}

impl LogFilter {
    pub fn is_empty(&self) -> bool {
        self.author.trim().is_empty() && self.path.trim().is_empty() && self.text.is_empty()
    }

    /// With only a path, git connects the commits it keeps (history simplification), so the
    /// graph still makes sense; other filters leave gaps.
    pub fn keeps_graph(&self) -> bool {
        self.author.trim().is_empty() && self.text.is_empty()
    }
}

/// Which branches the graph of all branches leaves out (`hidden`), or the only ones it shows
/// (`solo`, which wins). Full ref names such as `refs/heads/topic`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct RefView {
    pub hidden: Vec<String>,
    pub solo: Vec<String>,
}

impl RefView {
    pub fn is_empty(&self) -> bool {
        self.hidden.is_empty() && self.solo.is_empty()
    }
}

/// How much a commit changed: files, and lines added and removed (`--shortstat`; a merge
/// against its first parent).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommitStats {
    pub files: u32,
    pub added: u32,
    pub removed: u32,
}

/// A local branch that looks done with, and why.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CleanupCandidate {
    pub name: String,
    pub sha: String,
    /// `merged` into the default branch, `squashed` (its changes are there as other
    /// commits: squash- or rebase-merged), or `gone` (its upstream was deleted).
    pub reason: String,
    /// Its upstream, as `remote/branch`, when it still exists.
    pub upstream: Option<String>,
    /// Unix seconds of its last commit.
    pub time: i64,
}

/// How the history is listed.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct LogOptions {
    pub view: RefView,
    /// Newest first by commit date, rather than keeping each branch's commits together.
    pub date_order: bool,
    /// Stashes as rows right above the commit each was made on.
    pub stashes: bool,
    /// While the repository has no commit-graph file, read in git's plain order rather than
    /// keeping each branch's commits together, which first walks the whole history: a page read
    /// so is marked `LogPage::provisional`.
    pub quick_first: bool,
}

/// A bisect in progress, read from `BISECT_LOG`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Bisect {
    /// The newest commit marked bad.
    pub bad: Option<String>,
    /// Commits marked good and skipped so far.
    pub good: usize,
    pub skipped: usize,
    /// Set once git has found it.
    pub first_bad: Option<String>,
}

/// What undo and redo would do, as English labels such as "Commit".
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UndoLabels {
    pub undo: Option<String>,
    pub redo: Option<String>,
}

/// Discarded changes kept so they can be put back (`refs/mergecraft/discards/…`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiscardBackup {
    pub name: String,
    pub sha: String,
    /// Unix seconds of the discard.
    pub time: i64,
    pub paths: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReflogEntry {
    pub sha: String,
    pub selector: String,
    pub action: String,
    pub time: i64,
    pub subject: String,
    pub author: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Comparison {
    pub files: Vec<FileChange>,
    pub base_only: i64,
    pub target_only: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum ConflictChunk {
    Common {
        lines: Vec<String>,
    },
    Conflict {
        ours: Vec<String>,
        base: Vec<String>,
        theirs: Vec<String>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConflictVersions {
    pub path: String,
    pub base: Option<String>,
    pub ours: Option<String>,
    pub theirs: Option<String>,
    pub working: Option<String>,
    pub chunks: Vec<ConflictChunk>,
}

/// What a mutating operation reports back.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpResult {
    pub ok: bool,
    pub conflicts: bool,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub operation: Option<Operation>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub files: Option<Vec<String>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RebaseStep {
    pub sha: String,
    pub action: String,
    #[serde(default)]
    pub message: Option<String>,
    /// A shell command run right after this step (an `exec` line); the rebase stops when it
    /// fails.
    #[serde(default)]
    pub exec: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RepoEntry {
    pub path: String,
    pub name: String,
    pub last_opened: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exists: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DirEntry {
    pub name: String,
    pub path: String,
    pub is_repo: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DirListing {
    pub path: String,
    pub parent: Option<String>,
    pub home: String,
    pub roots: Vec<String>,
    pub is_repo: bool,
    pub dirs: Vec<DirEntry>,
}
