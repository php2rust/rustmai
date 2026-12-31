# How to migrate a page

These steps worked for the pages that are ported. They are not special to
Kimai: use them for other applications built on Symfony too.

1. Start the original application with a test database and one user for each
   role. Give the port the same database and the same `APP_SECRET`.
2. Compare first: add the path to `compare/signed_in.py`. The port must answer
   501 for it, and the report shows what is missing.
3. Copy the templates and translations with their notices. Do not write them
   again. The build compiles them, and it names each function and filter that
   is missing.
4. Port the services that the page uses. For a pure function, add inputs to
   `tests/recorded/record.php` and record the answers of PHP. Do not write an
   expected answer from memory.
5. Compare each role. A page that is correct for the administrator can be
   wrong for a user with fewer permissions.
   Do the same for settings, teams, languages and time zones: write one SQL
   file for each into `compare/scenarios` and run `compare/scenarios.py`. This
   found a wrong team filter that all tests of the query had passed.
6. Accept a difference only with a reason in the comparison script.
7. Load the page in rounds and look at the memory of the server. PHP frees
   everything after a request, and a cycle of `Rc` or `Arc` here is a leak.
   Do it for a guest and for a signed-in user, because they use different
   parts. `valgrind` names the code that made the lost objects.

## What needs attention

- **Signatures.** Symfony mixes the name of the user provider into the
  signature of the remember-me cookie. Without that name, both sides reject
  the cookies of the other side, and each test of one side alone passes.
- **Versions.** The ports follow Symfony 8. An application for Symfony 6.4
  shows small differences, such as `zh-Hant` in place of `zh_Hant` in
  `Content-Language`. Read the source of both versions before you accept one.
- **Refused values.** What is only deprecated in Symfony 6.4 is an error in
  Symfony 8. A date field refuses a date whose time zone is not that of
  `model_timezone`. Convert the date in a listener for `PRE_SET_DATA` (see
  `DatePickerType` in `src/form/fields.rs`).
- **Pages that are the same for some entities.** Kimai repeats the pages for
  teams, comments, rates and the deletion in each controller. The port has them
  one time, with the names as data (`src/controller/entity_pages.rs`,
  `src/controller/api_entity.rs`, `src/repository/details.rs`). Compare the PHP
  methods line by line first: small differences become a field of the data.
- **Default options.** A form type of Symfony 8 can have other defaults. For
  example, `CurrencyType` leaves out currencies that are not in use. Set the
  options `active_at` and `legal_tender` to `null` for the list of Symfony 6.4.
- **ICU.** The names and number formats of a locale change with the ICU
  version. The port has the data of ICU 78, so compare with the version of the
  original before you look for a defect.
- **Caches.** The original can keep settings in a cache. Clear it after you
  change the database, or both sides have different settings.
- **Request state.** `Locale::set_default()` and `date_default_timezone_set()`
  belong to a thread here, and a thread serves many requests. Set both at the
  start of each request.
- **Shared data.** The original and the port can run at the same time on one
  database, so an application can move page by page.
- **Dates of entities.** The ports have two families of date objects:
  Doctrine makes `value::datetime`, and the Symfony ports make
  `date::object`. An entity takes both. Read a date with
  `date::object::date_of()`, which knows both. Code that changes a
  `\DateTime` in place must look for both types (see `localize_dates` in
  `src/doctrine/getters.rs`).
- **Classes of entities.** The validator, the property accessor and the forms
  look for declared classes. `symfony_doctrine_bridge::entity_classes::declare`
  declares an entity for all of them. Call it after the bodies of the methods
  are registered (see `declare_for_symfony` in `src/doctrine/mapping/mod.rs`).
  A form can then also make a new entity, for example in a `CollectionType`,
  with the registered `__construct`.
- **Collections of a form.** With `by_reference: false`, a form changes an
  entity only through its methods (`addMember()`, `removeMember()`). Write
  their bodies with all checks of the original.
- **Data objects of forms.** Give a form an object (`StdClass`) when the
  original has one. The validator goes into an array and checks each entity in
  it, but it does not go into an object (see `src/form/multi_update.rs`). A
  search form with an array as its data refused a customer whose old name
  breaks a rule of the customer form.
- **Connections.** Count the open connections to the database after requests
  that end in different ways, also a form with an error. One request that is
  not freed keeps one connection, long before the memory grows visibly.
