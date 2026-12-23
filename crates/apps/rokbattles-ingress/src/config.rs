//! Environment-driven configuration for the ingress service.

use std::env;

/// Runtime configuration loaded from environment variables.
#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub struct Config {
    /// Connection URI including the database used by ingress.
    pub mongo_uri: String,
    /// Required bearer token for relay uploads.
    pub relay_token: String,
}

/// Errors returned when required configuration is missing.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum ConfigError {
    #[error("missing required env var: {key}")]
    Missing { key: &'static str },
}

impl Config {
    /// Loads configuration from the environment; startup loads `.env` separately.
    pub fn from_env() -> Result<Self, ConfigError> {
        Self::from_lookup(|key| env::var(key).ok())
    }

    fn from_lookup<F>(lookup: F) -> Result<Self, ConfigError>
    where
        F: Fn(&str) -> Option<String>,
    {
        let mongo_uri = lookup("MONGODB_URI").ok_or(ConfigError::Missing { key: "MONGODB_URI" })?;
        let relay_token = lookup("RELAY_TOKEN")
            .filter(|value| !value.is_empty())
            .ok_or(ConfigError::Missing { key: "RELAY_TOKEN" })?;

        Ok(Self { mongo_uri, relay_token })
    }
}

#[cfg(test)]
mod tests {
    use rustc_hash::FxHashMap;

    use super::*;

    fn lookup(vars: FxHashMap<&'static str, &'static str>) -> impl Fn(&str) -> Option<String> {
        move |key| vars.get(key).map(|value| (*value).to_string())
    }

    #[test]
    fn uses_defaults_for_optional_values() {
        let cfg = Config::from_lookup(lookup(FxHashMap::from_iter([
            ("MONGODB_URI", "mongodb://localhost:27017/rokbattles"),
            ("RELAY_TOKEN", "secret"),
        ])))
        .expect("config");

        assert_eq!(
            cfg,
            Config {
                mongo_uri: "mongodb://localhost:27017/rokbattles".to_string(),
                relay_token: "secret".to_string(),
            }
        );
    }

    #[test]
    fn requires_mongo_uri() {
        let err = Config::from_lookup(lookup(FxHashMap::default())).expect_err("missing uri");
        assert_eq!(err, ConfigError::Missing { key: "MONGODB_URI" });
    }

    #[test]
    fn requires_relay_token() {
        let error = Config::from_lookup(lookup(FxHashMap::from_iter([(
            "MONGODB_URI",
            "mongodb://localhost:27017/rokbattles",
        )])))
        .expect_err("relay token should be required");

        assert_eq!(error, ConfigError::Missing { key: "RELAY_TOKEN" });
    }

    #[test]
    fn rejects_empty_relay_token() {
        let error = Config::from_lookup(lookup(FxHashMap::from_iter([
            ("MONGODB_URI", "mongodb://localhost:27017/rokbattles"),
            ("RELAY_TOKEN", ""),
        ])))
        .expect_err("relay token should not be empty");

        assert_eq!(error, ConfigError::Missing { key: "RELAY_TOKEN" });
    }
}
