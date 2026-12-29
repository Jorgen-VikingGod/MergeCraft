//! UI decisions that need no toolkit, so they can be tested directly.

use std::collections::BTreeMap;

use mergecraft_core::model::{ConflictChunk, DiffLine, Operation, OperationSides, Remote, Status};

use crate::i18n::{tr, trf};

pub fn short_sha(sha: &str) -> &str {
    &sha[..sha.len().min(7)]
}

/// A file's size for people: "512 B", "307 KB", "1.4 MB".
pub fn file_size(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    let size = bytes as f64;
    if bytes < 1024 {
        format!("{bytes} B")
    } else if (size / KB).round() < KB {
        format!("{:.0} KB", size / KB)
    } else {
        format!("{:.1} MB", size / KB / KB)
    }
}

/// How large a picture of `size` pixels is drawn in `room`: whole, at most one of its pixels to
/// one of the screen's, except that a small icon is enlarged enough to see what changed.
pub fn picture_scale(size: egui::Vec2, room: egui::Vec2, pixels_per_point: f32) -> f32 {
    const ENLARGED: f32 = 256.0;
    let fits = (room.x / size.x).min(room.y / size.y);
    fits.min((ENLARGED / size.max_elem()).max(1.0 / pixels_per_point))
}

/// "1 file", "3 files", in the interface language: the table has a line for each form
/// ("1 file", "{count} files").
pub fn plural(count: usize, word: &str) -> String {
    if count == 1 {
        tr(&format!("1 {word}")).to_owned()
    } else {
        trf(
            &format!("{{count}} {word}s"),
            &[("count", &count.to_string())],
        )
    }
}

/// The commits picked after a Ctrl/Cmd+click (`range` false: the clicked one is added or
/// taken out) or a Shift+click (`range`: everything between the selected commit and the
/// clicked one) on `sha`. `listed` is the history as shown, newest first; the result keeps
/// that order. A first Ctrl+click starts from the selected commit.
pub fn pick_commits(
    listed: &[String],
    picked: &[String],
    selected: Option<&str>,
    sha: &str,
    range: bool,
) -> Vec<String> {
    let position = |wanted: &str| listed.iter().position(|sha| sha == wanted);
    let mut chosen: Vec<String> = if picked.is_empty() {
        selected.map(str::to_owned).into_iter().collect()
    } else {
        picked.to_vec()
    };
    if range {
        let anchor = selected.and_then(position).or_else(|| position(sha));
        if let (Some(anchor), Some(end)) = (anchor, position(sha)) {
            let (from, to) = (anchor.min(end), anchor.max(end));
            chosen = listed[from..=to].to_vec();
        }
    } else if let Some(at) = chosen.iter().position(|picked| picked == sha) {
        chosen.remove(at);
    } else {
        chosen.push(sha.to_owned());
    }
    chosen.sort_by_key(|sha| position(sha).unwrap_or(usize::MAX));
    chosen
}

/// The order and actions `git rebase --autosquash` would give: `(subject, sha)` oldest
/// first in, `(index into steps, new action)` out. `fixup!`/`amend!` become fixups and
/// `squash!` squashes, each right after the commit it names (by subject or sha prefix) and
/// after earlier ones for the same commit. Those naming nothing in the list stay put.
pub fn autosquash(steps: &[(String, String)]) -> Vec<(usize, Option<&'static str>)> {
    let marker = |subject: &str| -> Option<(&'static str, String)> {
        for (prefix, action) in [
            ("fixup! ", "fixup"),
            ("amend! ", "fixup"),
            ("squash! ", "squash"),
        ] {
            if let Some(rest) = subject.strip_prefix(prefix) {
                return Some((action, rest.to_owned()));
            }
        }
        None
    };
    let mut order: Vec<(usize, Option<&'static str>)> = Vec::new();
    for (index, (subject, _)) in steps.iter().enumerate() {
        if let Some((action, target)) = marker(subject) {
            // A marker on a marker ("fixup! fixup! x") names the same commit.
            let mut target = target;
            while let Some((_, inner)) = marker(&target) {
                target = inner;
            }
            let found = order.iter().position(|(other, _)| {
                let (other_subject, other_sha) = &steps[*other];
                *other != index
                    && (*other_subject == target
                        || (target.len() >= 4 && other_sha.starts_with(&target)))
            });
            if let Some(found) = found {
                let mut at = found + 1;
                while at < order.len() && order[at].1.is_some() {
                    at += 1;
                }
                order.insert(at, (index, Some(action)));
                continue;
            }
        }
        order.push((index, None));
    }
    order
}

/// "a, b, c and 2 more files": at most `shown` names, then how many more.
pub fn list_short(names: &[String], shown: usize) -> String {
    let joined = names
        .iter()
        .take(shown)
        .cloned()
        .collect::<Vec<_>>()
        .join(", ");
    match names.len().saturating_sub(shown) {
        0 => joined,
        rest => trf(
            "{path} and {more}",
            &[("path", &joined), ("more", &plural(rest, "more file"))],
        ),
    }
}

/// Where the history list's columns start, from the right edge in: commit, date, author,
/// changes. `None` for a hidden column; the description ends at `subject_end`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ColumnX {
    pub sha: Option<f32>,
    pub date: Option<f32>,
    pub author: Option<f32>,
    pub changes: Option<f32>,
    /// The left edges of the date and author columns, where they are resized.
    pub date_edge: Option<f32>,
    pub author_edge: Option<f32>,
    pub subject_end: f32,
}

pub const SHA_COLUMN: f32 = 76.0;
pub const CHANGES_COLUMN: f32 = 100.0;

pub fn column_x(right: f32, columns: &crate::settings::Columns) -> ColumnX {
    let mut edge = right;
    let mut take = |shown: bool, width: f32, pad: f32| {
        shown.then(|| {
            edge -= width;
            (edge + pad, edge)
        })
    };
    let sha = take(columns.sha, SHA_COLUMN, 4.0);
    let date = take(columns.date, columns.date_width, 8.0);
    let author = take(columns.author, columns.author_width, 8.0);
    let changes = take(columns.changes, CHANGES_COLUMN, 8.0);
    ColumnX {
        sha: sha.map(|(x, _)| x),
        date: date.map(|(x, _)| x),
        author: author.map(|(x, _)| x),
        changes: changes.map(|(x, _)| x),
        date_edge: date.map(|(_, edge)| edge),
        author_edge: author.map(|(_, edge)| edge),
        subject_end: edge,
    }
}

/// What to offer after a push, pull or fetch failed, read from git's message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NextStep {
    /// The remote has commits the branch doesn't: pull them, or force-push.
    PullOrForce,
    /// The branch tracks nothing to pull from.
    SetUpstream,
    /// There is no remote to talk to.
    AddRemote,
}

pub fn next_step(error: &str) -> Option<NextStep> {
    if error.contains("[rejected]")
        && (error.contains("fetch first") || error.contains("non-fast-forward"))
    {
        Some(NextStep::PullOrForce)
    } else if error.contains("There is no tracking information for the current branch")
        || error.contains("has no upstream branch")
    {
        Some(NextStep::SetUpstream)
    } else if error.contains("No configured push destination")
        || error.contains("No remote repository specified")
    {
        Some(NextStep::AddRemote)
    } else {
        None
    }
}

/// The repository URL of a `mergecraft://clone?url=…` link, which a web page can use to offer
/// "clone in MergeCraft". Only https URLs are taken: a link must not point the clone at a local
/// path or an ssh host it names. The dialog still asks before anything is cloned.
pub fn clone_link(link: &str) -> Option<String> {
    let query = link
        .strip_prefix("mergecraft://clone")?
        .trim_start_matches('/');
    let query = query.strip_prefix('?')?;
    let value = query
        .split('&')
        .find_map(|pair| pair.strip_prefix("url="))?;
    // Percent-decoding, byte by byte; malformed escapes make the link unusable.
    let bytes = value.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'%' => {
                let hex = std::str::from_utf8(bytes.get(index + 1..index + 3)?).ok()?;
                decoded.push(u8::from_str_radix(hex, 16).ok()?);
                index += 3;
            }
            b'+' => {
                decoded.push(b' ');
                index += 1;
            }
            byte => {
                decoded.push(byte);
                index += 1;
            }
        }
    }
    let url = String::from_utf8(decoded).ok()?;
    let safe = url.starts_with("https://")
        && url.len() > "https://".len()
        && !url.chars().any(|c| c.is_whitespace() || c.is_control());
    safe.then_some(url)
}

/// How a git setting is entered in Settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingKind {
    /// Free text, with a hint.
    Text(&'static str),
    /// One of these (value, English label); "" is "not set".
    Choice(&'static [(&'static str, &'static str)]),
}

const YES_NO: &[(&str, &str)] = &[("", "Not set"), ("true", "Yes"), ("false", "No")];

/// The git settings shown in Settings › Git, by key (lower case, as git lists them), with
/// their English label.
pub const GIT_SETTINGS: [(&str, &str, SettingKind); 11] = [
    (
        "user.name",
        "Name",
        SettingKind::Text("Your name, as commits show it"),
    ),
    ("user.email", "Email", SettingKind::Text("you@example.com")),
    (
        "commit.gpgsign",
        "Sign commits",
        SettingKind::Choice(YES_NO),
    ),
    (
        "tag.gpgsign",
        "Sign annotated tags",
        SettingKind::Choice(YES_NO),
    ),
    (
        "gpg.format",
        "Signing with",
        SettingKind::Choice(&[
            ("", "Not set (GPG)"),
            ("openpgp", "GPG"),
            ("ssh", "An SSH key"),
            ("x509", "X.509 (S/MIME)"),
        ]),
    ),
    (
        "user.signingkey",
        "Signing key",
        SettingKind::Text("A GPG key id, or an SSH key file"),
    ),
    (
        "gpg.ssh.allowedsignersfile",
        "Allowed signers file",
        SettingKind::Text("To check SSH signatures"),
    ),
    (
        "core.autocrlf",
        "Line endings",
        SettingKind::Choice(&[
            ("", "Not set"),
            ("true", "CRLF in the working tree (Windows)"),
            ("input", "LF in commits, as written in the working tree"),
            ("false", "Leave them as they are"),
        ]),
    ),
    (
        "init.defaultbranch",
        "First branch of new repositories",
        SettingKind::Text("main"),
    ),
    (
        "rerere.enabled",
        "Remember conflict resolutions (rerere)",
        SettingKind::Choice(YES_NO),
    ),
    (
        "core.hookspath",
        "Hooks folder",
        SettingKind::Text(".git/hooks"),
    ),
];

/// How a signature's state is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Good,
    Warning,
    Bad,
    Muted,
}

/// What a commit's signature state (`%G?`) means, in English, and how it looks.
pub fn signature_label(status: char) -> (&'static str, Tone) {
    match status {
        'G' => ("Good signature", Tone::Good),
        'U' => ("Good signature, key of unknown trust", Tone::Warning),
        'X' => ("Good signature, but it has expired", Tone::Warning),
        'Y' => ("Good signature by an expired key", Tone::Warning),
        'R' => ("Signed by a revoked key", Tone::Bad),
        'B' => ("Bad signature", Tone::Bad),
        _ => ("Signed, but it can't be checked here", Tone::Muted),
    }
}

/// Amending HEAD rewrites a commit others may already have: it is on its upstream when the
/// branch has one and nothing of its own beyond it.
pub fn amend_rewrites_pushed(status: &Status) -> bool {
    let branch = &status.branch;
    branch.upstream.is_some() && branch.ahead == 0 && !branch.detached && branch.oid.is_some()
}

/// One co-author per line, as `Name <mail>`; other lines are left out.
pub fn co_author_trailers(text: &str) -> Vec<String> {
    text.lines()
        .map(str::trim)
        .filter(|line| is_co_author(line))
        .map(|line| format!("Co-authored-by: {line}"))
        .collect()
}

/// Where "Push after committing" pushes without asking: the upstream, when it is a branch
/// of the same name. `None` asks with the push dialog instead.
pub fn push_target(status: &Status, remotes: &[Remote]) -> Option<(String, String)> {
    let head = status
        .branch
        .head
        .as_deref()
        .filter(|_| !status.branch.detached)?;
    match split_upstream(status.branch.upstream.as_deref(), remotes) {
        (Some(remote), Some(branch)) if branch == head => Some((remote, branch)),
        _ => None,
    }
}

/// Whether a co-author line looks like `Name <mail>`.
pub fn is_co_author(line: &str) -> bool {
    let line = line.trim();
    match (line.find('<'), line.strip_suffix('>')) {
        (Some(open), Some(_)) => open > 0 && line[open + 1..line.len() - 1].contains('@'),
        _ => false,
    }
}

