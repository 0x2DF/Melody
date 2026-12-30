-- Discoveries: songs a user wants to listen to again (SDS §6.18). Each row
-- belongs to one user, and only that user reaches it.

create table public.discoveries (
  id uuid primary key,
  user_id uuid not null default auth.uid() references auth.users on delete cascade,
  title text not null default '' check (char_length(title) <= 300),
  artist text not null default '' check (char_length(artist) <= 300),
  album text check (char_length(album) <= 300),
  genre text check (char_length(genre) <= 100),
  reference_url text check (reference_url ~ '^https://' and char_length(reference_url) <= 2000),
  note text check (char_length(note) <= 2000),
  video_id text check (video_id ~ '^[A-Za-z0-9_-]{11}$'),
  status text not null default 'to_listen' check (status in ('to_listen', 'added', 'dismissed')),
  favorite boolean not null default false,
  added_via text not null default 'user' check (added_via in ('user', 'import', 'assistant')),
  -- Null while the artist or title is missing, which leaves the row out of the
  -- check for duplicates.
  track_key text check (track_key ~ '^[0-9a-f]{40}$'),
  created_at timestamptz not null default now(),
  updated_at timestamptz not null default now(),
  deleted_at timestamptz,
  check (title <> '' or artist <> '')
);

create unique index discoveries_one_per_song on public.discoveries (user_id, track_key)
  where deleted_at is null;
create index discoveries_changes on public.discoveries (user_id, updated_at, id);

revoke all on public.discoveries from anon, authenticated;
grant all on public.discoveries to service_role;
grant select, insert, update on public.discoveries to authenticated;
alter table public.discoveries enable row level security;

-- Whether the caller's tier meets the gate. A missing gate denies.
create function public.may_use_discoveries() returns boolean
language sql stable set search_path = '' as $$
  select public.tier_rank((select auth.jwt()) ->> 'tier') >= public.tier_rank(coalesce(
    (select min_tier from public.feature_gates where feature = 'discoveries'), 'premium'
  ))
$$;

create policy "owners read their discoveries" on public.discoveries
  for select to authenticated
  using (user_id = (select auth.uid()) and (select public.may_use_discoveries()));
create policy "owners add discoveries" on public.discoveries
  for insert to authenticated
  with check (user_id = (select auth.uid()) and (select public.may_use_discoveries()));
create policy "owners edit their discoveries" on public.discoveries
  for update to authenticated
  using (user_id = (select auth.uid()) and (select public.may_use_discoveries()))
  with check (user_id = (select auth.uid()) and (select public.may_use_discoveries()));

create function public.protect_discovery() returns trigger
language plpgsql set search_path = '' as $$
declare
  -- A token issued to an assistant names the client it was issued to.
  assistant boolean := coalesce((select auth.jwt()) ->> 'client_id', '') <> '';
begin
  if tg_op = 'UPDATE' then
    new.user_id := old.user_id;
    new.created_at := old.created_at;
    new.added_via := old.added_via;
    if assistant and new.deleted_at is distinct from old.deleted_at then
      raise exception 'an assistant cannot delete discoveries' using errcode = '42501';
    end if;
  elsif assistant then
    new.added_via := 'assistant';
    new.deleted_at := null;
  end if;
  if new.deleted_at is null and (tg_op = 'INSERT' or old.deleted_at is not null) and (
    select count(*) from public.discoveries
    where user_id = new.user_id and deleted_at is null
  ) >= 5000 then
    raise exception 'the list is full' using errcode = '23514';
  end if;
  new.updated_at := now();
  return new;
end
$$;

create trigger protect_discovery before insert or update on public.discoveries
  for each row execute function public.protect_discovery();

insert into public.feature_gates (feature, min_tier, description) values
  ('discoveries', 'registered', 'Discoveries')
on conflict (feature) do nothing;

-- Deleted rows stay for 90 days, so other devices learn of the deletion.
create extension if not exists pg_cron with schema pg_catalog;
select cron.schedule('delete-old-discoveries', '*/15 * * * *', $$
  delete from public.discoveries where deleted_at < now() - interval '90 days'
$$);
