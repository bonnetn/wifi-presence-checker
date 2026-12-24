use std::collections::{HashMap, HashSet};

use anyhow::{Context, Result, bail};
use bytestring::ByteString;
#[cfg(test)]
use mockall_double::double;
use serde::Deserialize;

#[cfg_attr(test, double)]
use crate::command::CommandRunner;
use crate::mac::MacAddress;

pub struct Ubus {
    runner: CommandRunner,
}

impl Ubus {
    pub fn new(runner: CommandRunner) -> Self {
        Self { runner }
    }

    pub async fn interfaces(&self) -> Result<Vec<ByteString>> {
        let output = self
            .runner
            .run(&["list", "hostapd.*"])
            .await
            .context("listing hostapd interfaces through ubus")?;
        parse_interfaces(&output)
    }

    pub async fn tracked_present(
        &self,
        interface: &str,
        tracked: &HashSet<MacAddress>,
    ) -> Result<bool> {
        let object = format!("hostapd.{interface}");
        let output = self
            .runner
            .run(&["call", &object, "get_clients"])
            .await
            .with_context(|| format!("getting clients from ubus object {object}"))?;
        contains_tracked_client(output.as_ref(), tracked)
    }
}

fn parse_interfaces(output: &ByteString) -> Result<Vec<ByteString>> {
    let prefix = "hostapd.";
    let mut interfaces = Vec::new();
    for object in output.lines().map(str::trim) {
        if object.starts_with(prefix) {
            let name = &object[prefix.len()..];
            if !name.is_empty() {
                interfaces.push(output.slice_ref(name));
            }
        }
    }
    interfaces.sort_unstable();
    interfaces.dedup();
    if interfaces.is_empty() {
        bail!("ubus reported no hostapd interfaces")
    }
    Ok(interfaces)
}

fn contains_tracked_client(output: &str, tracked: &HashSet<MacAddress>) -> Result<bool> {
    let response: UbusClients<'_> =
        serde_json::from_str(output).context("parsing ubus client JSON")?;
    for client in response.clients.keys() {
        let mac = client
            .parse::<MacAddress>()
            .map_err(|error| anyhow::anyhow!("ubus returned invalid client address: {error}"))?;
        if tracked.contains(&mac) {
            return Ok(true);
        }
    }
    Ok(false)
}

#[derive(Debug, Deserialize)]
struct UbusClients<'a> {
    #[serde(borrow)]
    clients: HashMap<&'a str, serde_json::Value>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn interfaces_contract_returns_available_hostapd_interfaces() -> anyhow::Result<()> {
        let mut runner = CommandRunner::default();
        runner.expect_run().returning(|_| {
            Ok(ByteString::from_static(include_str!(
                "../fixtures/ubus-hostapd-list.txt"
            )))
        });
        let interfaces = Ubus::new(runner).interfaces().await?;
        let names: Vec<&str> = interfaces.iter().map(AsRef::as_ref).collect();
        assert_eq!(names, ["ra0", "ra3", "rai0", "rax0"]);
        Ok(())
    }

    #[tokio::test]
    async fn interfaces_contract_rejects_a_response_without_hostapd_objects() {
        let mut runner = CommandRunner::default();
        runner
            .expect_run()
            .returning(|_| Ok(ByteString::from_static("network.wan\n")));
        assert!(Ubus::new(runner).interfaces().await.is_err());
    }

    #[tokio::test]
    async fn presence_contract_matches_a_configured_client() -> anyhow::Result<()> {
        let mut runner = CommandRunner::default();
        runner.expect_run().returning(|_| {
            Ok(ByteString::from_static(include_str!(
                "../fixtures/ubus-get-clients.json"
            )))
        });
        let tracked = HashSet::from([parse_mac("aa:bb:cc:dd:ee:01")?]);
        assert!(Ubus::new(runner).tracked_present("ra0", &tracked).await?);
        Ok(())
    }

    #[tokio::test]
    async fn presence_contract_reports_false_for_an_unconfigured_client() -> anyhow::Result<()> {
        let mut runner = CommandRunner::default();
        runner.expect_run().returning(|_| {
            Ok(ByteString::from_static(include_str!(
                "../fixtures/ubus-get-clients.json"
            )))
        });
        let tracked = HashSet::from([parse_mac("aa:bb:cc:dd:ee:ff")?]);
        assert!(!Ubus::new(runner).tracked_present("ra0", &tracked).await?);
        Ok(())
    }

    #[tokio::test]
    async fn presence_contract_rejects_malformed_response() {
        let mut runner = CommandRunner::default();
        runner
            .expect_run()
            .returning(|_| Ok(ByteString::from_static("{not-json}")));
        let tracked = HashSet::new();
        assert!(
            Ubus::new(runner)
                .tracked_present("ra0", &tracked)
                .await
                .is_err()
        );
    }

    #[tokio::test]
    async fn presence_contract_rejects_missing_clients_field() {
        let mut runner = CommandRunner::default();
        runner
            .expect_run()
            .returning(|_| Ok(ByteString::from_static(r#"{"freq":2422}"#)));
        assert!(
            Ubus::new(runner)
                .tracked_present("ra0", &HashSet::new())
                .await
                .is_err()
        );
    }

    #[tokio::test]
    async fn presence_contract_rejects_invalid_client_address() {
        let mut runner = CommandRunner::default();
        runner
            .expect_run()
            .returning(|_| Ok(ByteString::from_static(r#"{"clients":{"not-a-mac":{}}}"#)));
        assert!(
            Ubus::new(runner)
                .tracked_present("ra0", &HashSet::new())
                .await
                .is_err()
        );
    }

    #[tokio::test]
    async fn presence_contract_propagates_command_failure() {
        let mut runner = CommandRunner::default();
        runner
            .expect_run()
            .returning(|_| Err(anyhow::anyhow!("ubus unavailable")));
        assert!(
            Ubus::new(runner)
                .tracked_present("ra0", &HashSet::new())
                .await
                .is_err()
        );
    }

    fn parse_mac(value: &str) -> anyhow::Result<MacAddress> {
        value.parse::<MacAddress>().map_err(anyhow::Error::msg)
    }
}
