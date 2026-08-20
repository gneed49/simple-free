-- Run after linking the future Supabase project.
-- Each assertion should return zero rows for a different authenticated user.
begin;
select plan(7);
select results_eq('select count(*) from public.profiles', array[0::bigint], 'profiles are owner-scoped');
select results_eq('select count(*) from public.clients', array[0::bigint], 'clients are owner-scoped');
select results_eq('select count(*) from public.client_rates', array[0::bigint], 'rates are owner-scoped');
select results_eq('select count(*) from public.activity_entries', array[0::bigint], 'activities are owner-scoped');
select results_eq('select count(*) from public.invoices', array[0::bigint], 'invoices are owner-scoped');
select results_eq('select count(*) from public.invoice_items', array[0::bigint], 'invoice items are owner-scoped');
select results_eq('select count(*) from public.payments', array[0::bigint], 'payments are owner-scoped');
select * from finish();
rollback;

