use crate::core::error::{PoshError, Result};
use std::io;
use std::path::Path;
use std::process::Stdio;
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncReadExt};

async fn bounded(reader: impl AsyncRead + Unpin, max: usize) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    reader.take(max as u64 + 1).read_to_end(&mut bytes).await?;
    if bytes.len() > max {
        return Err(io::Error::other("Renderer exceeded the output size limit"));
    }
    Ok(bytes)
}

pub async fn render(executable: &Path, path: &Path, shell: &str, columns: u16) -> Result<String> {
    render_with_deadline(executable, path, shell, columns, Duration::from_secs(5)).await
}

async fn render_with_deadline(
    executable: &Path,
    path: &Path,
    shell: &str,
    columns: u16,
    deadline: Duration,
) -> Result<String> {
    let mut child = tokio::process::Command::new(executable)
        .args(["print", "primary", "--config"])
        .arg(path)
        .args(["--shell", shell])
        .env("TERM", "xterm-256color")
        .env("COLORTERM", "truecolor")
        .env("COLUMNS", columns.max(1).to_string())
        .env("LINES", "10")
        .env_remove("POSH_SESSION_ID")
        .env_remove("POSH_THEME")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()?;
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| io::Error::other("Renderer stdout unavailable"))?;
    let stderr = child
        .stderr
        .take()
        .ok_or_else(|| io::Error::other("Renderer stderr unavailable"))?;
    let result = tokio::time::timeout(deadline, async {
        tokio::try_join!(
            child.wait(),
            bounded(stdout, 256 * 1024),
            bounded(stderr, 16 * 1024)
        )
    })
    .await;
    let (status, stdout, stderr) = match result {
        Ok(Ok(result)) => result,
        Ok(Err(e)) => {
            let _ = child.kill().await;
            return Err(e.into());
        }
        Err(_) => {
            let _ = child.kill().await;
            return Err(PoshError::Preview("Oh My Posh timed out".into()));
        }
    };
    if !status.success() {
        let text: String = String::from_utf8_lossy(&stderr)
            .chars()
            .filter(|ch| !ch.is_control())
            .take(500)
            .collect();
        return Err(PoshError::Preview(format!(
            "Oh My Posh exited with {status}: {text}"
        )));
    }
    let text = String::from_utf8_lossy(&stdout)
        .replace("\\[", "")
        .replace("\\]", "");
    if text.trim().is_empty() {
        return Err(PoshError::Preview(
            "Oh My Posh returned an empty prompt".into(),
        ));
    }
    Ok(text)
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::{fs, os::unix::fs::PermissionsExt};

    #[tokio::test]
    async fn classifies_timeout_exit_and_plain_error_like_prompt() {
        let root = tempfile::tempdir().unwrap();
        let executable = root.path().join("renderer");
        let write = |script: &str| {
            fs::write(&executable, script).unwrap();
            fs::set_permissions(&executable, fs::Permissions::from_mode(0o700)).unwrap();
        };
        write("#!/bin/sh\nprintf 'preview error: valid output'\n");
        assert_eq!(
            render(&executable, Path::new("theme"), "bash", 40)
                .await
                .unwrap(),
            "preview error: valid output"
        );
        write("#!/bin/sh\nprintf 'bad config' >&2\nexit 2\n");
        assert!(render(&executable, Path::new("theme"), "bash", 40)
            .await
            .unwrap_err()
            .to_string()
            .contains("bad config"));
        write("#!/bin/sh\nexec sleep 5\n");
        assert!(render_with_deadline(
            &executable,
            Path::new("theme"),
            "bash",
            40,
            Duration::from_millis(30)
        )
        .await
        .unwrap_err()
        .to_string()
        .contains("timed out"));
    }
}
