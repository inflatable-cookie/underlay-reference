-- underlay-auth serialises passkey metadata with `credential_id`, but the
-- baseline unique index reads `credentialId`, so it never enforced anything.
-- Safe to run where the index already reads `credential_id`.

DROP INDEX IF EXISTS auth.idx_auth_passkey_credential_id_unique;

UPDATE auth.credentials
SET metadata = (metadata - 'credentialId')
    || jsonb_build_object('credential_id', metadata -> 'credentialId')
WHERE type = 'passkey'
  AND metadata ? 'credentialId'
  AND NOT metadata ? 'credential_id';

-- The migration runs in one transaction, so raising here changes nothing.
DO $$
DECLARE
    duplicates BIGINT;
BEGIN
    SELECT COUNT(*) INTO duplicates
    FROM (
        SELECT 1
        FROM auth.credentials
        WHERE type = 'passkey' AND metadata ->> 'credential_id' IS NOT NULL
        GROUP BY metadata ->> 'credential_id'
        HAVING COUNT(*) > 1
    ) AS shared;

    IF duplicates > 0 THEN
        RAISE EXCEPTION 'duplicate passkey credential IDs: % shared by more than one row in auth.credentials', duplicates
            USING HINT = 'Nothing was changed or deleted. Group passkey rows by metadata credential_id (or credentialId), decide which rows to keep, then migrate again.';
    END IF;
END $$;

CREATE UNIQUE INDEX idx_auth_passkey_credential_id_unique
    ON auth.credentials ((metadata ->> 'credential_id'))
    WHERE type = 'passkey';
