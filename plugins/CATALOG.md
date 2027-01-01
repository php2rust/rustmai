# Catalog of the plugins

These are the public plugins of Kimai whose licence permits a port. Each one
becomes a crate in this directory, with the name of the original, its licence
and its copyright notice. A port of a plugin with the licence AGPL or GPL keeps
that licence. The list is of 31 December 2026 (search on GitHub and Packagist,
and the store of Kimai).

Lines: the lines of PHP, Twig and JavaScript without the tests.
State: empty (not started), "in progress", "ported" or "not ported" with the reason.

| Plugin | Author | Licence | Lines | What it does | State |
|---|---|---|---|---|---|
| [kimai_plugin_security](https://github.com/district09/kimai_plugin_security) | district09 | MIT | 91 | A Kimai 2 plugin, which adds some security related functionality  | ported: [`security-headers`](security-headers) |
| [FavouriteTimesheetApiBundle](https://github.com/Benimautner/FavouriteTimesheetApiBundle) | Benimautner | AGPL-3.0 | 92 | A simple plugin adding an api endpoint for Kimai | ported: [`favourite-timesheet-api`](favourite-timesheet-api) |
| [kimai-apiuserpermissionsbundle](https://github.com/backoffice-plus/kimai-apiuserpermissionsbundle) | backoffice-plus | MIT (only in `composer.json`) | 102 | add api route for user permissions | ported: [`api-user-permissions`](api-user-permissions) |
| [kimai-user-preference-bundle](https://github.com/backoffice-plus/kimai-user-preference-bundle) | backoffice-plus | MIT (only in `composer.json`) | 109 | enables workhours and holidays in user preferences | ported: [`user-preference`](user-preference) |
| [kimai-customfieldsbundle](https://github.com/backoffice-plus/kimai-customfieldsbundle) | backoffice-plus | MIT (only in `composer.json`) | 112 | add custom fields | ported: [`activity-icon`](activity-icon) |
| [kimai-auto-profile-bundle](https://github.com/TheFehr/kimai-auto-profile-bundle) | TheFehr | MIT | 116 | Automatically switches the datatable profile (desktop/mobile) based on the browser viewport width | ported: [`auto-profile`](auto-profile) |
| [CustomFieldsBundle](https://github.com/LibreCodeCoop/CustomFieldsBundle) | LibreCodeCoop | AGPL-3.0 | 128 | add custom fields | ported: [`custom-fields`](custom-fields) |
| [kimai-timesheet-category-bundle](https://github.com/backoffice-plus/kimai-timesheet-category-bundle) | backoffice-plus | MIT (only in `composer.json`) | 134 | add category to timesheet | ported: [`timesheet-category`](timesheet-category) |
| [WeekendTrackingBundle](https://github.com/Wolfimschafspelz/WeekendTrackingBundle) | Wolfimschafspelz | MIT | 137 | A Kimai 2 plugin to track weekend times | ported: [`weekend-tracking`](weekend-tracking) |
| [LoginAlertsBundle](https://github.com/6801318d8d/LoginAlertsBundle) | 6801318d8d | MIT | 171 | Push failed Kimai logins and wrong two-factor codes to ntfy, as they happen | ported: [`login-alerts`](login-alerts) |
| [kimai_plugin_archive-timesheets-command](https://github.com/district09/kimai_plugin_archive-timesheets-command) | district09 | MIT | 173 | A Kimai 2 plugin, which allows you to archive timesheets older than a specified timeframe, using a command | ported: [`archive-timesheets-command`](archive-timesheets-command) |
| [DashNewsBundle](https://github.com/synsi23b/DashNewsBundle) | synsi23b | MIT | 189 | Display news in the Dashboard of users | ported: [`dash-news`](dash-news); the original reads its news from one fixed website, the port from the setting `dash_news.news` |
| [kimai-statistics-bundle](https://github.com/backoffice-plus/kimai-statistics-bundle) | backoffice-plus | MIT (only in `composer.json`) | 192 | add api route for statistics | ported: [`statistics`](statistics) |
| [kimai_plugin_personal-calendar-pref](https://github.com/district09/kimai_plugin_personal-calendar-pref) | district09 | MIT | 210 | A Kimai 2 plugin, which allows users to set a customized start and end time for the calendar display in their  | ported: [`personal-calendar-pref`](personal-calendar-pref) |
| [ResizableColumnsBundle](https://github.com/6801318d8d/ResizableColumnsBundle) | 6801318d8d | MIT | 217 | Resizable columns in Kimai's lists: drag the edge of a column header, double-click it to reset; widths are rem | ported: [`resizable-columns`](resizable-columns) |
| [SwitchUserBundle](https://github.com/ralf1070/SwitchUserBundle) | ralf1070 | MIT (only in `composer.json`) | 220 | User impersonation plugin for Kimai - switch to another user's perspective | ported: [`switch-user`](switch-user) |
| [QuickRestartBundle](https://github.com/ChillCode/QuickRestartBundle) | ChillCode | GPL-3.0 | 226 | Reiniciar ultima tarea con un clic | ported: [`quick-restart`](quick-restart) |
| [kimai-loopback-auth-plugin](https://github.com/moonexpr/kimai-loopback-auth-plugin) | moonexpr | MIT | 231 | Passwordless auto-login for same-machine (loopback) requests via the REMOTE_USER FastCGI param. No core files  | ported: [`loopback-auth`](loopback-auth) |
| [HostTimezoneBundle](https://github.com/Bucket1616/HostTimezoneBundle) | Bucket1616 | MIT | 257 | Allows individual Kimai users to automatically sync their profile timezone with their browser's detected timez | ported: [`host-timezone`](host-timezone) |
| [kimai-apijwtbundle](https://github.com/backoffice-plus/kimai-apijwtbundle) | backoffice-plus | MIT (only in `composer.json`) | 262 | add jwt authorization | ported: [`api-jwt`](api-jwt); Kimai answers a wrong token with 500, the port with 403 |
| [Fail2BanBundle](https://github.com/Keleo/Fail2BanBundle) | Keleo | MIT | 278 | A Kimai plugin which logs all failed login attempts to a dedicated logfile, which can be consumed by Fail2Ban | ported: [`fail2ban`](fail2ban) |
| [kimai-timesheet-renderer](https://github.com/tinboyko/kimai-timesheet-renderer) | tinboyko | MIT (only in `composer.json`) | 285 | Codality mods | ported: [`timesheet-renderer`](timesheet-renderer); the original does not start in Kimai 2.78 without changes |
| [DeductionTimeBundle](https://github.com/Keleo/DeductionTimeBundle) | Keleo | MIT | 303 | Configure certain activities as deduction time, resulting in negative durations for timesheets | ported: [`deduction-time`](deduction-time) |
| [InvoiceFormatFixationBundle](https://github.com/Keleo/InvoiceFormatFixationBundle) | Keleo | MIT | 307 | Kimai extension to configure a language, which will be used to format money, date and time values in invoices | ported: [`invoice-format-fixation`](invoice-format-fixation) |
| [TimerSecondsBundle](https://github.com/6801318d8d/TimerSecondsBundle) | 6801318d8d | MIT | 318 | Show the running Kimai timer as HH:MM:SS, refreshed every second, and times and durations with seconds | ported: [`timer-seconds`](timer-seconds) |
| [GitLabBundle](https://github.com/LibreCodeCoop/GitLabBundle) | LibreCodeCoop | MIT | 333 | Integrate GitLab estimate and spend to Kimai | ported: [`gitlab`](gitlab); the original needs changes for the settings page of Kimai 2.78 |
| [kimai-plugin-description-suggestions](https://github.com/cloudchristoph/kimai-plugin-description-suggestions) | cloudchristoph | MIT | 349 | Kimai plugin that suggests your recent description texts below the description field in timesheet forms, based | ported: [`description-suggestions`](description-suggestions) |
| [kimai2-http-remote-auth](https://github.com/cHolzberger/kimai2-http-remote-auth) | cHolzberger | MIT | 352 | trust remote-user header | not ported: it is for Kimai 1 and trusts the header of each client; [`loopback-auth`](loopback-auth) does the same with a list of trusted servers |
| [kimai-slovak-plugin](https://github.com/Enginecrafter77/kimai-slovak-plugin) | Enginecrafter77 | MIT (only in `composer.json`) | 357 | A plugin for kimai providing Slovak Republic specific fields for invoices | ported: [`slovak`](slovak) |
| [kimai-mobile-setup-bundle](https://github.com/cloudrizon/kimai-mobile-setup-bundle) | cloudrizon | MIT | 359 | Kimai Mobile Setup Plugin streamlines workspace setup in the Kimai Mobile app by creating QR codes for the gen | not ported: it calls a method that Kimai 2.78 does not have, and Kimai 2.78 shows the QR code itself |
| [AutoRefreshBundle](https://github.com/6801318d8d/AutoRefreshBundle) | 6801318d8d | MIT | 360 | Keep open Kimai pages up to date, within a second, with timesheets changed in the mobile app, another device o | ported: [`auto-refresh`](auto-refresh) |
| [kimai2-custom-export](https://github.com/arno1979/kimai2-custom-export) | arno1979 | MIT (only in `composer.json`) | 408 | A Kimai 2 plugin | not ported: it calls database methods that Kimai 2.78 does not have |
| [RunningBalanceBundle](https://github.com/Benimautner/RunningBalanceBundle) | Benimautner | AGPL-3.0 | 421 | A simple demo plugin for Kimai | ported: [`running-balance`](running-balance); the port also checks the right to see reports, and shows an empty chart for a project without a start |
| [RecalculateRatesBundle](https://github.com/Keleo/RecalculateRatesBundle) | Keleo | MIT | 423 | A Kimai plugin, which forces recalculation of hourly/fixed rates on timesheet update | ported: [`recalculate-rates`](recalculate-rates) |
| [kimai2-SmallBusinessRuleBundle](https://github.com/LiaraAlis/kimai2-SmallBusinessRuleBundle) | LiaraAlis | MIT | 429 | Kimai2 bundle which adds a function for small business regulation as it is possible in Germany and Austria | ported: [`small-business-rule`](small-business-rule) |
| [kimai-plugin-compact-week-report](https://github.com/cloudchristoph/kimai-plugin-compact-week-report) | cloudchristoph | MIT | 438 | Kimai plugin with a compact weekly report: one row per customer/project without activity breakdown, with round | ported: [`compact-week-report`](compact-week-report) |
| [kimai-sevdesk-plugin](https://github.com/vanlueckn/kimai-sevdesk-plugin) | vanlueckn | MIT (only in `composer.json`) | 438 | A plugin for kimai for creating invoices in sevdesk | not ported: it works only with Kimai 1 |
| [kimai-export-extras-bundle](https://github.com/FaliseDotCom/kimai-export-extras-bundle) | FaliseDotCom | MIT | 441 | Improvements to Kimai's exports: export templates keep their column order, and columns can be dragged into a n | not ported: it does nothing since Kimai 2.69, which has this function |
| [github-api-bundle](https://github.com/Bjoern3003/github-api-bundle) | Bjoern3003 | MIT | 450 | A Kimai 2 plugin, which allows to use github-api to connec to to githu | not ported: it works only with Kimai 1, and it is a library without a function of its own |
| [TimerNotesBundle](https://github.com/6801318d8d/TimerNotesBundle) | 6801318d8d | MIT | 454 | Notes, edit and stop-and-start-next for the running timer, from Kimai's toolbar | ported: [`timer-notes`](timer-notes) |
| [kimai-duration-plugin](https://github.com/glorpen/kimai-duration-plugin) | glorpen | GPL-3.0 | 455 | Enables setting duration rounding option (same as global one) to override rounding for any Customer, Project o | ported: [`duration-rounding`](duration-rounding) |
| [ReadOnlyAccessBundle](https://github.com/fungus75/ReadOnlyAccessBundle) | fungus75 | MIT | 483 | A Kimai 2 plugin, that creates a readonly user who can show recorded times for a special company | not ported: it works only with Kimai 1 |
| [LockdownPerUserBundle](https://github.com/Keleo/LockdownPerUserBundle) | Keleo | MIT | 491 | Allows to set the lockdown period per user | ported: [`lockdown-per-user`](lockdown-per-user) |
| [kimai2-SmallBusinessExtraTaxBundle](https://github.com/nestorPons/kimai2-SmallBusinessExtraTaxBundle) | nestorPons | MIT (only in `composer.json`) | 511 | Kimai2 bundle which adds a function for small business regulation as it is possible in Germany and Austria | not ported: it does not work, because its form has a field that Kimai does not store; `small-business-rule` has the other functions |
| [AppPushBundle](https://github.com/6801318d8d/AppPushBundle) | 6801318d8d | MIT | 523 | Tell phone apps at once when your Kimai timesheets change, through UnifiedPush or a direct event stream | ported: [`app-push`](app-push); the commands of the program send no messages |
| [kimai-ai-chatbot](https://github.com/asyntai/kimai-ai-chatbot) | asyntai | MIT | 525 | Adds the Asyntai AI chat assistant to Kimai. It answers your users around the clock, in their language | ported: [`asyntai-chatbot`](asyntai-chatbot) |
| [kimai-plugin-misc](https://github.com/pietrobaricco/kimai-plugin-misc) | pietrobaricco | MIT (only in `composer.json`) | 570 | Adds some useful stuff | not ported: it works only with Kimai 1 |
| [Kimai-CustromReportBundle](https://github.com/theapu/Kimai-CustromReportBundle) | theapu | MIT | 574 | A Kimai 2 plugin, which allows to view weekly report for all users | not ported: it works only with Kimai 1 |
| [WeeklyOverviewBundle](https://github.com/Fave42/WeeklyOverviewBundle) | Fave42 | MIT | 597 | A Plugin for Kimai versions >2.0.0, which allows you to have a weekly overview with overtime calculations | ported: [`weekly-overview`](weekly-overview) |
| [ZipProjectRendererBundle](https://github.com/jens-2305/ZipProjectRendererBundle) | jens-2305 | MIT | 625 | A Kimai 2 plugin that allows to create a separate PDF file per project | not ported: it works only with Kimai 1 |
| [WorkingTimeSpanBundle](https://github.com/ralf1070/WorkingTimeSpanBundle) | ralf1070 | MIT | 652 | Alternative working time calculation based on first start to last end time | ported: [`working-time-span`](working-time-span) |
| [GradesReviewsBundle](https://github.com/smart-sites/GradesReviewsBundle) | smart-sites | MIT | 680 | Send a Grades.com review request by email when a Kimai invoice is created or marked as paid | ported: [`grades-reviews`](grades-reviews) |
| [CustomerGroupsBundle](https://github.com/6801318d8d/CustomerGroupsBundle) | 6801318d8d | MIT | 708 | Collapsible customer groups in Kimai's project lists, select lists as tall as the window, no keyboard on touch | ported: [`customer-groups`](customer-groups) |
| [kimai-user-activity-report](https://github.com/eudo1111/kimai-user-activity-report) | eudo1111 | MIT | 719 | User activity report for Kimai | ported: [`user-activity-report`](user-activity-report) |
| [SimpleAccountingBundle](https://github.com/kimai/SimpleAccountingBundle) | kimai | MIT | 720 | A Kimai plugin for simple accounting | ported: [`simple-accounting`](simple-accounting) |
| [CustomCSSBundle](https://github.com/Keleo/CustomCSSBundle) | Keleo | MIT | 733 | Edit custom CSS rules through an administration screen | ported: [`custom-css`](custom-css) |
| [CalDavSyncBundle](https://github.com/6801318d8d/CalDavSyncBundle) | 6801318d8d | MIT | 800 | Copy finished Kimai timesheets into any CalDAV calendar (one way), as they are saved | ported: [`caldav-sync`](caldav-sync) |
| [kimai-invoice-emailer-plugin](https://github.com/adkinteractive/kimai-invoice-emailer-plugin) | adkinteractive | MIT | 803 | Send invoices and payment reminders to customers via email | ported: [`invoice-emailer`](invoice-emailer); without a company name the original answers with an error, the port uses its own name; the port refuses the link from another website |
| [WhatsappRemindersBundle](https://github.com/arabybot/WhatsappRemindersBundle) | arabybot | MIT | 865 | Reminds people on WhatsApp of a timer they left running and of a working day without recorded time | ported: [`whatsapp-reminders`](whatsapp-reminders) |
| [Kimai-OIDC-plugin](https://github.com/pokertour/Kimai-OIDC-plugin) | pokertour | AGPL-3.0 | 871 | OpenID Connect SSO plugin for Kimai 2.x with PKCE, verified email matc | ported: [`oidc`](oidc) |
| [Personal-Task-Bundle---ToDo-Kimai2-](https://github.com/bytequest-cl/Personal-Task-Bundle---ToDo-Kimai2-) | bytequest-cl | MIT (only in `composer.json`) | 896 | Personal tasks and backlog planning add-on for Kimai 2 (no Timesheet coupling) | ported: [`personal-tasks`](personal-tasks) |
| [kimai-project-context-report](https://github.com/eudo1111/kimai-project-context-report) | eudo1111 | MIT | 907 | project context report for Kimai | ported: [`project-context-report`](project-context-report) |
| [CustomTimesheetFormBundle](https://github.com/lduer/CustomTimesheetFormBundle) | lduer | MIT | 937 | A Kimai 2 plugin, modifies the timesheet form | not ported: it works only with Kimai 1 |
| [WeeklyTargetsBundle](https://github.com/6801318d8d/WeeklyTargetsBundle) | 6801318d8d | MIT | 959 | Weekly time targets (at least / at most) on Kimai projects and customers, a report of target vs. tracked time  | ported: [`weekly-targets`](weekly-targets) |
| [KimaiCvsImportBundle](https://github.com/neontribe/KimaiCvsImportBundle) | neontribe | MIT | 992 | A Kimai-2 plugin, which allows timesheets/customers/projects/activites to be read from a CSV file | not ported: it works only with Kimai 1 |
| [kimai-pomodoro](https://github.com/CameronCandau/kimai-pomodoro) | CameronCandau | MIT | 1029 |  | ported: [`pomodoro`](pomodoro) |
| [DompdfRendererBundle](https://github.com/alexleach/DompdfRendererBundle) | alexleach | MIT | 1163 | A Kimai 2 plugin which renders PDFs using Dompdf | ported: [`dompdf-renderer`](dompdf-renderer) |
| [kimai-ws-timesheet](https://github.com/websystemspl/kimai-ws-timesheet) | websystemspl | MIT | 1195 | Team tweaks for the Kimai timesheet page: description column on by default, one merged project picker, a day,  | ported: [`ws-timesheet`](ws-timesheet) |
| [FortnoxBundle](https://github.com/happiness/FortnoxBundle) | happiness | AGPL-3.0 (only in `composer.json`) | 1209 | Kimai plugin for generating Fortnox customer invoice time-report attachments | ported: [`fortnox`](fortnox) |
| [GuidelinesBundle](https://github.com/moui/GuidelinesBundle) | moui | MIT | 1209 | Kimai plugin that shows admin-edited guidelines (Markdown) on the dashboard, can require a timesheet descripti | ported: [`guidelines`](guidelines) |
| [kimai_ai_plugin](https://github.com/jcroucher/kimai_ai_plugin) | jcroucher | MIT | 1276 | An AI plugin for Kimai | ported: [`ai-assistant`](ai-assistant) |
| [CustomerDomainsBundle](https://github.com/arabyhost/CustomerDomainsBundle) | arabyhost | MIT | 1304 | Shows when the domains and SSL certificates of your customers expire, and writes an email before they do | ported: [`customer-domains`](customer-domains) |
| [kimai-email-plugin](https://github.com/wesley-dean/kimai-email-plugin) | wesley-dean | MIT | 1317 | Send Kimai invoices through secured manual or opt-in creation-time email workflows | ported: [`invoice-email`](invoice-email); it has the id of `invoice-emailer`, so only one of the two can be active |
| [WorkingTimeLockBundle](https://github.com/moui/WorkingTimeLockBundle) | moui | MIT | 1392 | Kimai plugin to snapshot and lock completed working-time months per user, so a later contract change cannot re | ported: [`working-time-lock`](working-time-lock) |
| [MissingHoursBundle](https://github.com/moui/MissingHoursBundle) | moui | MIT | 1541 | Kimai plugin that shows users how many working hours they are missing, gives team leads a missing-hours report | ported: [`missing-hours`](missing-hours) |
| [RecurringTimesheetBundle](https://github.com/svenkrefeld/RecurringTimesheetBundle) | svenkrefeld | AGPL-3.0 | 1590 | Recurring timesheets for Kimai: mark a timesheet as recurring and let a daily cron job create the follow-up en | ported: [`recurring-timesheet`](recurring-timesheet) |
| [EasyBackupBundle](https://github.com/mxgross/EasyBackupBundle) | mxgross | MIT | 1660 | A Plugin for Kimai versions >2.0.0, which allows you to backup your environment with a single click | ported: [`easy-backup`](easy-backup) |
| [ManagementReportsBundle](https://github.com/moui/ManagementReportsBundle) | moui | MIT | 1751 | Management reports for Kimai: an hours summary with KPIs, charts and concentration rankings, a work contracts  | ported: [`management-reports`](management-reports) |
| [AakSamlBundle](https://github.com/itk-kimai/AakSamlBundle) | itk-kimai | AGPL-3.0 | 1793 | Bundle to handle mapping between City of Aarhus SAML claims and Kimai team structure | ported: [`aak-saml`](aak-saml) |
| [kimai-automatic-breaks](https://github.com/pegelf/kimai-automatic-breaks) | pegelf | AGPL-3.0 | 1833 | Configurable automatic break deductions for Kimai with team exclusions and editable corrections | ported: [`automatic-breaks`](automatic-breaks) |
| [kimai-swiss-qr](https://github.com/eudo1111/kimai-swiss-qr) | eudo1111 | MIT | 1841 | Swiss QR Code generation for Kimai invoices | ported: [`swiss-qr`](swiss-qr) |
| [SupportHoursBundle](https://github.com/moui/SupportHoursBundle) | moui | MIT | 1910 | Kimai plugin that reports support hours per customer, exports them to an Excel workbook and emails it monthly | ported: [`support-hours`](support-hours) |
| [ClockInBundle](https://github.com/lduer/ClockInBundle) | lduer | MIT | 1926 | This Kimai 2 plugin provides additional features for a simpler ClockIn usage on mobile screens | not ported: it works only with Kimai 1 |
| [KimaiExpensesCommunityBundle](https://github.com/schrauger/KimaiExpensesCommunityBundle) | schrauger | MIT (only in `composer.json`) | 1989 | Free self-hosted expense tracking plugin for Kimai | ported: [`expenses`](expenses) |
| [kimai-odt-templates-bundle](https://github.com/FaliseDotCom/kimai-odt-templates-bundle) | FaliseDotCom | MIT | 2042 | Exports and invoices from OpenDocument text templates (.odt), made in LibreOffice Writer | ported: [`odt-templates`](odt-templates) |
| [PeriodInsertBundle](https://github.com/lnNgyn1/PeriodInsertBundle) | lnNgyn1 | MIT | 2260 | A plugin for Kimai which generates entries for a given time-period | ported: [`period-insert`](period-insert) |
| [kimai-google-calendar-plugin](https://github.com/vonbraunlabs/kimai-google-calendar-plugin) | vonbraunlabs | MIT | 2430 | Imports Google Calendar events and completed Google Tasks as timesheet records in Kimai | ported: [`google-calendar`](google-calendar) |
| [kimai-plugin-mcp-server](https://github.com/mcbyte-it/kimai-plugin-mcp-server) | mcbyte-it | AGPL-3.0 | 2485 | Model Context Protocol server plugin for Kimai | ported: [`mcp-server`](mcp-server) |
| [kimai-mobile-gps-info-bundle](https://github.com/cloudrizon/kimai-mobile-gps-info-bundle) | cloudrizon | MIT | 2548 | GPS location tracking for Kimai timesheet entries from mobile clients | ported: [`mobile-gps`](mobile-gps) |
| [kimai-contracts](https://github.com/mranner/kimai-contracts) | mranner | BSD-2-Clause | 2579 | Kimai plugin: recurring customer contracts (hosting, domains, licenses) with purchase prices per license, read | ported: [`contracts`](contracts) |
| [CustomerPortalBundle](https://github.com/Keleo/CustomerPortalBundle) | Keleo | MIT | 2669 | Share timesheets and statistics via URLs | ported: [`customer-portal`](customer-portal) |
| [AbsencesBundle](https://github.com/moui/AbsencesBundle) | moui | MIT | 2747 | Company holiday calendar and per-person absences (full or partial days) for Kimai, fed into Kimai's working ti | ported: [`absences`](absences) |
| [kimai-inline-timesheet-edit-bundle](https://github.com/FaliseDotCom/kimai-inline-timesheet-edit-bundle) | FaliseDotCom | MIT | 3434 | Edit your own Kimai records directly in the record list: click a record, Tab between its fields and press Ente | ported: [`inline-edit`](inline-edit) |
| [RemoteWorkBundle](https://github.com/kevinpapst/RemoteWorkBundle) | kevinpapst | MIT | 3489 | Remote Work plugin for Kimai - track homeoffice and business trips | ported: [`remote-work`](remote-work) |
| [kimai-kanban-bundle](https://github.com/mattheusrocha2/kimai-kanban-bundle) | mattheusrocha2 | MIT | 3641 | Kanban board and task lists (Trello-style, with checklists and native Kimai time tracking) for Kimai | ported: [`kanban`](kanban) |
| [HappinessBundle](https://github.com/happiness/HappinessBundle) | happiness | MIT (only in `composer.json`) | 3668 | Customizes various aspects of Kimai | ported: [`happiness`](happiness) |
| [WeeklyPlanningBundle](https://github.com/moui/WeeklyPlanningBundle) | moui | MIT | 3934 | Weekly capacity planning for Kimai: per-person project allocations, assignment rollups with budget forecasts,  | ported: [`weekly-planning`](weekly-planning) |
| [RevenueBundle](https://github.com/BeckeBauer/RevenueBundle) | BeckeBauer | MIT | 4301 | Record partial payments, write-offs and corrections for invoices and evaluate your revenue by date of payment | ported: [`revenue`](revenue) |
| [kimai-quick-timer-bar-bundle](https://github.com/FaliseDotCom/kimai-quick-timer-bar-bundle) | FaliseDotCom | MIT | 4418 | Quick start bar for Kimai: type what you are working on, pick a project and press start | ported: [`quick-timer-bar`](quick-timer-bar) |
| [kimai-client-report](https://github.com/websystemspl/kimai-client-report) | websystemspl | MIT | 4569 | Share a time report with a client under a public link (web page or PDF), plus an internal work report for the  | ported: [`client-report`](client-report); for a report of all teams, Kimai shows some names of team members as empty, the port shows them |
| [kimai-stripe-connector](https://github.com/wesley-dean/kimai-stripe-connector) | wesley-dean | CC0-1.0 | 5120 | Kimai plugin for Stripe Payment Links and conservative payment reconciliation | ported: [`stripe-connector`](stripe-connector) |
| [kimai-abrechnung-bundle](https://github.com/shrippen/kimai-abrechnung-bundle) | shrippen | GPL-3.0 | 5550 | Kimai plugin: Billing overview for billable, unfinished-export timesheets grouped by customer | ported: [`abrechnung`](abrechnung) |
| [forecastapp-to-kimai-planner](https://github.com/Angrycreative/forecastapp-to-kimai-planner) | Angrycreative | AGPL-3.0 | 5570 | Import people's planning, time off and tentative work from Harvest Forecast into the Kimai Weekly Planner (Pla | ported: [`forecast-import`](forecast-import) |
| [kimai-reporting-graphs-bundle](https://github.com/FaliseDotCom/kimai-reporting-graphs-bundle) | FaliseDotCom | MIT | 6094 | Reporting extras for Kimai: quarterly reports, a summary report with charts, and charts and detail links on th | ported: [`reporting-graphs`](reporting-graphs); the PHP plugin needs one more argument in `PeriodProjectStatisticService` to work with Kimai 2.78; for an empty `date`, Kimai answers with an error, the port shows the current period |
| [ApprovalBundle](https://github.com/KatjaGlassConsulting/ApprovalBundle) | KatjaGlassConsulting | MIT | 7350 | A Kimai plugin to manage approvals and supporting related API | ported: [`approval`](approval); safer than the original: only a super admin reads and changes the settings and the histories, a team lead changes only the weeks of their teams, and not their own without the setting for that, another site cannot start the links that change a week, and a wrong id or date gives an error page in place of an exception; after a submission with the API, the original can lock too many weeks, because it changes the first record of the user in its memory; for the same reason, its mail to the team leads leaves out weeks of a user who is in two teams |
| [kimai-farbfaecher-bundle](https://github.com/shrippen/kimai-farbfaecher-bundle) | shrippen | GPL-3.0 | 8167 | Kimai plugin: finds color clashes between customers, projects and activities and suggests distinct, related co | ported: [`farbfaecher`](farbfaecher) |
| [PlannerBundle](https://github.com/happiness/PlannerBundle) | happiness | AGPL-3.0 (only in `composer.json`) | 9522 | a lightweight weekly team capacity planner plugin for Kimai, inspired by tools like Forecastapp. It allows tea | ported: [`planner`](planner), with the holidays of [Yasumi](https://github.com/azuyalabs/yasumi) (MIT) as data |
| [ChromeExtBundle](https://github.com/neontribe/ChromeExtBundle) | neontribe | MIT | 9630 |  | not ported: it works only with Kimai 1 |
| [KimaiMcpBundle](https://github.com/simone-gasparini/KimaiMcpBundle) | simone-gasparini | AGPL-3.0 (only in `composer.json`) | 9861 | MCP + OAuth2 plugin for Kimai | ported: [`mcp-oauth`](mcp-oauth); safer than the original, which answers each request of an agent with a session cookie that opens all pages; the links that sort the log work, while the original stops with an error |
| [kimai-holiday-bundle](https://github.com/shrippen/kimai-holiday-bundle) | shrippen | GPL-3.0 | 10922 | Open-source Kimai plugin: working hours, overtime, vacations, sickness, PTO, public holidays (WorkContractBund | ported: [`holiday`](holiday); the calendar data has the day that is stored, while the original shows the day before to users west of UTC; a form without a date gives a message, while the original stops with an error |
| [kimai-drehzettel-bundle](https://github.com/shrippen/kimai-drehzettel-bundle) | shrippen | GPL-3.0 | 17453 | Kimai plugin: Drehzettel, film crew timesheets with TV FFS rules, weekly and monthly PDF | ported: [`drehzettel`](drehzettel), with the holidays of [`holiday`](holiday) |

## Not possible or not useful

| Plugin | Reason |
|---|---|
| [kimai-plugins-for-ai-automation](https://github.com/OneDuckyBoy/kimai-plugins-for-ai-automation) | It has no licence. |
| [SharedProjectTimesheetsBundle](https://github.com/dexterity42/SharedProjectTimesheetsBundle) | CustomerPortalBundle replaced it. |
| [ImportBundle](https://github.com/kevinpapst/ImportBundle) | Its licence is proprietary. |
| [DemoBundle](https://github.com/kimai/DemoBundle) | A sample for developers; `plugins/example` has this function. |
| [LduerThemeBundle](https://github.com/lduer/LduerThemeBundle) | It does not work with Kimai 2. |
| [kimai-plugin-ui](https://github.com/shrippen/kimai-plugin-ui) | A library: it comes with the plugins that use it. |
| [kimai-plugins](https://github.com/srsgores/kimai-plugins) | It has no licence. |
| [Ticket Title Linker](https://www.kimai.org/en/store/pcsg-ticket-title-linker-bundle.html), [Trainee Report](https://www.kimai.org/en/store/pcsg-trainee-report-bundle.html) | They are free of charge, but their page shows no source repository and no licence. |
| The 21 paid plugins of the store | Their terms do not permit a copy. |

## Notes on the ports

Each port gives the same pages, forms, answers and database rows as the PHP
plugin in Kimai 2.78, with these exceptions:

- `favourite-timesheet-api`: the original gives each user all data of the
  records, also budgets, the preferences of the user and the members of the
  teams. The port gives the records as `/api/timesheets/recent` does, which is
  what the description of the original promises.
- `recalculate-rates`: the original is for Kimai 1 and stops Kimai 2.78. For the
  comparison, the types of its calculator and its setting were corrected.
- `custom-css`: the original lists its files in the order of the file system.
  The port sorts them by name.
- `weekend-tracking`: the original is for an old Kimai and uses a widget that
  does not exist now, so there was no comparison.
- `slovak`: Kimai puts the preview of the two invoices in yen on four pages, and
  the port on three.
- `simple-accounting`: the port needs the right `view_invoice` and refuses a
  request from another site.
- `grades-reviews`: the port has its own `User-Agent`.
- `mcp-server`: after a tool replaced the tags of a record, the original gives
  them as an object with numbers as names. The port always gives a list.
