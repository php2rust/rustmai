# Plan

Goal: a Rust application that behaves as Kimai 2.78.0 (commit 5e6ba8db) with
the same database. The work also tests the php2rust ports: a defect of a port
is corrected in the repository of that port, not here.

## Phases

1. **Sign-in: done.** Routes, locales, settings, users, sessions, login form,
   remember-me cookie, throttling, logout, wizard redirect, error pages.
2. **Timesheet pages: done.** The page layout, the
   menu, the permissions of the roles, the About page, and the list of the user's own
   times with its search form, stored search, columns, pages and buttons, and
   the forms to create, edit and duplicate a record, the start, the stop and
   the deletion, the actions for selected rows, and the export as a CSV file,
   an XLSX file and a page to print, also with stored templates.
3. **Customers, projects, activities, tags and teams: done.** The list of the
   customers with its search form, stored search, columns, pages, buttons and
   the rules for teams; the forms to create, edit and delete a customer and to
   select its teams; the page of a customer with its budgets, projects, teams,
   comments and rates; the form for a new team of a customer; the export of
   the list; the same pages for the projects, with their activities on the page
   of a project, and their copy; the same pages for the activities, which have
   no comments; the list, the forms and the actions for selected rows of the
   tags; the list of the teams, the forms to create, copy and edit a team, and
   its access to customers and projects.
4. Dashboard, calendar, quick entry and reports (done): the calendar with its
   settings, the calendar of another user, and the records to drag; the quick
   entry of the times of a week; the dashboard with its boxes; the
   reports about the work of a user and of all users in a week, a month and a
   year; the reports about the budgets, the months and the details of the
   projects, about projects without new work, and about the projects of the
   customers in a month; the Excel files of the reports.
5. **Users, profiles, permissions and system settings: done.** The page of the
   permissions with its roles; the list of the users with its Excel file, new
   users and the deletion of a user; the page of a user with the statistics,
   and the forms for the account, the password, the roles, the teams, the
   settings, the access tokens with their QR code, the two-factor login and
   the contract; the working times of a year; the system settings; the list of
   the locales; the first steps of a new user.
6. **The other pages: done.** The times of all users with their forms, actions
   and export; the favourite records; the saved columns of a table; the
   registration of new users; the reset of a forgotten password with a login
   link; the mails about the changes of an account; the page of the plugins;
   the state of the system.
7. **The JSON API: done.** Clients list, read, create, change and delete time records,
   customers, projects, activities, teams, tags and users, with their rates,
   comments, own fields and preferences, and read the state and the settings.
8. **Invoices and exports: done.** The export of the time records with its
   preview and its templates, also as a PDF file; the invoices with their
   search, preview, calculators, numbers, templates and states, their files as
   HTML, PDF, Word and Excel, the upload of own documents, the export of the
   list, and their part of the API.
9. **Console commands and database migrations: done.** The installation of the
   database and the update of an older one, with the 83 migrations of Kimai,
   on MariaDB and on MySQL; the commands for users, their roles and passwords,
   invoices, exports, the test mail, running records, plugins and the version.

## Decisions

- Kimai uses Symfony 6.4 and Doctrine ORM 2. The ported packages follow
  Symfony 8 and ORM 3. A difference that comes from the version is accepted
  and listed in the comparison script.
- Templates, translations and routes are files of Kimai. The build compiles
  the templates to Rust.
- A route that is not ported answers with status 501, never with a page that
  only looks correct.
- The queries of the lists and the voters have the rules of the teams.
- PHP plugins of Kimai cannot run here. The templates keep each event that
  Kimai sends (`ThemeEvent` and others), so that a plugin has a place to be
  ported to.
- One application state for the process, one service container for a request.

## Not ported in phase 1

- The limit for unknown session ids (250 each hour) and trusted proxies.

## Not ported in the timesheet list

- The own fields of plugins (meta fields) as columns.
- The queries of `TimesheetLoader` that load the teams of all projects before
  the list needs them. The answers are the same, with more queries for a user
  who does not see all data.
- The routes behind the dialog with the columns (`bookmark_*`). The page uses
  stored columns.

## Not ported in the timesheet forms

- The own fields of plugins (`metaFields`, and `updateMeta` of the form for
  many records). The form keeps the place for them.