/// Splits `origin/feature/x` into the longest matching remote and the branch.
pub fn split_upstream(
    upstream: Option<&str>,
    remotes: &[Remote],
) -> (Option<String>, Option<String>) {
    let Some(upstream) = upstream else {
        return (None, None);
    };
    let mut names: Vec<&str> = remotes.iter().map(|remote| remote.name.as_str()).collect();
    names.sort_by_key(|name| std::cmp::Reverse(name.len()));
    for name in names {
        if let Some(branch) = upstream
            .strip_prefix(name)
            .and_then(|rest| rest.strip_prefix('/'))
        {
            return (Some(name.to_owned()), Some(branch.to_owned()));
        }
    }
    (None, Some(upstream.to_owned()))
}

// ------------------------------------------------------------- side by side

/// Byte ranges of a line.
type Spans = Vec<std::ops::Range<usize>>;

/// The pieces a line is compared in: runs of letters, digits and `_`, runs of whitespace, and
/// each other character on its own.
fn words(text: &str) -> Vec<std::ops::Range<usize>> {
    let class = |c: char| {
        if c.is_alphanumeric() || c == '_' {
            0
        } else if c.is_whitespace() {
            1
        } else {
            2
        }
    };
    let mut pieces: Vec<std::ops::Range<usize>> = Vec::new();
    let mut last = None;
    for (at, c) in text.char_indices() {
        let kind = class(c);
        match pieces.last_mut() {
            Some(piece) if kind != 2 && last == Some(kind) => piece.end = at + c.len_utf8(),
            _ => pieces.push(at..at + c.len_utf8()),
        }
        last = Some(kind);
    }
    pieces
}

/// The most pieces a line may have to be compared word by word; longer ones are left as
/// they are, as comparing them would take too long.
const MAX_WORDS: usize = 400;

/// What changed between an old and a new line, word by word: the byte ranges in each that
/// the other doesn't have. `None` when the lines have too little in common for that to help.
fn changed_words(old: &str, new: &str) -> Option<(Spans, Spans)> {
    let (a, b) = (words(old), words(new));
    if a.len() > MAX_WORDS || b.len() > MAX_WORDS {
        return None;
    }
    let (a_text, b_text) = (|i: usize| &old[a[i].clone()], |j: usize| &new[b[j].clone()]);
    // The longest run of pieces both have, in order (a table of common lengths from the end).
    let (n, m) = (a.len(), b.len());
    let mut common = vec![0u16; (n + 1) * (m + 1)];
    let at = |i: usize, j: usize| i * (m + 1) + j;
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            common[at(i, j)] = if a_text(i) == b_text(j) {
                common[at(i + 1, j + 1)] + 1
            } else {
                common[at(i + 1, j)].max(common[at(i, j + 1)])
            };
        }
    }
    let (mut kept_a, mut kept_b) = (vec![false; n], vec![false; m]);
    let (mut i, mut j) = (0, 0);
    while i < n && j < m {
        if a_text(i) == b_text(j) {
            kept_a[i] = true;
            kept_b[j] = true;
            i += 1;
            j += 1;
        } else if common[at(i + 1, j)] >= common[at(i, j + 1)] {
            i += 1;
        } else {
            j += 1;
        }
    }
    // Lines that share too little are simply different: marking nearly all of them says
    // nothing the line's own colour doesn't.
    // Whitespace (the indent, say) is no likeness.
    let shared: usize = (0..n)
        .filter(|i| kept_a[*i] && !a_text(*i).trim().is_empty())
        .map(|i| a[i].len())
        .sum();
    if shared * 10 < old.trim().len().max(new.trim().len()) * 4 {
        return None;
    }
    let ranges = |pieces: &[std::ops::Range<usize>], kept: &[bool]| {
        let mut out: Vec<std::ops::Range<usize>> = Vec::new();
        for (piece, kept) in pieces.iter().zip(kept) {
            if *kept {
                continue;
            }
            match out.last_mut() {
                Some(last) if last.end == piece.start => last.end = piece.end,
                _ => out.push(piece.clone()),
            }
        }
        out
    };
    Some((ranges(&a, &kept_a), ranges(&b, &kept_b)))
}

/// The words that changed in a hunk's lines, by line index: each run of removed lines is
/// compared, line by line, with the run of added lines right after it.
pub fn word_marks(lines: &[DiffLine]) -> BTreeMap<usize, Vec<std::ops::Range<usize>>> {
    let mut marks = BTreeMap::new();
    let mut index = 0;
    while index < lines.len() {
        let removed: Vec<usize> = (index..lines.len())
            .take_while(|at| lines[*at].t == '-')
            .collect();
        let added: Vec<usize> = (index + removed.len()..lines.len())
            .take_while(|at| lines[*at].t == '+')
            .collect();
        if removed.is_empty() || added.is_empty() {
            index += removed.len().max(1);
            continue;
        }
        for (old, new) in removed.iter().zip(&added) {
            if let Some((old_marks, new_marks)) =
                changed_words(&lines[*old].text, &lines[*new].text)
            {
                marks.insert(*old, old_marks);
                marks.insert(*new, new_marks);
            }
        }
        index += removed.len() + added.len();
    }
    marks
}

/// Rows of context kept above a change the diff jumps to.
const CHANGE_LEAD: f32 = 60.0;

/// Where to scroll a diff for its next change (`forward`) or the one before, given where its
/// changes start and where it is scrolled to now; `None` when there is none that way.
pub fn next_change(tops: &[f32], offset: f32, forward: bool) -> Option<f32> {
    let targets = tops.iter().map(|top| (top - CHANGE_LEAD).max(0.0));
    if forward {
        targets.filter(|to| *to > offset + 1.0).reduce(f32::min)
    } else {
        targets.filter(|to| *to < offset - 1.0).reduce(f32::max)
    }
}

/// What discarding lines of a hunk does to the file: its added lines (`+`) are taken out
/// (`-`), its removed ones put back (`+`). `chosen` is the lines picked, `None` for all.
pub fn discard_preview(lines: &[DiffLine], chosen: Option<&[usize]>) -> Vec<(char, String)> {
    lines
        .iter()
        .enumerate()
        .filter(|(index, _)| chosen.is_none_or(|chosen| chosen.contains(index)))
        .filter_map(|(_, line)| match line.t {
            '+' => Some(('-', line.text.clone())),
            '-' => Some(('+', line.text.clone())),
            _ => None,
        })
        .collect()
}

/// Earlier and later states of something being edited, for undo and redo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UndoStack<T> {
    back: Vec<T>,
    forward: Vec<T>,
}

impl<T> Default for UndoStack<T> {
    fn default() -> Self {
        Self {
            back: Vec::new(),
            forward: Vec::new(),
        }
    }
}

impl<T> UndoStack<T> {
    /// The most states kept to go back to.
    const LIMIT: usize = 200;

    /// Keeps `before`, the state a change is about to leave, to go back to. A new change
    /// forgets what could be redone.
    pub fn record(&mut self, before: T) {
        self.back.push(before);
        if self.back.len() > Self::LIMIT {
            self.back.remove(0);
        }
        self.forward.clear();
    }

    /// The state to go back to from `now`, which redo brings back.
    pub fn undo(&mut self, now: T) -> Option<T> {
        let earlier = self.back.pop()?;
        self.forward.push(now);
        Some(earlier)
    }

    /// The state undo left, from `now`, which undo goes back to again.
    pub fn redo(&mut self, now: T) -> Option<T> {
        let later = self.forward.pop()?;
        self.back.push(now);
        Some(later)
    }

    pub fn can_undo(&self) -> bool {
        !self.back.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.forward.is_empty()
    }
}

/// The next conflict without a choice after `after` (from the start for `None`), going round
/// to the first one past the end.
pub fn next_unresolved(choices: &[Option<Choice>], after: Option<usize>) -> Option<usize> {
    let start = after.map_or(0, |after| after + 1);
    let open = |index: &usize| choices[*index].is_none();
    (start..choices.len())
        .find(open)
        .or_else(|| (0..start.min(choices.len())).find(open))
}

/// How many unchanged lines "Show more unchanged lines" adds around each change.
pub const MORE_LINES: i64 = 20;

/// Whether a diff read with `context` lines around each change leaves unchanged lines out:
/// above its first hunk, between hunks, or below its last one.
pub fn hides_lines(hunks: &[mergecraft_core::model::Hunk], context: i64) -> bool {
    let (Some(first), Some(last)) = (hunks.first(), hunks.last()) else {
        return false;
    };
    if hunks.len() > 1 || first.old_start > 1 || first.new_start > 1 {
        return true;
    }
    // A last hunk that ends in fewer unchanged lines than asked for reached the file's end,
    // and so does one that ends in "No newline at end of file".
    if last.lines.last().is_some_and(|line| line.t == '\\') {
        return false;
    }
    let below = last
        .lines
        .iter()
        .rev()
        .take_while(|line| line.t == ' ')
        .count();
    i64::try_from(below).unwrap_or(i64::MAX) >= context
}

/// A hunk as a patch git can apply, with its file's header.
pub fn hunk_patch(
    old: Option<&str>,
    new: Option<&str>,
    hunk: &mergecraft_core::model::Hunk,
) -> String {
    let side = |path: Option<&str>, prefix: &str| {
        path.map_or_else(|| "/dev/null".to_owned(), |path| format!("{prefix}{path}"))
    };
    let mut patch = format!(
        "--- {}\n+++ {}\n{}\n",
        side(old, "a/"),
        side(new, "b/"),
        hunk.header.trim_end()
    );
    for line in &hunk.lines {
        let sign = if line.t == '\\' { "\\ " } else { "" };
        let tag = if line.t == '\\' {
            String::new()
        } else {
            line.t.to_string()
        };
        patch.push_str(&format!("{sign}{tag}{}\n", line.text));
    }
    patch
}

/// Pairs removed and added runs; context lines appear on both sides.
/// Items are line indices within a hunk.
pub fn to_split(tags: &[char]) -> Vec<(Option<usize>, Option<usize>)> {
    let mut rows = Vec::new();
    let (mut removed, mut added) = (Vec::new(), Vec::new());
    let flush = |rows: &mut Vec<(Option<usize>, Option<usize>)>,
                 removed: &mut Vec<usize>,
                 added: &mut Vec<usize>| {
        for i in 0..removed.len().max(added.len()) {
            rows.push((removed.get(i).copied(), added.get(i).copied()));
        }
        removed.clear();
        added.clear();
    };
    for (index, tag) in tags.iter().enumerate() {
        match tag {
            '-' => removed.push(index),
            '+' => added.push(index),
            _ => {
                flush(&mut rows, &mut removed, &mut added);
                rows.push((Some(index), Some(index)));
            }
        }
    }
    flush(&mut rows, &mut removed, &mut added);
    rows
}

// ----------------------------------------------------------------- conflicts

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    Ours,
    Theirs,
    OursTheirs,
    TheirsOurs,
}

/// Rebuilds the file from chunks; unresolved conflicts keep their markers.
pub fn build_result(chunks: &[ConflictChunk], choices: &[Option<Choice>]) -> String {
    let mut lines: Vec<&str> = Vec::new();
    let mut index = 0;
    for chunk in chunks {
        match chunk {
            ConflictChunk::Common { lines: common } => {
                lines.extend(common.iter().map(String::as_str))
            }
            ConflictChunk::Conflict { ours, theirs, .. } => {
                let (ours, theirs): (Vec<&str>, Vec<&str>) = (
                    ours.iter().map(String::as_str).collect(),
                    theirs.iter().map(String::as_str).collect(),
                );
                match choices.get(index).copied().flatten() {
                    Some(Choice::Ours) => lines.extend(ours),
                    Some(Choice::Theirs) => lines.extend(theirs),
                    Some(Choice::OursTheirs) => {
                        lines.extend(ours);
                        lines.extend(theirs);
                    }
                    Some(Choice::TheirsOurs) => {
                        lines.extend(theirs);
                        lines.extend(ours);
                    }
                    None => {
                        lines.push("<<<<<<< ours");
                        lines.extend(ours);
                        lines.push("=======");
                        lines.extend(theirs);
                        lines.push(">>>>>>> theirs");
                    }
                }
                index += 1;
            }
        }
    }
    lines.join("\n")
}

// -------------------------------------------------------------- shortcuts

