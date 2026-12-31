<a href="https://php2rust.io"><img src="https://raw.githubusercontent.com/php2rust/.github/main/php2rust.svg" alt="php2rust — PHP to Rust" width="360" height="88"></a>

[Website](https://php2rust.io) · [All projects](https://github.com/php2rust)

_php2rust is an independent project. It is not affiliated with, or endorsed by, the authors of the original PHP software._

# Rustmai

An independent port to Rust of the time-tracking application
[Kimai](https://github.com/kimai/kimai), version 2.78.0. It runs on the
[php2rust](https://php2rust.io) ports of Symfony, Doctrine and Twig
([source code](https://github.com/php2rust)).

**This project is based on Kimai. It is not affiliated with, or endorsed by,
the Kimai project.** "Kimai" is a registered trademark of its owner. This port
has a name and a logo of its own, and it contains no code of paid plugins.

The pages of Kimai, its JSON API, its console commands and the installation of
its database are ported. [PLAN.md](PLAN.md) lists what is left out. A plugin in
PHP cannot run here, but [PLUGINS.md](PLUGINS.md) tells how to write one in
Rust. **Nobody uses this port for real
data yet. Make a copy of your database before you try it.**

## Run it

You need Rust, Docker (for the stylesheets and scripts), and a MySQL or MariaDB
server.

```sh
scripts/fetch-assets.sh
export DATABASE_URL='mysql://user:password@127.0.0.1:3306/kimai'
export APP_SECRET='a long random text'
cargo run -- kimai:install
cargo run -- kimai:user:create admin admin@example.com ROLE_SUPER_ADMIN
cargo run
```

`kimai:install` makes the database and its tables. It also updates the database
of an older version of Kimai to the tables of version 2.78.0.

| Variable | Meaning | Default |
| --- | --- | --- |
| `DATABASE_URL` | the database, as for Kimai | necessary |
| `APP_SECRET` | the secret that signs cookies; use the value of Kimai to keep its remember-me cookies | necessary |
| `LISTEN_ADDR` | the address of the server | `127.0.0.1:8002` |
| `STATIC_DIR` | the directory of the logo and the built assets | `static` |
| `DATA_DIR` | the directory for the files that the program makes, such as the invoices (`var/data` in Kimai) and the counts for the limits of the sign-in | `var/data` |
| `LOG_DIR` | the directory for the log files of plugins (`var/log` in Kimai) | `var/log` |
| `INVOICE_DOCUMENT_DIR` | the directory for the uploaded Word and Excel documents (`var/invoices` in Kimai) | `var/invoices` |
| `MAILER_URL` | the mail server, such as `smtp://user:password@mail.example.com:587` | no mail goes out |
| `MAILER_FROM` | the address that sends the mails | empty; set it with `MAILER_URL` |
| `TRUSTED_HOSTS` | the names of this server, with `\|` between two; without it, nobody can ask for a new password, and the mails about an account have no links | empty |
| `TRUSTED_PROXIES` | the addresses of the proxies in front of this server, with a comma between two; `REMOTE_ADDR` is the address of each request, for a server that only a proxy can reach | empty |
| `SETTINGS_FILE` | a YAML file with the settings of the installation (`config/packages/local.yaml` in Kimai): LDAP, SAML, permissions, rules for rates and rounding | none |
| `DEFAULT_URI` | the address of the server, for the links that a console command makes | `http://localhost` |

## Settings file

`SETTINGS_FILE` has the form of `config/packages/local.yaml` in Kimai, and a
wrong setting stops the program at the start with the message of Kimai. A value
can come from the environment, as in Symfony: `password: '%env(LDAP_PASSWORD)%'`.
Only the part `kimai` counts. The program ignores the other parts, which
configure bundles of Symfony, with a warning.

The settings for the sign-in with [LDAP](https://www.kimai.org/documentation/ldap.html)
are those of Kimai:

```yaml
kimai:
    ldap:
        activate: true
        connection:
            host: ldap.example.com
            useSsl: true
            username: cn=reader,dc=example,dc=com
            password: '%env(LDAP_PASSWORD)%'
        user:
            baseDn: ou=people,dc=example,dc=com
            attributes:
                - { ldap_attr: mail, user_method: setEmail }
```

The settings for the sign-in with [SAML](https://www.kimai.org/documentation/saml.html)
are also those of Kimai, below `kimai: saml:`. The identity provider gets the
metadata from `/auth/saml/metadata`. Each message is valid one time, and
`DATA_DIR/saml` has the ids of the messages that were used.

If you start more than one process, they must share `DATA_DIR`.

## Console commands

Without an argument the program starts the server. With an argument it executes
a command and ends. The commands have the names, the arguments and the output
of Kimai: `cargo run -- list` shows them all, and `cargo run -- help
kimai:invoice:create` shows the options of one command.

## Check it

`cargo test` compares the port with answers that were recorded from Kimai.
[compare/README.md](compare/README.md) tells how to compare the pages with a
Kimai server that runs, and [MIGRATING.md](MIGRATING.md) how to port a page.

## Licence

GNU Affero General Public License, version 3 or later, as Kimai: see
[LICENSE](LICENSE) and [NOTICE](NOTICE). If you let users use a modified
version through a network, you must offer them its source code (section 13).
The theme templates come from the Tabler bundle (MIT, `licenses/`).
