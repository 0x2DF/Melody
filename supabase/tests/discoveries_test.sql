begin;
create extension if not exists pgtap with schema extensions;
select plan(19);

insert into auth.users (id, email, raw_user_meta_data) values
  ('00000000-0000-0000-0000-00000000000a', 'ada@example.test', '{}'),
  ('00000000-0000-0000-0000-00000000000b', 'bob@example.test', '{}');

set local role authenticated;
set local request.jwt.claims to
  '{"sub": "00000000-0000-0000-0000-00000000000a", "role": "authenticated", "tier": "registered"}';

select lives_ok(
  $$ insert into public.discoveries (id, title, artist, track_key) values
     ('10000000-0000-0000-0000-000000000001', 'So Easy', 'Olivia Dean', repeat('a', 40)) $$,
  'a user can add a discovery');
select is((select user_id from public.discoveries), '00000000-0000-0000-0000-00000000000a'::uuid,
  'it belongs to them');
select throws_ok(
  $$ insert into public.discoveries (id, title, artist, track_key) values
     (gen_random_uuid(), 'So easy', 'olivia dean', repeat('a', 40)) $$,
  '23505', null, 'the same song is refused');
select throws_ok(
  $$ insert into public.discoveries (id) values (gen_random_uuid()) $$,
  '23514', null, 'a discovery needs an artist or a title');
select throws_ok(
  $$ insert into public.discoveries (id, title, reference_url)
     values (gen_random_uuid(), 'x', 'javascript:alert(1)') $$,
  '23514', null, 'a reference is an https link');
select throws_ok(
  $$ insert into public.discoveries (id, user_id, title) values
     (gen_random_uuid(), '00000000-0000-0000-0000-00000000000b', 'x') $$,
  '42501', null, 'a user cannot add to another list');
select throws_ok('delete from public.discoveries', '42501', null, 'rows are not deleted directly');

update public.discoveries set favorite = true, added_via = 'assistant',
  user_id = '00000000-0000-0000-0000-00000000000b';
select results_eq(
  'select favorite, added_via, user_id from public.discoveries',
  $$ values (true, 'user', '00000000-0000-0000-0000-00000000000a'::uuid) $$,
  'an edit cannot change the owner or who added it');

-- Another user.
set local request.jwt.claims to
  '{"sub": "00000000-0000-0000-0000-00000000000b", "role": "authenticated", "tier": "registered"}';
select is_empty('select 1 from public.discoveries', 'another user sees nothing');
update public.discoveries set title = 'changed';
select lives_ok(
  $$ insert into public.discoveries (id, title, artist, track_key) values
     (gen_random_uuid(), 'So Easy', 'Olivia Dean', repeat('a', 40)) $$,
  'two users can have the same song');

-- An assistant acting for Ada.
set local request.jwt.claims to '{"sub": "00000000-0000-0000-0000-00000000000a",
  "role": "authenticated", "tier": "registered", "client_id": "c"}';
select is((select title from public.discoveries), 'So Easy', 'another user changed nothing');
insert into public.discoveries (id, title) values ('10000000-0000-0000-0000-000000000002', 'New');
select is(
  (select added_via from public.discoveries where title = 'New'), 'assistant',
  'what an assistant adds is marked');
select throws_ok(
  'update public.discoveries set deleted_at = now()', '42501', null, 'an assistant cannot delete');

set local request.jwt.claims to
  '{"sub": "00000000-0000-0000-0000-00000000000a", "role": "authenticated", "tier": "registered"}';
update public.discoveries set deleted_at = now() where title = 'So Easy';
select lives_ok(
  $$ insert into public.discoveries (id, title, artist, track_key) values
     (gen_random_uuid(), 'So Easy', 'Olivia Dean', repeat('a', 40)) $$,
  'a deleted song can be added again');
insert into public.discoveries (id, title)
  select gen_random_uuid(), 'song ' || n from generate_series(1, 4998) n;
select throws_ok(
  $$ insert into public.discoveries (id, title) values (gen_random_uuid(), 'one more') $$,
  '23514', null, 'the list holds 5,000');

-- Signed out, and below the gate.
set local role anon;
set local request.jwt.claims to '{"role": "anon"}';
select throws_ok('select * from public.discoveries', '42501', null, 'hidden when signed out');
reset role;
update public.feature_gates set min_tier = 'premium' where feature = 'discoveries';
set local role authenticated;
set local request.jwt.claims to
  '{"sub": "00000000-0000-0000-0000-00000000000a", "role": "authenticated", "tier": "registered"}';
select is_empty('select 1 from public.discoveries', 'a raised gate hides the list');
select throws_ok(
  $$ insert into public.discoveries (id, title) values (gen_random_uuid(), 'x') $$,
  '42501', null, 'and refuses additions');

reset role;
delete from auth.users where id = '00000000-0000-0000-0000-00000000000a';
select is_empty(
  $$ select 1 from public.discoveries where user_id = '00000000-0000-0000-0000-00000000000a' $$,
  'deleting the user deletes their list');

select * from finish();
rollback;
