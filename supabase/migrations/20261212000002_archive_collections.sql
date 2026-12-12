-- The collections the Internet Archive preset searches, unless an administrator
-- has configured it already.
update public.preset_sources
set config = '{"collections": ["netlabels", "etree"]}'
where kind = 'internet_archive' and config = '{}';
