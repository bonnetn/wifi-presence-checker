use std::{net::SocketAddr, path::PathBuf, time::Duration};

use clap::Parser;

use crate::mac::MacAddress;

#[derive(Clone, Debug, Parser)]
#[command(
    name = "wifi-presence-server",
    about = "Reports whether a tracked Wi-Fi client is present"
)]
pub struct Args {
    #[arg(long, env = "WIFI_PRESENCE_LISTEN", default_value = "127.0.0.1:8080")]
    pub listen: SocketAddr,

    #[arg(long = "track-mac", env = "WIFI_PRESENCE_TRACK_MAC", required = true)]
    pub tracked_macs: Vec<MacAddress>,

    #[arg(long, env = "WIFI_PRESENCE_UBUS", default_value = "ubus")]
    pub ubus: PathBuf,

    #[arg(
        long,
        env = "WIFI_PRESENCE_COMMAND_TIMEOUT_MILLISECONDS",
        default_value_t = 1000
    )]
    pub command_timeout_milliseconds: u64,

    #[arg(long, env = "RUST_LOG", default_value = "info")]
    pub log_level: String,
}

impl Args {
    pub fn command_timeout(&self) -> Duration {
        Duration::from_millis(self.command_timeout_milliseconds.max(1))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_repeated_tracked_macs_and_uses_defaults() -> anyhow::Result<()> {
        let args = Args::try_parse_from([
            "wifi-presence-server",
            "--track-mac",
            "aa:bb:cc:dd:ee:01",
            "--track-mac",
            "aa:bb:cc:dd:ee:02",
        ])?;
        assert_eq!(args.tracked_macs.len(), 2);
        assert_eq!(args.listen, "127.0.0.1:8080".parse::<SocketAddr>()?);
        assert_eq!(args.ubus, PathBuf::from("ubus"));
        assert_eq!(args.command_timeout(), Duration::from_secs(1));
        Ok(())
    }

    #[test]
    fn clamps_zero_command_timeout() -> anyhow::Result<()> {
        let args = Args::try_parse_from([
            "wifi-presence-server",
            "--track-mac",
            "aa:bb:cc:dd:ee:01",
            "--command-timeout-milliseconds",
            "0",
        ])?;
        assert_eq!(args.command_timeout(), Duration::from_millis(1));
        Ok(())
    }

    #[test]
    fn requires_at_least_one_tracked_mac() {
        assert!(Args::try_parse_from(["wifi-presence-server"]).is_err());
    }
}
