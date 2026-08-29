-- Real ownership tests: two authenticated identities and forbidden cross-access.
begin;
select plan(16);

insert into auth.users (id, email, confirmed_at)
values
  ('11111111-1111-4111-8111-111111111111', 'alice@example.test', now()),
  ('22222222-2222-4222-8222-222222222222', 'bob@example.test', now());

set local role authenticated;
select set_config('request.jwt.claim.sub', '11111111-1111-4111-8111-111111111111', true);
select set_config('request.jwt.claim.role', 'authenticated', true);

insert into public.profiles (user_id, owner_name)
values ('11111111-1111-4111-8111-111111111111', 'Alice');
insert into public.clients (id, user_id, name)
values ('aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa', '11111111-1111-4111-8111-111111111111', 'Client Alice');
insert into public.projects (id, user_id, client_id, name)
values ('aaaaaaaa-aaaa-4aaa-8aaa-bbbbbbbbbbbb', '11111111-1111-4111-8111-111111111111', 'aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa', 'Projet Alice');
insert into public.workspace_snapshots (user_id, payload, content_hash)
values ('11111111-1111-4111-8111-111111111111', '{}'::jsonb, repeat('0', 64));

select is((select count(*) from public.clients), 1::bigint, 'Alice voit son client');
select is((select count(*) from public.projects), 1::bigint, 'Alice voit son projet');
select is((select count(*) from public.workspace_snapshots), 1::bigint, 'Alice voit son instantane');

select set_config('request.jwt.claim.sub', '22222222-2222-4222-8222-222222222222', true);

select is((select count(*) from public.profiles), 0::bigint, 'Bob ne voit pas le profil Alice');
select is((select count(*) from public.clients), 0::bigint, 'Bob ne voit pas le client Alice');
select is((select count(*) from public.projects), 0::bigint, 'Bob ne voit pas le projet Alice');
select is((select count(*) from public.workspace_snapshots), 0::bigint, 'Bob ne voit pas l instantane Alice');

select throws_ok(
  $$insert into public.clients (user_id, name) values ('11111111-1111-4111-8111-111111111111', 'Intrusion')$$,
  '42501', null,
  'Bob ne peut pas creer une ligne au nom Alice'
);
select throws_ok(
  $$insert into public.projects (user_id, client_id, name) values ('22222222-2222-4222-8222-222222222222', 'aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa', 'Projet croise')$$,
  '42501', null,
  'Bob ne peut pas rattacher un projet au client Alice'
);
select throws_ok(
  $$insert into public.workspace_snapshots (user_id, payload, content_hash) values ('11111111-1111-4111-8111-111111111111', '{}'::jsonb, repeat('1', 64))$$,
  '42501', null,
  'Bob ne peut pas remplacer l instantane Alice'
);

select results_eq(
  $$with changed as (update public.clients set name = 'Pirate' where id = 'aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa' returning 1) select count(*) from changed$$,
  array[0::bigint],
  'La mise a jour croisee ne touche aucune ligne'
);
select results_eq(
  $$with removed as (delete from public.clients where id = 'aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa' returning 1) select count(*) from removed$$,
  array[0::bigint],
  'La suppression croisee ne touche aucune ligne'
);

insert into public.profiles (user_id, owner_name)
values ('22222222-2222-4222-8222-222222222222', 'Bob');
insert into public.clients (id, user_id, name)
values ('bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb', '22222222-2222-4222-8222-222222222222', 'Client Bob');
select is((select count(*) from public.clients), 1::bigint, 'Bob peut creer et voir son client');

select set_config('request.jwt.claim.sub', '11111111-1111-4111-8111-111111111111', true);
select is((select name from public.clients where id = 'aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa'), 'Client Alice', 'Le client Alice est intact');
select is((select count(*) from public.clients), 1::bigint, 'Alice ne voit pas le client Bob');
select is((select count(*) from public.audit_events), 0::bigint, 'Le journal est prive par defaut');

select * from finish();
rollback;
