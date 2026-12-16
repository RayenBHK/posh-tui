use super::error::{PoshError, Result};
use super::{shell::Shell, storage};
use std::fs;
use std::io::{self, ErrorKind};
use std::ops::Range;
use std::path::{Path, PathBuf};

const START: &str = "# posh-tui:start";
const END: &str = "# posh-tui:end";

pub fn shell_error(message: impl Into<String>) -> PoshError {
    PoshError::Shell(message.into())
}

pub fn managed_range(source: &str) -> Result<Option<Range<usize>>> {
    let mut start = None;
    let mut block = None;
    let mut offset = 0;
    for (index, line) in source.split_inclusive('\n').enumerate() {
        match line
            .trim_end_matches('\n')
            .trim_end_matches('\r')
            .trim_matches([' ', '\t'])
        {
            START if start.is_none() && block.is_none() => start = Some((offset, index + 1)),
            END if start.is_some() => {
                if let Some((begin, _)) = start.take() {
                    block = Some(begin..offset + line.len());
                }
            }
            START | END => {
                return Err(shell_error(format!(
                    "Ambiguous managed marker on line {}",
                    index + 1
                )))
            }
            _ => {}
        }
        offset += line.len();
    }
    if let Some((_, line)) = start {
        return Err(shell_error(format!(
            "Missing closing marker for line {line}"
        )));
    }
    Ok(block)
}

pub fn init_line(shell: &Shell, executable: &Path, theme: &Path) -> Result<String> {
    let quote = |path: &Path| -> Result<String> {
        let path = path
            .to_str()
            .filter(|p| !p.contains(['\n', '\r', '\0']))
            .ok_or_else(|| shell_error("Shell paths must be UTF-8 without line breaks"))?;
        let quoted = match shell {
            Shell::Fish => path.replace('\\', "\\\\").replace('\'', "\\'"),
            _ => path.replace('\'', "'\\''"),
        };
        Ok(format!("'{quoted}'"))
    };
    let executable = quote(executable)?;
    let theme = quote(theme)?;
    match shell {
        Shell::Fish => Ok(format!("{executable} init fish --config {theme} | source")),
        Shell::Bash | Shell::Zsh => Ok(format!(
            "eval \"$({executable} init {} --config {theme})\"",
            shell.name()
        )),
        Shell::Unknown(_) => Err(shell_error("Shell editing supports Bash, Zsh and Fish")),
    }
}

pub fn find_renderer() -> Result<PathBuf> {
    if let Some(paths) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&paths) {
            let name = if cfg!(windows) {
                "oh-my-posh.exe"
            } else {
                "oh-my-posh"
            };
            let candidate = dir.join(name);
            if let Ok(meta) = fs::metadata(&candidate) {
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    if meta.permissions().mode() & 0o111 == 0 {
                        continue;
                    }
                }
                if meta.is_file() {
                    return Ok(candidate.canonicalize()?);
                }
            }
        }
    }
    Err(shell_error("oh-my-posh was not found on PATH"))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Operation {
    Apply,
    Undo,
    SoftRevert,
    HardRevert,
}

impl Operation {
    pub fn title(self) -> &'static str {
        match self {
            Self::Apply => "Apply theme",
            Self::Undo => "Undo",
            Self::SoftRevert => "Remove managed block",
            Self::HardRevert => "Hard revert",
        }
    }
}

pub fn propose(
    before: Option<&[u8]>,
    operation: Operation,
    init: Option<&str>,
) -> Result<Option<Vec<u8>>> {
    let src = decode(before.unwrap_or_default())?;
    let block = managed_range(src)?;
    match operation {
        Operation::Apply => {
            let newline = if src
                .split_once('\n')
                .is_some_and(|(first, _)| first.ends_with('\r'))
            {
                "\r\n"
            } else {
                "\n"
            };
            let init = init.ok_or_else(|| shell_error("Missing initialization command"))?;
            let body = [START, init, END].join(newline);
            let result = if let Some(range) = block {
                let tail_newline = if src[range.clone()].ends_with('\n') {
                    newline
                } else {
                    ""
                };
                format!(
                    "{}{body}{tail_newline}{}",
                    &src[..range.start],
                    &src[range.end..]
                )
            } else {
                let separator = if src.is_empty() || src.ends_with('\n') {
                    ""
                } else {
                    newline
                };
                format!("{src}{separator}{body}{newline}")
            };
            Ok(Some(result.into_bytes()))
        }
        Operation::SoftRevert | Operation::HardRevert => {
            if before.is_none() {
                return Ok(None);
            }
            let mut result = Vec::with_capacity(src.len());
            let mut offset = 0;
            let outside =
                |offset: usize| !block.as_ref().is_some_and(|range| range.contains(&offset));
            let candidates = src.split_inclusive('\n').scan(0, |position, line| {
                let at = *position;
                *position += line.len();
                Some((at, line))
            });
            if operation == Operation::HardRevert {
                let external: Vec<_> = candidates
                    .filter(|(at, _)| outside(*at))
                    .map(|(_, line)| line)
                    .collect();
                if external.iter().any(|line| line.contains("oh-my-posh"))
                    && (external
                        .iter()
                        .any(|line| line.contains("<<") || line.trim_end().ends_with('\\'))
                        || external.iter().any(|line| {
                            line.contains("oh-my-posh")
                                && (line.trim_start().starts_with(['}', ')'])
                                    || line.trim_end().ends_with(['{', '|', '&', '(']))
                        }))
                {
                    return Err(shell_error("Manual Oh My Posh lines may span multiple lines. Review the shell file manually."));
                }
            }
            for line in src.split_inclusive('\n') {
                if outside(offset)
                    && !(operation == Operation::HardRevert && line.contains("oh-my-posh"))
                {
                    result.extend_from_slice(line.as_bytes());
                }
                offset += line.len();
            }
            Ok(Some(result))
        }
        Operation::Undo => Err(shell_error("Undo requires a recovery record")),
    }
}

