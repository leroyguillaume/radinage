<p align="center">
  <img src="radinage-webapp/public/logo.svg" alt="Radinage logo: a smiling green wallet holding a euro coin" width="160">
</p>

# Radinage

[![quality](https://github.com/leroyguillaume/radinage/actions/workflows/quality.yaml/badge.svg)](https://github.com/leroyguillaume/radinage/actions/workflows/quality.yaml) [![OpenSSF Scorecard](https://api.scorecard.dev/projects/github.com/leroyguillaume/radinage/badge)](https://scorecard.dev/viewer/?uri=github.com/leroyguillaume/radinage)

A self-hosted personal bank account tracker: import your bank statements, sort them into budgets, and see what you can still spend this year.

## Description

Radinage keeps a record of your bank operations and compares them with the budgets you plan, month by month, so the end-of-year balance is never a surprise. It does not connect to your bank: operations come from the CSV or Excel exports banks already provide.

- **Accounts**: follow several checking and savings accounts, and your loans. A checking account whose statements you import holds its operations, and its balance follows from the balance your bank showed on one day plus the operations imported since; any other account adds to the last balance you read on it what landed on it since, through transfers or the savings budgets you send to it, an estimate that leaves out interest and market changes until you record a new balance. Each account keeps the history of the balances you record, with what was estimated for each, and charts its balance over time. A loan, amortizing or in fine, at a fixed rate, is worth the capital still owed by its amortization schedule until you record the figure your bank shows; its page gives the capital repaid, the installment, the interest paid and to come, the schedule, and the expense budget that follows its installment, which it offers to create.
- **Operations**: import bank statements (CSV/XLSX) with import profiles that remember each bank's file layout (with a fallback column for a label some banks leave blank) and the account it imports on, set up from a preview of a sample file and managed from the page of that account; move an operation to another account, link operations to budgets by hand, or split one operation (a cash withdrawal, say) across several budgets, each part optionally counted in another month. Select several operations outside any budget in a month to move them to another account or change their category at once.
- **Categories**: sort operations into your own categories, each with a name, a colour and an optional icon, independently of budgets, and whether its refunds offset its spending in the statistics; an operation linked to a budget takes the budget's default category unless given its own, and each part of a split operation has its own. Label rules put new operations in a category automatically, and can be applied to past ones. Filter the operations of a month by category.
- **Search**: list operations across your whole history by label, or with no label at all, filtered by accounts, categories, budgets, amount range, expense or income, transfers between your accounts (left out unless asked for) and a date range open on either end, with the totals of every match; select several results to move them to another account or change their category at once.
- **Budgets**: recurring (weekly, monthly, quarterly, yearly) or one-off, for expenses, income or savings, with matching rules that categorise operations automatically. Follow them month by month or over a calendar year: what each budget received or spent so far against what it expected, month by month, its year-end projection at the current pace, and the year summed by budget type.
- **Transfers**: mark an operation as a transfer with another of your accounts, by hand or with rules recognizing it by its label, on each of the two accounts whose statements you import. Money put on a savings account counts as savings, money taken back from one is deducted from net savings rather than counted as income, and a transfer between checking accounts is neither income nor expense; its two sides are paired when both statements are imported and recognized, and a likely other side is offered to link by hand otherwise. The month's transfers list each transfer once, from one account to the other, and flag those whose other side was not found.
- **Ignore rules**: leave operations out of every total, budget and forecast automatically, by label (prefix, suffix or substring) and optionally exact amount, as they are created or imported; apply a new rule to your history, or create one from an operation's sheet. Operations can also be ignored by hand.
- **Forecast**, over a calendar year: starting from the balance of your imported checking accounts or from zero, actuals for past months (operations outside any budget counted as income or expense by their own sign), the current month's actuals plus what its budgets still expect, budgets beyond it, spending outside budgets at your average of the last three months, the daily amount you can still spend outside budgets without the year ending in deficit, whatever the account balance (negative when the budgets alone already do), and the month the balance would first turn negative. Selecting a month opens its breakdown budget by budget: what each one expects, what is already linked to it and what the forecast counts, then spending outside budgets.
- **Statistics**: income, expenses, savings and balance over any range of months, net worth month by month stacked by account, and income and expenses by category.
- **Multi-user**: sessions revoked on logout, an admin account and invitation links.
- **Access tokens**: from the settings on a computer, create tokens, read-only or read-write, never expiring or expiring on a date you pick, to reach the API from a script or an AI without the webapp; revoke them there too. When the deployment turns MCP on, an MCP page shows how to connect Claude Code, Claude Desktop or another MCP client with one.
- **Installable**: add the webapp to a phone's home screen (Safari on iOS: Share → Add to Home Screen; Chrome on Android or desktop: Install app) to open it full screen like a native app. A new version shows up as a prompt to reload; nothing is stored for offline use, so the app needs the network.

See [ARCHITECTURE.md](ARCHITECTURE.md) for the design and the reasoning behind it.

## Getting started

### Prerequisites

To run the stack with Docker Compose:

- [Docker](https://docs.docker.com/get-started/get-docker/) with the Compose plugin

To run the services from source:

- [mise](https://mise.jdx.dev/installing-mise.html), which installs Rust, Node.js and Task at the versions in [mise.toml](mise.toml)
- PostgreSQL 19, or Docker to run it

### Installation

```bash
git clone https://github.com/leroyguillaume/radinage.git
```

```bash
cd radinage
```

### Configuration

The API (`radinage-api`) reads its configuration from environment variables, or the equivalent `--kebab-case` flags:

| Variable | Required | Default | Description |
| --- | --- | --- | --- |
| `DATABASE_URL` | yes | — | PostgreSQL connection string |
| `ADMIN_PASSWORD` | yes | — | Password of the admin account created at startup |
| `WEBAPP_URL` | yes | — | Public URL of the webapp, used to build invitation and reset links |
| `ADMIN_USERNAME` | no | `admin` | Username of the admin account |
| `LISTEN_ADDR` | no | `0.0.0.0:3000` | Address the HTTP server listens on |
| `CORS_ORIGINS` | no | — | Comma-separated allowed CORS origins; empty allows no cross-origin request |
| `ROOT_PATH` | no | — | Path prefix the API is served under |
| `SESSION_LIFETIME_SECS` | no | `86400` | Session lifetime in seconds, from login to the token's expiry |
| `INVITATION_EXPIRATION_SECS` | no | `259200` | Lifetime of invitation and reset links in seconds |
| `MAX_BUDGETS_PER_USER` | no | `100` | Maximum number of budgets per user |
| `MAX_IMPORT_PROFILES_PER_USER` | no | `20` | Maximum number of import profiles per user |
| `MAX_CATEGORIES_PER_USER` | no | `50` | Maximum number of categories per user |
| `MAX_IGNORE_RULES_PER_USER` | no | `100` | Maximum number of ignore rules per user |
| `MAX_TRANSFER_RULES_PER_USER` | no | `100` | Maximum number of transfer rules per user |
| `MAX_ACCOUNTS_PER_USER` | no | `20` | Maximum number of accounts per user |
| `MAX_ACCESS_TOKENS_PER_USER` | no | `20` | Maximum number of access tokens per user, expired ones included |
| `MCP_ENABLED` | no | `false` | Show the webapp's MCP page; requires `MCP_URL` |
| `MCP_URL` | with `MCP_ENABLED` | — | Public URL of the MCP server clients connect to |
| `LOG_FILTER` | no | `info` | `tracing` filter directive; an invalid one stops the startup |
| `LOG_JSON` | no | `false` | Emit logs as JSON |

The webapp image (nginx):

| Variable | Required | Default | Description |
| --- | --- | --- | --- |
| `API_HOST` | no | `api:3000` | Upstream `host:port` that `/api/` is proxied to |

Database migrations are applied by the API at startup.

### Usage

#### With Docker Compose

This builds the two images from the [Dockerfile](Dockerfile), then starts them with PostgreSQL:

```bash
docker compose --profile radinage up
```

| Service | URL |
| --- | --- |
| Webapp | <http://localhost:8080> |
| API | <http://localhost:3000> |
| PostgreSQL | `localhost:5432` |

Sign in to the webapp as `admin` with the `ADMIN_PASSWORD` set in [docker-compose.yaml](docker-compose.yaml).

#### From source

Install the tools, trusting the repository's `mise.toml` first:

```bash
mise trust
```

```bash
mise install
```

Start PostgreSQL alone; mise points `DATABASE_URL` at it:

```bash
docker compose up -d postgres
```

Start the API, with the other required variables above exported:

```bash
task run:api
```

Start the webapp; it serves on <http://localhost:5173> and proxies `/api` to the API:

```bash
task run:webapp
```

#### Upgrading PostgreSQL

The `postgres` image keeps each major version's data in its own directory of the Compose volume, `/var/lib/postgresql/<major>/docker`, and refuses to start while the previous major's directory is there. After a major bump of the image in [docker-compose.yaml](docker-compose.yaml), carry the data over with a dump and a restore, the API stopped.

Set the previous major:

```bash
old=18
```

Stop PostgreSQL, and create its container if it does not exist:

```bash
docker compose stop postgres
```

```bash
docker compose create postgres
```

Start the previous major on the same volume:

```bash
docker run -d --rm --name radinage-postgres-$old --volumes-from "$(docker compose ps -aq postgres)" postgres:$old
```

```bash
until docker exec radinage-postgres-$old pg_isready -h localhost -q; do sleep 1; done
```

Dump the database, then stop it:

```bash
docker exec radinage-postgres-$old pg_dump -U radinage -Fc radinage > "${TMPDIR:-/tmp}/radinage.dump"
```

```bash
docker stop radinage-postgres-$old
```

Delete the previous major's data:

```bash
docker run --rm --volumes-from "$(docker compose ps -aq postgres)" postgres:$old rm -rf /var/lib/postgresql/$old
```

Start the new major and restore the dump into it:

```bash
docker compose up -d postgres
```

```bash
until docker compose exec postgres pg_isready -h localhost -q; do sleep 1; done
```

```bash
docker compose exec -T postgres pg_restore -U radinage -d radinage < "${TMPDIR:-/tmp}/radinage.dump"
```

### Deployment

Images are published to GHCR for `linux/amd64` and `linux/arm64`: `ghcr.io/leroyguillaume/radinage-api` and `ghcr.io/leroyguillaume/radinage-webapp`. Each image and the chart carry a provenance attestation signed by this repository's release workflow; each image also carries an attested CycloneDX SBOM, attached to its GitHub release as well. Check them with the [GitHub CLI](https://cli.github.com/) before deploying:

```bash
gh attestation verify oci://ghcr.io/leroyguillaume/radinage-api:2.5.0 --repo leroyguillaume/radinage
```

```bash
gh attestation verify oci://ghcr.io/leroyguillaume/radinage-webapp:2.5.0 --repo leroyguillaume/radinage
```

```bash
gh attestation verify oci://ghcr.io/leroyguillaume/charts/radinage:1.11.0 --repo leroyguillaume/radinage
```

The Helm chart reads the database connection string from an existing Secret, `radinage-db` with a `url` key by default:

```bash
kubectl create secret generic radinage-db --from-literal=url='postgresql://USER:PASSWORD@HOST:5432/radinage'
```

```bash
helm install radinage oci://ghcr.io/leroyguillaume/charts/radinage --version 1.11.0 --set global.domain=radinage.example.com
```

The chart can also deploy [oas2mcp](https://github.com/therealm-tech/oas2mcp), which exposes the API as an MCP server: set `oas2mcp.enabled=true` and give it an ingress through `oas2mcp.oas2mcp.ingress.*`. Its defaults assume a release named `radinage`. Separately, `apps.api.mcp.enabled=true` and `apps.api.mcp.url` turn on the API's MCP feature and tell it the server's public URL; the two settings do not depend on each other.

Every chart value is documented in [helm/radinage/README.md](helm/radinage/README.md).

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md).

## License

Apache-2.0 — see [LICENSE.md](LICENSE.md).
