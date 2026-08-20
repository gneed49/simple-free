# Architecture

```text
Leptos (WASM)
  ├─ local-first repository (available day one)
  └─ future HTTP sync
          ↓
       Axum API
          ↓
   SQLx connection pool
          ↓
 Supabase PostgreSQL + RLS
```

The frontend and API share the `simple-free-domain` crate. This keeps billing rules, serialization and validation consistent without sharing infrastructure code.

## Modules

- `clients`: client identity, billing details and multiple rates
- `activity`: daily quantities in days or hours, with a snapshotted rate
- `billing`: invoices and payment lifecycle
- `reporting`: CRA and dashboard projections

## Local-first decision

The local repository makes the product fully usable before Supabase is provisioned and keeps the Tauri app useful offline. Remote sync can be introduced behind the same domain boundary without redesigning the UI.

