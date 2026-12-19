-- underlay-auth reads credential metadata in snake_case. 202612190000 renamed
-- `credentialId`; this renames the other old keys. A row that already has the
-- new key is left as it is.

UPDATE auth.credentials
SET metadata = (metadata - 'lastCounter')
    || jsonb_build_object('last_counter', metadata -> 'lastCounter')
WHERE metadata ? 'lastCounter'
  AND NOT metadata ? 'last_counter';

UPDATE auth.credentials
SET metadata = (metadata - 'memoryKb')
    || jsonb_build_object('memory_kb', metadata -> 'memoryKb')
WHERE metadata ? 'memoryKb'
  AND NOT metadata ? 'memory_kb';

UPDATE auth.credentials
SET metadata = (metadata - 'googleUserId')
    || jsonb_build_object('google_user_id', metadata -> 'googleUserId')
WHERE metadata ? 'googleUserId'
  AND NOT metadata ? 'google_user_id';
