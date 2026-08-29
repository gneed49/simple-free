-- Simple Free declarative schema for Supabase Postgres 17.
-- Offline-generated UUIDs are deliberately retained as primary keys so local-first
-- entities can sync without server-side ID remapping. This app's expected volume is
-- small enough that UUIDv4 index locality is not a material concern.

create table if not exists public.profiles (
  user_id uuid primary key references auth.users(id) on delete cascade,
  owner_name text not null default '',
  business_name text not null default '',
  legal_form text not null default '',
  email text not null default '',
  address text not null default '',
  address_line2 text not null default '',
  postal_code text not null default '',
  city text not null default '',
  region text not null default '',
  country_code text not null default 'FR' check (country_code ~ '^[A-Z]{2}$'),
  registration_number text not null default '',
  siren text not null default '',
  siret text not null default '',
  vat_number text not null default '',
  iban text not null default '',
  bic_swift text not null default '',
  currency text not null default 'EUR' check (currency ~ '^[A-Z]{3}$'),
  tax_mode text not null default 'vat' check (tax_mode in ('vat', 'exempt')),
  vat_on_debits boolean not null default false,
  default_tax_rate numeric(5,2) not null default 20 check (default_tax_rate between 0 and 100),
  vat_exemption_text text not null default '',
  early_payment_discount text not null default '',
  late_penalty_text text not null default '',
  recovery_indemnity numeric(14,2) not null default 40 check (recovery_indemnity >= 0),
  payment_terms_text text not null default '',
  default_invoice_template text not null default 'modern' check (default_invoice_template in ('classic', 'modern', 'compact')),
  custom_fields jsonb not null default '[]'::jsonb check (jsonb_typeof(custom_fields) = 'array'),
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
  address_line2 text not null default '',
  postal_code text not null default '',
  city text not null default '',
  region text not null default '',
  country_code text not null default 'FR' check (country_code ~ '^[A-Z]{2}$'),
  billing_address jsonb,
  delivery_address jsonb,
  siren text not null default '',
  vat_number text not null default '',
  currency text not null default 'EUR' check (currency ~ '^[A-Z]{3}$'),
  payment_terms_days smallint not null default 30 check (payment_terms_days between 0 and 365),
  invoice_reference text not null default '',
  custom_fields jsonb not null default '[]'::jsonb check (jsonb_typeof(custom_fields) = 'array'),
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

create table if not exists public.projects (
  id uuid primary key default gen_random_uuid(),
  user_id uuid not null references auth.users(id) on delete cascade,
  client_id uuid not null references public.clients(id) on delete restrict,
  name text not null check (length(trim(name)) > 0),
  code text not null default '',
  status text not null default 'active' check (status in ('active', 'paused', 'completed')),
  budget numeric(14,2) not null default 0 check (budget >= 0),
  currency text not null default 'EUR' check (currency ~ '^[A-Z]{3}$'),
  notes text not null default '',
  created_at timestamptz not null default now(),
  updated_at timestamptz not null default now()
);

create table if not exists public.invoices (
  id uuid primary key default gen_random_uuid(),
  user_id uuid not null references auth.users(id) on delete cascade,
  client_id uuid not null references public.clients(id) on delete restrict,
  kind text not null default 'invoice' check (kind in ('invoice', 'credit_note', 'corrective')),
  source_invoice_id uuid references public.invoices(id) on delete restrict,
  correction_reason text not null default '',
  number text not null,
  issue_date date not null,
  due_date date not null,
  service_date date not null,
  period_start date not null,
  period_end date not null,
  subtotal numeric(14,2) not null default 0 check (subtotal >= 0),
  tax_total numeric(14,2) not null default 0 check (tax_total >= 0),
  total numeric(14,2) not null default 0 check (total >= 0),
  currency text not null default 'EUR' check (currency ~ '^[A-Z]{3}$'),
  status text not null default 'draft' check (status in ('draft', 'issued', 'sent', 'paid', 'overdue', 'cancelled')),
  paid_at date,
  template text not null default 'modern' check (template in ('classic', 'modern', 'compact')),
  vat_on_debits boolean not null default false,
  terms jsonb not null default '{}'::jsonb check (jsonb_typeof(terms) = 'object'),
  issuer_snapshot jsonb not null check (jsonb_typeof(issuer_snapshot) = 'object'),
  customer_snapshot jsonb not null check (jsonb_typeof(customer_snapshot) = 'object'),
  purchase_order text not null default '',
  operation_category text not null default 'Prestation de services',
  note text not null default '',
  custom_fields jsonb not null default '[]'::jsonb check (jsonb_typeof(custom_fields) = 'array'),
  revision_count integer not null default 0 check (revision_count >= 0),
  locked_at timestamptz,
  created_at timestamptz not null default now(),
  updated_at timestamptz not null default now(),
  unique (user_id, number),
  check (due_date >= issue_date),
  check (period_end >= period_start),
  check (total = subtotal + tax_total),
  check (source_invoice_id is null or source_invoice_id <> id),
  check ((status = 'paid' and paid_at is not null) or status <> 'paid')
);

create table if not exists public.activity_entries (
  id uuid primary key default gen_random_uuid(),
  user_id uuid not null references auth.users(id) on delete cascade,
  client_id uuid not null references public.clients(id) on delete restrict,
  project_id uuid references public.projects(id) on delete set null,
  invoice_id uuid references public.invoices(id) on delete set null,
  activity_date date not null,
  quantity numeric(8,2) not null check (quantity > 0),
  unit text not null check (unit in ('day', 'hour')),
  rate numeric(14,2) not null check (rate > 0),
  currency text not null default 'EUR' check (currency ~ '^[A-Z]{3}$'),
  note text not null default '',
  created_at timestamptz not null default now(),
  updated_at timestamptz not null default now()
  ,check (
    (unit = 'day' and quantity in (0.5, 1.0))
    or (unit = 'hour' and mod(quantity, 0.5) = 0)
  )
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
  tax_exemption text not null default '',
  source_activity_ids uuid[] not null default '{}',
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
  method text not null default 'manual',
  reference text not null default '',
  recorded_at timestamptz not null default now()
);

create table if not exists public.quotes (
  id uuid primary key default gen_random_uuid(),
  user_id uuid not null references auth.users(id) on delete cascade,
  client_id uuid not null references public.clients(id) on delete restrict,
  number text not null,
  issue_date date not null,
  valid_until date not null,
  currency text not null default 'EUR' check (currency ~ '^[A-Z]{3}$'),
  status text not null default 'draft' check (status in ('draft', 'sent', 'accepted', 'rejected', 'expired', 'converted')),
  note text not null default '',
  converted_invoice_id uuid references public.invoices(id) on delete set null,
  created_at timestamptz not null default now(),
  updated_at timestamptz not null default now(),
  unique (user_id, number),
  check (valid_until >= issue_date)
);

create table if not exists public.quote_items (
  id uuid primary key default gen_random_uuid(),
  user_id uuid not null references auth.users(id) on delete cascade,
  quote_id uuid not null references public.quotes(id) on delete cascade,
  description text not null check (length(trim(description)) > 0),
  quantity numeric(10,2) not null check (quantity > 0),
  unit text not null check (unit in ('day', 'hour', 'item')),
  unit_price numeric(14,2) not null check (unit_price >= 0),
  tax_rate numeric(5,2) not null default 0 check (tax_rate between 0 and 100),
  tax_exemption text not null default '',
  position smallint not null default 0 check (position >= 0),
  created_at timestamptz not null default now()
);

create table if not exists public.collection_reminders (
  id uuid primary key default gen_random_uuid(),
  user_id uuid not null references auth.users(id) on delete cascade,
  invoice_id uuid not null references public.invoices(id) on delete cascade,
  sent_on date not null,
  channel text not null check (channel in ('email', 'phone', 'letter', 'other')),
  note text not null default '',
  recorded_at timestamptz not null default now()
);

create table if not exists public.running_timers (
  id uuid primary key default gen_random_uuid(),
  user_id uuid not null unique references auth.users(id) on delete cascade,
  project_id uuid not null references public.projects(id) on delete cascade,
  client_id uuid not null references public.clients(id) on delete restrict,
  note text not null default '',
  started_at timestamptz not null,
  created_at timestamptz not null default now()
);

create table if not exists public.audit_events (
  id uuid primary key default gen_random_uuid(),
  user_id uuid not null references auth.users(id) on delete cascade,
  entity_type text not null,
  entity_id uuid not null,
  action text not null,
  detail text not null default '',
  occurred_at timestamptz not null default now()
);

-- Canonical encrypted-at-rest-on-device snapshot used by the smart sync API.
-- The server never accepts a user_id from the client: it derives it from the
-- validated session and RLS still enforces ownership in Postgres.
create table if not exists public.workspace_snapshots (
  user_id uuid primary key references auth.users(id) on delete cascade,
  payload jsonb not null check (jsonb_typeof(payload) = 'object'),
  content_hash text not null check (content_hash ~ '^[0-9a-f]{64}$'),
  revision bigint not null default 1 check (revision > 0),
  updated_at timestamptz not null default now()
);

-- A row-level CHECK cannot enforce the cumulative one-day ceiling. Serialize
-- entries for one owner/date and reject a total above one full day.
create or replace function public.enforce_daily_activity_limit()
returns trigger
language plpgsql
set search_path = ''
as $$
declare
  existing_quantity numeric(8,2);
begin
  if new.unit = 'day' then
    perform pg_advisory_xact_lock(hashtextextended(new.user_id::text || new.activity_date::text, 0));
    select coalesce(sum(quantity), 0)
      into existing_quantity
      from public.activity_entries
      where user_id = new.user_id
        and activity_date = new.activity_date
        and unit = 'day'
        and id <> new.id;
    if existing_quantity + new.quantity > 1 then
      raise exception 'daily day quantity cannot exceed 1';
    end if;
  end if;
  return new;
end;
$$;

drop trigger if exists activity_entries_daily_limit on public.activity_entries;
create trigger activity_entries_daily_limit
before insert or update of activity_date, quantity, unit on public.activity_entries
for each row execute function public.enforce_daily_activity_limit();

revoke execute on function public.enforce_daily_activity_limit() from public, anon, authenticated;
grant execute on function public.enforce_daily_activity_limit() to postgres, service_role;

-- Foreign-key, ownership and expected reporting access paths.
create index if not exists clients_user_id_idx on public.clients (user_id);
create index if not exists clients_user_active_idx on public.clients (user_id, archived);
create index if not exists client_rates_user_id_idx on public.client_rates (user_id);
create index if not exists client_rates_client_id_idx on public.client_rates (client_id);
create unique index if not exists client_rates_one_default_idx on public.client_rates (client_id, unit) where is_default;
create index if not exists projects_user_id_idx on public.projects (user_id);
create index if not exists projects_client_id_idx on public.projects (client_id);
create index if not exists projects_user_status_idx on public.projects (user_id, status);
create index if not exists invoices_user_id_idx on public.invoices (user_id);
create index if not exists invoices_client_id_idx on public.invoices (client_id);
create index if not exists invoices_user_status_due_idx on public.invoices (user_id, status, due_date);
create index if not exists invoices_user_issue_number_idx on public.invoices (user_id, issue_date, number);
create index if not exists activity_entries_user_id_idx on public.activity_entries (user_id);
create index if not exists activity_entries_client_id_idx on public.activity_entries (client_id);
create index if not exists activity_entries_invoice_id_idx on public.activity_entries (invoice_id);
create index if not exists activity_entries_project_id_idx on public.activity_entries (project_id);
create index if not exists activity_entries_user_date_idx on public.activity_entries (user_id, activity_date);
create index if not exists activity_entries_unbilled_idx on public.activity_entries (user_id, activity_date) where invoice_id is null;
create index if not exists invoice_items_user_id_idx on public.invoice_items (user_id);
create index if not exists invoice_items_invoice_id_idx on public.invoice_items (invoice_id);
create index if not exists invoice_items_source_activity_ids_idx on public.invoice_items using gin (source_activity_ids);
create index if not exists payments_user_id_idx on public.payments (user_id);
create index if not exists payments_invoice_id_idx on public.payments (invoice_id);
create index if not exists quotes_user_id_idx on public.quotes (user_id);
create index if not exists quotes_client_id_idx on public.quotes (client_id);
create index if not exists quotes_converted_invoice_id_idx on public.quotes (converted_invoice_id);
create index if not exists quotes_user_status_idx on public.quotes (user_id, status);
create index if not exists quote_items_user_id_idx on public.quote_items (user_id);
create index if not exists quote_items_quote_id_idx on public.quote_items (quote_id);
create index if not exists collection_reminders_user_id_idx on public.collection_reminders (user_id);
create index if not exists collection_reminders_invoice_id_idx on public.collection_reminders (invoice_id);
create index if not exists running_timers_project_id_idx on public.running_timers (project_id);
create index if not exists running_timers_client_id_idx on public.running_timers (client_id);
create index if not exists audit_events_user_id_idx on public.audit_events (user_id);
create index if not exists audit_events_entity_idx on public.audit_events (user_id, entity_type, entity_id);
create index if not exists audit_events_occurred_idx on public.audit_events (user_id, occurred_at desc);

alter table public.profiles enable row level security;
alter table public.clients enable row level security;
alter table public.client_rates enable row level security;
alter table public.projects enable row level security;
alter table public.activity_entries enable row level security;
alter table public.invoices enable row level security;
alter table public.invoice_items enable row level security;
alter table public.payments enable row level security;
alter table public.quotes enable row level security;
alter table public.quote_items enable row level security;
alter table public.collection_reminders enable row level security;
alter table public.running_timers enable row level security;
alter table public.audit_events enable row level security;
alter table public.workspace_snapshots enable row level security;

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
create policy client_rates_insert_own on public.client_rates for insert to authenticated with check ((select auth.uid()) = user_id and exists (select 1 from public.clients where clients.id = client_id and clients.user_id = (select auth.uid())));
create policy client_rates_update_own on public.client_rates for update to authenticated using ((select auth.uid()) = user_id) with check ((select auth.uid()) = user_id and exists (select 1 from public.clients where clients.id = client_id and clients.user_id = (select auth.uid())));
create policy client_rates_delete_own on public.client_rates for delete to authenticated using ((select auth.uid()) = user_id);

create policy projects_select_own on public.projects for select to authenticated using ((select auth.uid()) = user_id);
create policy projects_insert_own on public.projects for insert to authenticated with check ((select auth.uid()) = user_id and exists (select 1 from public.clients where clients.id = client_id and clients.user_id = (select auth.uid())));
create policy projects_update_own on public.projects for update to authenticated using ((select auth.uid()) = user_id) with check ((select auth.uid()) = user_id and exists (select 1 from public.clients where clients.id = client_id and clients.user_id = (select auth.uid())));
create policy projects_delete_own on public.projects for delete to authenticated using ((select auth.uid()) = user_id);

create policy activity_entries_select_own on public.activity_entries for select to authenticated using ((select auth.uid()) = user_id);
create policy activity_entries_insert_own on public.activity_entries for insert to authenticated with check ((select auth.uid()) = user_id and exists (select 1 from public.clients where clients.id = client_id and clients.user_id = (select auth.uid())) and (project_id is null or exists (select 1 from public.projects where projects.id = project_id and projects.user_id = (select auth.uid()))) and (invoice_id is null or exists (select 1 from public.invoices where invoices.id = invoice_id and invoices.user_id = (select auth.uid()))));
create policy activity_entries_update_own on public.activity_entries for update to authenticated using ((select auth.uid()) = user_id) with check ((select auth.uid()) = user_id and exists (select 1 from public.clients where clients.id = client_id and clients.user_id = (select auth.uid())) and (project_id is null or exists (select 1 from public.projects where projects.id = project_id and projects.user_id = (select auth.uid()))) and (invoice_id is null or exists (select 1 from public.invoices where invoices.id = invoice_id and invoices.user_id = (select auth.uid()))));
create policy activity_entries_delete_own on public.activity_entries for delete to authenticated using ((select auth.uid()) = user_id);

create policy invoices_select_own on public.invoices for select to authenticated using ((select auth.uid()) = user_id);
create policy invoices_insert_own on public.invoices for insert to authenticated with check ((select auth.uid()) = user_id and exists (select 1 from public.clients where clients.id = client_id and clients.user_id = (select auth.uid())) and (source_invoice_id is null or exists (select 1 from public.invoices as source where source.id = source_invoice_id and source.user_id = (select auth.uid()))));
create policy invoices_update_own on public.invoices for update to authenticated using ((select auth.uid()) = user_id) with check ((select auth.uid()) = user_id and exists (select 1 from public.clients where clients.id = client_id and clients.user_id = (select auth.uid())) and (source_invoice_id is null or exists (select 1 from public.invoices as source where source.id = source_invoice_id and source.user_id = (select auth.uid()))));
create policy invoices_delete_own on public.invoices for delete to authenticated using ((select auth.uid()) = user_id);

create policy invoice_items_select_own on public.invoice_items for select to authenticated using ((select auth.uid()) = user_id);
create policy invoice_items_insert_own on public.invoice_items for insert to authenticated with check ((select auth.uid()) = user_id and exists (select 1 from public.invoices where invoices.id = invoice_id and invoices.user_id = (select auth.uid())));
create policy invoice_items_update_own on public.invoice_items for update to authenticated using ((select auth.uid()) = user_id) with check ((select auth.uid()) = user_id and exists (select 1 from public.invoices where invoices.id = invoice_id and invoices.user_id = (select auth.uid())));
create policy invoice_items_delete_own on public.invoice_items for delete to authenticated using ((select auth.uid()) = user_id);

create policy payments_select_own on public.payments for select to authenticated using ((select auth.uid()) = user_id);
create policy payments_insert_own on public.payments for insert to authenticated with check ((select auth.uid()) = user_id and exists (select 1 from public.invoices where invoices.id = invoice_id and invoices.user_id = (select auth.uid())));
create policy payments_update_own on public.payments for update to authenticated using ((select auth.uid()) = user_id) with check ((select auth.uid()) = user_id and exists (select 1 from public.invoices where invoices.id = invoice_id and invoices.user_id = (select auth.uid())));
create policy payments_delete_own on public.payments for delete to authenticated using ((select auth.uid()) = user_id);

create policy quotes_select_own on public.quotes for select to authenticated using ((select auth.uid()) = user_id);
create policy quotes_insert_own on public.quotes for insert to authenticated with check ((select auth.uid()) = user_id and exists (select 1 from public.clients where clients.id = client_id and clients.user_id = (select auth.uid())) and (converted_invoice_id is null or exists (select 1 from public.invoices where invoices.id = converted_invoice_id and invoices.user_id = (select auth.uid()))));
create policy quotes_update_own on public.quotes for update to authenticated using ((select auth.uid()) = user_id) with check ((select auth.uid()) = user_id and exists (select 1 from public.clients where clients.id = client_id and clients.user_id = (select auth.uid())) and (converted_invoice_id is null or exists (select 1 from public.invoices where invoices.id = converted_invoice_id and invoices.user_id = (select auth.uid()))));
create policy quotes_delete_own on public.quotes for delete to authenticated using ((select auth.uid()) = user_id);

create policy quote_items_select_own on public.quote_items for select to authenticated using ((select auth.uid()) = user_id);
create policy quote_items_insert_own on public.quote_items for insert to authenticated with check ((select auth.uid()) = user_id and exists (select 1 from public.quotes where quotes.id = quote_id and quotes.user_id = (select auth.uid())));
create policy quote_items_update_own on public.quote_items for update to authenticated using ((select auth.uid()) = user_id) with check ((select auth.uid()) = user_id and exists (select 1 from public.quotes where quotes.id = quote_id and quotes.user_id = (select auth.uid())));
create policy quote_items_delete_own on public.quote_items for delete to authenticated using ((select auth.uid()) = user_id);

create policy collection_reminders_select_own on public.collection_reminders for select to authenticated using ((select auth.uid()) = user_id);
create policy collection_reminders_insert_own on public.collection_reminders for insert to authenticated with check ((select auth.uid()) = user_id and exists (select 1 from public.invoices where invoices.id = invoice_id and invoices.user_id = (select auth.uid())));
create policy collection_reminders_update_own on public.collection_reminders for update to authenticated using ((select auth.uid()) = user_id) with check ((select auth.uid()) = user_id and exists (select 1 from public.invoices where invoices.id = invoice_id and invoices.user_id = (select auth.uid())));
create policy collection_reminders_delete_own on public.collection_reminders for delete to authenticated using ((select auth.uid()) = user_id);

create policy running_timers_select_own on public.running_timers for select to authenticated using ((select auth.uid()) = user_id);
create policy running_timers_insert_own on public.running_timers for insert to authenticated with check ((select auth.uid()) = user_id and exists (select 1 from public.projects where projects.id = project_id and projects.user_id = (select auth.uid())) and exists (select 1 from public.clients where clients.id = client_id and clients.user_id = (select auth.uid())));
create policy running_timers_update_own on public.running_timers for update to authenticated using ((select auth.uid()) = user_id) with check ((select auth.uid()) = user_id and exists (select 1 from public.projects where projects.id = project_id and projects.user_id = (select auth.uid())) and exists (select 1 from public.clients where clients.id = client_id and clients.user_id = (select auth.uid())));
create policy running_timers_delete_own on public.running_timers for delete to authenticated using ((select auth.uid()) = user_id);

create policy audit_events_select_own on public.audit_events for select to authenticated using ((select auth.uid()) = user_id);
create policy audit_events_insert_own on public.audit_events for insert to authenticated with check ((select auth.uid()) = user_id);
create policy audit_events_delete_own on public.audit_events for delete to authenticated using ((select auth.uid()) = user_id);

create policy workspace_snapshots_select_own on public.workspace_snapshots for select to authenticated using ((select auth.uid()) = user_id);
create policy workspace_snapshots_insert_own on public.workspace_snapshots for insert to authenticated with check ((select auth.uid()) = user_id);
create policy workspace_snapshots_update_own on public.workspace_snapshots for update to authenticated using ((select auth.uid()) = user_id) with check ((select auth.uid()) = user_id);
create policy workspace_snapshots_delete_own on public.workspace_snapshots for delete to authenticated using ((select auth.uid()) = user_id);

-- New Supabase projects no longer auto-expose tables to the Data API.
grant usage on schema public to authenticated;
revoke all on public.profiles, public.clients, public.client_rates, public.projects, public.activity_entries, public.invoices, public.invoice_items, public.payments, public.quotes, public.quote_items, public.collection_reminders, public.running_timers, public.audit_events, public.workspace_snapshots from anon, authenticated;
grant select, insert, update, delete on public.profiles to authenticated;
grant select, insert, update, delete on public.clients to authenticated;
grant select, insert, update, delete on public.client_rates to authenticated;
grant select, insert, update, delete on public.projects to authenticated;
grant select, insert, update, delete on public.activity_entries to authenticated;
grant select, insert, update, delete on public.invoices to authenticated;
grant select, insert, update, delete on public.invoice_items to authenticated;
grant select, insert, update, delete on public.payments to authenticated;
grant select, insert, update, delete on public.quotes to authenticated;
grant select, insert, update, delete on public.quote_items to authenticated;
grant select, insert, update, delete on public.collection_reminders to authenticated;
grant select, insert, update, delete on public.running_timers to authenticated;
grant select, insert, delete on public.audit_events to authenticated;
grant select, insert, update, delete on public.workspace_snapshots to authenticated;
grant all on public.profiles, public.clients, public.client_rates, public.projects, public.activity_entries, public.invoices, public.invoice_items, public.payments, public.quotes, public.quote_items, public.collection_reminders, public.running_timers, public.audit_events, public.workspace_snapshots to service_role;