pub async fn check_shell_syntax(shell: &Shell, bytes: &[u8]) -> Result<()> {
    use std::{io::Write, process::Stdio, time::Duration};
    let mut staged = tempfile::NamedTempFile::new()?;
    staged.write_all(bytes)?;
    staged.flush()?;
    let mut command = tokio::process::Command::new(shell.name());
    match shell {
        Shell::Bash => {
            command.args(["--noprofile", "--norc"]);
        }
        Shell::Zsh => {
            command.arg("-f");
        }
        Shell::Fish => {
            command.arg("--no-config");
        }
        Shell::Unknown(_) => {
            return Err(shell_error("Cannot check syntax for an unsupported shell"))
        }
    }
    let status = tokio::time::timeout(
        Duration::from_secs(3),
        command
            .arg("-n")
            .arg(staged.path())
            .env_remove("BASH_ENV")
            .env_remove("ENV")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .status(),
    )
    .await
    .map_err(|_| shell_error("Shell syntax check timed out"))??;
    if !status.success() {
        return Err(shell_error(
            "Hard revert would leave syntax errors. Review matching lines manually.",
        ));
    }
    Ok(())
}

pub fn decode(bytes: &[u8]) -> Result<&str> {
    let text =
        std::str::from_utf8(bytes).map_err(|_| shell_error("Shell file must be valid UTF-8"))?;
    if text.starts_with('\u{feff}') || text.contains('\0') {
        return Err(shell_error("Unsupported shell file encoding"));
    }
    Ok(text)
}

#[derive(Debug, PartialEq, Eq)]
struct FileIdentity {
    readonly: bool,
    #[cfg(unix)]
    unix: (u64, u64, u32, u32, u32, i64, i64),
}

pub struct ShellTarget {
    pub logical: PathBuf,
    pub resolved: PathBuf,
    pub bytes: Option<Vec<u8>>,
    identity: Option<FileIdentity>,
    pub permissions: Option<fs::Permissions>,
    #[cfg(unix)]
    pub owner: Option<(u32, u32)>,
}

impl ShellTarget {
    pub fn read(path: &Path) -> Result<Self> {
        let resolved = storage::resolve_file(path)?;
        let result = fs::symlink_metadata(&resolved);
        let metadata = match result {
            Ok(meta) => {
                if !meta.is_file() || meta.len() > 4 * 1024 * 1024 {
                    return Err(shell_error(
                        "Shell file must be a regular file of at most 4 MiB",
                    ));
                }
                #[cfg(unix)]
                {
                    use std::os::unix::fs::MetadataExt;
                    if meta.nlink() != 1 {
                        return Err(shell_error("Shell target has multiple hard links"));
                    }
                }
                Some(meta)
            }
            Err(e) if e.kind() == ErrorKind::NotFound => None,
            Err(e) => return Err(e.into()),
        };
        let bytes = metadata.as_ref().map(|_| fs::read(&resolved)).transpose()?;
        if let Some(bytes) = &bytes {
            decode(bytes)?;
        }
        let identity = metadata.as_ref().map(|meta| FileIdentity {
            readonly: meta.permissions().readonly(),
            #[cfg(unix)]
            unix: {
                use std::os::unix::fs::MetadataExt;
                (
                    meta.dev(),
                    meta.ino(),
                    meta.mode(),
                    meta.uid(),
                    meta.gid(),
                    meta.mtime(),
                    meta.mtime_nsec(),
                )
            },
        });
        Ok(Self {
            logical: path.to_owned(),
            resolved,
            bytes,
            identity,
            permissions: metadata.as_ref().map(fs::Metadata::permissions),
            #[cfg(unix)]
            owner: metadata.as_ref().map(|meta| {
                use std::os::unix::fs::MetadataExt;
                (meta.uid(), meta.gid())
            }),
        })
    }

    pub fn check(&self) -> Result<()> {
        let current = Self::read(&self.logical)?;
        if current.resolved != self.resolved
            || current.bytes != self.bytes
            || current.identity != self.identity
        {
            return Err(shell_error("Shell file changed. Open a fresh review."));
        }
        Ok(())
    }