- **Files for other programs.** Compare what the file means, not its bytes:
  the cells, the formats, the widths, the merged cells and the frozen rows of a
  workbook (`compare/exports.py`). Two libraries write different XML for the
  same workbook. A text format such as CSV must have the same bytes.
- **Loaders.** An original often loads the related entities of a list before
  the page reads them. Without that step the answer is the same, but each
  record needs more queries (see `load_related` in
  `src/repository/timesheet.rs`).
- **Large collections.** An association with `fetch: 'EXTRA_LAZY'` does not
  load its entities for `contains()`. Ask with the same method (`has()` in
  `src/doctrine/entity.rs`), and do not read the whole collection first: the
  order of the entities is different after an `add()`.
- **Methods that a template looks for.** A template of the original can hide a
  part of the page when an object does not have a method. The port gives no
  error for it, so read each template for the methods that it calls.
- **Nested rules.** `#[Assert\Valid]` on an association brings the rules of
  the other entity. Look for it before you write the rules of a form.
- **Embedded controllers.** `render(controller(...))` in a template sends a
  sub-request through the kernel. The kernel needs the renderer of the page,
  and the renderer needs the kernel, so one of them gets the other later (see
  `LateKernel` in `src/kernel.rs`). A listener can ignore a sub-request: in
  Kimai, an embedded page writes dates for the language of the page, and the
  rest of the page writes them for the user. Compare a page in two languages.
- **Arguments that are entities.** Symfony loads all entities of the arguments
  before it looks at `#[IsGranted]`. An unknown id gives status 404, also to a
  user without the permission.
- **Forms.** Compare the rows of the database after each submission, not only
  the answer (`compare/forms.py`). Bring the rows back before the other server
  gets the same submission, so that both use the same ids.
- **Hidden choices.** The same field can take a selected value that is hidden
  in one search form and refuse it in another one. Compare each form with a
  hidden entity in the address, also when the forms share their code.
- **Requests of scripts.** A page can look correct and still not work, because
  its script calls routes of an API. Read the scripts of the page for their
  addresses, and port these routes in the same step (`compare/api.py`).
- **Digits.** `\d` in a PHP pattern with the flag `u` matches the digits of all
  scripts, but `(int)` knows only those of ASCII. Record such a rule with texts
  that are at its limits (`src/api/parameters.rs`).
- **Forms of an API.** An API can use the form of a page with other fields. The
  body of the request also has its own rules before the form gets it: `false`
  becomes `null`, and `hourly_rate` becomes `hourlyRate`.
- **Rows without an order.** A collection of Doctrine without `OrderBy` gets
  its rows in the order that the database likes, which can change with an index
  or after a write. Sort such a list in the comparison, not in the port
  (`with_ordered_preferences` in `compare/api.py`).
- **Copies.** `clone` in PHP runs `__clone()` of the entity, which leaves out
  the id and the number and copies the collections. Write a copy as a list of
  its properties, and compare all columns and all related rows. Look also for
  a getter that changes a column (`getStart()` sets the time zone).
- **New objects with an equal value.** Doctrine ORM 2 takes each new date
  object as a change, also when its time is the same. ORM 3 compares the times.
  A listener that runs only for changed entities, such as one that calculates
  an amount, then does not run. Send each form also without a change, and
  compare the calculated columns.
- **Translated messages of fields.** The choice type and the file type translate
  their messages when a value arrives. Give the core extension of the form
  component a translator (`src/form/mod.rs`), or these messages stay English.
  Send wrong values in a second language too.
- **Stored JSON.** Write a stored value with the port of `json_encode()`
  (`json::encode`). Another writer can escape other characters.
- **Lists of services.** An original can find a list of classes in a folder and
  read their properties. Record the properties of all of them in one test
  (`tests/widgets.rs`), because a page shows only the ones of its user.
- **Templates that become other files.** An original can render a template and
  give the HTML to a library that makes a workbook. Port what this library
  reads from the template, and record its answers for texts that look like
  numbers (`src/export/html.rs`): `1.50` is a number, `007` and `1,50` are not.
- **Values for documents of users.** An original can fill a Word or Excel file
  with named values. Make a document with all names in the comparison script and
  upload it to both programs (`compare/invoices.py`): one file compares each
  value in each language.
- **Rows of a plugin that is not there.** The database can have values that no
  code knows. Put some in the test data of each form, because a page without
  them says nothing (`MetaFieldsType` in `src/form/fields.rs`).
