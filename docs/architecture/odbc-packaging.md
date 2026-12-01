# M11 — ODBC Bridge Packaging Investigation

Investigation of platform packaging, linking, and distribution constraints for
an optional ODBC provider (`odbc-api` / `unixODBC` / `odbc32.dll`) in Magma.

---

## 1. Platform Matrix

| Platform | System Driver Manager | Default Presence | Link / Packaging Risk |
|----------|-----------------------|------------------|-----------------------|
| **macOS (arm64 / x86_64)** | `unixODBC` (`libodbc.2.dylib`) via Homebrew (`/opt/homebrew/lib` or `/usr/local/lib`) or legacy `iODBC` (`/usr/lib/libiodbc.dylib`) | Not installed by default on clean macOS | Hard-linking `-lodbc` breaks `.app` bundle portability and notarization unless `libodbc.2.dylib` + `libltdl.7.dylib` are bundled and `install_name_tool`-rewritten. |
| **Linux (glibc / musl)** | `unixODBC` (`libodbc.so.2`) via `apt install unixodbc` / `dnf install unixODBC` | Not installed by default on minimal distros | Hard-linking adds `DT_NEEDED: libodbc.so.2`, preventing Magma from launching on machines without `unixodbc` installed. |
| **Windows (x86_64 / arm64)** | Inbox `odbc32.dll` (`C:\Windows\System32\odbc32.dll`) | Always present on Windows 10/11 | Zero driver-manager packaging cost; users still install vendor ODBC drivers (Oracle, Snowflake, SAP HANA, DB2, etc.). |

---

## 2. Linking Strategy Decision

**Rejected: unconditional compile-time linking (`odbc-api` as a default dep).**
`odbc-api` links `-lodbc` (`odbc-sys`) at compile time on Unix. Making it a
default dependency of `crates/db` would:
- Break `cargo build` on developer machines without `unixodbc-dev` headers.
- Break portable macOS `.app` and Linux tarball/AppImage binaries on machines
  without `libodbc`.

**Recommended: opt-in Cargo feature + runtime `dlopen` probe.**
1. Default builds ship `OdbcProviderFactory` (`crates/db/src/provider/odbc_provider.rs`)
   with **zero** link-time dependency on `libodbc`. It exposes the ODBC
   descriptor, connection schema (`dsn`, `connection-string`, `user`,
   `password` as `FormKind::Secret`), and a runtime driver-manager probe
   (`probe_driver_manager()`) that reports exactly what is installed on the host.
2. Full ODBC execution plugs in behind an optional Cargo feature
   (`features = ["odbc"]`, backed by `odbc-api`) or a `libloading` `dlopen`
   loader targeting `libodbc.2.dylib` / `libodbc.so.2` / `odbc32.dll` at
   connection time, so the core binary never carries a hard `DT_NEEDED` entry.
3. Because native providers (PostgreSQL, MySQL/MariaDB, MSSQL, SQLite, MongoDB,
   Redis, and declarative HTTP/JSON) already cover primary engines with full
   type fidelity, ODBC remains strictly a compatibility bridge for long-tail
   enterprise drivers (Oracle, Snowflake, DB2, SAP HANA, Teradata).

---

## 3. Security & Credential Handling

- Passwords entered in the ODBC connect form (`FormKind::Secret`) stay in
  Magma's `Credentials` / `secrets.json` and are injected into the ODBC
  connection string only inside `OdbcProviderFactory::open()`, never persisted
  in `ConnectionConfig` and never echoed into errors or logs.
- `build_connection_string()` escapes `;` / `}` in values using ODBC brace
  quoting (`{...}` with `}` doubled as `}}`) to prevent connection-string
  injection.
