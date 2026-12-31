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

## What takes the place of what

| In a PHP plugin | Method of `Plugin` |
| --- | --- |
| `composer.json` | `metadata` |
| `prepend()` of the extension: permissions and settings | `settings` |
| the settings that `registerBundleConfiguration()` adds | `configuration` |
| `Resources/config/routes.yaml` | `routes`, as JSON |
| `Controller/` | `controllers` |
| `Resources/views/` | `templates`; `build.rs` compiles the directory `templates` |
| `Resources/translations/` | `translations`; `build.rs` lists the directory `translations` |
| `Migrations/` | `migrations`, as SQL files |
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
| `ThemeEvent` | `content` |
| `CalculatorInterface`, `NumberGeneratorInterface` of invoices | `invoice_calculators`, `invoice_number_generators` |
| `InvoiceModelHydrator`, `InvoiceItemHydrator` | `invoice_values`, `invoice_line_values` |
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
| `RoundingInterface`, `TrackingModeInterface` | `rounding_modes`, `tracking_modes` |
| `TimesheetConstraint`, `ProjectConstraint` | `check_record`, `check_project` |
| `EmailEvent`, `UserEmailEvent`, `EmailSelfRegistrationEvent`, `EmailPasswordResetEvent` | `before_mail` |
| `PermissionsEvent` | `change_permissions` |
| the events of customers, projects, activities, teams, users, time records and invoices (`…CreatePreEvent`, `…UpdatePostEvent` and others) | `on_event`; `Event::name()` is the name of the class in Kimai |

The routes of a plugin come before those of the application, as in Kimai. If
two routes have the same name, the one of the application stays.

An own field is a value that the plugin adds to a record. `own_fields` gives
the fields for the forms and for the API, with their types, rules and default
values. `own_columns` gives the ones that a list or an exported file shows.
Kimai and Rustmai store them in the same tables (`kimai2_customers_meta` and
others), so the values stay when a project moves from one to the other.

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