/// The commands keys can be given to: (id, English label, default keys). Keys are written as
/// craft-keymap chords, where `Cmd` is Ctrl outside macOS. The arrow keys, Escape and the
/// rebase editor's letters are fixed and not listed.
pub const SHORTCUTS: [(&str, &str, &[&str]); 21] = [
    ("view.history", "All commits", &["Cmd+1"]),
    ("view.changes", "Local changes", &["Cmd+2"]),
    ("edit.undo", "Undo the last operation", &["Cmd+Z"]),
    (
        "edit.redo",
        "Redo the last operation",
        &["Cmd+Shift+Z", "Cmd+Y"],
    ),
    ("search", "Search commits", &["Cmd+F"]),
    (
        "files.select_all",
        "Select every file of the list",
        &["Cmd+A"],
    ),
    ("repo.open", "Open repository", &["Cmd+O", "Cmd+T"]),
    ("tab.close", "Close tab", &["Cmd+W"]),
    ("commit", "Commit", &["Cmd+Enter"]),
    (
        "commit.all",
        "Stage everything and commit",
        &["Cmd+Shift+Enter"],
    ),
    ("repo.refresh", "Refresh repository", &["F5", "Cmd+R"]),
    ("settings", "Settings", &["Cmd+Comma"]),
    ("zoom.in", "Zoom in", &["Cmd+Equals", "Cmd+Plus"]),
    ("zoom.out", "Zoom out", &["Cmd+Minus"]),
    ("zoom.reset", "Actual size", &["Cmd+0"]),
    ("window.fullscreen", "Full screen", &["F11"]),
    ("palette", "Find a command", &["Cmd+Shift+P", "F1"]),
    ("diff.next", "Next change", &["F7"]),
    ("diff.previous", "Previous change", &["Shift+F7"]),
    (
        "repo.terminal",
        "Open a terminal in the repository",
        &["Cmd+Shift+T"],
    ),
    (
        "repo.editor",
        "Open the repository in the editor",
        &["Cmd+Shift+E"],
    ),
];

/// A command's keys: the user's (an empty list: cleared), else its defaults.
pub fn shortcut_keys(user: &BTreeMap<String, Vec<String>>, id: &str) -> Vec<craft_keymap::Chord> {
    let texts: Vec<&str> = match user.get(id) {
        Some(own) => own.iter().map(String::as_str).collect(),
        None => SHORTCUTS
            .iter()
            .find(|(each, _, _)| *each == id)
            .map_or_else(Vec::new, |(_, _, keys)| keys.to_vec()),
    };
    texts
        .into_iter()
        .filter_map(|text| craft_keymap::Chord::parse(text).ok())
        .collect()
}

/// Gives `id` the key `chord`, in place of its key number `slot` or (`None`) added to its keys,
/// and takes it from any other command that had it. Returns the commands it was taken from.
pub fn assign_shortcut(
    user: &mut BTreeMap<String, Vec<String>>,
    id: &str,
    slot: Option<usize>,
    chord: &craft_keymap::Chord,
) -> Vec<&'static str> {
    let mut taken = Vec::new();
    for (other, _, _) in SHORTCUTS {
        if other == id {
            continue;
        }
        let keys = shortcut_keys(user, other);
        if keys.contains(chord) {
            let kept: Vec<String> = keys
                .iter()
                .filter(|key| *key != chord)
                .map(ToString::to_string)
                .collect();
            user.insert(other.to_owned(), kept);
            taken.push(other);
        }
    }
    let mut keys = shortcut_keys(user, id);
    match slot.filter(|slot| *slot < keys.len()) {
        Some(slot) => keys[slot] = *chord,
        None if !keys.contains(chord) => keys.push(*chord),
        None => {}
    }
    // The same key twice, after replacing one with a key it already has.
    let mut unique: Vec<craft_keymap::Chord> = Vec::new();
    for key in keys {
        if !unique.contains(&key) {
            unique.push(key);
        }
    }
    user.insert(
        id.to_owned(),
        unique.iter().map(ToString::to_string).collect(),
    );
    forget_defaults(user, id);
    taken
}

/// A command whose keys are its defaults again needs no entry of its own.
fn forget_defaults(user: &mut BTreeMap<String, Vec<String>>, id: &str) {
    let defaults: Vec<craft_keymap::Chord> = shortcut_keys(&BTreeMap::new(), id);
    if user.get(id).is_some() && shortcut_keys(user, id) == defaults {
        user.remove(id);
    }
}

/// Whether the branch `full` (`refs/heads/…`) can be hidden from the graph: not the branch
/// checked out, whose commits git shows anyway (only its label would go).
pub fn can_hide(full: &str, current_branch: Option<&str>) -> bool {
    current_branch.is_none_or(|current| full != format!("refs/heads/{current}"))
}

/// What the operation banner calls the operation in progress: "Merging feature into main",
/// "Rebasing feature onto main". Without names (sides unknown) the plain "Merge in progress".
pub fn operation_title(operation: &Operation, sides: Option<&OperationSides>) -> String {
    let named = |value: &str| (!value.is_empty()).then(|| value.to_owned());
    let ours = sides.and_then(|sides| named(&sides.ours));
    let theirs = sides.and_then(|sides| named(&sides.theirs));
    match (operation, ours, theirs) {
        (Operation::Merge { .. }, Some(ours), Some(theirs)) => trf(
            "Merging {theirs} into {ours}",
            &[("theirs", &theirs), ("ours", &ours)],
        ),
        (Operation::Merge { .. }, ..) => tr("Merge in progress").to_owned(),
        (Operation::Rebase { branch, .. }, Some(ours), _) => match branch {
            Some(branch) => trf(
                "Rebasing {branch} onto {ours}",
                &[("branch", branch), ("ours", &ours)],
            ),
            None => trf("Rebasing onto {ours}", &[("ours", &ours)]),
        },
        (Operation::Rebase { .. }, ..) => tr("Rebase in progress").to_owned(),
        (Operation::CherryPick { .. }, Some(ours), Some(theirs)) => trf(
            "Cherry-picking {theirs} onto {ours}",
            &[("theirs", &theirs), ("ours", &ours)],
        ),
        (Operation::CherryPick { .. }, ..) => tr("Cherry-pick in progress").to_owned(),
        (Operation::Revert { .. }, Some(ours), Some(theirs)) => trf(
            "Reverting {theirs} on {ours}",
            &[("theirs", &theirs), ("ours", &ours)],
        ),
        (Operation::Revert { .. }, ..) => tr("Revert in progress").to_owned(),
        (Operation::Am, ..) => tr("Applying patches (git am)").to_owned(),
    }
}

/// What the two sides of a conflict are called, with what they are in this operation: "main
/// · this branch" and "feature · being merged". A rebase swaps the roles git gives them: ours
/// is what the branch goes onto, theirs your own commit.
pub fn side_labels(
    operation: Option<&Operation>,
    sides: Option<&OperationSides>,
) -> (String, String) {
    let named = |value: &str| (!value.is_empty()).then(|| value.to_owned());
    let ours = sides.and_then(|sides| named(&sides.ours));
    let theirs = sides.and_then(|sides| named(&sides.theirs));
    let label = |name: Option<String>, role: &str, fallback: &str| match name {
        Some(name) => trf(role, &[("name", &name)]),
        None => tr(fallback).to_owned(),
    };
    match operation {
        Some(Operation::Rebase { .. }) => (
            label(
                ours,
                "{name} · being rebased onto",
                "Upstream (being rebased onto)",
            ),
            label(
                theirs,
                "{name} · your commit",
                "Your commit (being replayed)",
            ),
        ),
        Some(Operation::CherryPick { .. }) => (
            label(ours, "{name} · this branch", "Ours (HEAD)"),
            label(theirs, "{name} · being picked", "Theirs (incoming)"),
        ),
        Some(Operation::Revert { .. }) => (
            label(ours, "{name} · this branch", "Ours (HEAD)"),
            label(theirs, "{name} · being reverted", "Theirs (incoming)"),
        ),
        Some(Operation::Merge { .. }) => (
            label(ours, "{name} · this branch", "Ours (HEAD)"),
            label(theirs, "{name} · being merged", "Theirs (incoming)"),
        ),
        _ => (
            label(ours, "{name} · this branch", "Ours (HEAD)"),
            tr("Theirs (incoming)").to_owned(),
        ),
    }
}

/// What Continue commits a merge with: the commit box's message, once it has a summary.
/// Other operations commit what they replay, with its own message.
pub fn continue_message(operation: &Operation, summary: &str, body: &str) -> Option<String> {
    (matches!(operation, Operation::Merge { .. }) && !summary.trim().is_empty())
        .then(|| commit_message(summary, body))
}

/// Whether the commit box gives way to a note about the operation in progress: a rebase,
/// cherry-pick, revert or patch commits what it replays when continued. A merge keeps it for
/// its message, and a rebase stopped at an `edit` step for amending.
pub fn commit_box_gives_way(operation: Option<&Operation>) -> bool {
    match operation {
        None | Some(Operation::Merge { .. }) => false,
        Some(Operation::Rebase { editing, .. }) => !editing,
        Some(_) => true,
    }
}

/// What each side did to a conflicted file, from its two status letters (`UU`, `AA`, `DU`…:
/// ours first): "Changed", "Added" or "Deleted"; and in one sentence what that makes.
pub fn conflict_kind(status: &str) -> (&'static str, &'static str, &'static str) {
    let side = |letter: Option<char>| match letter {
        Some('A') => "Added",
        Some('D') => "Deleted",
        _ => "Changed",
    };
    let mut letters = status.chars();
    let (ours, theirs) = (letters.next(), letters.next());
    let summary = match (ours, theirs) {
        (Some('A'), Some('A')) => {
            "Both sides added a file with this name, with different contents."
        }
        (Some('D'), Some('D')) => "Both sides deleted this file.",
        (Some('D'), _) | (_, Some('D')) => "One side changed this file, the other deleted it.",
        (Some('A'), _) | (_, Some('A')) => "One side added this file while the other changed it.",
        _ => "Both sides changed this file in the same places.",
    };
    (side(ours), side(theirs), summary)
}

pub fn has_conflict_markers(text: &str) -> bool {
    text.split('\n').any(|line| {
        ["<<<<<<<", ">>>>>>>"].iter().any(|marker| {
            line.strip_prefix(marker)
                .is_some_and(|rest| rest.is_empty() || rest.starts_with(' '))
        })
    })
}

// -------------------------------------------------------- interactive rebase

/// Why a rebase plan can't start. Input: each step's action, and for rewords
/// whether its message is filled in and its body has loaded.
pub fn rebase_problem(steps: &[(&str, bool, bool)]) -> Option<&'static str> {
    let Some(first) = steps.iter().find(|step| step.0 != "drop") else {
        return Some(if steps.is_empty() {
            "There are no commits to rebase."
        } else {
            "All commits are dropped."
        });
    };
    if matches!(first.0, "squash" | "fixup") {
        return Some(
            "The first remaining commit cannot be squashed or fixed up (there is nothing above it).",
        );
    }
    if steps.iter().any(|step| step.0 == "reword" && !step.1) {
        return Some("Reworded commits need a message.");
    }
    if steps.iter().any(|step| step.0 == "reword" && !step.2) {
        return Some("Loading commit message…");
    }
    None
}

// ---------------------------------------------------------------- ref trees

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TreeRow {
    /// Identifies a folder for collapsing.
    pub key: String,
    pub label: String,
    pub depth: usize,
    /// The index of the item, or `None` for a folder.
    pub item: Option<usize>,
}

/// Whether `name` contains `filter` (already in lower case), whatever the case. The sidebar asks
/// this of every ref in every frame, so plain ASCII is compared without a lower-case copy.
pub fn contains_folded(name: &str, filter: &str) -> bool {
    if filter.is_empty() {
        return true;
    }
    if name.is_ascii() && filter.is_ascii() {
        return name
            .as_bytes()
            .windows(filter.len())
            .any(|window| window.eq_ignore_ascii_case(filter.as_bytes()));
    }
    name.to_lowercase().contains(filter)
}

/// Folder rows for `/`-separated names, hiding what's inside collapsed folders.
/// Names must be sorted, which is how git lists refs.
pub fn build_tree(
    prefix: &str,
    names: &[&str],
    is_collapsed: impl Fn(&str) -> bool,
) -> Vec<TreeRow> {
    #[derive(Default)]
    struct Node<'a> {
        folders: BTreeMap<&'a str, Node<'a>>,
        items: Vec<(&'a str, usize)>,
    }
    let mut root = Node::default();
    for (index, name) in names.iter().enumerate() {
        let parts: Vec<&str> = name.split('/').collect();
        let (leaf, folders) = parts.split_last().expect("split yields at least one part");
        let mut node = &mut root;
        for folder in folders {
            node = node.folders.entry(folder).or_default();
        }
        node.items.push((leaf, index));
    }
    fn walk(
        node: &Node<'_>,
        path: &str,
        depth: usize,
        is_collapsed: &impl Fn(&str) -> bool,
        rows: &mut Vec<TreeRow>,
    ) {
        for (name, child) in &node.folders {
            let key = format!("{path}/{name}");
            rows.push(TreeRow {
                key: key.clone(),
                label: (*name).to_owned(),
                depth,
                item: None,
            });
            if !is_collapsed(&key) {
                walk(child, &key, depth + 1, is_collapsed, rows);
            }
        }
        for (label, index) in &node.items {
            rows.push(TreeRow {
                key: format!("{path}/{label}"),
                label: (*label).to_owned(),
                depth,
                item: Some(*index),
            });
        }
    }
    let mut rows = Vec::new();
    walk(&root, prefix, 0, &is_collapsed, &mut rows);
    rows
}

