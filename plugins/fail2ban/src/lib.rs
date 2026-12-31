//! A port of [`Fail2BanBundle`](https://www.kimai.org/store/keleo-fail2ban-bundle.html).
//!
//! Writes the address of a client whose sign-in failed to `fail2ban.log` in
//! `LOG_DIR`. The program `Fail2Ban` reads this file and can block the address.

use std::fs::{self, OpenOptions};
use std::io::{self, Write as _};
use std::path::Path;
use std::sync::Arc;

use kimai_rs::error::throwable;
use kimai_rs::event_subscriber::listen;
use kimai_rs::plugin::{Metadata, Plugin};
use kimai_rs::services::Services;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use symfony_event_dispatcher::EventDispatcherInterface;
use symfony_http_foundation::request::Request;
use symfony_http_kernel::exception::Throwable;
use symfony_security_http::event::login_failure_event::LoginFailureEvent;

/// `LoginFailureEvent::class`.
const LOGIN_FAILURE: &str = "Symfony\\Component\\Security\\Http\\Event\\LoginFailureEvent";
const FILE: &str = "fail2ban.log";

/// The line that Monolog writes, without its end.
fn line(time: &str, address: &str) -> String {
    format!("[{time}] fail2ban.ERROR: {address} [] {{\"channel\":\"fail2ban\"}}")
}

/// Adds a line to the file. One call writes the whole line, so that the lines
/// of two requests do not mix.
fn write(directory: &Path, line: &str) -> io::Result<()> {
    fs::create_dir_all(directory)?;
    let path = directory.join(FILE);
    let mut file = OpenOptions::new().create(true).append(true).open(path)?;
    file.write_all(format!("{line}\n").as_bytes())
}

/// `onAuthenticationFailure($event)`.
fn log_address(services: &Services, event: &mut LoginFailureEvent) -> Result<(), Throwable> {
    let address = event
        .get_request()
        .with_mut(Request::get_client_ip)
        .map_err(throwable)?
        .map_or_default(|address| address.to_string_lossy().into_owned());
    let time = DateTimeImmutable::now().format("Y-m-d\\TH:i:s.uP");
    let directory = &services.config().log_dir;
    // The user gets the usual answer also when the file is not writable.
    if let Err(error) = write(directory, &line(&time, &address)) {
        let path = directory.join(FILE);
        eprintln!("Cannot write to {}: {error}", path.display());
    }
    Ok(())
}

/// The plugin.
pub struct Fail2Ban;

impl Plugin for Fail2Ban {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "Fail2BanBundle",
            name: "Fail2Ban",
            description: env!("CARGO_PKG_DESCRIPTION"),
            version: env!("CARGO_PKG_VERSION"),
            homepage: env!("CARGO_PKG_HOMEPAGE"),
        }
    }

    fn listeners(
        &self,
        services: &Arc<Services>,
        dispatcher: &dyn EventDispatcherInterface,
    ) -> Result<(), Throwable> {
        listen(services, dispatcher, LOGIN_FAILURE, 100, log_address)
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use rstest::rstest;

    use super::{FILE, line, write};

    /// A line of Kimai 2.78.0 with the PHP plugin.
    const RECORDED: &str = "[2026-12-31T11:47:37.289571+00:00] fail2ban.ERROR: 172.18.0.1 [] {\"channel\":\"fail2ban\"}";

    #[rstest]
    fn writes_the_line_of_monolog() {
        let line = line("2026-12-31T11:47:37.289571+00:00", "172.18.0.1");
        assert_eq!(line, RECORDED);
    }

    #[rstest]
    fn adds_lines_to_the_file() -> std::io::Result<()> {
        let directory = tempfile::tempdir()?;
        let logs = directory.path().join("log");
        write(&logs, "a")?;
        write(&logs, "b")?;
        assert_eq!(fs::read_to_string(logs.join(FILE))?, "a\nb\n");
        Ok(())
    }
}
