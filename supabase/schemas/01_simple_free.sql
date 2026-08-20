-- Simple Free declarative schema for Supabase Postgres 17.
-- Offline-generated UUIDs are deliberately retained as primary keys so local-first
-- entities can sync without server-side ID remapping. This app's expected volume is
-- small enough that UUIDv4 index locality is not a material concern.

create table if not exists public.profiles (
  user_id uuid primary key references auth.users(id) on delete cascade,
  owner_name text not null default '',
  business_name text not null default '',
  email text not null default '',
  address text not null default '',
  registration_number text not null default '',
  vat_number text not null default '',
  iban text not null default '',
  currency text not null default 'EUR' check (currency ~ '^[A-Z]{3}$'),
  created_at timestamptz not null default now(),
  updated_at timestamptz not null default now()
);

create table if not exists public.clients (
  id uuid primary key default gen_random_uuid(),
  user_id uuid not null references auth.users(id) on delete cascade,
  name text not null check (length(trim(name)) > 0),
  company_name text not null default '',
  billing_email text not null default '',
  address text not null default '',
  country text not null default '',
  vat_number text not null default '',
  currency text not null default 'EUR' check (currency ~ '^[A-Z]{3}$'),
  payment_terms_days smallint not null default 30 check (payment_terms_days between 0 and 365),
  invoice_reference text not null default '',
  archived boolean not null default false,
  created_at timestamptz not null default now(),
  updated_at timestamptz not null default now()
);

create table if not exists public.client_rates (
  id uuid primary key default gen_random_uuid(),
  user_id uuid not null references auth.users(id) on delete cascade,
  client_id uuid not null references public.clients(id) on delete cascade,
  label text not null check (length(trim(label)) > 0),
  unit text not null check (unit in ('day', 'hour')),
  amount numeric(14,2) not null check (amount > 0),
  is_default boolean not null default false,
  active_from date,
  active_until date,
  created_at timestamptz not null default now(),
  check (active_until is null or active_from is null or active_until >= active_from)
);

create table if not exists public.invoices (
  id uuid primary key default gen_random_uuid(),
  user_id uuid not null references auth.users(id) on delete cascade,
  client_id uuid not null references public.clients(id) on delete restrict,
  number text not null,
  issue_date date not null,
  due_date date not null,
  period_start date not null,
  period_end date not null,
  amount numeric(14,2) not null check (amount >= 0),
  currency text not null default 'EUR' check (currency ~ '^[A-Z]{3}$'),
  status text not null default 'draft' check (status in ('draft', 'issued', 'sent', 'paid', 'overdue', 'cancelled')),
  paid_at date,
  note text not null default '',
  created_at timestamptz not null default now(),
  updated_at timestamptz not null default now(),
  unique (user_id, number),
  check (due_date >= issue_date),
  check (period_end >= period_start),
  check ((status = 'paid' and paid_at is not null) or status <> 'paid')
);

create table if not exists public.activity_entries (
  id uuid primary key default gen_random_uuid(),
  user_id uuid not null references auth.users(id) on delete cascade,
  client_id uuid not null references public.clients(id) on delete restrict,
  invoice_id uuid references public.invoices(id) on delete set null,
  activity_date date not null,
  quantity numeric(8,2) not null check (quantity > 0),
  unit text not null check (unit in ('day', 'hour')),
  rate numeric(14,2) not null check (rate > 0),
  currency text not null default 'EUR' check (currency ~ '^[A-Z]{3}$'),
  note text not null default '',
  created_at timestamptz not null default now(),
  updated_at timestamptz not null default now()
);

create table if not exists public.invoice_items (
  id uuid primary key default gen_random_uuid(),
  user_id uuid not null references auth.users(id) on delete cascade,
  invoice_id uuid not null references public.invoices(id) on delete cascade,
  description text not null,
  quantity numeric(10,2) not null check (quantity > 0),
  unit text not null check (unit in ('day', 'hour', 'item')),
  unit_price numeric(14,2) not null check (unit_price >= 0),
  tax_rate numeric(5,2) not null default 0 check (tax_rate between 0 and 100),
  position smallint not null default 0 check (position >= 0),
  created_at timestamptz not null default now()
);

create table if not exists public.payments (
  id uuid primary key default gen_random_uuid(),
  user_id uuid not null references auth.users(id) on delete cascade,
  invoice_id uuid not null references public.invoices(id) on delete restrict,
  amount numeric(14,2) not null check (amount > 0),
  currency text not null default 'EUR' check (currency ~ '^[A-Z]{3}$'),
  paid_at date not null,
  source text not null default 'manual' check (source in ('manual', 'revolut')),
  external_reference text,
  created_at timestamptz not null default now()
);

