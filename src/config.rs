//! The settings of the process, from its environment variables.

use std::env;
use std::net::SocketAddr;
use std::path::PathBuf;

/// The address when `LISTEN_ADDR` is not set.
const DEFAULT_LISTEN_ADDR: &str = "127.0.0.1:8002";
/// The directory when `STATIC_DIR` is not set.
const DEFAULT_STATIC_DIR: &str = "static";

/// The settings of the process.
#[derive(Clone)]
pub struct Config {
    /// `DATABASE_URL`, such as `mysql://user:password@127.0.0.1:3306/kimai`.
    pub database_url: String,
    /// `APP_SECRET`: it signs the remember-me cookies.
    pub secret: String,
    /// `LISTEN_ADDR`.
    pub listen_addr: SocketAddr,
    /// `STATIC_DIR`: the directory with the files that need no program.
    pub static_dir: PathBuf,
}

impl Config {
    /// Reads the environment.
    ///
    /// # Errors
    ///
    /// A required variable is not set, or an address is not valid.
    pub fn from_env() -> Result<Self, String> {
        let required = |name: &str| {
            env::var(name)
                .ok()
                .filter(|value| !value.is_empty())
                .ok_or_else(|| format!("the environment variable {name} is not set"))
        };
        let listen_addr = env::var("LISTEN_ADDR").unwrap_or_else(|_| DEFAULT_LISTEN_ADDR.into());
        Ok(Self {
            database_url: required("DATABASE_URL")?,
            secret: required("APP_SECRET")?,
            listen_addr: listen_addr
                .parse()
                .map_err(|_| format!("LISTEN_ADDR is not an address: {listen_addr}"))?,
            static_dir: env::var_os("STATIC_DIR")
                .map_or_else(|| DEFAULT_STATIC_DIR.into(), PathBuf::from),
        })
    }
}
