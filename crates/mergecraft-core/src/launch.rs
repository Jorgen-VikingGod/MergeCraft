//! Starting the user's editor and terminal. A command is split into a program and its
//! arguments, never handed to a shell; `$REPO` and `$FILE` in it become the paths.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::runner::child_env;
use crate::{Error, Result};

/// Splits a command line as a shell would split plain words: spaces separate them, and
/// "double" or 'single' quotes keep spaces in one. Backslashes stay as they are, so Windows
/// paths need no doubling.
pub fn split(command: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut word = String::new();
    let mut quote = None;
    let mut started = false;
    for c in command.chars() {
        match (quote, c) {
            (Some(open), c) if c == open => quote = None,
            (Some(_), c) => word.push(c),
            (None, '"' | '\'') => {
                quote = Some(c);
                started = true;
            }
            (None, c) if c.is_whitespace() => {
                if started || !word.is_empty() {
                    words.push(std::mem::take(&mut word));
                }
                started = false;
            }
            (None, c) => word.push(c),
        }
    }
    if started || !word.is_empty() {
        words.push(word);
    }
    words
}

/// The program and arguments for `command`, with `$REPO` and `$FILE` filled in (`$FILE` is the
/// repository when there is no file). With `append`, a command that names neither gets the
/// file, or else the repository, as its last argument: `code` opens what it is given.
pub fn plan(command: &str, repo: &str, file: Option<&str>, append: bool) -> Result<Vec<String>> {
    let words = split(command);
    if words.is_empty() {
        return Err(Error::Validation("Enter the command to run".to_owned()));
    }
    let target = file.unwrap_or(repo);
    let named = words
        .iter()
        .any(|word| word.contains("$REPO") || word.contains("$FILE"));
    let mut planned: Vec<String> = words
        .iter()
        .map(|word| word.replace("$FILE", target).replace("$REPO", repo))
        .collect();
    if append && !named {
        planned.push(target.to_owned());
    }
    Ok(planned)
}

/// The program's name as a menu shows it: `code` for `/usr/bin/code --wait`.
pub fn program_name(command: &str) -> Option<String> {
    let first = split(command).into_iter().next()?;
    // Either separator: a setting made for Windows reads the same everywhere.
    let file = first.rsplit(['/', '\\']).next()?;
    let name = match file.rsplit_once('.') {
        Some((stem, _)) if !stem.is_empty() => stem,
        _ => file,
    };
    (!name.is_empty()).then(|| name.to_owned())
}

/// The PATH the programs MergeCraft starts see: git's, which packaged builds take from the
/// login shell.
fn search_path() -> Option<OsString> {
    let env = child_env();
    if let Some((_, path)) = env.set.iter().find(|(key, _)| key == "PATH") {
        return Some(path.into());
    }
    if env.remove.iter().any(|key| key == "PATH") {
        return None;
    }
    std::env::var_os("PATH")
}

/// Where `program` is: as given when it has a folder in it, otherwise the first match on the
/// PATH (on Windows also with the endings of `PATHEXT`, so `code` finds `code.cmd`).
pub fn find(program: &str) -> Option<PathBuf> {
    let given = Path::new(program);
    if given.components().count() > 1 {
        return given.is_file().then(|| given.to_path_buf());
    }
    let endings: Vec<String> = if cfg!(windows) {
        let listed = std::env::var("PATHEXT").unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD".to_owned());
        std::iter::once(String::new())
            .chain(listed.split(';').map(str::to_owned))
            .filter(|ending| ending.is_empty() || ending.starts_with('.'))
            .collect()
    } else {
        vec![String::new()]
    };
    std::env::split_paths(&search_path()?).find_map(|dir| {
        endings.iter().find_map(|ending| {
            let candidate = dir.join(format!("{program}{ending}"));
            // On Windows a bare name without an ending is no program.
            let bare = ending.is_empty() && cfg!(windows) && given.extension().is_none();
            (!bare && candidate.is_file()).then_some(candidate)
        })
    })
}

