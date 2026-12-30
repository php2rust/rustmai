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
- **Shared data.** The original and the port can run at the same time on one
  database, so an application can move page by page.