/// What a commit message becomes: the summary, then the body after a blank line.
pub fn commit_message(summary: &str, body: &str) -> String {
    let (summary, body) = (summary.trim(), body.trim());
    if body.is_empty() {
        format!("{summary}\n")
    } else {
        format!("{summary}\n\n{body}\n")
    }
}

/// Splits a message into the commit box's summary and body.
pub fn split_message(message: &str) -> (String, String) {
    let normalised = message.replace("\r\n", "\n");
    let (summary, body) = normalised.split_once('\n').unwrap_or((&normalised, ""));
    (summary.to_owned(), body.trim_start_matches('\n').to_owned())
}

pub fn patch_file_name(sha: &str, subject: &str) -> String {
    let mut slug = String::new();
    for c in subject.to_lowercase().chars() {
        if c.is_ascii_alphanumeric() {
            slug.push(c);
        } else if !slug.ends_with('-') {
            slug.push('-');
        }
    }
    let slug = slug.trim_matches('-');
    let slug: String = slug.chars().take(50).collect();
    format!(
        "{}-{}.patch",
        short_sha(sha),
        if slug.is_empty() { "commit" } else { &slug }
    )
}

/// Menu entries for ignoring a file: (label, pattern) for the file, its extension and its folder.
pub fn ignore_patterns(path: &str) -> Vec<(String, String)> {
    let name = path.rsplit('/').next().unwrap_or(path);
    let mut options = vec![(
        trf("Ignore “{path}”", &[("path", path)]),
        format!("/{path}"),
    )];
    if let Some(at) = name.rfind('.').filter(|at| *at > 0) {
        let extension = &name[at..];
        options.push((
            trf(
                "Ignore all “*{extension}” files",
                &[("extension", extension)],
            ),
            format!("*{extension}"),
        ));
    }
    if let Some(at) = path.rfind('/') {
        let dir = &path[..=at];
        options.push((
            trf("Ignore folder “{dir}”", &[("dir", dir)]),
            format!("/{dir}"),
        ));
    }
    options
}

/// The pattern that would store files like this one in LFS ("*.psd"), unless LFS already
/// tracks exactly that for this file: a pattern counts only when its attributes file's folder
/// holds the file (a root `.gitattributes` holds everything). Files without an extension get
/// none: their own path is rarely what someone wants tracked.
pub fn lfs_track_suggestion(
    path: &str,
    tracked: &[mergecraft_core::model::LfsPattern],
) -> Option<String> {
    let name = path.rsplit('/').next().unwrap_or(path);
    let at = name
        .rfind('.')
        .filter(|at| *at > 0 && *at + 1 < name.len())?;
    let pattern = format!("*{}", &name[at..]);
    let covers = |source: &str| {
        let folder = source
            .strip_suffix(".gitattributes")
            .unwrap_or(source)
            .trim_end_matches('/');
        folder.is_empty() || path.starts_with(&format!("{folder}/"))
    };
    (!tracked
        .iter()
        .any(|known| known.pattern == pattern && covers(&known.source)))
    .then_some(pattern)
}

/// A hosting service whose web pages for commits, branches and tags MergeCraft knows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Site {
    GitHub,
    GitLab,
    Bitbucket,
    Azure,
    /// Gitea and Forgejo, such as Codeberg.
    Gitea,
}

/// A repository's home page on its hosting service, worked out from a remote's URL.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WebRepo {
    pub site: Site,
    /// `https://host/owner/name`, without `.git`.
    pub base: String,
}

impl WebRepo {
    /// Reads `https://`, `ssh://` and `git@host:owner/name` URLs. `None` for a host whose
    /// pages it doesn't know, or a local path: a guessed link would lead nowhere.
    pub fn parse(url: &str) -> Option<Self> {
        let url = url.trim();
        let (host, path) = if let Some((scheme, rest)) = url.split_once("://") {
            if !matches!(scheme, "https" | "http" | "ssh" | "git") {
                return None;
            }
            let (authority, path) = rest.split_once('/')?;
            let host = authority.rsplit('@').next()?;
            // A web port stays; an SSH port is no web page's.
            let host = if scheme.starts_with("http") {
                host
            } else {
                host.split(':').next()?
            };
            (host.to_owned(), path.to_owned())
        } else {
            // scp-like: user@host:path. A local path (C:\...) has no user in it.
            let (authority, path) = url.split_once(':')?;
            if !authority.contains('@') {
                return None;
            }
            (authority.rsplit('@').next()?.to_owned(), path.to_owned())
        };
        let host = host.to_ascii_lowercase();
        let path = path.trim_matches('/');
        let path = path
            .strip_suffix(".git")
            .unwrap_or(path)
            .trim_end_matches('/');
        if host.is_empty() || path.is_empty() {
            return None;
        }
        let bare = host.split(':').next().unwrap_or(&host);
        // Azure DevOps: dev.azure.com/org/project/_git/name, org.visualstudio.com/project/_git/name,
        // and over SSH ssh.dev.azure.com:v3/org/project/name.
        if bare == "ssh.dev.azure.com"
            || bare.ends_with(".visualstudio.com") && bare.starts_with("vs-ssh.")
        {
            let parts: Vec<&str> = path
                .strip_prefix("v3/")
                .unwrap_or(path)
                .split('/')
                .collect();
            let [org, project, name] = parts[..] else {
                return None;
            };
            return Some(Self {
                site: Site::Azure,
                base: format!("https://dev.azure.com/{org}/{project}/_git/{name}"),
            });
        }
        if bare == "dev.azure.com" || bare.ends_with(".visualstudio.com") {
            return path.contains("/_git/").then(|| Self {
                site: Site::Azure,
                base: format!("https://{host}/{path}"),
            });
        }
        let site = if bare.contains("github") {
            Site::GitHub
        } else if bare.contains("gitlab") {
            Site::GitLab
        } else if bare.contains("bitbucket") {
            Site::Bitbucket
        } else if bare == "codeberg.org" || bare.contains("gitea") || bare.contains("forgejo") {
            Site::Gitea
        } else {
            return None;
        };
        Some(Self {
            site,
            base: format!("https://{host}/{path}"),
        })
    }

    /// The service's name, as in "Open on GitHub".
    pub fn name(&self) -> &'static str {
        match self.site {
            Site::GitHub => "GitHub",
            Site::GitLab => "GitLab",
            Site::Bitbucket => "Bitbucket",
            Site::Azure => "Azure DevOps",
            Site::Gitea => "the website",
        }
    }

    pub fn commit(&self, sha: &str) -> String {
        let sha = url_part(sha);
        match self.site {
            Site::GitHub | Site::Azure | Site::Gitea => format!("{}/commit/{sha}", self.base),
            Site::GitLab => format!("{}/-/commit/{sha}", self.base),
            Site::Bitbucket => format!("{}/commits/{sha}", self.base),
        }
    }

    pub fn branch(&self, name: &str) -> String {
        let name = url_part(name);
        match self.site {
            Site::GitHub => format!("{}/tree/{name}", self.base),
            Site::GitLab => format!("{}/-/tree/{name}", self.base),
            Site::Bitbucket => format!("{}/src/{name}", self.base),
            Site::Azure => format!("{}?version=GB{name}", self.base),
            Site::Gitea => format!("{}/src/branch/{name}", self.base),
        }
    }

    pub fn tag(&self, name: &str) -> String {
        let name = url_part(name);
        match self.site {
            Site::GitHub => format!("{}/releases/tag/{name}", self.base),
            Site::GitLab => format!("{}/-/tags/{name}", self.base),
            Site::Bitbucket => format!("{}/src/{name}", self.base),
            Site::Azure => format!("{}?version=GT{name}", self.base),
            Site::Gitea => format!("{}/src/tag/{name}", self.base),
        }
    }
}

/// A ref name or SHA as part of a URL path: anything but letters, digits, `-._~` and `/`
/// percent-encoded.
fn url_part(text: &str) -> String {
    let mut out = String::new();
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~/".contains(&byte) {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// Whether one of the LFS patterns covers `path`, as git reads `.gitattributes`: a pattern
/// without a slash matches the file's name in any folder below its attributes file, one with a
/// slash the path from that folder on. `*` and `?` stay within a folder, `**` crosses them.
pub fn lfs_stores(path: &str, tracked: &[mergecraft_core::model::LfsPattern]) -> bool {
    tracked.iter().any(|known| {
        let folder = known
            .source
            .strip_suffix(".gitattributes")
            .unwrap_or(&known.source)
            .trim_end_matches('/');
        let below = if folder.is_empty() {
            Some(path)
        } else {
            path.strip_prefix(folder)
                .and_then(|rest| rest.strip_prefix('/'))
        };
        let Some(below) = below else {
            return false;
        };
        let pattern = known.pattern.as_str();
        if pattern.trim_start_matches('/').contains('/') {
            glob(pattern.trim_start_matches('/').as_bytes(), below.as_bytes())
        } else {
            let name = below.rsplit('/').next().unwrap_or(below);
            glob(pattern.as_bytes(), name.as_bytes())
        }
    })
}

/// Matches `text` against a gitattributes glob: `*`, `?` and `**`; anything else literally.
fn glob(pattern: &[u8], text: &[u8]) -> bool {
    match pattern {
        [] => text.is_empty(),
        [b'*', b'*', rest @ ..] => {
            let rest = rest.strip_prefix(b"/").unwrap_or(rest);
            (0..=text.len()).any(|at| glob(rest, &text[at..]))
        }
        [b'*', rest @ ..] => {
            let reach = text.iter().position(|&c| c == b'/').unwrap_or(text.len());
            (0..=reach).any(|at| glob(rest, &text[at..]))
        }
        [b'?', rest @ ..] => text
            .split_first()
            .is_some_and(|(&c, tail)| c != b'/' && glob(rest, tail)),
        [c, rest @ ..] => text
            .split_first()
            .is_some_and(|(t, tail)| t == c && glob(rest, tail)),
    }
}

/// "3 hours ago", "in 1 minute": whole phrases in the table, as other languages change the
/// word with the phrase around it ("vor 3 Stunden").
fn relative(amount: i64, unit: &str, past: bool) -> String {
    let count = amount.to_string();
    match (amount, unit, past) {
        (1, "day", true) => tr("yesterday").to_owned(),
        (1, "day", false) => tr("tomorrow").to_owned(),
        (1, _, true) => tr(&format!("1 {unit} ago")).to_owned(),
        (1, _, false) => tr(&format!("in 1 {unit}")).to_owned(),
        (_, _, true) => trf(&format!("{{count}} {unit}s ago"), &[("count", &count)]),
        (_, _, false) => trf(&format!("in {{count}} {unit}s"), &[("count", &count)]),
    }
}

/// Compact date for lists: relative within a week, otherwise the date.
pub fn short_date_at(time: i64, now: i64) -> String {
    let seconds = time - now;
    let (past, distance) = (seconds <= 0, seconds.abs());
    let rounded = |unit: i64| (distance + unit / 2) / unit;
    if distance < 60 {
        tr("just now").to_owned()
    } else if distance < 3600 {
        relative(rounded(60), "minute", past)
    } else if distance < 86_400 {
        relative(rounded(3600), "hour", past)
    } else if distance < 7 * 86_400 {
        relative(rounded(86_400), "day", past)
    } else {
        calendar_date(time)
    }
}

/// The history shows dates in every frame; turning a time into local time asks the system for
/// the time zone each time (slow on Windows), so dates are kept once made.
fn calendar_date(time: i64) -> String {
    thread_local! {
        static MADE: std::cell::RefCell<std::collections::HashMap<i64, String>> =
            std::cell::RefCell::default();
    }
    MADE.with_borrow_mut(|made| {
        if made.len() > 4096 {
            made.clear();
        }
        made.entry(time)
            .or_insert_with(|| local_format(time, "%b %-d, %Y"))
            .clone()
    })
}

pub fn short_date(time: i64) -> String {
    short_date_at(time, chrono::Utc::now().timestamp())
}

pub fn full_date(time: i64) -> String {
    local_format(time, "%b %-d, %Y, %-I:%M %p")
}

fn local_format(time: i64, format: &str) -> String {
    chrono::DateTime::from_timestamp(time, 0)
        .map(|moment| {
            moment
                .with_timezone(&chrono::Local)
                .format(format)
                .to_string()
        })
        .unwrap_or_default()
}

/// Stable hue for an author name, for avatar circles.
pub fn name_hue(name: &str) -> u32 {
    let hash = name.encode_utf16().fold(0i32, |hash, unit| {
        hash.wrapping_mul(31).wrapping_add(i32::from(unit))
    });
    hash.unsigned_abs() % 360
}

pub fn initials(name: &str) -> String {
    let parts: Vec<&str> = name.split_whitespace().collect();
    let first = |part: &str| {
        part.chars()
            .next()
            .map(|c| c.to_uppercase().to_string())
            .unwrap_or_default()
    };
    match &parts[..] {
        [] => "?".to_owned(),
        [only] => first(only),
        [head, .., last] => first(head) + &first(last),
    }
}

/// The corner radius of the fill under the whole window, or `None` when the window is opaque
/// and needs none. `transparent`: the window was made see-through for round corners;
/// `rounded`: they are round right now (not while maximized).
pub fn underlay_corner(transparent: bool, rounded: bool, radius: u8) -> Option<u8> {
    transparent.then_some(if rounded { radius } else { 0 })
}

/// Whether uncommitted changes would get in the way of a checkout: staged or changed tracked
/// files. New untracked files don't count (git leaves them where they are), and neither does a
/// conflict, which git refuses to check out over and which can't be stashed.
pub fn changes_in_the_way(status: &Status) -> bool {
    status.conflicts.is_empty()
        && (!status.staged.is_empty() || status.unstaged.iter().any(|file| file.status != "?"))
}

/// How much of a repository a refresh reads again: the status alone, or also the refs (and
/// the history, when they changed).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Scope {
    Status,
    Full,
}

