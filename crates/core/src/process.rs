//! Own the child through pipe I/O as well as wait. Dropping a stage (timeout
//! or cancellation) kills its process group and schedules an explicit reap.
use std::{
    io,
    process::{ExitStatus, Stdio},
    time::Duration,
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    process::{Child, Command},
};

struct Running(Option<Child>);
impl Drop for Running {
    fn drop(&mut self) {
        let Some(mut child) = self.0.take() else {
            return;
        };
        if let Some(pid) = child.id() {
            // SAFETY: our unreaped child leads a new process group. We wait
            // only after draining stdout so a descendant cannot strand a pipe.
            unsafe {
                libc::kill(-(pid as libc::pid_t), libc::SIGKILL);
            }
        }
        let _ = child.start_kill();
        tokio::spawn(async move {
            let _ = tokio::time::timeout(Duration::from_secs(5), child.wait()).await;
        });
    }
}

pub(crate) async fn run(
    cmd: &mut Command,
    input: &[u8],
    capture: bool,
) -> io::Result<(ExitStatus, Vec<u8>)> {
    let mut running = Running(Some(
        cmd.process_group(0)
            .kill_on_drop(true)
            .stdin(Stdio::piped())
            .stderr(Stdio::null())
            .stdout(if capture {
                Stdio::piped()
            } else {
                Stdio::null()
            })
            .spawn()?,
    ));
    let child = running.0.as_mut().unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let mut output = vec![];
    let send = async move { stdin.write_all(input).await };
    let read = async {
        if let Some(stdout) = child.stdout.take() {
            const LIMIT: u64 = 32 * 1024 * 1024;
            stdout.take(LIMIT + 1).read_to_end(&mut output).await?;
            if output.len() as u64 > LIMIT {
                return Err(io::Error::other("Process response exceeds 32 MiB"));
            }
        }
        Ok::<_, io::Error>(())
    };
    tokio::try_join!(send, read)?;
    let status = child.wait().await?;
    running.0.take();
    Ok((status, output))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn blocked_stdin_and_inherited_stdout_are_bounded_and_reaped() {
        let tmp = tempfile::tempdir().unwrap();
        let pid = tmp.path().join("pid");
        let mut cmd = Command::new("sh");
        cmd.arg("-c")
            .arg("echo $$ > \"$1\"; sleep 60")
            .arg("test")
            .arg(&pid);
        let input = vec![1; 1024 * 1024];
        assert!(
            tokio::time::timeout(Duration::from_millis(400), run(&mut cmd, &input, true))
                .await
                .is_err()
        );
        let child = std::fs::read_to_string(pid).unwrap();
        let path = format!("/proc/{}", child.trim());
        tokio::time::timeout(Duration::from_secs(5), async {
            while std::path::Path::new(&path).exists() {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await
        .unwrap();
    }
}