-- Foreign-key, ownership and expected reporting access paths.
create index if not exists clients_user_id_idx on public.clients (user_id);
create index if not exists clients_user_active_idx on public.clients (user_id, archived);
create index if not exists client_rates_user_id_idx on public.client_rates (user_id);
create index if not exists client_rates_client_id_idx on public.client_rates (client_id);
create unique index if not exists client_rates_one_default_idx on public.client_rates (client_id, unit) where is_default;
create index if not exists invoices_user_id_idx on public.invoices (user_id);
create index if not exists invoices_client_id_idx on public.invoices (client_id);
create index if not exists invoices_user_status_due_idx on public.invoices (user_id, status, due_date);
create index if not exists activity_entries_user_id_idx on public.activity_entries (user_id);
create index if not exists activity_entries_client_id_idx on public.activity_entries (client_id);
create index if not exists activity_entries_invoice_id_idx on public.activity_entries (invoice_id);
create index if not exists activity_entries_user_date_idx on public.activity_entries (user_id, activity_date);
create index if not exists activity_entries_unbilled_idx on public.activity_entries (user_id, activity_date) where invoice_id is null;
create index if not exists invoice_items_user_id_idx on public.invoice_items (user_id);
create index if not exists invoice_items_invoice_id_idx on public.invoice_items (invoice_id);
create index if not exists payments_user_id_idx on public.payments (user_id);
create index if not exists payments_invoice_id_idx on public.payments (invoice_id);

alter table public.profiles enable row level security;
alter table public.clients enable row level security;
alter table public.client_rates enable row level security;
alter table public.activity_entries enable row level security;
alter table public.invoices enable row level security;
alter table public.invoice_items enable row level security;
alter table public.payments enable row level security;

-- One consistent owner policy per operation. UPDATE has both USING and WITH CHECK.
create policy profiles_select_own on public.profiles for select to authenticated using ((select auth.uid()) = user_id);
create policy profiles_insert_own on public.profiles for insert to authenticated with check ((select auth.uid()) = user_id);
create policy profiles_update_own on public.profiles for update to authenticated using ((select auth.uid()) = user_id) with check ((select auth.uid()) = user_id);
create policy profiles_delete_own on public.profiles for delete to authenticated using ((select auth.uid()) = user_id);

create policy clients_select_own on public.clients for select to authenticated using ((select auth.uid()) = user_id);
create policy clients_insert_own on public.clients for insert to authenticated with check ((select auth.uid()) = user_id);
create policy clients_update_own on public.clients for update to authenticated using ((select auth.uid()) = user_id) with check ((select auth.uid()) = user_id);
create policy clients_delete_own on public.clients for delete to authenticated using ((select auth.uid()) = user_id);

create policy client_rates_select_own on public.client_rates for select to authenticated using ((select auth.uid()) = user_id);
create policy client_rates_insert_own on public.client_rates for insert to authenticated with check ((select auth.uid()) = user_id);
create policy client_rates_update_own on public.client_rates for update to authenticated using ((select auth.uid()) = user_id) with check ((select auth.uid()) = user_id);
create policy client_rates_delete_own on public.client_rates for delete to authenticated using ((select auth.uid()) = user_id);

create policy activity_entries_select_own on public.activity_entries for select to authenticated using ((select auth.uid()) = user_id);
create policy activity_entries_insert_own on public.activity_entries for insert to authenticated with check ((select auth.uid()) = user_id);
create policy activity_entries_update_own on public.activity_entries for update to authenticated using ((select auth.uid()) = user_id) with check ((select auth.uid()) = user_id);
create policy activity_entries_delete_own on public.activity_entries for delete to authenticated using ((select auth.uid()) = user_id);

create policy invoices_select_own on public.invoices for select to authenticated using ((select auth.uid()) = user_id);
create policy invoices_insert_own on public.invoices for insert to authenticated with check ((select auth.uid()) = user_id);
create policy invoices_update_own on public.invoices for update to authenticated using ((select auth.uid()) = user_id) with check ((select auth.uid()) = user_id);
create policy invoices_delete_own on public.invoices for delete to authenticated using ((select auth.uid()) = user_id);

create policy invoice_items_select_own on public.invoice_items for select to authenticated using ((select auth.uid()) = user_id);
create policy invoice_items_insert_own on public.invoice_items for insert to authenticated with check ((select auth.uid()) = user_id);
create policy invoice_items_update_own on public.invoice_items for update to authenticated using ((select auth.uid()) = user_id) with check ((select auth.uid()) = user_id);
create policy invoice_items_delete_own on public.invoice_items for delete to authenticated using ((select auth.uid()) = user_id);

create policy payments_select_own on public.payments for select to authenticated using ((select auth.uid()) = user_id);
create policy payments_insert_own on public.payments for insert to authenticated with check ((select auth.uid()) = user_id);
create policy payments_update_own on public.payments for update to authenticated using ((select auth.uid()) = user_id) with check ((select auth.uid()) = user_id);
create policy payments_delete_own on public.payments for delete to authenticated using ((select auth.uid()) = user_id);

-- New Supabase projects no longer auto-expose tables to the Data API.
grant usage on schema public to authenticated;
grant select, insert, update, delete on public.profiles to authenticated;
grant select, insert, update, delete on public.clients to authenticated;
grant select, insert, update, delete on public.client_rates to authenticated;
grant select, insert, update, delete on public.activity_entries to authenticated;
grant select, insert, update, delete on public.invoices to authenticated;
grant select, insert, update, delete on public.invoice_items to authenticated;
grant select, insert, update, delete on public.payments to authenticated;