- **Libraries for Markdown.** Two libraries make other HTML. Look for the
  changes that the original makes to its library: they can be there for
  security, for example that an image is only a link (`src/markdown.rs`).
- **Fields that a form type extension removes.** An extension can remove a
  field when the system has no data for it, for example the teams. Compare each
  form also with an empty system.
- **Imported macros.** Two `{% from %}` tags with other macros in one template
  need twig-rs PR 141 or later. Update `Cargo.lock` before you look for a
  defect in the template.
- **Preferences of a page.** Settings that the original keeps in rows of names
  and values have no column types. Compare the stored text, because `false`
  can be `0`, an empty text or no row.
- **Examples that depend on the version of ICU.** A page can show a number for
  each locale. Compare its cells one time by hand, then leave out only the
  cells that come from the data of ICU.
- **Second codes.** A login with a code has a time limit, a limit for wrong
  codes and a memory of used codes. A comparison needs a script that makes the
  codes itself (`compare/two_factor.py`), and a rest between two runs.
- **Listeners of the entity manager.** Look for all classes that listen to
  `onFlush` before you port the page that stores an entity. In Kimai, a new
  password ends the other sessions of the user only because a listener changes
  a date (`src/doctrine/security_signature.rs`). The page itself looks correct
  without it.
- **Dates in the session.** `unserialize()` in the ports makes only the classes
  that are on a list. A user with a date in the session needs
  `DateTimeImmutable` on that list (`stored_date` in `src/security/mod.rs`), or
  the user must sign in again.
- **Pages that store data.** A page that only shows data can also change the
  database. The weekly times of Kimai store all default settings of the user.
  Compare the rows of all tables that a request can touch, not only those of
  the entity.
- **Order of the form guessers.** The first guess of the validator and of
  Doctrine wins when both are equally sure, so add the extensions of the form
  factory in the order of the original. A field has the wrong `maxlength` when
  the order is different.
- **Repositories that change `findOneBy()`.** An entity in the arguments of a
  controller comes from the repository of the application. In Kimai an unknown
  user name throws an authentication error, so the answer is the login page and
  not status 404, and the address of a user works as the name.
- **Types of setters.** `setUsername(string $name)` refuses `null` with a
  `TypeError`. The bodies of the entity methods have no types, so write this
  check where a form can send an empty text.
- **Two equal refusals.** A comparison of a form is also "the same" when both
  sides send the browser to the sign-in page, for example because the test
  data has a lock or the user has no permission. Let the script report each
  case that does not open its form, and mark the few that must stay closed
  (`denied` in `compare/forms.py`). This check found 25 cases that tested
  less than their names said.
- **Mails.** Start both programs with a local mail server of the comparison
  script (`compare/mails.py`). Compare the envelope, the headers and the
  decoded parts, open the links of the mails, and let the server refuse one
  address.
- **Static values of a request.** `Request::setTrustedHosts()` and
  `setTrustedProxies()` change static properties. The port keeps them for each
  thread, so set them in each thread that answers requests
  (`src/trusted_hosts.rs`). Send a request with a wrong `Host` to check it.
- **Errors in the session.** The login page reads the last error from the
  session. The class table needs all error classes:
  `symfony_security_http::php::allow_classes()`.
- **Periods with two time zones.** The begin and the end of a period can have
  different time zones. Compare statistics with a user in the east and a viewer
  in the west (`tests/statistic.rs`).
- **Migrations of the database.** Do not write the statements again by hand.
  Most of them depend on the schema tool of Doctrine, so let the original make
  them: run each migration with `doctrine:migrations:execute --up
  --write-sql=DIRECTORY VERSION` on MariaDB and on MySQL, and keep one SQL file for each version
  (`migrations/`). Port only the migrations that change rows with PHP code
  (`src/migrations/data.rs`), and compare them with a database that has rows
  for each branch of that code (`compare/upgrade/`).
- **Console commands.** Compare the definition of each command with
  `help NAME --format=json` (`tests/command.rs`), and what a command does with
  `compare/console.py`. Also run each command with wrong arguments, with a
  closed input, and with a mail server that refuses.
- **Code that a page and a command share.** A controller that makes a file and
  its response in one step cannot serve a command. Separate the file from the
  response when you port the page (`src/controller/timesheet_export.rs`).
- **Links without a request.** A command has no host, so the links in its files
  and mails come from `framework.router.default_uri`. Set the context of the
  router and push a request for it before the command starts
  (`src/command/environment.rs`).
