-- The starting gates and preset sources. Administrators change them afterwards.

insert into public.feature_gates (feature, min_tier, description) values
  ('catalog_sources', 'registered', 'Catalog sources'),
  ('manifest_generation', 'registered', 'Manifest generation'),
  ('offline_cache', 'registered', 'Offline cache'),
  ('explore', 'registered', 'Explore'),
  ('online_lyrics', 'registered', 'Online lyrics'),
  ('recommendations', 'registered', 'Recommendations and autofill'),
  ('radio', 'registered', 'Radio'),
  ('jam', 'registered', 'Jam')
on conflict (feature) do nothing;

-- Jamendo needs a public client_id in its config before it can be queried.
insert into public.preset_sources (kind, name, config, sort) values
  ('jamendo', 'Jamendo', '{}', 1),
  ('internet_archive', 'Internet Archive', '{}', 2);
