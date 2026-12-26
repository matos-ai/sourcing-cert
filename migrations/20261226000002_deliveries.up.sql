ALTER TABLE domains
    ADD COLUMN sent_at TIMESTAMPTZ,
    ADD COLUMN refused_reason TEXT;

CREATE INDEX domains_pending ON domains (first_seen_at DESC)
    WHERE sent_at IS NULL AND refused_reason IS NULL;

CREATE INDEX domains_sent_at ON domains (sent_at) WHERE sent_at IS NOT NULL;
