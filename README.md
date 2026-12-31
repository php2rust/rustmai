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

**The port is not complete. Do not use it for real data.** The sign-in, the
timesheets with their export, the quick entry of a week, the calendar, the
dashboard, the reports, the customers, the projects, the activities, the tags,
the teams, the users, the system settings, the registration, the reset of a
password, the export, the invoices and the JSON API work. Each page that is not
ported yet answers with status 501. See [PLAN.md](PLAN.md).

## Run it

You need Rust, Docker (for the stylesheets and scripts), and a MySQL or MariaDB
database with the tables of Kimai 2.78.0. The port does not make the tables
yet: let Kimai 2.78.0 install the database first.

```sh
scripts/fetch-assets.sh
DATABASE_URL='mysql://user:password@127.0.0.1:3306/kimai' \
APP_SECRET='a long random text' \
cargo run
```

| Variable | Meaning | Default |
| --- | --- | --- |
| `DATABASE_URL` | the database, as for Kimai | necessary |
| `APP_SECRET` | the secret that signs cookies; use the value of Kimai to keep its remember-me cookies | necessary |
| `LISTEN_ADDR` | the address of the server | `127.0.0.1:8002` |
| `STATIC_DIR` | the directory of the logo and the built assets | `static` |
| `DATA_DIR` | the directory for the files that the program makes, such as the invoices (`var/data` in Kimai) | `var/data` |
| `INVOICE_DOCUMENT_DIR` | the directory for the uploaded Word and Excel documents (`var/invoices` in Kimai) | `var/invoices` |
| `MAILER_URL` | the mail server, such as `smtp://user:password@mail.example.com:587` | no mail goes out |
| `MAILER_FROM` | the address that sends the mails | empty; set it with `MAILER_URL` |
| `TRUSTED_HOSTS` | the names of this server, with `\|` between two; without it, nobody can ask for a new password, and the mails about an account have no links | empty |
| `TRUSTED_PROXIES` | the addresses of the proxies in front of this server, with a comma between two | empty |

## Check it

`cargo test` compares the port with answers that were recorded from Kimai.
[compare/README.md](compare/README.md) tells how to compare the pages with a
Kimai server that runs, and [MIGRATING.md](MIGRATING.md) how to port a page.

## Licence

GNU Affero General Public License, version 3 or later, as Kimai: see
[LICENSE](LICENSE) and [NOTICE](NOTICE). If you let users use a modified
version through a network, you must offer them its source code (section 13).
The theme templates come from the Tabler bundle (MIT, `licenses/`).
