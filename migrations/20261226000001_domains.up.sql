CREATE TABLE positions (
    log_url TEXT PRIMARY KEY,
    next_entry BIGINT NOT NULL CHECK (next_entry >= 0),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE domains (
    domain TEXT PRIMARY KEY,
    hostnames TEXT[] NOT NULL CHECK (cardinality(hostnames) > 0),
    first_seen_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX domains_first_seen_at ON domains (first_seen_at);
