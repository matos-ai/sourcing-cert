# sourcing-cert

Follows the public certificate logs, keeps the domains whose certificates name a watched host such as `iam.example.com`, and sends them to [Matos](https://github.com/matos-ai/matos).

Every public HTTPS certificate is written to a public log. The program reads all new certificates, keeps the names that match your patterns, and drops the rest. It knows nothing about your business: to watch for something else, deploy it again with other settings.

## Run it

You need Rust and Docker.

```bash
docker run -d --name sourcing-cert-db -e POSTGRES_PASSWORD=sourcing -p 5433:5432 postgres:17

DATABASE_URL=postgres://postgres:sourcing@localhost:5433/postgres \
PATTERNS='iam.*,auth.*,sso.*' \
LOGS=willow,sycamore \
cargo run --release
```

Each new domain appears in the terminal:

```
INFO domain found domain="example.com" hostnames={"auth.example.com"}
```

The first start begins at the end of the logs, so the past is not read. Later starts resume where the program stopped.

Export the results:

```bash
docker exec sourcing-cert-db psql -U postgres --csv \
  -c "SELECT domain, array_to_string(hostnames, ' ') AS hostnames, first_seen_at FROM domains ORDER BY first_seen_at DESC" \
  > domains.csv
```

## Settings

| Variable | Default | Role |
|---|---|---|
| `PATTERNS` | required | Host names to keep, separated by commas. `*` stands for any text |
| `LOGS` | required | Certificate logs to read, by name, separated by commas |
| `DATABASE_URL` | required | Postgres database of this deployment |
| `TLDS` | every extension | Extensions to keep, such as `fr,com` |
| `MATOS_URL` | nothing is sent | Webhook address of the Matos source. It contains a token: keep it secret |
| `MAX_PER_DAY` | `50` | Domains sent to Matos per day at most, latest first. The day starts at midnight UTC |
| `RUST_LOG` | `info,sqlx=warn` | Log level. `debug` also shows the reading progress |

### Which logs?

A log is only the place where certificates are published. Reading several finds more domains.

These names work: `willow`, `sycamore` (Let's Encrypt), `parcelyard`, `plumbersarms` (Google), `monument`, `statue` (Sectigo), `gouda`, `halloumi` (IPng Networks). The current addresses come from [Google's log list](https://www.gstatic.com/ct/log_list/v3/log_list.json), read again every day. Only logs of the `tiled_logs` kind can be read.

## Send to Matos

1. In Matos, create a source and copy its webhook address.
2. Start the program with `MATOS_URL` set to that address.

Each domain is sent once and becomes a card:

```json
{
  "title": "example.com",
  "domain": "example.com",
  "hostnames": ["auth.example.com"],
  "signal": "certificate",
  "observed_at": "2026-12-26T09:12:00Z",
  "evidence_url": "https://crt.sh/?q=example.com"
}
```

If Matos is down, the domains wait in Postgres and are sent later.

## Deploy on Kubernetes

Install the chart once per use, each with its own database.

```bash
kubectl create secret generic sourcing-cert --from-literal=DATABASE_URL='postgres://…'
kubectl create secret generic sourcing-cert-matos --from-literal=MATOS_URL='https://…/hooks/sources/…'

helm install sourcing-cert deploy/helm/sourcing-cert \
  --set image.tag=latest \
  --set matos.existingSecret=sourcing-cert-matos
```

Every value is described in [values.yaml](deploy/helm/sourcing-cert/values.yaml). The program creates its tables at startup and must run as a single replica per database.

## Release

| Event | Published to `ghcr.io/matos-ai` |
|---|---|
| Push to `main` | Image `sourcing-cert:sha-<commit>` and `sourcing-cert:latest` |
| Tag `v1.2.3` | Image `sourcing-cert:1.2.3` and chart `charts/sourcing-cert` |

Raise `version` in [Chart.yaml](deploy/helm/sourcing-cert/Chart.yaml) before tagging: a chart version already published is skipped.

## Code

```
apps/listener/       settings, startup, loops
libs/core/src/
  domain/            rules and ports, no HTTP and no SQL
  application/       use cases
  infrastructure/    certificate logs, Matos, Postgres
migrations/
```

Run the checks with a Postgres where the tests can create databases:

```bash
export DATABASE_URL=postgres://postgres:sourcing@localhost:5433/postgres
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```