- The options of `DatePickerType`, `TimePickerType` and `DurationType` that
  only other forms use.

## Not ported in the export

- The columns with the own fields of plugins.
- The records of an export are all in the memory, as in Kimai.
- An XLSX file has the same cells, formulas, formats and widths, but not the
  same bytes. The cells with sums also have their result, for programs that do
  not calculate them.

## Different in the PDF files

Kimai makes them from HTML with mPDF, and the port with `fulgur`. The texts,
the paper, the headers and the footers are the same. The lines of a text and
the pages can end at another place.

- mPDF brings its own fonts. The port takes the fonts of the computer, so
  install the DejaVu fonts, and a font with the letters of each language. mPDF
  prints boxes for Japanese texts, and the port prints the letters.
- The files do not obey PDF/A, and there is no watermark.
- An image must be in the HTML as `data:`. The port never opens an address or
  a file that a template names.
- `fulgur` 0.46 can lose a line of a text at the end of a page, if a line has
  no whole number of pixels, so `src/pdf` gives long texts such a height. It
  finds only the texts of an element: a long text beside a table or a
  paragraph in the same element is not corrected.
- The program keeps only the first letter of a sign that joins letters (`fl`,
  and some Arabic letters) for a search in the file. The picture is correct.

## Not ported in the invoices

- Twig files of users. The build compiles the templates, so a file that comes
  later cannot be one. Kimai also refuses them, unless `upload_twig` is on. A
  project that needs its own template puts it in
  `templates/app/invoice/renderer` and in `src/invoice/document.rs`.
- OpenDocument files (`.ods`).
- The calculators, number generators and values that plugins add. The traits
  `Calculator` and `NumberGenerator` have the place for them.

## Different in the invoices

- The calculators with two ids for a line join them in Kimai without a
  separator, so the records of project 1 and activity 12 can be in the line of
  project 11 and activity 2. Here they are in two lines.
- A pattern for the number that gives only negative numbers (`-{c}`) shows an
  error. Kimai searches without an end, until the server stops it.
- A number with letters such as `Å` works. In Kimai, the browser gets an error
  in place of the file.
- The copy of a template has its own custom fields.
- A name of an unknown value in the row of a Word document stays as it is.
  Kimai adds the number of the line to it.

## Different in the texts with Markdown

`comrak` makes the HTML in place of Parsedown, with the changes that Kimai
makes to Parsedown: an image is only a link, and HTML stays text.

- The full Markdown needs a space after the `#` of a title.
- A link to a script has an empty address. Kimai changes the `:` in it.

## Different in the list of the customers

- An empty `visibility` in the URL (`?visibility=`) shows the visible
  customers. Kimai answers with status 500, because `setVisibility()` refuses
  `null`. The search form never sends this value.

## Not ported in the export of the customers

- The columns with the own fields of plugins. `export::entity::Table` takes
  its columns as an argument, so they have a place.
- A text such as `#N/A` is a text. Kimai writes it as the error of a formula.

## Not ported in the forms of a customer

- The own fields of plugins (`metaFields`). The forms keep the place for them.

## Not ported in the pages of a project or an activity

- The own fields of plugins, and the boxes and attachments that plugins add.

## Different in the form of a project

- An empty name gives the message of the validator. Kimai answers with status
  500, because `setName()` refuses `null`.
- A project whose dates have another time zone than the user keeps the rule of
  Kimai: the form shows the day in the time zone of the user, and a stored
  form changes the time zone and possibly the day. This is a defect of Kimai
  that the port copies, so that both can use one database.

## Different in the form of a team

- When the database refuses a change with which the user leaves the own team,
  the page with the error still offers the customers and projects of this team.
  Kimai offers those of the other teams, because the user in its memory has
  left the team already. Nothing is stored in either program.

## Not ported in the page of a customer

- The boxes and the attachments that plugins add.

## Not ported in the calendar

- The calendars of Google (`calendar.google` in the configuration file) and
  the events that plugins add. `src/calendar.rs` has the place for both.

## Not ported in the quick entry

- The own fields of plugins (`metaFields` of the rows). The rows keep the
  place for them.

## Different in the quick entry

- An address with an empty `date` and an empty `user` (`?date=&user=`) shows
  the current week. Kimai answers with status 500. The page never makes this
  address.

## Not ported in the dashboard

