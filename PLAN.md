# Plan

Goal: a Rust application that behaves as Kimai 2.78.0 (commit 5e6ba8db) with
the same database. The work also tests the php2rust ports: a defect of a port
is corrected in the repository of that port, not here.

## Phases

1. **Sign-in: done.** Routes, locales, settings, users, sessions, login form,
   remember-me cookie, throttling, logout, wizard redirect, error pages.
2. **Timesheet pages: next.** List with filter and pages, start, stop, create,
   edit, duplicate, delete, export of the user's own times. They need the page
   layout, the menu, permissions, forms, and the entities Timesheet, Project,
   Activity, Customer, Tag and Team.
3. Customers, projects, activities, tags and teams.
4. Dashboard, calendar, quick entry and reports.
5. Users, profiles, permissions and system settings.
6. JSON API with its access tokens.
7. Invoices and exports (PDF, XLSX, CSV).
8. Console commands and database migrations.

## Decisions

- Kimai uses Symfony 6.4 and Doctrine ORM 2. The ported packages follow
  Symfony 8 and ORM 3. A difference that comes from the version is accepted
  and listed in the comparison script.
- Templates, translations and routes are files of Kimai. The build compiles
  the templates to Rust.
- A route that is not ported answers with status 501, never with a page that
  only looks correct.
- One application state for the process, one service container for a request.

## Not ported in phase 1

- Two-factor sign-in, SAML, LDAP and login links.
- The firewall of the API.
- The unlock page: a remembered user gets the usual login page.
- The limit for unknown session ids (250 each hour) and trusted proxies.
- The new hash of an old password at the sign-in.

## Before users can use it on a network

- 110 translation, template and configuration files contain the name "Kimai".
  Replace it with the name of this product in each message that a page shows.
- Section 13 of the licence: put a link to the source code where each user
  sees it (the footer and the About page).
- Phases 1 to 5, and a database installation that does not need Kimai.
