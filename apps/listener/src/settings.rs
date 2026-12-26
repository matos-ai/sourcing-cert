use std::{num::NonZeroU32, str::FromStr};

use clap::Parser;

use sourcing_cert_core::domain::watch::{Pattern, Tld};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct List<T>(pub Vec<T>);

impl<T: FromStr> FromStr for List<T> {
    type Err = T::Err;

    fn from_str(raw: &str) -> Result<Self, Self::Err> {
        raw.split(',')
            .map(str::trim)
            .filter(|item| !item.is_empty())
            .map(str::parse)
            .collect::<Result<_, _>>()
            .map(Self)
    }
}

#[derive(Parser)]
#[command(
    version,
    about = "Keeps the domains whose certificates name a watched host"
)]
pub struct Settings {
    #[arg(
        help = "Host names to keep, separated by commas, such as `iam.*,auth.*`",
        long,
        env = "PATTERNS"
    )]
    pub patterns: List<Pattern>,
    #[arg(
        help = "Extensions to keep, separated by commas, such as `fr`; every extension when empty",
        long,
        env = "TLDS",
        default_value = ""
    )]
    pub tlds: List<Tld>,
    #[arg(
        help = "Certificate logs to read, by name, separated by commas, such as `willow`",
        long,
        env = "LOGS"
    )]
    pub logs: List<String>,
    #[arg(
        help = "Postgres database of this deployment",
        long,
        env = "DATABASE_URL",
        hide_env_values = true
    )]
    pub database_url: String,
    #[arg(
        help = "Webhook address of the Matos source that receives the domains; nothing is sent when empty",
        long,
        env = "MATOS_URL",
        hide_env_values = true,
        default_value = ""
    )]
    pub matos_url: String,
    #[arg(
        help = "Domains sent to Matos per day at most, latest first (UTC)",
        long,
        env = "MAX_PER_DAY",
        default_value = "50"
    )]
    pub max_per_day: NonZeroU32,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_list_skips_blanks_and_reports_a_bad_item() {
        let logs: List<String> = "willow, sycamore,".parse().unwrap();

        assert_eq!(logs.0, ["willow", "sycamore"]);
        assert_eq!("".parse::<List<Tld>>().unwrap().0, []);
        assert!("iam.*,https://x".parse::<List<Pattern>>().is_err());
    }
}