/// A refresh to start: how much it reads, and the id its completion reports back with.
pub type Ticket = (Scope, u64);

/// One refresh at a time per repository: asked for while one runs, a refresh waits, and all
/// asked for meanwhile become one, as wide as the widest of them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Refreshes {
    running: Option<(Scope, std::time::Instant, u64)>,
    waiting: Option<Scope>,
    /// The scope and start of the refresh started last, running or not.
    last: Option<(Scope, std::time::Instant)>,
}

impl Refreshes {
    /// Reading a repository takes seconds at worst; a refresh running longer than this never
    /// reported back, and no longer holds the next ones up.
    const LOST: std::time::Duration = std::time::Duration::from_secs(60);

    /// Ids are unique across tabs, so a refresh of a closed tab can't finish one of a tab
    /// opened again on the same repository.
    fn start(&mut self, scope: Scope) -> Ticket {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        let id = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let now = std::time::Instant::now();
        self.running = Some((scope, now, id));
        self.last = Some((scope, now));
        (scope, id)
    }

    /// Whether a change seen `at` is read already by a refresh of at least `scope`: one that
    /// started after it, or one waiting to start. After a command its own refresh has read
    /// what it changed, so the watcher's report of the same changes needs no second one.
    pub fn covers(&self, scope: Scope, at: std::time::Instant) -> bool {
        self.waiting >= Some(scope)
            || self
                .last
                .is_some_and(|(last, started)| last >= scope && started > at)
    }

    /// A refresh is wanted: the one to start right away, or `None` when it waits.
    pub fn request(&mut self, scope: Scope) -> Option<Ticket> {
        if self
            .running
            .is_some_and(|(_, since, _)| since.elapsed() < Self::LOST)
        {
            self.waiting = self.waiting.max(Some(scope));
            None
        } else {
            Some(self.start(scope))
        }
    }

    /// Whether `id` is the refresh running now, not one that was given up on.
    pub fn is_current(&self, id: u64) -> bool {
        self.running.is_some_and(|(_, _, running)| running == id)
    }

    /// Refresh `id` is done: the one that waited, to start now. A refresh that was given up
    /// on changes nothing.
    pub fn finished(&mut self, id: u64) -> Option<Ticket> {
        if !self.is_current(id) {
            return None;
        }
        self.running = None;
        self.waiting.take().map(|scope| self.start(scope))
    }
}

/// What the history shows depends on: where HEAD and every branch, tag and stash point. The
/// history is read again only when this changes (or what is asked of it does).
pub fn history_fingerprint(refs: &mergecraft_core::model::Refs) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    refs.head.hash(&mut hasher);
    // A deeper fetch of a shallow clone adds older commits without moving any ref.
    refs.shallow_boundary.hash(&mut hasher);
    for branch in &refs.local {
        (&branch.name, &branch.sha, branch.current).hash(&mut hasher);
    }
    for branch in &refs.remote {
        (&branch.name, &branch.sha).hash(&mut hasher);
    }
    for tag in &refs.tags {
        (&tag.name, &tag.sha).hash(&mut hasher);
    }
    for stash in &refs.stashes {
        stash.sha.hash(&mut hasher);
    }
    hasher.finish()
}

/// The width the graph column may be dragged to: at least a few lanes. The description's room
/// (`graph_room`) limits it on the other side.
pub fn graph_column(width: f32) -> f32 {
    width.max(40.0)
}

/// The room the description keeps beside the graph: its header, the "All branches" and
/// "Current branch" switch, and a little of the text.
pub const DESCRIPTION_ROOM: f32 = 380.0;

/// The widest the graph column can be when the graph and the description share `space`: the
/// description keeps `DESCRIPTION_ROOM`, and in a narrow window the graph keeps a lane or two.
pub fn graph_room(space: f32) -> f32 {
    (space - DESCRIPTION_ROOM).max(40.0)
}

/// The graph's sideways scroll, kept between its start and the point where its last lane
/// reaches the column's right edge. `content` is the width of all lanes, `shown` the column's.
pub fn graph_offset(offset: f32, content: f32, shown: f32) -> f32 {
    offset.clamp(0.0, (content - shown).max(0.0))
}

/// Lines added and removed in a diff.
pub fn diff_stats(diff: &mergecraft_core::model::FileDiff) -> (usize, usize) {
    let lines = diff.hunks.iter().flat_map(|hunk| &hunk.lines);
    lines.fold((0, 0), |(added, removed), line| match line.t {
        '+' => (added + 1, removed),
        '-' => (added, removed + 1),
        _ => (added, removed),
    })
}

/// Things already read from git, kept so that showing them again starts no process: the
/// `capacity` used last are kept, the one used longest ago goes first.
#[derive(Debug, Clone)]
pub struct Lru<K, V> {
    capacity: usize,
    entries: std::collections::HashMap<K, (V, u64)>,
    clock: u64,
}

impl<K: std::hash::Hash + Eq + Clone, V: Clone> Lru<K, V> {
    pub fn new(capacity: usize) -> Self {
        Self {
            capacity: capacity.max(1),
            entries: std::collections::HashMap::new(),
            clock: 0,
        }
    }

    pub fn get(&mut self, key: &K) -> Option<V> {
        self.clock += 1;
        let clock = self.clock;
        self.entries.get_mut(key).map(|(value, used)| {
            *used = clock;
            value.clone()
        })
    }

    pub fn insert(&mut self, key: K, value: V) {
        self.clock += 1;
        if self.entries.len() >= self.capacity && !self.entries.contains_key(&key) {
            let oldest = self
                .entries
                .iter()
                .min_by_key(|(_, (_, used))| *used)
                .map(|(key, _)| key.clone());
            if let Some(oldest) = oldest {
                self.entries.remove(&oldest);
            }
        }
        self.entries.insert(key, (value, self.clock));
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn clear(&mut self) {
        self.entries.clear();
    }
}

/// One row of a file list shown as folders: a folder, or a file of the list by its index.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileTreeRow {
    /// `path` is the folder's whole path. `name` joins folders that hold only one folder
    /// ("src/app"), so a deep path doesn't take a row for each step. `files` counts the files
    /// under it, however deep.
    Folder {
        path: String,
        name: String,
        depth: usize,
        open: bool,
        files: usize,
    },
    File {
        index: usize,
        depth: usize,
    },
}

#[derive(Default)]
struct TreeFolder<'a> {
    folders: BTreeMap<&'a str, TreeFolder<'a>>,
    files: Vec<(&'a str, usize)>,
    count: usize,
}

/// The rows of a file list shown as folders: folders first, then files, each by name. The files
/// of a folder for which `closed` is true are left out.
pub fn file_tree<'a>(
    paths: impl IntoIterator<Item = &'a str>,
    closed: &dyn Fn(&str) -> bool,
) -> Vec<FileTreeRow> {
    let mut root = TreeFolder::default();
    for (index, path) in paths.into_iter().enumerate() {
        let mut folder = &mut root;
        let mut parts = path.split('/').filter(|part| !part.is_empty()).peekable();
        while let Some(part) = parts.next() {
            folder.count += 1;
            if parts.peek().is_none() {
                folder.files.push((part, index));
            } else {
                folder = folder.folders.entry(part).or_default();
            }
        }
    }
    let mut rows = Vec::new();
    emit_folder(&root, "", 0, closed, &mut rows);
    rows
}

fn emit_folder(
    folder: &TreeFolder,
    prefix: &str,
    depth: usize,
    closed: &dyn Fn(&str) -> bool,
    rows: &mut Vec<FileTreeRow>,
) {
    for (name, child) in &folder.folders {
        let mut child = child;
        let mut path = if prefix.is_empty() {
            (*name).to_owned()
        } else {
            format!("{prefix}/{name}")
        };
        let mut label = (*name).to_owned();
        while child.files.is_empty()
            && child.folders.len() == 1
            && let Some((inner, below)) = child.folders.iter().next()
        {
            path = format!("{path}/{inner}");
            label = format!("{label}/{inner}");
            child = below;
        }
        let open = !closed(&path);
        rows.push(FileTreeRow::Folder {
            path: path.clone(),
            name: label,
            depth,
            open,
            files: child.count,
        });
        if open {
            emit_folder(child, &path, depth + 1, closed, rows);
        }
    }
    let mut files = folder.files.clone();
    files.sort();
    rows.extend(
        files
            .into_iter()
            .map(|(_, index)| FileTreeRow::File { index, depth }),
    );
}

/// The order in which a file list shows its files, as indexes into it: the list's own order,
/// or the tree's without the files of closed folders. Up, Down and Shift+click follow it.
pub fn shown_order<'a>(
    paths: impl IntoIterator<Item = &'a str>,
    tree: bool,
    closed: &dyn Fn(&str) -> bool,
) -> Vec<usize> {
    if !tree {
        return paths
            .into_iter()
            .enumerate()
            .map(|(index, _)| index)
            .collect();
    }
    file_tree(paths, closed)
        .into_iter()
        .filter_map(|row| match row {
            FileTreeRow::File { index, .. } => Some(index),
            FileTreeRow::Folder { .. } => None,
        })
        .collect()
}

