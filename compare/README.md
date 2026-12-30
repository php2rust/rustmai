# Compare the port with Kimai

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

The script masks tokens, session ids, times, the address, the name of the
product and its icons. `VERSION_DIFFERENCES` lists the differences that come
from Symfony 8 (Kimai 2.78.0 uses Symfony 6.4).