- The boxes, the usual boxes and the amounts that plugins add. `widgets()` in
  `src/widget/mod.rs`, `selected()` in `src/widget/dashboard.rs` and
  `Measure::value` in `src/widget/counter.rs` are the places for them.

## Not ported in the reports

- The reports that plugins add, and their changes to the queries. `src/reporting/mod.rs`
  and `query()` in `src/repository/statistic.rs` are the places for them.
- The changes of plugins to the budgets of projects
  (`ProjectBudgetStatisticEvent`). `src/reporting/project.rs` is the place for
  them.

## Different in the reports

- A name that starts with `=` is a text in the Excel file. Kimai writes it as a
  formula, which a spreadsheet program then calculates.
- An address with an empty `date`, `lastChange` or `sumType` (`?date=`) shows
  the report with the usual value. Kimai answers with status 500. The pages
  never make these addresses.

## Different in the actions for many users

- Kimai compares the users of the form by their display names, so it removes
  one of two users with the same name. The port compares their ids.

## Different in the pages of the system

- The page about the state of the system shows the settings and the packages of
  this program in place of those of PHP. The log goes to the standard output,
  so the page has no log file, and the address that deletes it answers with
  status 404. The program does not look for a new version of Kimai.
- The page of the plugins does not load the list of plugins that one can buy,
  because they are for PHP. A plugin that is ported to Rust belongs in
  `src/plugin.rs`.

## Not ported in the mails

- The logo in the mails, which belongs to Kimai.
- The events before a mail goes out (`EmailSelfRegistrationEvent`,
  `EmailPasswordResetEvent` and others), which only plugins use.
- The special value `REMOTE_ADDR` in `TRUSTED_PROXIES`.

## Different in the sign-in with SAML

- The program reads the user only from the text that a signature protects.
  php-saml checks the signature and then reads the message again.
- It checks the signature of a message before it decrypts a part of it, also
  without the setting `strict`.
- The log has one text for each wrong signature. php-saml tells which part is
  wrong. The setting `debug` has no effect.
- The name of the user can be missing in a message (`wantNameId: false`), but
  with `wantXMLValidation` such a message does not obey the schema. This is a
  defect of the crate `uppsala` for a `choice` whose parts start with the same
  element.
- php-saml refuses a signed assertion after its encryption when it has an
  encrypted name with spaces between the elements. The port accepts it.
- The ids of the messages that were used are files in `DATA_DIR/saml`.
- The `X-Forwarded-*` headers count only if they come from an address in
  `TRUSTED_PROXIES`.

## Different in the login links and the limits

- The port counts the uses of a login link, and the requests for a new
  password, in the memory of the process. A new start sets them to zero. With
  more than one process, each has its own count.

## Not ported in the console

- `kimai:reload`, because the program has no cache on the disk.
- `kimai:reset:dev`, `kimai:reset:test`, `kimai:reset:locales` and
  `kimai:translations`, which are for the developers of Kimai.
- The options of `kimai:plugins` that install packages of PHP plugins, and the
  installer of a bundle.
- The way back of a migration (`down()`). Kimai does not use it for an update.

## Different in the console

- The installation makes no `var/` directory and clears no cache.
- Symfony 8 has other options for each command than Symfony 6.4, such as
  `--silent`. `--env`, `--no-debug` and `--profile` do not exist here.

## Not ported in the API

- The old tokens (`X-AUTH-USER` and `X-AUTH-TOKEN`), which Kimai removes in a
  later version. Such a request gets the answer for a wrong token.
- The own fields that a plugin defines. `PATCH /api/customers/{id}/meta` and
  the same for the other entities change the fields that are in the database.
- The API documentation (`/api/doc`).

## Different in the API

- `GET /api/version` has the version of Kimai, but the name of this program in
  the notice about the authors.
- Kimai answers with status 500 when a client gives a project or an activity an
  empty name, or searches tags with a list (`?name[]=a`). The port answers with
  the error of the field, and without the filter.

## Open gaps of the ports

Each one has a workaround here, which goes away when the port is corrected.

- The two families of date objects: `localize_dates` and `date_of()` handle
  both (see `MIGRATING.md`).

## Before users can use it on a network

- The link to the source code (section 13 of the licence) is in the footer
  and on the About page. Put it on the sign-in page too.
- A test by users with real data.
