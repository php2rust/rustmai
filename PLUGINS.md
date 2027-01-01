# Plugins

Rustmai is one of the [php2rust](https://php2rust.io) ports.

A plugin of Kimai is a PHP bundle, so it cannot run in this program. A plugin
of Rustmai is a Rust crate that implements the trait
[`Plugin`](src/plugin/mod.rs), and a small program that starts Rustmai with it.
All plugins are compiled into one program. There is no installation into a
program that runs.

[`plugins/example`](plugins/example) is a plugin that uses almost every part
of the interface, and
[`compare/plugin/ExampleBundle`](compare/plugin/ExampleBundle) is the same
plugin for Kimai. Read the two side by side to port a plugin.

The licence of Kimai also covers a plugin that is compiled into this program:
if you give the program to others, or let them use it through a network, they
must get its source (AGPL, version 3 or later). Do not port a paid plugin
without the permission of its author.

## Make one

1. Copy `plugins/example` and change the names in `Cargo.toml`. In another
   repository, name the crates `kimai-rs` and `plugin-build` with
   `git = "https://github.com/php2rust/rustmai", branch = "main"`.
2. Implement `Plugin`. Only `metadata()` is necessary.
3. Start the program:

   ```rust
   fn main() -> Result<(), Box<dyn std::error::Error>> {
       kimai_rs::program::run(vec![Box::new(Example)])
   }
   ```

4. Install the tables with the command `kimai:install`. The migrations of a
   plugin run after those of the application, and they have their own table.

## The plugins of this repository

[`plugins/CATALOG.md`](plugins/CATALOG.md) lists the public plugins of Kimai
whose licence permits a port, and says which of them are ported. Each port is a
crate in `plugins/` with the licence and the copyright notice of the original.
The program `rustmai-with-plugins` contains all of them:

```sh
RUSTMAI_PLUGINS=custom-css,fail2ban cargo run -p rustmai-plugins
```

The names are those of the directories. Without the variable, no plugin is
active.

To port one more, make its crate with
`python3 scripts/new_plugin.py DIRECTORY NAME`, where `DIRECTORY` has the
source of the PHP plugin, and add it to `plugins/all`. Then write the cases for
the comparison in `plugins/NAME/compare/`.

## What takes the place of what

| In a PHP plugin | Method of `Plugin` |
| --- | --- |
| `composer.json` | `metadata` |
| `prepend()` of the extension: permissions and settings | `settings` |
| the settings that `registerBundleConfiguration()` adds | `configuration` |
| the own part of `local.yaml` next to `kimai` (`Configuration` of the extension) | `own_part`; the settings file has it under the same name |
| `Resources/config/routes.yaml` | `routes`, as JSON |
| `Controller/` | `controllers` |
| `Resources/views/` | `templates`; `build.rs` compiles the directory `templates` |
| a template of Kimai that the plugin replaces with its own | the same path below `templates/overrides/`, such as `templates/overrides/timesheet/index.html.twig`. It can extend the replaced one as `@KimaiCore/timesheet/index.html.twig` |
| `getFunctions()` of a Twig extension | `plugin_build::plugin_with_functions` in `build.rs`, in place of `plugin` |
| `twig.form_themes` that `prepend()` adds | `form_themes` |
| `Resources/translations/` | `translations`; `build.rs` lists the directory `translations` |
| `Resources/public/` | `files`; `build.rs` lists the directory `public`, and the address is that of `assets:install`, such as `/bundles/example/js/list.js` |
| `Migrations/` | `migrations`, as SQL files |
| `Entity/` | `entities` |
| `Command/` | `commands` |
| `Widget/` | `widgets` |
| `DashboardEvent` | `change_dashboard` |
| `PermissionSectionsEvent` | `permission_sections` |
| `SystemConfigurationEvent` | `change_system_settings` |
| `PrepareUserEvent`, `UserPreferenceEvent` | `preference_values`, `preferences` |
| `…MetaDefinitionEvent` of customers, projects, activities, time records, invoices and their templates | `own_fields` |
| `…MetaDisplayEvent` | `own_columns` |
| `UserPreferenceDisplayEvent` | `preference_columns` |
| `ThemeJavascriptTranslationsEvent` | `script_texts` |
| `WizardEvent` | `wizard_steps` |
| `ConfigureMainMenuEvent` | `change_menu` |
| `PageActionsEvent` | `change_actions` |
| a compiler pass for `tabler_bundle.icons` | `icons` |
| `ThemeEvent` | `content`, and `content_priority` for the priority of the listener |
| `UserDetailsEvent` | `change_user_links` |
| `EventSubscriberInterface` for the events of Symfony (`kernel.request` and others) | `listeners`, with `kimai_rs::event_subscriber::listen` |
| types of forms, `FormExtensionInterface` | `form_types`, `form_extensions` |
| the validators of own constraints (`ConstraintValidator`) | `validators` |
| a form with `ApiFormInterface` | `form_types`, and its class in `api_forms` |
| subscribers of the JMS serializer | `before_api_answer`, `change_api_answer` |
| other lines or sums of an invoice | `change_invoice_sums` |
| `InvoiceItemRepositoryInterface`: other records that an invoice bills, and `setExported()` for them | `invoice_entries`, `export_invoice_entries` |
| `CalculatorInterface`, `NumberGeneratorInterface` of invoices | `invoice_calculators`, `invoice_number_generators` |
| `InvoiceModelHydrator`, `InvoiceItemHydrator` | `invoice_values`, `invoice_line_values` |
| `RendererInterface` of invoices, to put a picture in a Word document or a workbook | `invoice_pictures` |
| `RendererInterface` of invoices, for another type of document | `invoice_renderers` |
| the documents of invoices, `InvoiceDocumentsEvent` | `invoice_documents`, `change_invoice_documents` |
| `InvoicePreRenderEvent`, `InvoicePostRenderEvent` | `before_invoice`, `after_invoice` |
| `CalendarConfigurationEvent`, `CalendarGoogleSourceEvent`, `CalendarSourceEvent` | `change_calendar_configuration`, `google_calendars`, `calendar_sources` |
| `CalendarDragAndDropSourceEvent`, `RecentActivityEvent` | `change_drag_sources`, `change_recent_activities` |
| `CustomerDetailControllerEvent`, `ProjectDetailControllerEvent`, `ActivityDetailControllerEvent`, `WorkContractDetailControllerEvent` | `boxes` |
| `ReportingEvent` | `reports` |
| `RevenueStatisticEvent`, `UserRevenueStatisticEvent` | `revenue` |
| `CustomerStatisticEvent`, `ProjectStatisticEvent`, `ActivityStatisticEvent`, `ProjectBudgetStatisticEvent`, `ActivityBudgetStatisticEvent` | `change_statistics` |
| `TimesheetStatisticsQueryEvent` | `change_statistics_query` |
| `ExportItemsQueryEvent` | `maximum_export_items` |
| `WorkingTimeMode` | `contract_modes` |
| `WorkingTimeYearEvent`, `WorkingTimeYearSummaryEvent` | `change_working_times`, `year_summaries` |
| `CalculatorInterface` of time records | `record_calculators` |
| `RoundingInterface`, `TrackingModeInterface` | `rounding_modes`, `duration_step`, `tracking_modes` |
| `TimesheetConstraint`, `ProjectConstraint` | `check_record`, `check_project` |
| `EmailEvent`, `UserEmailEvent`, `EmailSelfRegistrationEvent`, `EmailPasswordResetEvent` | `before_mail` |
| `PermissionsEvent` | `change_permissions` |
| `LocaleService`, a changed `config/locales.php` | `change_locale` |
| a Twig function `duration` | `duration` |
| `RendererInterface` and `ExportRendererInterface` of exports | `timesheet_exporters`, `exporters` |
| `AuthenticatorInterface` of the firewall for the pages | `authenticators` |
| a firewall for the API in `security.yaml` | `api_firewalls` |
| `TimeReportSummaryEvent` of FortnoxBundle | `time_report_lines` |
| the events of customers, projects, activities, teams, users, time records and invoices (`…CreatePreEvent`, `…UpdatePostEvent` and others) | `on_event`; `Event::name()` is the name of the class in Kimai |

The routes of a plugin come before those of the application, as in Kimai. If
two routes have the same name, the one of the application stays.

An own field is a value that the plugin adds to a record. `own_fields` gives
the fields for the forms and for the API, with their types, rules and default
values. `own_columns` gives the ones that a list or an exported file shows.
Kimai and Rustmai store them in the same tables (`kimai2_customers_meta` and
others), so the values stay when a project moves from one to the other.

A listener for `TwoFactorFailureEvent::NAME` learns of a wrong second code.
`kimai_rs::security::switch_user_listener()` lets a user with a role see the
program as another user.

`Event::services()` gives the services of the request to a method that has only
the event. `SystemConfiguration::replace()` changes a setting for one request.
`PageView::path()`, `is_granted()` and `script_value()` are the functions
`path()`, `is_granted()` and the filter `json_encode|raw` of a template.
`PageView::database` and `PageView::permissions` are for a `content` that needs
records. `kimai_rs::twig::functions::services()` gives the services to a Twig
function of a plugin.

A migration is a file with one SQL statement for each line. If a step depends on
the data, use `Migration::with_changes()`.

`plugin_build::plugin("Name")` in `build.rs` prepares the texts and the
templates, and the macros `kimai_rs::plugin_translations!()` and
`kimai_rs::plugin_templates!()` give them to the crate.

An error in `on_event` stops the change. A change of a record in an event with
`Pre` is stored with the record.

## What is not in the interface yet

- Lines of exports and invoices that are not time records
  (`ExportRepositoryInterface`, `InvoiceItemRepositoryInterface`), such as
  expenses, and own file formats for them.
- `ThemeEventMenuStart` and `ThemeEventMenuEnd`.
- `WorkingTimeYearsEvent`, `WorkingTimeQueryStatsEvent` and
  `WorkingTimeQueryUsersStatsEvent`.
- `WorkingTimeApproveMonthEvent` and `WorkingTimeUnlockMonthEvent`. The program
  has no page that approves a month.

## Compare it with Kimai

`compare/README.md` tells how to run the comparison scripts with the example
plugin on both servers.
