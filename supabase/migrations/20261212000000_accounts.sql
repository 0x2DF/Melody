-- Accounts, tiers, feature gates and the tables later features use (SDS §8.2).
-- Tables are reachable through the API only as far as the grants below allow,
-- and row level security narrows that to the rows the caller may see.

create type public.tier as enum ('registered', 'premium');

create function public.tier_rank(t text) returns int
language sql immutable set search_path = '' as $$
  select case t when 'premium' then 2 when 'registered' then 1 else 0 end
$$;

create table public.profiles (
  id uuid primary key references auth.users on delete cascade,
  display_name text check (char_length(display_name) between 1 and 80),
  avatar_url text check (char_length(avatar_url) <= 2048),
  tier public.tier not null default 'registered',
  created_at timestamptz not null default now(),
  updated_at timestamptz not null default now()
);

create table public.feature_gates (
  feature text primary key,
  min_tier text not null check (min_tier in ('unregistered', 'registered', 'premium')),
  description text
);

create table public.preset_sources (
  id uuid primary key default gen_random_uuid(),
  kind text not null check (kind in ('jamendo', 'internet_archive')),
  name text not null,
  config jsonb not null,
  enabled boolean not null default true,
  sort int not null default 0
);

create table public.jam_sessions (
  id uuid primary key default gen_random_uuid(),
  host_id uuid not null references public.profiles on delete cascade,
  join_code text not null unique,
  lan_endpoints jsonb not null,
  cert_fingerprint text not null,
  status text not null default 'active' check (status in ('active', 'ended')),
  created_at timestamptz not null default now(),
  ended_at timestamptz,
  expires_at timestamptz not null default now() + interval '12 hours'
);

create table public.rate_limits (
  user_id uuid not null references auth.users on delete cascade,
  window_start timestamptz not null,
  count int not null,
  primary key (user_id, window_start)
);

revoke all on public.profiles, public.feature_gates, public.preset_sources,
  public.jam_sessions, public.rate_limits from anon, authenticated;
grant all on public.profiles, public.feature_gates, public.preset_sources,
  public.jam_sessions, public.rate_limits to service_role;

alter table public.profiles enable row level security;
alter table public.feature_gates enable row level security;
alter table public.preset_sources enable row level security;
alter table public.jam_sessions enable row level security;
alter table public.rate_limits enable row level security;

-- Profiles: owners read theirs and edit the name and picture.
grant select on public.profiles to authenticated;
grant update (display_name, avatar_url) on public.profiles to authenticated;

create policy "owners read their profile" on public.profiles
  for select to authenticated using (id = (select auth.uid()));
create policy "owners edit their profile" on public.profiles
  for update to authenticated
  using (id = (select auth.uid())) with check (id = (select auth.uid()));

-- A tier is set by an administrator, through the service role or SQL, even if a
-- grant is ever widened by mistake.
create function public.protect_profile() returns trigger
language plpgsql set search_path = '' as $$
begin
  if new.tier is distinct from old.tier and current_user in ('anon', 'authenticated') then
    raise exception 'tier can only be changed by an administrator' using errcode = '42501';
  end if;
  new.updated_at := now();
  return new;
end
$$;

create trigger protect_profile before update on public.profiles
  for each row execute function public.protect_profile();

create function public.create_profile() returns trigger
language plpgsql security definer set search_path = '' as $$
begin
  insert into public.profiles (id, display_name)
  values (
    new.id,
    nullif(left(trim(coalesce(
      new.raw_user_meta_data ->> 'full_name',
      new.raw_user_meta_data ->> 'name',
      split_part(new.email, '@', 1)
    )), 80), '')
  );
  return new;
end
$$;

create trigger create_profile after insert on auth.users
  for each row execute function public.create_profile();

-- Gates: everyone reads them, only an administrator writes them.
grant select on public.feature_gates to anon, authenticated;
create policy "anyone reads the gates" on public.feature_gates
  for select to anon, authenticated using (true);

-- Presets: visible to callers who meet the explore gate. A missing gate hides them.
grant select on public.preset_sources to anon, authenticated;
create policy "presets need the explore gate" on public.preset_sources
  for select to anon, authenticated using (
    public.tier_rank((select auth.jwt()) ->> 'tier') >= public.tier_rank(coalesce(
      (select min_tier from public.feature_gates where feature = 'explore'), 'premium'
    ))
  );

-- jam_sessions and rate_limits have no grants or policies: they are reached only
-- through functions.

-- The access token carries the tier, which the server-side gates read.
create function public.custom_access_token_hook(event jsonb) returns jsonb
language plpgsql stable set search_path = '' as $$
declare
  user_tier public.tier;
begin
  select tier into user_tier from public.profiles where id = (event ->> 'user_id')::uuid;
  if user_tier is null then
    return event;
  end if;
  return jsonb_set(event, '{claims,tier}', to_jsonb(user_tier));
end
$$;

revoke execute on function public.custom_access_token_hook(jsonb) from public, anon, authenticated;
grant execute on function public.custom_access_token_hook(jsonb) to supabase_auth_admin;
grant usage on schema public to supabase_auth_admin;
grant select on public.profiles to supabase_auth_admin;
create policy "the auth server reads tiers" on public.profiles
  for select to supabase_auth_admin using (true);

-- Avatars: public to read by URL; each user writes only under their own id.
insert into storage.buckets (id, name, public, file_size_limit, allowed_mime_types)
values ('avatars', 'avatars', true, 1048576, array['image/png', 'image/jpeg']);

create policy "owners list their avatars" on storage.objects
  for select to authenticated using (
    bucket_id = 'avatars' and (storage.foldername(name))[1] = (select auth.uid())::text
  );
create policy "owners add avatars" on storage.objects
  for insert to authenticated with check (
    bucket_id = 'avatars' and (storage.foldername(name))[1] = (select auth.uid())::text
  );
create policy "owners replace avatars" on storage.objects
  for update to authenticated
  using (bucket_id = 'avatars' and (storage.foldername(name))[1] = (select auth.uid())::text)
  with check (bucket_id = 'avatars' and (storage.foldername(name))[1] = (select auth.uid())::text);
create policy "owners delete avatars" on storage.objects
  for delete to authenticated using (
    bucket_id = 'avatars' and (storage.foldername(name))[1] = (select auth.uid())::text
  );
