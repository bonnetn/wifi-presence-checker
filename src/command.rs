use std::{path::PathBuf, time::Duration};

use anyhow::{Context, Result, anyhow};
use bytes::Bytes;
use bytestring::ByteString;
use tokio::{process::Command, time};

pub struct CommandRunner {
    binary: PathBuf,
    timeout: Duration,
}

#[cfg_attr(test, mockall::automock)]
impl CommandRunner {
    pub fn new(binary: PathBuf, timeout: Duration) -> Self {
        Self { binary, timeout }
    }

    pub async fn run<'a>(&self, args: &[&'a str]) -> Result<ByteString> {
        let output = time::timeout(
            self.timeout,
            Command::new(&self.binary)
                .kill_on_drop(true)
                .args(args)
                .output(),
        )
        .await
        .with_context(|| format!("running {:?} timed out", self.binary))?
        .with_context(|| format!("starting {:?}", self.binary))?;
        if !output.status.success() {
            return Err(anyhow!(
                "command {:?} exited with {}: {}",
                self.binary,
                output.status,
                String::from_utf8_lossy(&output.stderr).trim()
            ));
        }
        ByteString::try_from(Bytes::from(output.stdout))
            .with_context(|| format!("decoding output from {:?} as UTF-8", self.binary))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn runner(timeout: Duration) -> CommandRunner {
        CommandRunner::new(PathBuf::from("sh"), timeout)
    }

    #[tokio::test]
    async fn command_contract_returns_error_when_binary_cannot_start() {
        let runner = CommandRunner::new(
            PathBuf::from("wifi-presence-server-command-does-not-exist"),
            Duration::from_secs(1),
        );
        assert!(runner.run(&[]).await.is_err());
    }

    #[tokio::test]
    async fn command_contract_returns_stdout_as_bytestring() -> anyhow::Result<()> {
        let output = runner(Duration::from_secs(1))
            .run(&["-c", "printf 'hello'"])
            .await?;
        assert_eq!(output.as_bytes().as_ref(), b"hello");
        Ok(())
    }

    #[tokio::test]
    async fn command_contract_rejects_nonzero_exit() {
        let result = runner(Duration::from_secs(1))
            .run(&["-c", "printf 'failure' >&2; exit 7"])
            .await;
        assert!(result.is_err());
    }

    #[tokio::test]
    async fn command_contract_times_out() {
        let result = runner(Duration::from_millis(10))
            .run(&["-c", "sleep 1"])
            .await;
        assert!(result.is_err());
    }

    #[tokio::test]
    async fn command_contract_rejects_non_utf8_stdout() {
        let result = runner(Duration::from_secs(1))
            .run(&["-c", "printf '\\377'"])
            .await;
        assert!(result.is_err());
    }
}
