use std::{fmt, str::FromStr};

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct MacAddress([u8; 6]);

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ParseMacAddressError {
    InvalidLength { found: usize },
    MissingSeparator { index: usize },
    InvalidHex { index: usize, byte: u8 },
}

impl MacAddress {
    pub fn parse(value: &str) -> Result<Self, ParseMacAddressError> {
        let bytes = value.as_bytes();
        if bytes.len() != 17 {
            return Err(ParseMacAddressError::InvalidLength { found: bytes.len() });
        }

        for index in [2, 5, 8, 11, 14] {
            if bytes[index] != b':' {
                return Err(ParseMacAddressError::MissingSeparator { index });
            }
        }

        let mut octets = [0_u8; 6];
        for (octet, start) in octets.iter_mut().zip([0, 3, 6, 9, 12, 15]) {
            let high = hex_digit(bytes[start], start)?;
            let low = hex_digit(bytes[start + 1], start + 1)?;
            *octet = (high << 4) | low;
        }

        Ok(Self(octets))
    }
}

fn hex_digit(byte: u8, index: usize) -> Result<u8, ParseMacAddressError> {
    match byte {
        b'0'..=b'9' => Ok(byte - b'0'),
        b'a'..=b'f' => Ok(byte - b'a' + 10),
        b'A'..=b'F' => Ok(byte - b'A' + 10),
        byte => Err(ParseMacAddressError::InvalidHex { index, byte }),
    }
}

impl FromStr for MacAddress {
    type Err = ParseMacAddressError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Self::parse(value)
    }
}

impl fmt::Display for ParseMacAddressError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidLength { found } => write!(
                formatter,
                "MAC address must contain exactly 17 characters, found {found}"
            ),
            Self::MissingSeparator { index } => {
                write!(formatter, "MAC address is missing ':' at byte {index}")
            }
            Self::InvalidHex { index, byte } => {
                write!(
                    formatter,
                    "invalid hexadecimal byte {byte:#04x} at position {index}"
                )
            }
        }
    }
}

impl std::error::Error for ParseMacAddressError {}

impl fmt::Display for MacAddress {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "{:02x}:{:02x}:{:02x}:{:02x}:{:02x}:{:02x}",
            self.0[0], self.0[1], self.0[2], self.0[3], self.0[4], self.0[5]
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_formats_a_mac_address() -> anyhow::Result<()> {
        let address = MacAddress::parse("AA:bb:01:02:03:ff")?;
        assert_eq!(address.to_string(), "aa:bb:01:02:03:ff");
        Ok(())
    }

    #[test]
    fn rejects_wrong_octet_count() {
        assert!(matches!(
            MacAddress::parse("aa:bb:cc"),
            Err(ParseMacAddressError::InvalidLength { found: 8 })
        ));
        assert!(MacAddress::parse("aa:bb:cc:dd:ee:ff:00").is_err());
    }

    #[test]
    fn rejects_invalid_octets_and_widths() {
        assert!(MacAddress::parse("aa:bb:cc:dd:ee:gg").is_err());
        assert!(MacAddress::parse("aa::cc:dd:ee:ff").is_err());
        assert!(MacAddress::parse("aa:bbb:cc:dd:ee:ff").is_err());
        assert!(MacAddress::parse(" aa:bb:cc:dd:ee:ff").is_err());
    }
}
