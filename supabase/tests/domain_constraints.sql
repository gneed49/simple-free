-- Run with `supabase test db` after starting the local Supabase stack.
begin;
select plan(13);

select col_type_is('public', 'profiles', 'default_invoice_template', 'text', 'profile stores default invoice template');
select col_type_is('public', 'profiles', 'custom_fields', 'jsonb', 'profile stores ordered custom fields');
select col_type_is('public', 'clients', 'country_code', 'text', 'client stores an ISO country');
select col_type_is('public', 'clients', 'currency', 'text', 'client stores an ISO currency');
select col_type_is('public', 'invoices', 'issuer_snapshot', 'jsonb', 'invoice freezes issuer data');
select col_type_is('public', 'invoices', 'customer_snapshot', 'jsonb', 'invoice freezes customer data');
select col_type_is('public', 'invoices', 'template', 'text', 'invoice stores its template');
select col_type_is('public', 'invoices', 'revision_count', 'integer', 'invoice tracks modifications');
select col_type_is('public', 'invoice_items', 'source_activity_ids', 'uuid[]', 'line reconciles source activities');
select col_type_is('public', 'invoice_items', 'tax_exemption', 'text', 'line stores an exemption');
select has_index('public', 'invoices', 'invoices_user_issue_number_idx', 'chronological invoice lookup is indexed');
select has_index('public', 'invoice_items', 'invoice_items_source_activity_ids_idx', 'activity sources are indexed');
select has_trigger('public', 'activity_entries', 'activity_entries_daily_limit', 'daily ceiling is enforced');

select * from finish();
rollback;
