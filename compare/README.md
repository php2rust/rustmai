# Compare the port with Kimai

Rustmai is one of the [php2rust](https://php2rust.io) ports.

`sign_in.py` sends the same requests to a Kimai 2.78.0 server and to the port,
and compares the status, the headers and the body of each answer.

1. Start a MariaDB server and Kimai 2.78.0 (the image in
   `scripts/fetch-assets.sh`) with a test database and one administrator.
2. Start the port with the same `DATABASE_URL` and the same `APP_SECRET`.
3. Run the script:

   ```sh
   COMPARE_USER=... COMPARE_PASSWORD=... python3 compare/sign_in.py
   ```

`REFERENCE_URL` (default `http://127.0.0.1:8001`) and `PORT_URL` (default
`http://127.0.0.1:8002`) name the servers. The differences go to
`compare/out/`. Use only a test database: the script makes sessions and failed
sign-ins.

Each script changes its database, so two scripts must not use the same one. To
save time, make some copies of the reference and its database, start a port for
each, and give each pair other scenarios (`forms.py teams`, `forms.py tags`).

The script masks tokens, session ids, times, the address, the name of the
product and its icons. `VERSION_DIFFERENCES` lists the differences that come
from Symfony 8 (Kimai 2.78.0 uses Symfony 6.4).

## Pages of signed-in users

`signed_in.py` compares pages for several users with
[rust-anything](https://github.com/erkamyaman/rust-anything) 6.5.0 or later
(`cargo install rust-anything`). It records the answers of Kimai two times to
find what changes, starts the port and compares the status, the headers and
the body.

1. Make one user for each role in the database of the reference
   (`bin/console kimai:user:create`), and give each the preference
   `__wizards__` with the value `intro,profile`.
2. Build the port with `cargo build`, and set `DATABASE_URL` and `APP_SECRET`
   to the values of the reference.
3. Run the script, for all pages or for some paths:

   ```sh
   COMPARE_USERS=name:password,name:password python3 compare/signed_in.py /en/about
   ```

The report is
`compare/out/signed-in/rust/app-cases/replay-report.md`. The recordings
contain cookies of the test users, so do not commit them. `NORMALIZERS` in the
script lists each difference that is accepted, with its reason.

## The login with a code

`two_factor.py` compares the login with an authenticator app: the page of the
profile, right, wrong, old and used codes, the time limit and the limit for
wrong codes. It makes the codes itself, and it needs the variables of
`forms.py` (see below) and the users `worker`, `lead` and `boss`:

```sh
python3 compare/two_factor.py
```

Both servers keep the count of the wrong codes for five minutes. Delete
`compare/out/data/cache` and `var/cache/prod/pools` of Kimai before you run the
script a second time.

## The limit for unknown sessions

`limits.py` sends session ids that nobody has until each server refuses them,
and checks that the port still refuses them after a new start. It needs the
variables of `external.py`, takes about 90 seconds and clears the cache of
Kimai.

## The sign-in with LDAP

`ldap.py` starts both servers with each settings file in `ldap/`. It signs in
with users of the directory and of the database, and compares the answers and
the accounts. It needs an OpenLDAP server with `ldap/directory.ldif`, and it
clears the cache of Kimai, so use only a test installation. `external.py` names
the variables:

```sh
docker run -d --name ldap --network kimai osixia/openldap:1.5.0
docker exec -i ldap ldapadd -x -D cn=admin,dc=example,dc=org -w admin < compare/ldap/directory.ldif
LDAP_HOST=172.18.0.4 python3 compare/ldap.py
```

## The sign-in with SAML

`saml.py` is the identity provider. For each settings file in `saml/` it makes
new keys, signs and encrypts the messages with the library of Kimai, and sends
them to both servers. It compares the pages, the metadata, the accounts and the
sign-out. It needs the variables of `external.py`, and as `ldap.py` it clears
the cache of Kimai:

```sh
SHOW=1 python3 compare/saml.py plain strict fingerprint loose
```

With `SHOW` it prints where Kimai sends the user, so that you see which cases
reach a sign-in. `plain` takes about two minutes.

## Settings, teams and permissions

`scenarios.py` compares the lists for each file in `scenarios/`. A
file changes the database, and its first comment names the paths. The script
also stores, uses and removes a default search. Both servers must run on a
database with the data of `timesheets.sql`:

```sh
COMPARE_USERS=name:password,name:password \
DATABASE_SHELL='mariadb --host=... kimai' \
CLEAR_CACHE='rm -rf /path/to/kimai/var/cache/prod/pools' \
python3 compare/scenarios.py
```

`reset.sql` runs before and after each scenario. It deletes the teams, the
bookmarks and the permissions, so use only a test database.

## Forms

`forms.py` sends the timesheet forms to both servers for each file in `forms/`
and compares the answers, the next page and the rows of the database. It needs
the same database and the same variables as `scenarios.py`, and three users
with the names `worker` (role user), `lead` (role team lead) and `boss` (role
super administrator), with mail addresses such as `worker@example.test`. A file
`NAME.sql` changes the settings for the
submissions in `NAME.json`:

```sh
SHOW=1 python3 compare/forms.py basic rates
```

`{super_admin}` in an address is the number of this role in the database.

A submission that must not reach its form has the mark `denied`. The script
reports each other submission that ends at a closed page or at the sign-in
page: two equal refusals say nothing about the form.

## Mails

`mails.py` is a mail server for both programs. It compares the mails, the
pages and the database for each file in `mails/`: the registration, the reset
of a password, and the changes of an account. Nothing goes out. Its first
comment tells how to start the two servers. The cases of `no_hosts` need
servers without `TRUSTED_HOSTS`:

```sh
MAIL_SERVERS=172.18.0.1:1031,127.0.0.1:1032 python3 compare/mails.py
```

It accepts these differences: the logo, the name of the product, the id of a
form error (new in Symfony 8), and the HTML entities that Symfony 6.4 leaves in
the text of a mail.

## Exports

`exports.py` compares the files and the pages of the export for each file in
`exports/`, which also has the paths. It needs the same database and variables
as `scenarios.py`, and `pip install openpyxl` to read the workbooks:

```sh
python3 compare/exports.py default templates
```

## Invoices

`invoices.py` uploads documents that it makes itself, opens the preview of an
invoice for each template in `invoices.sql`, and stores, downloads and deletes
invoices. The documents have the names of all values. An invoice of an earlier
run can still be in the directory `invoices` of one server, so empty it on both
before the run. It needs the same
variables as `forms.py` and the programs that `exports.py` needs. It deletes
the uploaded documents of both servers. If it stops before its end, delete the
files of the last invoice in the directories of both servers:

```sh
python3 compare/invoices.py preview "create 961"
```

## API

`api.py` sends the requests of each file in `api/` to both servers, with a
session or with a token, and compares the answers and the rows of the database.
It needs the same database, variables and users as `forms.py`. The tokens are
made only for the comparison, and `reset.sql` deletes them:

```sh
SHOW=1 python3 compare/api.py access tokens
```

## Console commands

`console.py` runs the commands of `console.json` in Kimai and in the port. It
compares the output, the exit code, the files, the mails and the rows of the
database. The text at the start of the script names the variables. Give names
to run a part of the cases, so that three pairs of servers can share the work:

```sh
python3 compare/console.py export "user create"
```

## Updates of the database

`upgrade.py` lets Kimai make the tables of an older version, fills them with
the rows in `upgrade/`, and updates one copy with Kimai and one with the port.
It compares the definitions of the tables, all rows and the list of the
migrations. Run it on MariaDB and on MySQL, because some migrations have other
statements there. The user of the database must be allowed to make and delete
databases:

```sh
python3 compare/upgrade.py early late
```

## The example plugin

`plugin/ExampleBundle` and `../plugins/example` are the same plugin for the two
servers. It writes a row for each event, and it changes the menu, the buttons,
the settings and more, so that each script also compares what a plugin gets.

1. Copy `plugin/ExampleBundle` to `var/plugins/` of Kimai, clear its cache and
   run `bin/console kimai:bundle:example:install`.
2. Build the port with `cargo build -p example-plugin`, and start it with
   `PROGRAM=rustmai-with-example`.
3. Run the scripts with `EXAMPLE_PLUGIN=1`. The pages and the forms of the
   plugin itself are in `plugin/`:

   ```sh
   EXAMPLE_PLUGIN=1 python3 compare/scenarios.py ../plugin/pages ../plugin/settings ../plugin/fields ../plugin/calendar ../plugin/statistics ../plugin/working_times ../plugin/modes
   EXAMPLE_PLUGIN=1 python3 compare/forms.py ../plugin/forms ../plugin/fields ../plugin/records ../plugin/morning
   EXAMPLE_PLUGIN=1 python3 compare/api.py ../plugin/fields_api
   EXAMPLE_PLUGIN=1 python3 compare/exports.py ../plugin/fields_exports ../plugin/fields_print
   EXAMPLE_PLUGIN=1 python3 compare/invoices.py plugin
   ```

The case `another user` of `forms/quick_entry_stored` is different with the
plugin, for the reason in `../PLAN.md` ("Different in the quick entry").

## The other plugins

A plugin in `../plugins/NAME` has its cases in `../plugins/NAME/compare/`: `.sql`
files for `scenarios.py` (pages), and `.json` files for `forms.py` and `api.py`,
each perhaps with a `.sql` file of the same name. Copy the PHP plugin to
`var/plugins/` of Kimai, run its command for the installation, start the port
with `RUSTMAI_PLUGINS=NAME cargo run -p rustmai-plugins`, and name the cases from
the directory of the script:

```sh
python3 compare/forms.py ../../plugins/NAME/compare/forms
MORE_SETTINGS=plugins/invoice-format-fixation/compare/language.sql python3 compare/invoices.py preview
```

A plugin that sends messages to other servers, or that needs a session, has a
script of its own there, such as `../plugins/switch-user/compare/switch.py`. Its
first lines tell how to run it.

Some plugins do not run in Kimai 2.78 as they are.
`../plugins/CATALOG.md` tells what was changed for the comparison.

## Without a plugin

Delete the bundle and its two tables before you compare without the plugin.

## Many records

`large.sql` makes the data of a large company: 200 users, 500 customers, 2000
projects and 400000 records. `large.py --load` loads it in a scratch database
and compares the pages that the file names, with the time that each server
needs for a page. Nothing removes the data, so make the database again after
it. Use a release build of the program to compare the times.

## Any database

`crawl.py` needs no cases. It signs in, follows the links of the pages and the
entities of the API, and compares each answer. It sends no forms. So it can use
data that was not made for these scripts: the copy of a real database, or the
demo data of Kimai, which `bin/console kimai:reset:dev` of its source code
makes. It opens four pages of each kind, unless `PAGES_OF_A_KIND` has another
number.

    COMPARE_USERS=susan_super:password:en,anna_admin:password:de \
        python3 compare/crawl.py

Two differences are known with the demo data:

- The list of the records has the running record without the name of its
  activity or project in Kimai. Kimai loads this record before the list, and
  the loader of the list then marks its activity and project as loaded. The
  port shows the names.
- The amounts in IDR have two decimals with ICU 76, which the image of Kimai
  has, and none with ICU 78, which the port follows.
