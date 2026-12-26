DROP INDEX domains_sent_at;
DROP INDEX domains_pending;
ALTER TABLE domains
    DROP COLUMN refused_reason,
    DROP COLUMN sent_at;
