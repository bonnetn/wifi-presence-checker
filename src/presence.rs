use std::{
    collections::HashSet,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use anyhow::{Context, Result};
use serde::Serialize;
use tokio::{sync::watch, time};
use tracing::info;

use crate::{args::Args, mac::MacAddress, ubus::Ubus};

#[derive(Clone, Debug, Serialize)]
pub struct PresenceSnapshot {
    pub present: bool,
    pub known: bool,
    pub last_successful_poll_unix: u64,
}

impl PresenceSnapshot {
    pub fn unknown() -> Self {
        Self {
            present: false,
            known: false,
            last_successful_poll_unix: 0,
        }
    }
}

pub async fn run_poller(
    ubus: Ubus,
    args: Args,
    sender: watch::Sender<PresenceSnapshot>,
) -> Result<()> {
    let tracked: HashSet<MacAddress> = args.tracked_macs.iter().copied().collect();
    let mut interval = time::interval(Duration::from_secs(5));
    let mut previous_presence = None;
    loop {
        interval.tick().await;
        let interfaces = ubus
            .interfaces()
            .await
            .context("discovering hostapd interfaces")?;
        let interface_count = interfaces.len();
        let mut present = false;
        for interface in interfaces {
            present |= ubus
                .tracked_present(interface.as_ref(), &tracked)
                .await
                .with_context(|| format!("polling hostapd interface {interface}"))?;
        }
        let snapshot = PresenceSnapshot {
            present,
            known: true,
            last_successful_poll_unix: unix_now()?,
        };
        if previous_presence != Some(snapshot.present) {
            info!(
                present = snapshot.present,
                interface_count, "presence state changed"
            );
            previous_presence = Some(snapshot.present);
        }
        sender
            .send(snapshot)
            .context("publishing presence snapshot")?;
    }
}

fn unix_now() -> Result<u64> {
    Ok(SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .context("system clock is before Unix epoch")?
        .as_secs())
}

#[cfg(test)]
mod tests {
    use super::*;
    use bytestring::ByteString;
    use clap::Parser;

    #[test]
    fn unknown_snapshot_is_false_and_not_known() {
        let snapshot = PresenceSnapshot::unknown();
        assert!(!snapshot.present);
        assert!(!snapshot.known);
        assert_eq!(snapshot.last_successful_poll_unix, 0);
    }

    #[tokio::test]
    async fn poller_publishes_presence_from_discovered_interfaces() -> anyhow::Result<()> {
        let mut runner = crate::command::MockCommandRunner::default();
        runner
            .expect_run()
            .times(1)
            .returning(|_| Ok(ByteString::from_static("hostapd.ra0\n")));
        runner.expect_run().times(1).returning(|_| {
            Ok(ByteString::from_static(
                r#"{"clients":{"aa:bb:cc:dd:ee:01":{}}}"#,
            ))
        });
        let ubus = Ubus::new(runner);
        let args =
            Args::try_parse_from(["wifi-presence-server", "--track-mac", "aa:bb:cc:dd:ee:01"])?;
        let (sender, mut receiver) = watch::channel(PresenceSnapshot::unknown());
        let task = tokio::spawn(run_poller(ubus, args, sender));

        receiver.changed().await?;
        let snapshot = receiver.borrow().clone();
        assert!(snapshot.present);
        assert!(snapshot.known);
        assert!(snapshot.last_successful_poll_unix > 0);

        task.abort();
        match task.await {
            Err(error) if error.is_cancelled() => Ok(()),
            Ok(_) => Err(anyhow::anyhow!("poller unexpectedly exited normally")),
            Err(error) => Err(anyhow::anyhow!("poller failed: {error}")),
        }
    }

    #[tokio::test]
    async fn poller_reports_presence_if_any_interface_has_a_tracked_client() -> anyhow::Result<()> {
        let mut runner = crate::command::MockCommandRunner::default();
        runner
            .expect_run()
            .times(1)
            .returning(|_| Ok(ByteString::from_static("hostapd.ra0\nhostapd.rai0\n")));
        runner
            .expect_run()
            .times(1)
            .returning(|_| Ok(ByteString::from_static(r#"{"clients":{}}"#)));
        runner.expect_run().times(1).returning(|_| {
            Ok(ByteString::from_static(
                r#"{"clients":{"aa:bb:cc:dd:ee:01":{}}}"#,
            ))
        });
        let ubus = Ubus::new(runner);
        let args =
            Args::try_parse_from(["wifi-presence-server", "--track-mac", "aa:bb:cc:dd:ee:01"])?;
        let (sender, mut receiver) = watch::channel(PresenceSnapshot::unknown());
        let task = tokio::spawn(run_poller(ubus, args, sender));
        receiver.changed().await?;
        assert!(receiver.borrow().present);
        task.abort();
        Ok(())
    }

    #[tokio::test]
    async fn poller_returns_error_when_interface_discovery_fails() -> anyhow::Result<()> {
        let mut runner = crate::command::MockCommandRunner::default();
        runner
            .expect_run()
            .returning(|_| Err(anyhow::anyhow!("ubus unavailable")));
        let ubus = Ubus::new(runner);
        let args =
            Args::try_parse_from(["wifi-presence-server", "--track-mac", "aa:bb:cc:dd:ee:01"])?;
        let (sender, _receiver) = watch::channel(PresenceSnapshot::unknown());
        assert!(run_poller(ubus, args, sender).await.is_err());
        Ok(())
    }
}
