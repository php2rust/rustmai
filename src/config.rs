//! The settings of the process, from its environment variables.

use std::env;
use std::net::SocketAddr;
use std::path::PathBuf;

use symfony_routing::request_context::RequestContext;

use crate::trusted_hosts;

/// The host of an address that nobody set.
const LOCAL_HOST: &str = "localhost";

/// The address when `LISTEN_ADDR` is not set.
const DEFAULT_LISTEN_ADDR: &str = "127.0.0.1:8002";
/// The directory when `STATIC_DIR` is not set.
const DEFAULT_STATIC_DIR: &str = "static";
/// The directory when `DATA_DIR` is not set.
const DEFAULT_DATA_DIR: &str = "var/data";
/// The directory when `LOG_DIR` is not set.
const DEFAULT_LOG_DIR: &str = "var/log";
/// The directory when `INVOICE_DOCUMENT_DIR` is not set.
const DEFAULT_INVOICE_DOCUMENT_DIR: &str = "var/invoices";

/// The transport that sends nothing.
const DEFAULT_MAILER_URL: &str = "null://null";

/// The settings of the process.
#[derive(Clone)]
pub struct Config {
    /// `DATABASE_URL`, such as `mysql://user:password@127.0.0.1:3306/kimai`.
    pub database_url: String,
    /// `APP_SECRET`: it signs the remember-me cookies.
    pub secret: String,
    /// `MAILER_URL`, such as `smtp://user:password@mail.example.com:587`.
    /// Without it, no mail goes out.
    pub mailer_url: String,
    /// `MAILER_FROM`: the address that sends the mails.
    pub mailer_from: String,
    /// `TRUSTED_HOSTS`: the names of this server. A mail has links only when
    /// they are known.
    pub trusted_hosts: String,
    /// `DEFAULT_URI`: the address of this server for a console command, which
    /// has no request.
    pub default_uri: Option<String>,
    /// `TRUSTED_PROXIES`: the addresses of the proxies in front of this
    /// server, with a comma between two.
    pub trusted_proxies: Vec<String>,
    /// `LISTEN_ADDR`.
    pub listen_addr: SocketAddr,
    /// `DATA_DIR`: the directory for the files that this program makes, such
    /// as the invoices.
    pub data_dir: PathBuf,
    /// `LOG_DIR`: the directory for the log files of plugins.
    pub log_dir: PathBuf,
    /// `INVOICE_DOCUMENT_DIR`: the directory with the uploaded documents, from
    /// which the invoices are made.
    pub invoice_document_dir: PathBuf,
    /// `STATIC_DIR`: the directory with the files that need no program.
    pub static_dir: PathBuf,
    /// `SETTINGS_FILE`: the file with the settings of the installation, as
    /// `config/packages/local.yaml` of Kimai.
    pub settings_file: Option<PathBuf>,
}

impl Config {
    /// A mail server is set.
    pub fn has_mailer(&self) -> bool {
        !self.mailer_url.starts_with("null://")
    }

    /// A mail can have links: a request has a trusted name of this server, or
    /// a console command knows its address.
    pub fn has_known_host(&self) -> bool {
        let Some(uri) = &self.default_uri else {
            return !self.trusted_hosts.is_empty();
        };
        let context =
            RequestContext::from_uri(uri.as_bytes(), LOCAL_HOST.as_bytes(), b"http", 80, 443);
        context.host().as_bytes() != LOCAL_HOST.as_bytes()
    }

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
        let optional = |name: &str| env::var(name).unwrap_or_default().trim().to_owned();
        let directory = |name: &str, default: &str| {
            env::var_os(name).map_or_else(|| default.into(), PathBuf::from)
        };
        let mailer_url = optional("MAILER_URL");
        let listen_addr = env::var("LISTEN_ADDR").unwrap_or_else(|_| DEFAULT_LISTEN_ADDR.into());
        Ok(Self {
            database_url: required("DATABASE_URL")?,
            secret: required("APP_SECRET")?,
            mailer_url: if mailer_url.is_empty() {
                DEFAULT_MAILER_URL.to_owned()
            } else {
                mailer_url
            },
            mailer_from: optional("MAILER_FROM"),
            trusted_hosts: trusted_hosts::pattern(&optional("TRUSTED_HOSTS")),
            default_uri: None,
            trusted_proxies: optional("TRUSTED_PROXIES")
                .split(',')
                .map(|proxy| proxy.trim().to_owned())
                .filter(|proxy| !proxy.is_empty())
                .collect(),
            listen_addr: listen_addr
                .parse()
                .map_err(|_| format!("LISTEN_ADDR is not an address: {listen_addr}"))?,
            data_dir: directory("DATA_DIR", DEFAULT_DATA_DIR),
            log_dir: directory("LOG_DIR", DEFAULT_LOG_DIR),
            invoice_document_dir: directory("INVOICE_DOCUMENT_DIR", DEFAULT_INVOICE_DOCUMENT_DIR),
            static_dir: directory("STATIC_DIR", DEFAULT_STATIC_DIR),
            settings_file: env::var_os("SETTINGS_FILE")
                .filter(|file| !file.is_empty())
                .map(PathBuf::from),
        })
    }
}