/// A terminal that is installed here, as program and arguments, opening in `repo`.
pub fn default_terminal(repo: &str) -> Option<Vec<String>> {
    let with = |words: &[&str]| -> Vec<String> {
        words
            .iter()
            .map(|word| word.replace("$REPO", repo))
            .collect()
    };
    if cfg!(target_os = "macos") {
        return Some(with(&["open", "-a", "Terminal", "$REPO"]));
    }
    if cfg!(windows) {
        return Some(if find("wt").is_some() {
            with(&["wt", "-d", "$REPO"])
        } else {
            with(&["cmd.exe", "/K"])
        });
    }
    // The user's own choice first, then the desktop's default, then the common ones: each
    // told the folder, as some keep one server process whose own folder they would use.
    if let Ok(chosen) = std::env::var("TERMINAL")
        && let Some(name) = split(&chosen).into_iter().next()
        && find(&name).is_some()
    {
        return Some(vec![name]);
    }
    const KNOWN: [&[&str]; 13] = [
        &["x-terminal-emulator"],
        &["ptyxis", "--new-window", "--working-directory=$REPO"],
        &["gnome-terminal", "--working-directory=$REPO"],
        &["kgx", "--working-directory=$REPO"],
        &["konsole", "--workdir", "$REPO"],
        &["xfce4-terminal", "--working-directory=$REPO"],
        &["tilix", "--working-directory=$REPO"],
        &["kitty", "--directory", "$REPO"],
        &["alacritty", "--working-directory", "$REPO"],
        &["wezterm", "start", "--cwd", "$REPO"],
        &["foot", "--working-directory=$REPO"],
        &["terminator", "--working-directory=$REPO"],
        &["xterm"],
    ];
    KNOWN
        .iter()
        .find(|words| find(words[0]).is_some())
        .map(|words| with(words))
}

/// Starts `words[0]` with the rest as its arguments, in `cwd`, and returns without waiting for
/// it. `console` gives it a console window of its own on Windows (a shell needs one); other
/// programs get none.
pub fn start(words: &[String], cwd: &str, console: bool) -> Result<()> {
    let Some((program, args)) = words.split_first() else {
        return Err(Error::Validation("Enter the command to run".to_owned()));
    };
    let Some(path) = find(program) else {
        return Err(Error::Invalid(format!("{program} was not found")));
    };
    let mut command = Command::new(path);
    command
        .args(args)
        .current_dir(cwd)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let env = child_env();
    for key in &env.remove {
        command.env_remove(key);
    }
    for (key, value) in &env.set {
        command.env(key, value);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NEW_CONSOLE: u32 = 0x0000_0010;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(if console {
            CREATE_NEW_CONSOLE
        } else {
            CREATE_NO_WINDOW
        });
    }
    #[cfg(not(windows))]
    let _ = console;
    let mut child = command
        .spawn()
        .map_err(|error| Error::Invalid(format!("{program}: {error}")))?;
    // Waited for on a thread of its own, so it doesn't linger as a zombie once it exits.
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commands_split_into_words_with_quotes_keeping_spaces() {
        assert_eq!(split("code --wait"), ["code", "--wait"]);
        assert_eq!(
            split(r#""C:\Program Files\Editor\ed.exe" -n  $FILE"#),
            [r"C:\Program Files\Editor\ed.exe", "-n", "$FILE"]
        );
        assert_eq!(split("ed 'a b' \"\""), ["ed", "a b", ""]);
        assert_eq!(split("a\"b c\"d"), ["ab cd"]);
        assert!(split("   ").is_empty());
    }

    #[test]
    fn the_paths_go_where_the_command_says_or_last() {
        let plan = |command, file, append| plan(command, "/r p", file, append).unwrap();
        assert_eq!(
            plan("code", Some("/r p/a.txt"), true),
            ["code", "/r p/a.txt"]
        );
        assert_eq!(plan("code", None, true), ["code", "/r p"]);
        assert_eq!(plan("kitty", None, false), ["kitty"]);
        assert_eq!(
            plan("subl --project $REPO $FILE:1", Some("/r p/a"), true),
            ["subl", "--project", "/r p", "/r p/a:1"]
        );
        assert_eq!(plan("ed $FILE", None, true), ["ed", "/r p"]);
        assert!(matches!(
            super::plan(" ", "/r", None, true),
            Err(Error::Validation(_))
        ));
    }

    #[test]
    fn a_program_is_named_without_its_folder_and_ending() {
        assert_eq!(
            program_name("/usr/bin/code --wait").as_deref(),
            Some("code")
        );
        assert_eq!(
            program_name(r#""C:\Program Files\Zed\zed.exe""#).as_deref(),
            Some("zed")
        );
        assert_eq!(program_name(""), None);
    }

    #[test]
    fn programs_are_found_on_the_path_and_started_in_a_folder() {
        assert!(find("git").is_some(), "git is on the PATH");
        assert!(find("no-such-program-anywhere").is_none());
        let dir = tempfile::tempdir().unwrap();
        let cwd = dir.path().to_str().unwrap();
        let words: Vec<String> = ["git", "init", "-q", "made-here"]
            .into_iter()
            .map(str::to_owned)
            .collect();
        start(&words, cwd, false).unwrap();
        let made = dir.path().join("made-here").join(".git");
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
        while !made.exists() && std::time::Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert!(made.exists(), "git ran in the folder given");
        let missing = vec!["no-such-program-anywhere".to_owned()];
        assert!(matches!(
            start(&missing, cwd, false),
            Err(Error::Invalid(_))
        ));
    }
}
