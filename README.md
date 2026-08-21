# Simple Free

Simple Free is a local-first freelance operations app built entirely with Rust application code:

- **Leptos + WebAssembly** for the interface
- **Tauri 2** for desktop and mobile packaging
- **Axum** for the HTTP API
- **SQLx + Supabase Postgres** for cloud persistence

The app works immediately in local mode. Clients, activities and invoices are persisted in the WebView storage; the prepared API and Supabase schema can be enabled once a Supabase project exists.

## Run the interface in a browser

```bash
cd apps/frontend
trunk serve
```

Open <http://127.0.0.1:1420>.

## Run the Tauri application

```bash
cd apps/desktop
cargo tauri dev
```

## Build Linux installers

Build the AppImage and RPM together so the Rust application is compiled only once:

```bash
cd apps/desktop
cargo tauri build --bundles appimage,rpm
```

The generated packages are written to:

- `target/release/bundle/appimage/`
- `target/release/bundle/rpm/`

An AppImage is portable: make it executable, then launch it directly. On Fedora,
install the RPM with `sudo dnf install ./path/to/package.rpm`.

## Run the API

```bash
cp .env.example .env
cargo run -p simple-free-api
```

Without `DATABASE_URL`, `/health` remains available and reports that cloud persistence is not configured. Add the Supabase connection string to enable the database-backed API.

## Quality checks

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cd apps/frontend && trunk build
cd ../desktop && cargo tauri build --debug --no-bundle
```

## Data architecture

Activity is the source of truth. CRA views, invoices and dashboard metrics are projections of activity and billing data. Monetary values are stored as integer cents in Rust and `numeric(14,2)` in PostgreSQL.

The declarative Supabase schema lives in `supabase/schemas/01_simple_free.sql`. Every exposed table has RLS policies scoped to `auth.uid()` and indexed ownership/foreign-key columns.