    pub fn ensure_writable(&self) -> Result<()> {
        if let Some(permissions) = &self.permissions {
            if permissions.readonly() {
                return Err(
                    io::Error::new(ErrorKind::PermissionDenied, "shell file is read-only").into(),
                );
            }
        }
        Ok(())
    }
}

pub fn diff(before: Option<&[u8]>, after: Option<&[u8]>) -> String {
    use similar::{ChangeTag, TextDiff};
    let original = before
        .and_then(|bytes| std::str::from_utf8(bytes).ok())
        .unwrap_or_default();
    let proposed = after
        .and_then(|bytes| std::str::from_utf8(bytes).ok())
        .unwrap_or_default();
    let mut output = String::new();
    if before.is_none() {
        output.push_str("Create a shell file (currently absent).\n");
    } else if after.is_none() {
        output.push_str("Remove the shell file (restore original absence).\n");
    }
    for change in TextDiff::from_lines(original, proposed).iter_all_changes() {
        let (marker, index) = match change.tag() {
            ChangeTag::Equal => continue,
            ChangeTag::Delete => ('-', change.old_index()),
            ChangeTag::Insert => ('+', change.new_index()),
        };
        let line = change.value();
        let body = line.trim_end_matches('\n');
        let (body, ending) = if let Some(crlf) = body.strip_suffix('\r') {
            (crlf, " [CRLF]")
        } else if line.ends_with('\n') {
            (body, "")
        } else {
            (body, " [no newline]")
        };
        let body: String = body
            .chars()
            .flat_map(|ch| {
                if ch.is_control() {
                    ch.escape_default().collect::<Vec<_>>()
                } else {
                    vec![ch]
                }
            })
            .collect();
        output.push_str(&format!(
            "{marker} {:>4} |{body}|{ending}\n",
            index.unwrap_or(0) + 1
        ));
    }
    output
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(unix)]
    #[test]
    fn quotes_absolute_arguments_in_available_shells() {
        use std::{os::unix::fs::PermissionsExt, process::Command};
        let temp = tempfile::tempdir().unwrap();
        let bin = temp.path().join("my posh $(sample) 'binary' \\file");
        let theme = temp.path().join("my theme $d 'json' \\file.omp.json");
        let capture = temp.path().join("capture");
        fs::write(&bin, "#!/bin/sh\nprintf '%s\\n' \"$@\" > \"$CAPTURE\"\n").unwrap();
        fs::set_permissions(&bin, fs::Permissions::from_mode(0o700)).unwrap();
        for (shell, startup_args) in [
            (Shell::Bash, &["--noprofile", "--norc", "-c"][..]),
            (Shell::Zsh, &["-f", "-c"][..]),
            (Shell::Fish, &["--no-config", "-c"][..]),
        ] {
            let command = init_line(&shell, &bin, &theme).unwrap();
            let output = Command::new(shell.name())
                .args(startup_args)
                .arg(command)
                .env_remove("BASH_ENV")
                .env("CAPTURE", &capture)
                .output();
            match output {
                Err(e) if e.kind() == ErrorKind::NotFound && !matches!(shell, Shell::Bash) => {
                    continue
                }
                Ok(out) => assert!(out.status.success(), "{}: {:?}", shell.name(), out),
                Err(e) => panic!("{e}"),
            }
            assert_eq!(
                fs::read_to_string(&capture).unwrap(),
                format!("init\n{}\n--config\n{}\n", shell.name(), theme.display())
            );
        }
    }

    #[test]
    fn malformed_markers_are_never_mutated() {
        for input in [
            "# posh-tui:start\nexport KEEP=yes\n",
            "# posh-tui:end\n",
            "# posh-tui:start\n# posh-tui:start\n# posh-tui:end\n",
            "# posh-tui:start\n# posh-tui:end\n# posh-tui:start\n# posh-tui:end\n",
        ] {
            for operation in [
                Operation::Apply,
                Operation::SoftRevert,
                Operation::HardRevert,
            ] {
                assert!(propose(Some(input.as_bytes()), operation, Some("example init")).is_err());
            }
        }
    }

    #[test]
    fn only_selected_ranges_change_and_review_lists_every_removal() {
        let original = b"# mention # posh-tui:start  \r\n# posh-tui:start\r\n# extra\r\n# posh-tui:end\r\n# oh-my-posh\r\nKEEP=\xc3\xa9  ";
        let soft = propose(Some(original), Operation::SoftRevert, None)
            .unwrap()
            .unwrap();
        assert_eq!(
            soft,
            b"# mention # posh-tui:start  \r\n# oh-my-posh\r\nKEEP=\xc3\xa9  "
        );
        let hard = propose(Some(original), Operation::HardRevert, None)
            .unwrap()
            .unwrap();
        assert_eq!(hard, b"# mention # posh-tui:start  \r\nKEEP=\xc3\xa9  ");
        let review = diff(Some(original), Some(&hard));
        assert_eq!(review.lines().count(), 4);
        assert!(review.contains("# extra| [CRLF]"));
        let applied = propose(Some(&hard), Operation::Apply, Some("init")).unwrap();
        assert_eq!(
            applied,
            propose(applied.as_deref(), Operation::Apply, Some("init")).unwrap()
        );
    }
}