/// The paths in `folder`, however deep.
pub fn files_under<'a>(paths: impl IntoIterator<Item = &'a str>, folder: &str) -> Vec<String> {
    paths
        .into_iter()
        .filter(|path| {
            path.strip_prefix(folder)
                .is_some_and(|rest| rest.starts_with('/'))
        })
        .map(str::to_owned)
        .collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn hidden_lines_are_found_above_between_and_below() {
        use mergecraft_core::model::{DiffLine, Hunk};
        let hunk = |start, lines: &[char]| Hunk {
            header: String::new(),
            old_start: start,
            old_lines: 0,
            new_start: start,
            new_lines: 0,
            context: String::new(),
            lines: lines
                .iter()
                .map(|t| DiffLine {
                    t: *t,
                    text: String::new(),
                    old: None,
                    new: None,
                    raw: None,
                })
                .collect(),
        };
        assert!(!super::hides_lines(&[], 3));
        assert!(super::hides_lines(&[hunk(4, &['+', ' '])], 3), "above");
        assert!(
            super::hides_lines(&[hunk(1, &['+']), hunk(9, &['+'])], 3),
            "between"
        );
        assert!(
            super::hides_lines(&[hunk(1, &['+', ' ', ' ', ' '])], 3),
            "below"
        );
        assert!(
            !super::hides_lines(&[hunk(1, &['+', ' ', ' '])], 3),
            "to the end"
        );
        assert!(!super::hides_lines(
            &[hunk(1, &['+', ' ', ' ', ' ', '\\'])],
            3
        ));
    }

    #[test]
    fn a_hunk_becomes_a_patch() {
        use mergecraft_core::model::{DiffLine, Hunk};
        let line = |t, text: &str| DiffLine {
            t,
            text: text.into(),
            old: None,
            new: None,
            raw: None,
        };
        let hunk = Hunk {
            header: "@@ -1,2 +1,2 @@".into(),
            old_start: 1,
            old_lines: 2,
            new_start: 1,
            new_lines: 2,
            context: String::new(),
            lines: vec![
                line(' ', "same"),
                line('-', "old"),
                line('+', "new"),
                line('\\', "No newline at end of file"),
            ],
        };
        assert_eq!(
            super::hunk_patch(Some("a.txt"), Some("a.txt"), &hunk),
            "--- a/a.txt\n+++ b/a.txt\n@@ -1,2 +1,2 @@\n same\n-old\n+new\n\\ No newline at end of file\n"
        );
        assert!(super::hunk_patch(None, Some("n.txt"), &hunk).starts_with("--- /dev/null\n"));
    }

    #[test]
    fn undo_and_redo_go_back_and_forth() {
        let mut stack = super::UndoStack::default();
        assert_eq!(stack.undo(1), None, "nothing to undo yet");
        stack.record(1);
        stack.record(2);
        // Now at 3.
        assert_eq!(stack.undo(3), Some(2));
        assert_eq!(stack.undo(2), Some(1));
        assert!(!stack.can_undo());
        assert_eq!(stack.redo(1), Some(2));
        assert!(stack.can_redo());
        stack.record(2);
        assert!(!stack.can_redo(), "a new change forgets the redo");
        assert_eq!(stack.undo(4), Some(2));
    }

    #[test]
    fn the_next_unresolved_conflict_goes_round() {
        use super::{Choice, next_unresolved};
        let choices = [None, Some(Choice::Ours), None, Some(Choice::Theirs)];
        assert_eq!(next_unresolved(&choices, None), Some(0));
        assert_eq!(next_unresolved(&choices, Some(0)), Some(2));
        assert_eq!(
            next_unresolved(&choices, Some(2)),
            Some(0),
            "round to the start"
        );
        assert_eq!(next_unresolved(&[Some(Choice::Ours)], None), None);
        assert_eq!(next_unresolved(&[], Some(3)), None);
    }

    #[test]
    fn a_discard_takes_out_added_lines_and_puts_back_removed_ones() {
        use mergecraft_core::model::DiffLine;
        let line = |t, text: &str| DiffLine {
            t,
            text: text.into(),
            old: None,
            new: None,
            raw: None,
        };
        let lines = [
            line(' ', "same"),
            line('-', "old"),
            line('+', "new"),
            line('+', "more"),
        ];
        assert_eq!(
            super::discard_preview(&lines, None),
            [
                ('+', "old".into()),
                ('-', "new".into()),
                ('-', "more".into())
            ]
        );
        assert_eq!(
            super::discard_preview(&lines, Some(&[0, 3])),
            [('-', "more".into())],
            "only the picked lines, and never context"
        );
    }

    #[test]
    fn changed_words_are_marked_in_both_lines() {
        use mergecraft_core::model::DiffLine;
        let line = |t, text: &str| DiffLine {
            t,
            text: text.into(),
            old: None,
            new: None,
            raw: None,
        };
        let lines = [
            line(' ', "fn main() {"),
            line('-', "    let total = count + 1;"),
            line('-', "    something else entirely"),
            line('+', "    let total = count + 2;"),
            line('+', "    完全に違う行です"),
            line('+', "    an extra line"),
        ];
        let marks = super::word_marks(&lines);
        let at = |index: usize| {
            marks
                .get(&index)
                .map(|ranges| {
                    ranges
                        .iter()
                        .map(|range| &lines[index].text[range.clone()])
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default()
        };
        assert_eq!(at(1), ["1"]);
        assert_eq!(at(3), ["2"]);
        assert!(at(2).is_empty() && at(4).is_empty(), "nothing in common");
        assert!(at(5).is_empty(), "no removed line to compare with");
        assert!(at(0).is_empty(), "context");

        // Sharing the indent and a word or two isn't enough.
        let lines = [
            line('-', "    println!(\"{total}\");"),
            line('+', "    let shown = total * 10;"),
        ];
        assert!(super::word_marks(&lines).is_empty());

        let lines = [line('-', "a(b, c)"), line('+', "a(b, d, c)")];
        let marks = super::word_marks(&lines);
        assert!(marks[&0].is_empty(), "nothing was taken out");
        assert_eq!(&lines[1].text[marks[&1][0].clone()], "d, ");
    }

    #[test]
    fn next_change_moves_from_change_to_change() {
        use super::next_change;
        let tops = [0.0, 200.0, 500.0];
        assert_eq!(next_change(&tops, 0.0, true), Some(140.0));
        assert_eq!(next_change(&tops, 140.0, true), Some(440.0));
        assert_eq!(next_change(&tops, 440.0, true), None, "the last one");
        assert_eq!(next_change(&tops, 440.0, false), Some(140.0));
        assert_eq!(next_change(&tops, 140.0, false), Some(0.0));
        assert_eq!(next_change(&tops, 0.0, false), None, "the first one");
        assert_eq!(next_change(&tops, 300.0, false), Some(140.0), "between two");
        assert_eq!(next_change(&[], 0.0, true), None);
    }

    #[test]
    fn a_file_tree_puts_folders_first_and_joins_lone_folders() {
        let paths = [
            "CHANGELOG.md",
            "crates/app/src/ui/graph.rs",
            "crates/app/src/ui/repo.rs",
            "crates/core/src/actions.rs",
            "crates/core/src/lib.rs",
            "README.md",
        ];
        let open = |_: &str| false;
        let rows = file_tree(paths, &open);
        let folder = |path: &str, name: &str, depth, files| FileTreeRow::Folder {
            path: path.into(),
            name: name.into(),
            depth,
            open: true,
            files,
        };
        let file = |index, depth| FileTreeRow::File { index, depth };
        assert_eq!(
            rows,
            vec![
                folder("crates", "crates", 0, 4),
                folder("crates/app/src/ui", "app/src/ui", 1, 2),
                file(1, 2),
                file(2, 2),
                folder("crates/core/src", "core/src", 1, 2),
                file(3, 2),
                file(4, 2),
                file(0, 0),
                file(5, 0),
            ]
        );
        // A closed folder keeps its row and hides what it holds.
        let closed = |path: &str| path == "crates/app/src/ui";
        let rows = file_tree(paths, &closed);
        assert_eq!(rows.len(), 7);
        assert!(matches!(
            &rows[1],
            FileTreeRow::Folder {
                open: false,
                files: 2,
                ..
            }
        ));
        assert_eq!(
            shown_order(paths, true, &closed),
            vec![3, 4, 0, 5],
            "the keys skip the files of a closed folder"
        );
        assert_eq!(shown_order(paths, false, &closed), vec![0, 1, 2, 3, 4, 5]);
    }

    #[test]
    fn files_under_a_folder_are_those_inside_it() {
        let paths = ["src/a.rs", "src/ui/b.rs", "srcx/c.rs", "src"];
        assert_eq!(files_under(paths, "src"), vec!["src/a.rs", "src/ui/b.rs"]);
    }

    #[test]
    fn remote_urls_lead_to_the_hosts_pages() {
        let web = |url: &str| WebRepo::parse(url).map(|web| (web.site, web.base));
        let hub = Some((Site::GitHub, "https://github.com/owner/name".to_owned()));
        for url in [
            "https://github.com/owner/name.git",
            "https://github.com/owner/name",
            "https://user:token@github.com/owner/name.git/",
            "git@github.com:owner/name.git",
            "ssh://git@github.com/owner/name.git",
            "ssh://git@github.com:22/owner/name",
        ] {
            assert_eq!(web(url), hub, "{url}");
        }
        assert_eq!(
            web("git@gitlab.example.org:group/sub/name.git"),
            Some((
                Site::GitLab,
                "https://gitlab.example.org/group/sub/name".to_owned()
            ))
        );
        assert_eq!(
            web("https://gitlab.example.org:8443/group/name"),
            Some((
                Site::GitLab,
                "https://gitlab.example.org:8443/group/name".to_owned()
            )),
            "a web port stays"
        );
        assert_eq!(
            web("git@bitbucket.org:team/name.git").map(|web| web.0),
            Some(Site::Bitbucket)
        );
        assert_eq!(
            web("https://codeberg.org/owner/name.git").map(|web| web.0),
            Some(Site::Gitea)
        );
        let azure = Some((
            Site::Azure,
            "https://dev.azure.com/org/project/_git/name".to_owned(),
        ));
        assert_eq!(
            web("https://org@dev.azure.com/org/project/_git/name"),
            azure
        );
        assert_eq!(web("git@ssh.dev.azure.com:v3/org/project/name"), azure);
        for nowhere in [
            "/home/me/repo.git",
            r"C:\repos\name",
            "file:///srv/repo.git",
            "https://git.example.com/owner/name.git",
            "https://dev.azure.com/org",
            "",
        ] {
            assert_eq!(web(nowhere), None, "{nowhere}");
        }
    }

    #[test]
    fn each_host_has_its_own_paths_for_commits_branches_and_tags() {
        let at = |url: &str| WebRepo::parse(url).unwrap();
        let hub = at("git@github.com:o/n.git");
        assert_eq!(hub.commit("abc"), "https://github.com/o/n/commit/abc");
        assert_eq!(
            hub.branch("feature/a b#1"),
            "https://github.com/o/n/tree/feature/a%20b%231"
        );
        assert_eq!(hub.tag("v1.0"), "https://github.com/o/n/releases/tag/v1.0");
        let lab = at("https://gitlab.com/o/n");
        assert_eq!(lab.commit("abc"), "https://gitlab.com/o/n/-/commit/abc");
        assert_eq!(lab.branch("main"), "https://gitlab.com/o/n/-/tree/main");
        assert_eq!(lab.tag("v1"), "https://gitlab.com/o/n/-/tags/v1");
        let bucket = at("https://bitbucket.org/o/n");
        assert_eq!(
            bucket.commit("abc"),
            "https://bitbucket.org/o/n/commits/abc"
        );
        assert_eq!(bucket.branch("main"), "https://bitbucket.org/o/n/src/main");
        let azure = at("https://dev.azure.com/org/p/_git/n");
        assert_eq!(
            azure.branch("main"),
            "https://dev.azure.com/org/p/_git/n?version=GBmain"
        );
        assert_eq!(
            azure.tag("v1"),
            "https://dev.azure.com/org/p/_git/n?version=GTv1"
        );
        let tea = at("https://codeberg.org/o/n");
        assert_eq!(
            tea.branch("main"),
            "https://codeberg.org/o/n/src/branch/main"
        );
        assert_eq!(tea.tag("v1"), "https://codeberg.org/o/n/src/tag/v1");
    }

    #[test]
    fn lfs_patterns_cover_files_as_git_reads_them() {
        use mergecraft_core::model::LfsPattern;
        let tracked = |pattern: &str, source: &str| LfsPattern {
            pattern: pattern.to_owned(),
            source: source.to_owned(),
            lockable: false,
        };
        let root = [tracked("*.psd", ".gitattributes")];
        assert!(lfs_stores("art.psd", &root));
        assert!(
            lfs_stores("deep/down/art.psd", &root),
            "a name in any folder"
        );
        assert!(!lfs_stores("art.psd.txt", &root));
        let assets = [tracked("*.wav", "assets/.gitattributes")];
        assert!(lfs_stores("assets/a.wav", &assets));
        assert!(lfs_stores("assets/x/a.wav", &assets));
        assert!(!lfs_stores("a.wav", &assets), "only below its file");
        assert!(!lfs_stores("assetsx/a.wav", &assets));
        let paths = [
            tracked("/media/*.mp4", ".gitattributes"),
            tracked("data/**/*.bin", ".gitattributes"),
            tracked("v?.dat", ".gitattributes"),
        ];
        assert!(lfs_stores("media/clip.mp4", &paths));
        assert!(
            !lfs_stores("media/sub/clip.mp4", &paths),
            "* stays in its folder"
        );
        assert!(!lfs_stores("other/media/clip.mp4", &paths));
        assert!(
            lfs_stores("data/a.bin", &paths),
            "** may be no folder at all"
        );
        assert!(lfs_stores("data/x/y/a.bin", &paths));
        assert!(lfs_stores("v1.dat", &paths) && !lfs_stores("v10.dat", &paths));
    }
    use super::*;

    #[test]
    fn a_change_seen_before_a_refresh_started_is_read_by_it() {
        let mut refreshes = Refreshes::default();
        let before = std::time::Instant::now();
        // Windows' clock can give both the same instant, which doesn't count as before.
        std::thread::sleep(std::time::Duration::from_millis(2));
        assert!(!refreshes.covers(Scope::Status, before));
        let (_, id) = refreshes.request(Scope::Status).unwrap();
        assert!(refreshes.covers(Scope::Status, before));
        assert!(
            !refreshes.covers(Scope::Full, before),
            "a status refresh reads no refs"
        );
        let after = std::time::Instant::now() + std::time::Duration::from_millis(1);
        assert!(!refreshes.covers(Scope::Status, after));
        assert!(refreshes.request(Scope::Full).is_none());
        assert!(
            refreshes.covers(Scope::Full, after),
            "the waiting one starts later"
        );
        refreshes.finished(id);
        assert!(refreshes.covers(Scope::Full, before));
    }

    #[test]
    fn the_cache_drops_what_was_used_longest_ago() {
        let mut cache = Lru::new(2);
        cache.insert("a", 1);
        cache.insert("b", 2);
        assert_eq!(cache.get(&"a"), Some(1));
        cache.insert("c", 3);
        assert_eq!(cache.get(&"b"), None, "b was used longest ago");
        assert_eq!(cache.get(&"a"), Some(1));
        assert_eq!(cache.get(&"c"), Some(3));
        cache.insert("c", 4);
        assert_eq!((cache.len(), cache.get(&"c")), (2, Some(4)));
        cache.clear();
        assert!(cache.is_empty());
    }

    #[test]
    fn the_ref_filter_ignores_case() {
        assert!(contains_folded("feature/Login", ""));
        assert!(contains_folded("feature/Login", "login"));
        assert!(contains_folded("FEATURE/login", "feature/l"));
        assert!(!contains_folded("main", "mainline"));
        assert!(!contains_folded("release", "login"));
        assert!(contains_folded("Übersetzung", "über"));
        assert!(!contains_folded("Übersetzung", "uber"));
    }

    #[test]
    fn refreshes_asked_for_meanwhile_become_one() {
        let mut refreshes = Refreshes::default();
        let (scope, first) = refreshes.request(Scope::Status).unwrap();
        assert_eq!(scope, Scope::Status);
        assert_eq!(refreshes.request(Scope::Status), None);
        assert_eq!(refreshes.request(Scope::Full), None);
        assert_eq!(refreshes.request(Scope::Status), None);
        let (scope, second) = refreshes.finished(first).unwrap();
        assert_eq!(scope, Scope::Full, "the widest one waited");
        assert_eq!(
            refreshes.finished(first),
            None,
            "a second report of the same refresh"
        );
        assert!(refreshes.is_current(second));
        assert_eq!(refreshes.finished(second), None);
        let (_, third) = refreshes.request(Scope::Full).unwrap();
        assert_eq!(refreshes.finished(third), None);
        assert!(!refreshes.is_current(third));
    }

    #[test]
    fn the_history_fingerprint_follows_the_refs() {
        use mergecraft_core::model::{LocalBranch, Refs};
        let branch = |sha: &str, current| LocalBranch {
            name: "main".into(),
            sha: sha.into(),
            upstream: None,
            ahead: 0,
            behind: 0,
            upstream_gone: false,
            current,
        };
        let refs = |sha: &str, current| Refs {
            local: vec![branch(sha, current)],
            head: Some(sha.into()),
            ..Refs::default()
        };
        let before = history_fingerprint(&refs("a", true));
        assert_eq!(before, history_fingerprint(&refs("a", true)));
        assert_ne!(
            before,
            history_fingerprint(&refs("b", true)),
            "a new commit"
        );
        assert_ne!(
            before,
            history_fingerprint(&refs("a", false)),
            "another branch"
        );
        let ahead = Refs {
            local: vec![LocalBranch {
                ahead: 3,
                ..branch("a", true)
            }],
            ..refs("a", true)
        };
        assert_eq!(
            before,
            history_fingerprint(&ahead),
            "counts don't change the history"
        );
        let shallow = |boundary: &[&str]| Refs {
            shallow: true,
            shallow_boundary: boundary.iter().map(|sha| (*sha).to_owned()).collect(),
            ..refs("a", true)
        };
        assert_eq!(
            history_fingerprint(&shallow(&["c"])),
            history_fingerprint(&shallow(&["c"]))
        );
        assert_ne!(
            history_fingerprint(&shallow(&["c"])),
            history_fingerprint(&shallow(&["d"])),
            "fetched deeper"
        );
    }

    #[test]
    fn lfs_suggests_the_extension_unless_it_is_tracked() {
        let tracked = |pattern: &str| mergecraft_core::model::LfsPattern {
            pattern: pattern.to_owned(),
            source: ".gitattributes".to_owned(),
            lockable: false,
        };
        assert_eq!(
            lfs_track_suggestion("art/cover.psd", &[]).as_deref(),
            Some("*.psd")
        );
        assert_eq!(
            lfs_track_suggestion("cover.PSD", &[tracked("*.psd")]).as_deref(),
            Some("*.PSD")
        );
        assert_eq!(
            lfs_track_suggestion("art/cover.psd", &[tracked("*.psd")]),
            None
        );
        assert_eq!(lfs_track_suggestion("Makefile", &[]), None);
        assert_eq!(lfs_track_suggestion(".env", &[]), None);
        assert_eq!(lfs_track_suggestion("notes.", &[]), None);
        // A folder's attributes cover only that folder.
        let in_assets = mergecraft_core::model::LfsPattern {
            source: "assets/.gitattributes".to_owned(),
            ..tracked("*.wav")
        };
        assert_eq!(
            lfs_track_suggestion("assets/drums/kick.wav", std::slice::from_ref(&in_assets)),
            None
        );
        assert_eq!(
            lfs_track_suggestion("sounds/kick.wav", std::slice::from_ref(&in_assets)).as_deref(),
            Some("*.wav")
        );
        assert_eq!(
            lfs_track_suggestion("assetsplus/kick.wav", &[in_assets]).as_deref(),
            Some("*.wav"),
            "a folder with a longer name isn't inside it"
        );
    }

    #[test]
    fn every_git_setting_shown_is_one_the_core_changes() {
        for (key, _, _) in GIT_SETTINGS {
            assert!(
                mergecraft_core::queries::CONFIG_KEYS.contains(&key),
                "{key}"
            );
        }
        assert_eq!(
            GIT_SETTINGS.len(),
            mergecraft_core::queries::CONFIG_KEYS.len()
        );
    }

    #[test]
    fn clone_links_give_https_urls_only() {
        assert_eq!(
            clone_link("mergecraft://clone?url=https%3A%2F%2Fexample.com%2Fa%2Fb.git").as_deref(),
            Some("https://example.com/a/b.git")
        );
        assert_eq!(
            clone_link("mergecraft://clone/?url=https://example.com/x.git&ref=main").as_deref(),
            Some("https://example.com/x.git")
        );
        assert_eq!(
            clone_link("mergecraft://clone?url=file%3A%2F%2F%2Fetc"),
            None
        );
        assert_eq!(
            clone_link("mergecraft://clone?url=git%40host%3Ax.git"),
            None
        );
        assert_eq!(
            clone_link("mergecraft://clone?url=https%3A%2F%2Fa%20b"),
            None
        );
        assert_eq!(clone_link("mergecraft://clone?url=%zz"), None);
        assert_eq!(clone_link("/home/me/repo"), None);
        assert_eq!(clone_link("mergecraft://other?url=https://x"), None);
    }

    #[test]
    fn failed_pushes_and_pulls_say_what_to_do_next() {
        let rejected =
            " ! [rejected]        HEAD -> main (fetch first)\nerror: failed to push some refs";
        assert_eq!(next_step(rejected), Some(NextStep::PullOrForce));
        assert_eq!(
            next_step(" ! [rejected]        main -> main (non-fast-forward)"),
            Some(NextStep::PullOrForce)
        );
        assert_eq!(
            next_step("There is no tracking information for the current branch.\nPlease specify"),
            Some(NextStep::SetUpstream)
        );
        assert_eq!(
            next_step("fatal: No configured push destination."),
            Some(NextStep::AddRemote)
        );
        assert_eq!(next_step("fatal: Authentication failed"), None);
    }

    #[test]
    fn columns_are_laid_out_from_the_right() {
        let mut columns = crate::settings::Columns::default();
        let x = column_x(1000.0, &columns);
        assert_eq!(x.sha, Some(1000.0 - 76.0 + 4.0));
        assert_eq!(x.date, Some(1000.0 - 76.0 - 120.0 + 8.0));
        assert_eq!(x.author, Some(1000.0 - 76.0 - 120.0 - 150.0 + 8.0));
        assert_eq!(x.changes, None);
        assert_eq!(x.subject_end, 1000.0 - 76.0 - 120.0 - 150.0);
        columns.date = false;
        columns.changes = true;
        let x = column_x(1000.0, &columns);
        assert_eq!(x.date, None);
        assert_eq!(x.author, Some(1000.0 - 76.0 - 150.0 + 8.0));
        assert_eq!(x.subject_end, 1000.0 - 76.0 - 150.0 - 100.0);
    }

    #[test]
    fn autosquash_moves_fixups_after_their_commit() {
        let steps: Vec<(String, String)> = [
            ("add a", "aaaa1111"),
            ("add b", "bbbb2222"),
            ("fixup! add a", "cccc3333"),
            ("squash! aaaa1111", "dddd4444"),
            ("fixup! nothing here", "eeee5555"),
        ]
        .map(|(s, h)| (s.to_owned(), h.to_owned()))
        .to_vec();
        assert_eq!(
            autosquash(&steps),
            [
                (0, None),
                (2, Some("fixup")),
                (3, Some("squash")),
                (1, None),
                (4, None)
            ]
        );
    }

    #[test]
    fn commits_are_picked_one_by_one_or_as_a_range_in_list_order() {
        let listed: Vec<String> = ["e", "d", "c", "b", "a"].map(String::from).to_vec();
        let picked = pick_commits(&listed, &[], Some("d"), "b", false);
        assert_eq!(picked, ["d", "b"]);
        let picked = pick_commits(&listed, &picked, Some("d"), "e", false);
        assert_eq!(picked, ["e", "d", "b"]);
        let picked = pick_commits(&listed, &picked, Some("d"), "d", false);
        assert_eq!(picked, ["e", "b"], "a second click takes it out");
        assert_eq!(
            pick_commits(&listed, &[], Some("b"), "e", true),
            ["e", "d", "c", "b"]
        );
        assert_eq!(pick_commits(&listed, &[], None, "c", true), ["c"]);
    }

    #[test]
    fn signature_states_read_as_words() {
        assert_eq!(signature_label('G'), ("Good signature", Tone::Good));
        assert_eq!(signature_label('B').1, Tone::Bad);
        assert_eq!(signature_label('U').1, Tone::Warning);
        assert_eq!(signature_label('E').1, Tone::Muted);
        for status in ['G', 'U', 'X', 'Y', 'R', 'B', 'E'] {
            let (label, _) = signature_label(status);
            let de = crate::i18n::I18N.from_code("de").unwrap();
            assert_ne!(
                crate::i18n::I18N.t(de, label),
                label,
                "no translation for {label}"
            );
        }
    }

    #[test]
    fn co_authors_need_a_name_and_an_address() {
        assert!(is_co_author("Ada Lovelace <ada@example.com>"));
        assert!(!is_co_author("<ada@example.com>"));
        assert!(!is_co_author("Ada"));
        assert!(!is_co_author("Ada <nowhere>"));
        assert_eq!(
            co_author_trailers("  Ada <a@b.c>\n\nnope\nBob <b@c.d>"),
            ["Co-authored-by: Ada <a@b.c>", "Co-authored-by: Bob <b@c.d>"]
        );
    }

    #[test]
    fn amending_warns_only_for_a_pushed_head_and_push_after_needs_a_same_named_upstream() {
        use mergecraft_core::model::BranchStatus;
        let remotes = [Remote {
            name: "origin".into(),
            fetch_url: String::new(),
            push_url: String::new(),
        }];
        let status = |upstream: Option<&str>, ahead| Status {
            branch: BranchStatus {
                head: Some("main".into()),
                oid: Some("abc".into()),
                upstream: upstream.map(str::to_owned),
                ahead,
                behind: 0,
                detached: false,
            },
            ..Status::default()
        };
        assert!(amend_rewrites_pushed(&status(Some("origin/main"), 0)));
        assert!(!amend_rewrites_pushed(&status(Some("origin/main"), 1)));
        assert!(!amend_rewrites_pushed(&status(None, 0)));
        assert_eq!(
            push_target(&status(Some("origin/main"), 1), &remotes),
            Some(("origin".into(), "main".into()))
        );
        assert_eq!(
            push_target(&status(Some("origin/other"), 1), &remotes),
            None
        );
        assert_eq!(push_target(&status(None, 1), &remotes), None);
    }

    #[test]
    fn only_tracked_changes_get_in_the_way_of_a_checkout() {
        use mergecraft_core::model::{ConflictFile, FileChange};
        let file = |status: &str| FileChange {
            path: "a".into(),
            status: status.into(),
            orig_path: None,
        };
        let mut status = Status::default();
        assert!(!changes_in_the_way(&status), "a clean tree");
        status.unstaged = vec![file("?")];
        assert!(!changes_in_the_way(&status), "only a new untracked file");
        status.unstaged = vec![file("M")];
        assert!(changes_in_the_way(&status), "a changed file");
        status.unstaged.clear();
        status.staged = vec![file("A")];
        assert!(changes_in_the_way(&status), "a staged file");
        status.conflicts = vec![ConflictFile {
            path: "b".into(),
            status: "UU".into(),
        }];
        assert!(
            !changes_in_the_way(&status),
            "conflicts: git itself says no"
        );
    }

    #[test]
    fn a_transparent_window_is_always_filled_also_when_maximized() {
        assert_eq!(underlay_corner(true, true, 10), Some(10));
        assert_eq!(
            underlay_corner(true, false, 10),
            Some(0),
            "maximized: square, but filled"
        );
        assert_eq!(
            underlay_corner(false, false, 10),
            None,
            "an opaque window needs no fill"
        );
    }

    #[test]
    fn dates_read_like_the_list_shows_them() {
        let now = 1_700_000_000;
        assert_eq!(short_date_at(now - 10, now), "just now");
        assert_eq!(short_date_at(now - 60, now), "1 minute ago");
        assert_eq!(short_date_at(now - 3 * 3600, now), "3 hours ago");
        assert_eq!(short_date_at(now - 86_400, now), "yesterday");
        assert_eq!(short_date_at(now - 3 * 86_400, now), "3 days ago");
        assert_eq!(short_date_at(now + 7200, now), "in 2 hours");
        assert!(short_date_at(now - 30 * 86_400, now).contains("2023"));
    }

    #[test]
    fn avatars_use_initials_and_a_stable_colour() {
        assert_eq!(initials("Juergen Koennemann"), "JK");
        assert_eq!(initials("Ada Byron King"), "AK");
        assert_eq!(initials("cher"), "C");
        assert_eq!(initials("  "), "?");
        assert_eq!(name_hue("Juergen"), name_hue("Juergen"));
        assert!(name_hue("Juergen") < 360);
    }

    fn remote(name: &str) -> Remote {
        Remote {
            name: name.into(),
            fetch_url: String::new(),
            push_url: String::new(),
        }
    }

    #[test]
    fn upstream_splits_on_the_longest_remote() {
        let remotes = [remote("origin"), remote("origin/fork")];
        assert_eq!(
            split_upstream(Some("origin/fork/main"), &remotes),
            (Some("origin/fork".into()), Some("main".into()))
        );
        assert_eq!(
            split_upstream(Some("origin/a/b"), &remotes),
            (Some("origin".into()), Some("a/b".into()))
        );
        assert_eq!(
            split_upstream(Some("elsewhere"), &remotes),
            (None, Some("elsewhere".into()))
        );
        assert_eq!(split_upstream(None, &remotes), (None, None));
    }

    #[test]
    fn split_pairs_changes_and_pads_the_shorter_side() {
        let tags = [' ', '-', '-', '+', ' ', '+', '\\'];
        assert_eq!(
            to_split(&tags),
            [
                (Some(0), Some(0)),
                (Some(1), Some(3)),
                (Some(2), None),
                (Some(4), Some(4)),
                (None, Some(5)),
                (Some(6), Some(6)),
            ]
        );
    }

    fn chunks() -> Vec<ConflictChunk> {
        vec![
            ConflictChunk::Common {
                lines: vec!["top".into()],
            },
            ConflictChunk::Conflict {
                ours: vec!["o".into()],
                base: vec![],
                theirs: vec!["t".into()],
            },
            ConflictChunk::Common {
                lines: vec!["end".into(), String::new()],
            },
        ]
    }

    #[test]
    fn result_follows_choices_and_keeps_markers_for_open_conflicts() {
        let build = |choice| build_result(&chunks(), &[choice]);
        assert_eq!(build(Some(Choice::Ours)), "top\no\nend\n");
        assert_eq!(build(Some(Choice::Theirs)), "top\nt\nend\n");
        assert_eq!(build(Some(Choice::OursTheirs)), "top\no\nt\nend\n");
        assert_eq!(build(Some(Choice::TheirsOurs)), "top\nt\no\nend\n");
        let open = build(None);
        assert_eq!(
            open,
            "top\n<<<<<<< ours\no\n=======\nt\n>>>>>>> theirs\nend\n"
        );
        assert!(has_conflict_markers(&open));
        assert!(!has_conflict_markers("top\n<<<<<<<not a marker\nend"));
    }

    #[test]
    fn operations_and_their_sides_are_named() {
        let sides = OperationSides {
            ours: "main".into(),
            theirs: "feature/alerts".into(),
        };
        let merge = Operation::Merge { head: "abc".into() };
        assert_eq!(
            operation_title(&merge, Some(&sides)),
            "Merging feature/alerts into main"
        );
        assert_eq!(operation_title(&merge, None), "Merge in progress");
        assert_eq!(
            side_labels(Some(&merge), Some(&sides)),
            (
                "main · this branch".to_owned(),
                "feature/alerts · being merged".to_owned()
            )
        );
        let rebase = Operation::Rebase {
            branch: Some("feature/alerts".into()),
            onto: Some("abc".into()),
            step: Some(1),
            total: Some(2),
            stopped_sha: None,
            editing: false,
        };
        let replaying = OperationSides {
            ours: "main".into(),
            theirs: "1234abc Warn earlier".into(),
        };
        assert_eq!(
            operation_title(&rebase, Some(&replaying)),
            "Rebasing feature/alerts onto main"
        );
        assert_eq!(
            side_labels(Some(&rebase), Some(&replaying)),
            (
                "main · being rebased onto".to_owned(),
                "1234abc Warn earlier · your commit".to_owned()
            )
        );
        assert_eq!(
            side_labels(Some(&rebase), None).1,
            "Your commit (being replayed)"
        );
    }

    #[test]
    fn a_merge_continues_with_the_commit_box_and_other_operations_without_it() {
        let merge = Operation::Merge { head: "abc".into() };
        assert_eq!(
            continue_message(&merge, "Merge feature", "Why.").as_deref(),
            Some("Merge feature\n\nWhy.\n")
        );
        assert_eq!(continue_message(&merge, "  ", "body only"), None);
        let rebase = |editing| Operation::Rebase {
            branch: None,
            onto: None,
            step: None,
            total: None,
            stopped_sha: None,
            editing,
        };
        assert_eq!(continue_message(&rebase(false), "typed", ""), None);
        assert!(!commit_box_gives_way(None));
        assert!(!commit_box_gives_way(Some(&merge)));
        assert!(commit_box_gives_way(Some(&rebase(false))));
        assert!(
            !commit_box_gives_way(Some(&rebase(true))),
            "an edit stop amends"
        );
        assert!(commit_box_gives_way(Some(&Operation::CherryPick {
            head: "a".into()
        })));
    }

    #[test]
    fn every_default_shortcut_is_a_key_and_none_is_given_twice() {
        let none = BTreeMap::new();
        let mut seen = Vec::new();
        for (id, _, defaults) in SHORTCUTS {
            let keys = shortcut_keys(&none, id);
            assert_eq!(keys.len(), defaults.len(), "{id}: {defaults:?}");
            for key in keys {
                assert!(!seen.contains(&key), "{key} twice");
                seen.push(key);
            }
        }
    }

    #[test]
    fn shortcuts_are_changed_added_cleared_and_taken_from_others() {
        let chord = |text: &str| craft_keymap::Chord::parse(text).unwrap();
        let mut user = BTreeMap::new();
        // Search gets Ctrl+K in place of Ctrl+F.
        assert!(assign_shortcut(&mut user, "search", Some(0), &chord("Cmd+K")).is_empty());
        assert_eq!(shortcut_keys(&user, "search"), [chord("Cmd+K")]);
        // A second key for it, taken from Refresh.
        let taken = assign_shortcut(&mut user, "search", None, &chord("F5"));
        assert_eq!(taken, ["repo.refresh"]);
        assert_eq!(
            shortcut_keys(&user, "search"),
            [chord("Cmd+K"), chord("F5")]
        );
        assert_eq!(shortcut_keys(&user, "repo.refresh"), [chord("Cmd+R")]);
        // Cleared is kept as cleared; defaults again need no entry.
        user.insert("commit".into(), Vec::new());
        assert!(shortcut_keys(&user, "commit").is_empty());
        assign_shortcut(&mut user, "zoom.out", Some(0), &chord("Cmd+Minus"));
        assert!(!user.contains_key("zoom.out"), "back to its default");
    }

    #[test]
    fn the_checked_out_branch_cannot_be_hidden() {
        assert!(!can_hide("refs/heads/main", Some("main")));
        assert!(can_hide("refs/heads/topic", Some("main")));
        assert!(can_hide("refs/remotes/origin/main", Some("main")));
        assert!(
            can_hide("refs/heads/main", None),
            "detached: nothing is checked out"
        );
    }

    #[test]
    fn conflicts_say_what_each_side_did() {
        assert_eq!(conflict_kind("UU").0, "Changed");
        assert!(conflict_kind("UU").2.starts_with("Both sides changed"));
        let (ours, theirs, _) = conflict_kind("DU");
        assert_eq!((ours, theirs), ("Deleted", "Changed"));
        let (ours, theirs, _) = conflict_kind("UD");
        assert_eq!((ours, theirs), ("Changed", "Deleted"));
        assert!(conflict_kind("UD").2.contains("deleted"));
        assert!(conflict_kind("AA").2.starts_with("Both sides added"));
    }

    #[test]
    fn rebase_plans_are_checked_like_the_editor_says() {
        let pick = ("pick", true, true);
        assert_eq!(rebase_problem(&[pick]), None);
        assert!(rebase_problem(&[]).unwrap().contains("no commits"));
        assert!(
            rebase_problem(&[("drop", true, true)])
                .unwrap()
                .contains("dropped")
        );
        assert!(
            rebase_problem(&[("drop", true, true), ("fixup", true, true)])
                .unwrap()
                .contains("first remaining")
        );
        assert_eq!(rebase_problem(&[pick, ("squash", true, true)]), None);
        assert!(
            rebase_problem(&[("reword", false, true)])
                .unwrap()
                .contains("message")
        );
        assert!(
            rebase_problem(&[("reword", true, false)])
                .unwrap()
                .contains("Loading")
        );
    }

    #[test]
    fn trees_nest_folders_and_hide_collapsed_ones() {
        let names = ["feature/a", "feature/deep/b", "main"];
        let all = build_tree("b", &names, |_| false);
        let shape: Vec<_> = all
            .iter()
            .map(|row| (row.label.as_str(), row.depth, row.item))
            .collect();
        assert_eq!(
            shape,
            [
                ("feature", 0, None),
                ("deep", 1, None),
                ("b", 2, Some(1)),
                ("a", 1, Some(0)),
                ("main", 0, Some(2)),
            ]
        );
        let collapsed = build_tree("b", &names, |key| key == "b/feature");
        let labels: Vec<_> = collapsed.iter().map(|row| row.label.as_str()).collect();
        assert_eq!(labels, ["feature", "main"]);
    }

    #[test]
    fn messages_round_trip_through_the_commit_box() {
        assert_eq!(commit_message(" hi ", "  "), "hi\n");
        assert_eq!(commit_message("hi", "\nbody\n"), "hi\n\nbody\n");
        assert_eq!(
            split_message("hi\r\n\r\nbody\nmore"),
            ("hi".to_owned(), "body\nmore".to_owned())
        );
        assert_eq!(split_message("hi"), ("hi".to_owned(), String::new()));
    }

    #[test]
    fn patch_names_are_safe() {
        assert_eq!(
            patch_file_name("abcdef1234", "Fix: the BIG bug!"),
            "abcdef1-fix-the-big-bug.patch"
        );
        assert_eq!(patch_file_name("abcdef1234", "!!!"), "abcdef1-commit.patch");
    }

    #[test]
    fn ignore_options_offer_file_extension_and_folder() {
        let options = ignore_patterns("src/a.log");
        let patterns: Vec<_> = options.iter().map(|o| o.1.as_str()).collect();
        assert_eq!(patterns, ["/src/a.log", "*.log", "/src/"]);
        assert_eq!(ignore_patterns(".env").len(), 1);
    }

    #[test]
    fn the_graph_scrolls_only_as_far_as_its_lanes_go() {
        assert_eq!(graph_offset(50.0, 600.0, 300.0), 50.0);
        assert_eq!(graph_offset(-5.0, 600.0, 300.0), 0.0);
        assert_eq!(graph_offset(900.0, 600.0, 300.0), 300.0);
        // Everything fits: no scrolling at all.
        assert_eq!(graph_offset(80.0, 200.0, 300.0), 0.0);
        assert_eq!(graph_column(5.0), 40.0);
        // The description keeps its room; a narrow window still shows a little graph.
        assert_eq!(graph_room(1000.0), 1000.0 - DESCRIPTION_ROOM);
        assert_eq!(graph_room(100.0), 40.0);
    }

    #[test]
    fn file_sizes_are_short() {
        assert_eq!(file_size(0), "0 B");
        assert_eq!(file_size(1023), "1023 B");
        assert_eq!(file_size(314_458), "307 KB");
        assert_eq!(file_size(1_048_575), "1.0 MB");
        assert_eq!(file_size(1_468_006), "1.4 MB");
    }

    #[test]
    fn pictures_fit_and_only_icons_are_enlarged() {
        let room = egui::vec2(800.0, 600.0);
        assert_eq!(picture_scale(egui::vec2(1600.0, 400.0), room, 1.0), 0.5);
        assert_eq!(picture_scale(egui::vec2(400.0, 300.0), room, 1.0), 1.0);
        assert_eq!(picture_scale(egui::vec2(400.0, 300.0), room, 2.0), 0.64);
        assert_eq!(picture_scale(egui::vec2(16.0, 16.0), room, 1.0), 16.0);
    }
}
