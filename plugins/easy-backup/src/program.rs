//! `execute($cmd)` of `Service/EasyBackupService.php`: the programs of the
//! database.
//!
//! The original writes one text for the shell and marks all special letters
//! in it, also the `<` of the usual command, so its restore never reads the
//! file. Here no shell sees the command: the words of the setting are the
//! arguments, and only a `<` between them has a meaning.

use std::fs::File;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use percent_encoding::percent_decode_str;
use url::Url;

/// Why there is no backup: a text for the user.
pub(crate) type Failure = String;

/// The schemes for which the setting has a program.
const SCHEMES: [&str; 2] = ["mysql", "mysqli"];

/// The database of the program.
pub(crate) struct Database(Url);

impl Database {
    pub(crate) fn new(address: &str) -> Result<Self, Failure> {
        let address = Url::parse(address).map_err(|error| error.to_string())?;
        Ok(Self(address))
    }

    pub(crate) fn scheme(&self) -> &str {
        self.0.scheme()
    }

    pub(crate) fn has_program(&self) -> bool {
        SCHEMES.contains(&self.scheme())
    }

    /// The values for the names in a command.
    fn values(&self) -> [(&'static str, Option<String>); 5] {
        let decoded = |text: &str| Some(percent_decode_str(text).decode_utf8_lossy().into_owned());
        [
            ("{user}", decoded(self.0.username())),
            ("{password}", decoded(self.0.password().unwrap_or_default())),
            ("{host}", decoded(self.0.host_str().unwrap_or_default())),
            ("{port}", self.0.port().map(|port| port.to_string())),
            ("{database}", decoded(self.0.path().trim_matches('/'))),
        ]
    }
}

/// A command of the settings.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Program {
    words: Vec<String>,
    /// The file that the program reads.
    input: Option<PathBuf>,
}

/// The words of a command.
fn split(command: &str) -> Result<Vec<String>, Failure> {
    let words = shlex::split(command).filter(|words| !words.is_empty());
    words.ok_or_else(|| format!("The command is not valid: {command}"))
}

impl Program {
    /// The command for this database and this file.
    pub(crate) fn new(command: &str, database: &Database, file: &Path) -> Result<Self, Failure> {
        let values = database.values();
        let file = file.to_string_lossy();
        let mut words = Vec::new();
        for word in split(command)? {
            let is_missing =
                |(name, value): &(&str, Option<String>)| value.is_none() && word.contains(name);
            // The usual port needs no argument.
            if values.iter().any(is_missing) {
                continue;
            }
            let word = values.iter().fold(word, |word, (name, value)| {
                word.replace(name, value.as_deref().unwrap_or_default())
            });
            words.push(word.replace("{sql_file}", &file));
        }
        let mut input = None;
        if let Some(place) = words.iter().position(|word| word == "<") {
            words.remove(place);
            if place < words.len() {
                input = Some(PathBuf::from(words.remove(place)));
            }
        }
        Ok(Self { words, input })
    }

    /// The first word of a command, which tells its version.
    pub(crate) fn version(command: &str) -> Result<Self, Failure> {
        let mut words = split(command)?;
        words.truncate(1);
        words.push("--version".to_owned());
        Ok(Self { words, input: None })
    }

    /// The command as a text.
    pub(crate) fn text(&self) -> String {
        self.words.join(" ")
    }

    /// Runs the program. Its texts go to `output`, or into the memory.
    pub(crate) fn run(&self, output: Option<File>) -> Result<Output, Failure> {
        let (name, arguments) = self.words.split_first().ok_or("The command is empty")?;
        let error = |error: std::io::Error| format!("{name}: {error}");
        let input = self.input.as_ref().map(File::open).transpose();
        let input = input.map_err(error)?;
        Command::new(name)
            .args(arguments)
            .stdin(input.map_or_else(Stdio::null, Stdio::from))
            .stdout(output.map_or_else(Stdio::piped, Stdio::from))
            .stderr(Stdio::piped())
            .output()
            .map_err(error)
    }
}

/// What a program reports, without the warning that each call gives.
pub(crate) fn reported(output: &Output) -> String {
    let text = String::from_utf8_lossy(&output.stderr);
    let is_known = |line: &str| {
        line.contains("Using a password on the command line interface can be insecure")
    };
    let lines = text.lines().filter(|line| !is_known(line));
    lines.collect::<Vec<_>>().join("\n").trim().to_owned()
}

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use super::*;

    const ADDRESS: &str = "mysql://us%40er:p%20w'$x@db.example:3307/kimai?charset=utf8";

    #[rstest]
    #[case::values("dump --user={user} -p{password}", &["dump", "--user=us@er", "-pp w'$x"])]
    #[case::address("dump --host={host} --port={port} {database}", &["dump", "--host=db.example", "--port=3307", "kimai"])]
    #[case::quotes("'my dump' \"a b\"", &["my dump", "a b"])]
    #[case::no_shell("dump ; rm -rf $HOME", &["dump", ";", "rm", "-rf", "$HOME"])]
    fn splits_a_command(#[case] command: &str, #[case] words: &[&str]) {
        let database = Database::new(ADDRESS).unwrap();
        let program = Program::new(command, &database, Path::new("dump.sql")).unwrap();
        assert_eq!(program.words, words);
    }

    #[test]
    fn leaves_out_the_usual_port() {
        let database = Database::new("mysql://user@db/kimai").unwrap();
        let program = Program::new("dump --port={port} {database}", &database, Path::new(""));
        assert_eq!(program.unwrap().words, ["dump", "kimai"]);
    }

    #[test]
    fn reads_the_file_after_the_sign() {
        let database = Database::new(ADDRESS).unwrap();
        let file = Path::new("/a b/dump.sql");
        let program = Program::new("sql {database} < {sql_file}", &database, file).unwrap();
        assert_eq!(
            program,
            Program {
                words: vec!["sql".to_owned(), "kimai".to_owned()],
                input: Some(file.to_owned())
            }
        );
    }
}
