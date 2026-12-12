begin;
create extension if not exists pgtap with schema extensions;
select plan(21);

insert into auth.users (id, email, raw_user_meta_data) values
  ('00000000-0000-0000-0000-00000000000a', 'ada@example.test', '{"full_name": "Ada L"}'),
  ('00000000-0000-0000-0000-00000000000b', 'bob@example.test', '{}');

select results_eq(
  $$ select display_name, tier::text from public.profiles
     where id::text like '00000000-%' order by id $$,
  $$ values ('Ada L', 'registered'), ('bob', 'registered') $$,
  'signing up creates a registered profile with a name'
);

select is(
  public.custom_access_token_hook(
    '{"user_id": "00000000-0000-0000-0000-00000000000a", "claims": {"role": "authenticated"}}'
  ) #>> '{claims,tier}',
  'registered', 'the access token gets the tier claim'
);
select ok(
  not has_function_privilege('authenticated', 'public.custom_access_token_hook(jsonb)', 'execute'),
  'users cannot call the token hook'
);

-- As a signed-in user.
set local role authenticated;
set local request.jwt.claims to
  '{"sub": "00000000-0000-0000-0000-00000000000a", "role": "authenticated", "tier": "registered"}';

select results_eq(
  'select id from public.profiles',
  $$ values ('00000000-0000-0000-0000-00000000000a'::uuid) $$,
  'a user sees only their own profile'
);
select lives_ok(
  $$ update public.profiles set display_name = 'Ada' $$, 'a user can rename themselves');
select throws_ok(
  $$ update public.profiles set tier = 'premium' $$, '42501', null, 'a user cannot change their tier');
select throws_ok(
  $$ insert into public.feature_gates values ('x', 'unregistered') $$, '42501', null,
  'a user cannot add a gate');
select throws_ok(
  $$ update public.feature_gates set min_tier = 'unregistered' $$, '42501', null,
  'a user cannot open a gate');
select throws_ok('select * from public.jam_sessions', '42501', null, 'no direct access to sessions');
select throws_ok('select * from public.rate_limits', '42501', null, 'no direct access to counters');
select is((select count(*) from public.preset_sources)::int, 2, 'a registered user sees the presets');

select lives_ok(
  $$ insert into storage.objects (bucket_id, name)
     values ('avatars', '00000000-0000-0000-0000-00000000000a/me.jpg') $$,
  'a user can write under their own id');
select throws_ok(
  $$ insert into storage.objects (bucket_id, name)
     values ('avatars', '00000000-0000-0000-0000-00000000000b/me.jpg') $$,
  '42501', null, 'a user cannot write under another id');

-- Signed out.
set local role anon;
set local request.jwt.claims to '{"role": "anon"}';

select is((select count(*) from public.feature_gates)::int, 8, 'anyone reads the gates');
select is((select count(*) from public.preset_sources)::int, 0, 'presets are hidden when signed out');
select throws_ok('select * from public.profiles', '42501', null, 'profiles are hidden when signed out');

-- An administrator raises the gate.
reset role;
update public.feature_gates set min_tier = 'premium' where feature = 'explore';
set local role authenticated;
set local request.jwt.claims to
  '{"sub": "00000000-0000-0000-0000-00000000000a", "role": "authenticated", "tier": "registered"}';
select is((select count(*) from public.preset_sources)::int, 0, 'a raised gate hides the presets');
set local request.jwt.claims to
  '{"sub": "00000000-0000-0000-0000-00000000000a", "role": "authenticated", "tier": "premium"}';
select is((select count(*) from public.preset_sources)::int, 2, 'the higher tier still sees them');

set local role service_role;
select lives_ok(
  $$ update public.profiles set tier = 'premium'
     where id = '00000000-0000-0000-0000-00000000000a' $$,
  'the service role can change a tier');

reset role;
select is(
  (select tier::text from public.profiles where id = '00000000-0000-0000-0000-00000000000a'),
  'premium', 'the tier changed');

delete from auth.users where id = '00000000-0000-0000-0000-00000000000a';
select is_empty(
  $$ select 1 from public.profiles where id = '00000000-0000-0000-0000-00000000000a' $$,
  'deleting the user deletes the profile');

select * from finish();
rollback;
