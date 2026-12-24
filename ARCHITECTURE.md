# Architecture

How Radinage is put together and why. Commands, configuration and deployment
steps live in the [README](README.md); contributor tooling lives in
[CONTRIBUTING.md](CONTRIBUTING.md).

## Overview

Radinage is two processes in front of one PostgreSQL database. The REST API
owns every rule and every byte of data; the web app is its client, for humans
in a browser. An optional third, oas2mcp, serves the same API to AI assistants
over MCP. The web app never talks to the database and holds no business
logic the API does not enforce. Decisions that reshaped the system are recorded
in [docs/adr/](docs/adr/).

```mermaid
flowchart LR
    browser["Browser"]
    client["MCP client"]
    webapp["radinage-webapp<br/>(nginx + SPA)"]
    mcp["oas2mcp<br/>(optional)"]
    api["radinage-api"]
    db[("PostgreSQL")]

    browser -->|"HTTP, static assets + /api/*"| webapp
    webapp -->|"HTTP reverse proxy, /api/* kept as-is"| api
    client -->|"MCP over Streamable HTTP, access token"| mcp
    mcp -->|"HTTP, OpenAPI document + tool calls, token relayed"| api
    api -->|"SQL over a connection pool"| db
```

## Components

**[radinage-api/](radinage-api/)**: Axum service exposing the REST API and its
OpenAPI document (`/openapi.json`, rendered at `/docs`). Layered as
handler → service → repository → database:

- [src/handlers/](radinage-api/src/handlers/) parse requests, check the caller
  through the `AuthUser` extractor and map domain values to `*Response` DTOs.
- [src/services/](radinage-api/src/services/) hold the logic that is not
  persistence: [matcher.rs](radinage-api/src/services/matcher.rs) picks the
  budget an operation belongs to, [importer.rs](radinage-api/src/services/importer.rs)
  turns a CSV or XLSX file into rows, and
  [forecast.rs](radinage-api/src/services/forecast.rs) projects the
  month-by-month balance behind `GET /forecast` and its budget-by-budget
  breakdown behind `GET /forecast/{year}/{month}`. All are pure functions over
  domain values, with no I/O.
- [src/repositories/](radinage-api/src/repositories/) define one trait per
  aggregate (`UserRepository`, `AccountRepository`, `OperationRepository`,
  `BudgetRepository`, `ImportProfileRepository`, `CategoryRepository`,
  `IgnoreRuleRepository`), each
  with a `Pg*` implementation and a mockall-generated mock for handler tests.
  Transfer rules belong to the account whose operations they match, so
  `AccountRepository` holds them too; sessions and access tokens belong to
  their user, so `UserRepository` holds them.
- [src/domain/](radinage-api/src/domain/) holds users, accounts, operations,
  budgets, categories, ignore rules, transfers and import profiles,
  including the `BudgetLink` and `BudgetKind` enums that carry most of the
  domain's shape.
- [src/auth/](radinage-api/src/auth/) hashes passwords with Argon2, opens
  sessions, issues access tokens and resolves each request's bearer token to
  its user in a middleware ahead of every route.
- [src/error.rs](radinage-api/src/error.rs) maps `AppError` to a status code and
  a `{"error": ...}` body; a database error is logged and returned as a
  generic 500 so SQL details never reach the client.

At startup it applies pending migrations, seeds the admin account if missing,
then serves. It does not serve the web app.

**[radinage-webapp/](radinage-webapp/)**: React SPA. File-based routes in
[src/routes/](radinage-webapp/src/routes/); every server call goes through
[src/lib/api.ts](radinage-webapp/src/lib/api.ts), which prefixes `/api`,
attaches the token and logs the user out on a 401. TanStack Query holds server
state; Zustand holds the client-only session in
[src/stores/](radinage-webapp/src/stores/). Colours come from the Mantine theme
in [src/theme.ts](radinage-webapp/src/theme.ts), and
[src/lib/tones.ts](radinage-webapp/src/lib/tones.ts) maps each budget type to
one palette colour so income, expense and savings read the same everywhere.
A category's colour is any `#rrggbb`, so that categories never compete for a
handful of palette entries; the web app proposes one generated to look unlike
the other categories' and warns when the one chosen is close to another's
([src/lib/category-colors.ts](radinage-webapp/src/lib/category-colors.ts)).
Its icon is one key of a closed set the API validates
([src/lib/category-icons.ts](radinage-webapp/src/lib/category-icons.ts) maps
icons to Tabler components). Colours alone stop being told apart well before a
user runs out of categories, so the icon is what keeps two of them distinct.

**Packaging**: the [Dockerfile](Dockerfile) builds two images from one
build graph, each running as UID/GID 65532:

| Target   | Contains                                                                    |
| -------- | --------------------------------------------------------------------------- |
| `api`    | the `radinage-api` binary (musl) on Alpine                             |
| `webapp` | the built SPA served by unprivileged nginx ([nginx.conf](nginx.conf), [default.conf.template](default.conf.template)) |

The [Helm chart](helm/radinage/) deploys the two as separate Deployments,
each with its own Service, ServiceAccount and optional HPA, behind one Ingress
that routes by path prefix. PostgreSQL is outside the chart: the API reads its
connection string from an existing Secret.
[docker-compose.yaml](docker-compose.yaml) wires the same two images to a
local PostgreSQL.

**oas2mcp** ([ADR-0002](docs/adr/0002-expose-the-api-over-mcp-through-oas2mcp.md))
is not built here: the chart deploys its published chart as a dependency when
`oas2mcp.enabled` is set. It turns each operation of the API's `/openapi.json`
into an MCP tool, except those tagged `Auth`, `Users` and `Access tokens` and
the file uploads, whose content would have to go through the model, and relays the client's `Authorization` header unchanged, so every tool call is
authorized by the API against the caller's access token. The webapp's MCP page
shows the server's URL from the API's `MCP_URL`, set independently of whether
the chart deploys oas2mcp.

## Data flow

**An authenticated request.** The SPA sends `/api/...` with
`Authorization: Bearer <token>`. nginx forwards it unchanged to the API, whose
router is nested under its root path. The authentication middleware hashes the
token with SHA-256 and looks the hash up among unexpired sessions, or among
unexpired access tokens when the token starts with `rdn_`, joined to `users` so
the role is the user's current one. A read-only access token is answered 403
on any method but a read before any handler runs. The `AuthUser` extractor
then yields the user id and role, or answers 401 when no token matched;
the `SessionUser` extractor, which the user and access-token endpoints take,
also answers 403 to an access token. The
handler passes that user id to every operation and budget
lookup, which filters on it in SQL, so another user's row is
indistinguishable from a missing one (404). The domain value is converted to a `*Response` DTO
before serialisation.

**A bank-statement import with auto-categorisation.**

```mermaid
sequenceDiagram
    participant SPA as radinage-webapp
    participant H as handlers/import.rs
    participant I as services/importer.rs
    participant R as OperationRepository
    participant M as services/matcher.rs
    participant P as ImportProfileRepository
    participant G as IgnoreRuleRepository
    participant A as AccountRepository
    SPA->>H: POST /operations/import (multipart: file + column mapping + account)
    H->>A: find(account, user): must receive operations
    H->>I: parse_csv / parse_xlsx (by file extension)
    I-->>H: parsed rows + per-row errors
    loop each parsed row
        H->>R: exists_by_fields(user, account, amount, date, label)
    end
    H->>G: list(user)
    H->>A: list_transfer_rules(user)
    loop each non-duplicate row
        H->>R: insert
        opt a transfer rule recognizes it, on either of its accounts
            H->>R: set_transfer, then pair_transfer
        end
        H->>M: match_operation(op, budgets the op accepts)
        H->>R: set_auto_link (when a budget matches)
        H->>M: match_category(op, all user categories), unless a transfer
        H->>R: set_category (when a category matches)
        H->>R: ignore_by_rule (when an ignore rule matches)
    end
    opt profileId sent
        H->>P: mark_used(profile, user)
    end
    H-->>SPA: imported, skipped, duplicateRows, errors
```

Duplicates are checked against the database as it was before the import, so
identical rows inside one file are all kept. A row that fails to parse or
insert is reported and does not abort the others; a matching failure is
ignored and leaves the operation unlinked. The matcher returns the first
budget whose period covers the operation's accounting date (its effective date
if set, otherwise its date) and whose rule matches the label by prefix, suffix
or substring, optionally also requiring the amount to equal the period's
amount. Applying a budget's rules later (`POST /budgets/{id}/apply`) runs the
same matcher over all of the user's operations.

Categories carry label rules of the same three shapes, without the amount. An
operation created or imported with no category of its own gets the first
category, by name, one of whose rules matches its label;
`POST /categories/{id}/apply` puts the existing operations matching one
category's rules in it, leaving those already in another category unless asked
to replace them. A rule writes the operation's own category, so it takes
precedence over the default category of the budget the operation is linked to,
and nothing records whether a hand or a rule set it.

Ignore rules use the same label patterns, optionally with an exact amount
compared whatever the operation's sign. Every operation created by hand or by
an import is ignored by the first of the user's rules, oldest first, that
matches it, independently of budget matching: an ignored operation keeps its
budget link and counts again as soon as it is no longer ignored. Applying a rule
(`POST /ignore-rules/{id}/apply`) ignores the existing operations it matches
that are not ignored yet; none of these paths ever changes how an already
ignored operation was ignored. A failure to list or apply the rules during an
import is logged and leaves the operations counted.

Transfer rules use the same label patterns. A rule names an imported checking
account with a pattern for its operations and the other account, with a second
pattern for that account's operations when it receives operations too. Every
operation created by hand or by an import becomes, before any budget or
category matching, a transfer with the other account of the first of the
user's rules, oldest first, that recognizes it on either of its two accounts,
and is paired with the other side if that one is already in (see *A transfer
says where the money went*). Applying a rule (`POST /transfer-rules/{id}/apply`)
makes the existing operations it recognizes transfers, leaving those already
transfers, then pairs them. A failure to list the rules
or to make a transfer during an import is logged and leaves the operation an
ordinary one.

The column mapping and the account travel with every import request, even when
the web app took them from an import profile: the profile only fills the form
and, through
`profileId`, records its last use so the most recent one is offered first.
The import itself stays self-contained, and a failure to record that use is
logged without failing an import whose operations are already stored. The web
app picks a profile's columns from `POST /operations/import/preview`, which
reads a sample file with the same CSV and XLSX readers as the import, so the
preview shows the cells exactly as the import will see them.

## State and persistence

PostgreSQL is the only store, owned exclusively by `radinage-api`. Users own
accounts, operations and budgets; budgets own their periods and matching rules;
deleting a user or a budget cascades through foreign keys. An account owns its
balances, at most one per date (`account_balances`). Every operation and every
import profile points at one of its owner's accounts, through a foreign key on
(account id, user id), so an account holding either cannot be deleted. An operation's budget link is
two columns (link type and budget id) that encode `BudgetLink`: unlinked,
manual, or auto. An operation can instead be split: `operation_splits` holds
its ordered parts, each with an amount, an optional date that attributes it
to another month than its operation's, and an optional budget that becomes
null when that budget is deleted. A split operation's own link stays unlinked,
and every aggregation counts its parts instead of its amount. Users also own
categories, which own their ordered label rules; an operation, each split part and each budget has an optional
category that becomes null when that category is deleted. Users own ignore
rules too; an ignored operation records the rule that ignored it, or none when
it was ignored by hand, and deleting a rule stops ignoring the operations it
ignored, in one transaction. An operation can be a transfer: it names the other
account, the transfer rule that made it one if any, and, between two accounts
receiving operations, the operation on the other side, which names it back.
Transfer rules belong to their two accounts and go with either; deleting one
undoes the transfers it made in one transaction, and an account that operations
are transfers with cannot be deleted. A loan account owns its terms in
`loans`, one row that goes with it. The schema is
defined by
[radinage-api/migrations/](radinage-api/migrations/).

The API process is otherwise stateless: sessions live in PostgreSQL with the
rest of the data, and there is no cache. A login stores a row in `sessions`:
the SHA-256 of a 256-bit random token, its owner and its expiry
(`SESSION_LIFETIME_SECS` after the login). Only the client ever holds the
token itself; the browser keeps it and the role in `localStorage`. Logging out
deletes the row (`DELETE /auth/session`), deleting a user deletes theirs, and
each login purges the expired ones. Access tokens live in `access_tokens` the
same way, with a name, their first 12 characters to tell them apart, their
access (`read` or `readWrite`), an optional expiry and when they were last
used; an expired token stays listed until its owner revokes it.

## Design decisions

**Static dispatch over repository traits.** `AppState<U, O, B, P, C, R, A>` is generic
over the seven repository types and handlers are generic functions. Tests swap
in mocks with no `dyn` and no runtime cost, at the price of generic parameters
on every handler signature.

**Runtime SQL, not compile-time-checked macros.** Queries use `sqlx::query()`
so building the crate never needs a reachable database or an offline query
cache. Column and type mistakes surface in the repository tests against a real
PostgreSQL instead of at compile time.

**Response DTOs per handler.** Domain structs carry `user_id`; handlers return
a dedicated `*Response` type that omits it. This keeps the internal ownership
key out of the public contract and lets the domain evolve without changing the
JSON.

**Opaque session tokens, checked against the database on every request.** A
session can be revoked the moment it should end, a role change applies from
the next request, and deleting a user cuts their access at once; no signing
key exists to leak or rotate. The cost is one indexed lookup per authenticated
request, cheap next to the queries the request runs anyway, and it holds
behind any number of replicas because they all share the one PostgreSQL. Only
the token's SHA-256 is stored, so a read of the table yields nothing that
authenticates; a fast hash suffices because the token carries 256 random bits,
which leave nothing to brute-force. The lookup happens in a middleware rather
than in the extractor, so handlers stay free of any bound on the user
repository.

**Access tokens are long-lived sessions with a narrower reach.** They are
stored and checked exactly like session tokens, so revoking one cuts it off at
the next request and nothing new can leak. The `rdn_` prefix tells the
middleware which table to look in and makes a token recognisable wherever it
leaks. Read-only is enforced on the HTTP method in the middleware rather than
per handler, so an endpoint added later is closed to a read-only token without
anyone remembering to close it. Managing users and tokens is refused to any
token, through the `SessionUser` extractor: a leaked token must not be able to
mint another one, change the password or act as an admin. The last use is
written at most once a minute, so a busy MCP client does not turn every read
into a write. The MCP feature flag only hands the webapp the URL of an MCP
server run outside the API: that server relays the client's token unchanged,
so the API stays the only place a request is authorized.

**A split keeps the bank operation.** Parts live beside the operation instead
of replacing it with several operations, so the imported row still exists for
duplicate detection on re-import and removing a split loses nothing. The cost
is that every aggregation expands split operations into their parts:
`list_for_summary` in SQL (which feeds both `/summary` and `/forecast`), and
[operation-parts.ts](radinage-webapp/src/lib/operation-parts.ts) in the web app.
A part dated on its own counts in its own month: a date filter matches a split
operation through any of its parts, and the web app keeps only the parts of
the month it shows.

**A budget's category is resolved on read.** Categories are a second axis,
independent of budgets: they say what money went on, budgets how much was
planned. To spare the user categorizing what a budget already says, a budget
may carry a default category, and an operation (or a split part) counts
towards its own category if it has one, else towards its budget's. That
effective category is computed in SQL whenever operations are read, filtered
or summed (`GET /operations?categoryId=`, `GET /summary/categories`), never
copied onto the operation: changing a budget's category re-sorts every
operation linked to it, and an auto-matched operation needs no write beyond its
link. A split operation has no category of its own, like it has no budget link;
splitting clears it and each part carries its own. The monthly tracking page filters
the month it already holds by the same rule, per part, in
[operation-parts.ts](radinage-webapp/src/lib/operation-parts.ts).

**Each category says whether its totals net.** An amount of the opposite sign
means a refund in a category like outings, which should offset the spending,
but a flow of its own in one like gifts, given and received. The amounts alone
cannot tell the two apart, so the category does: `GET /summary/categories`
reports a category with `net_totals` as its net sum, on the income or expense
side by its sign, and any other as its income and expenses summed apart. The
amounts without a category are summed apart too, since they mix unrelated
flows, a salary and a stray expense among them.

**Search returns whole operations.** `GET /operations` filters across all
dates, every filter optional, and returns the totals of every match with the
page, computed by the same query as the count. A split operation matches a
category or budget filter through any of its parts, but it is listed — and
summed in `totals` — for its whole amount: the search answers "which bank
operations", the category breakdowns of the statistics and monthly tracking
pages "how much went where". The endpoint keeps the transfers unless
`transfers` says otherwise, since the account page and the pairing of a
transfer's two sides list them through it; the search page asks for them to be
left out by default, a transfer being neither income nor expense and only
inflating both totals.

**The forecast is computed by the API.** `GET /forecast` returns, for each
month of a horizon of up to 24 months, income, expenses, savings, balance and
running balance. Past months come from the operations accounted so far, later
months from the amounts the budgets expect
(`BudgetKind::expected_amount_for_month`). The current month takes its
operations so far plus, for each budget, the part of its expected amount not
reached yet in the budget's direction (an expense budget of −550 with −330
linked still commits −220; one already exceeded commits nothing; an income not
yet received commits all of it); that sum is exposed as the month's
`committed`, so the month reads as what it will end at rather than what it is
at today. Spending outside any budget is forecast too, at `unbudgetedRate`:
the negative unbudgeted operations of the three complete months before the
current one, divided by the days of those months. It covers the days after
today in the current month and every day of a future month, and is exposed
per month as `unbudgetedForecast` (part of `expenses`). Days without
operations count as zero, so a short history lowers the rate rather than
extrapolating from a few weeks, and unbudgeted income never offsets it. The
window is anchored on today, not on the horizon, so every horizon and the
monthly tracking page, which shows `unbudgetedRate` × the days of the month as the
daily operations' forecast, use the same rate. Budget-linked amounts count under
their budget's type; an operation outside any budget counts as income or as an
expense by its own sign, so a salary and a grocery run in the same month never
cancel each other out. The running balance starts at `startingBalance`, the
balance of the imported checking accounts on the first day of the horizon. It
is the sum, over those of them with a balance, of each one's most recent
balance brought to that day with its own operations: operations accounted on
the balance date are taken as already in it, so the operations accounted after
it and before the horizon are added, or, when it is more recent than the
horizon start, those accounted from the start through its date are taken back
out. A user with no such balance starts at zero and `startingBalance` is null.
Savings accounts and checking accounts whose statements are not imported are
left out: their money is not what the operations and budgets move. Bringing the balance to the horizon start rather
than starting the horizon at the balance date keeps every month of the horizon
computed the same way, whatever the balance date. The response also carries
`dailyBudget`: the horizon's net flows (`totals`
balance, without `startingBalance`) before the unbudgeted forecast, shared over
`daysLeft`, the days from today (or from the start of a horizon not begun yet)
to its last day, today included. It is what can still be spent per day outside
any budget without the horizon's flows ending below zero: the unbudgeted
forecast is added back because that spending is what the amount pays for. The
starting balance is left out so that the amount reflects what the period
plans, and recording a balance does not turn money set aside into daily
spending. It stays negative when the budgets alone end in the red and is
null once the horizon is over. `firstNegativeMonth` is the
first current or future month whose running balance is below zero: it is a
warning about what is ahead, so a past month that dipped into the red and
recovered does not raise it. It is null when no balance is recorded: a running
balance started from zero says nothing about the account going into the red. `GET /forecast/{year}/{month}`
breaks one month down per budget (`expected`, `actual`, `remaining`, and
`projected` = actual + remaining, so a past month projects what was linked, the
current month adds what is not reached yet and a future month projects the
expected amount) plus the unbudgeted line (`actual` and `forecast`). It runs
the same per-month projection as `GET /forecast` over the same data, so its
`totals` are that month's figures there by construction rather than by a
second sum that could drift. Keeping this in the API gives
a single, tested definition of the numbers; the web app only formats them.

**An account's balance follows the bank; the forecast follows the accounts.**
An imported checking account is set up once, with the balance its bank showed
on one day; `currentBalance` then adds every operation of the account dated
after that day, ignored ones included and by bank date, because an ignored
transfer between two accounts still moved the money and the bank books it on
its own date. The forecast's starting balance instead brings each account to
the horizon with the same rows as its months: by accounting date and without
ignored operations, so that an operation moved to another month or left out is
not counted twice or once too many. Summed over the accounts, an ignored
transfer between two of them cancels out either way. Other accounts hold no
operations. They are worth their most recent balance
plus what landed on them since, by bank date, with its sign flipped, since what
left the checking account (-100) arrived on the other one (+100): every transfer
with the account, and, on a savings account, every other amount linked to one of
its savings budgets. A savings budget may name the savings account its money
goes to, because a budget already gathers the money put aside on one account,
by hand or through its matching rules; the database keeps that link on savings
and expense budgets only, and the API on savings accounts for a savings budget. An ignored transfer still
counts there, since the money moved; an ignored amount linked to a budget does
not, since it counts towards no budget and so saved nothing. A transfer
with another account landed on that account, whatever budget it is linked to,
so no amount is counted on two accounts. Correcting an account's
starting point is recording a newer balance; the older ones stay in its
history.

**A loan is an account owing its capital.** A loan account is worth minus the
capital still owed, so that it nets against the other accounts in net worth.
Its terms (amount, fixed annual rate, duration, first installment, amortizing
or in fine, optional insurance) give an amortization schedule computed by
`LoanTerms::installments`, rounded to the cent like a bank's, the last
installment absorbing what rounding left over. Its balance is not estimated
from transfers or budgets, which say what was paid rather than what was
repaid, but from that schedule: a reading of minus the amount on the day the
loan was paid out, one month before its first installment, then each
installment's capital on its date. A balance recorded on it replaces that
estimate from its date, as on any other account, which is how an early
repayment or a bank's own rounding is caught up; the schedule's reading is
dropped once a recorded balance sits on or before it. Its schedule, its figures
(installment, total interest, interest paid) and the progress the web app shows
all follow from the terms, so the API is the one place that computes them. A
loan holds no operations and takes part in no transfer: an installment debits
the checking account as an expense, and a transfer to the loan would count the
capital repaid twice. The accounts page keeps loans out of the total it shows
for the other accounts and sums what is owed apart; the net-worth chart leaves
them out. An expense budget may name the loan whose installments it pays, so
that the loan page shows the budget that follows its installment and offers to
create one when none does. That link is for display only: what the budget spends
is what left the checking account, and the loan's balance still follows its
schedule, so nothing the budget spends counts on the loan.

**A transfer says where the money went.** A bank statement shows money
leaving for, or arriving from, another account as one more operation. Counted
as such, putting 300 on a savings account would be a 300 expense, and moving
450 between two checking accounts a 450 expense on one and a 450 income on the
other. An operation can therefore be a transfer with another of the user's
accounts, which takes it out of income and expenses: a debit to a savings
account counts as savings (`Flows::savings`), a credit from one is money taken
back from savings (`Flows::withdrawals`), kept apart from income so that
emptying a savings account shows as savings going down rather than as earnings,
and a transfer with a checking account is neither (`Flows::transfers`, its net).
All three still count in the month's balance, so the running balance keeps
following the imported checking accounts. How a row counts is decided once, in
`SummaryRow::category`, for the summary and the forecast alike; a transfer is
never unbudgeted spending, so it does not feed the unbudgeted rate. Only money
put on a savings account can keep a budget link, and to a savings budget sending
its money to that account or to none in particular, which then tracks a goal: it
counts as that budget's savings, not twice. A transfer
has no category, so the statistics per category leave it out. Between two
accounts receiving operations, both sides are on a statement, so they are
paired, whichever of the two statements is imported first: with the transfer of
the other account back to this one, of opposite amount and closest by date
within `TRANSFER_PAIRING_DAYS` days. Only an operation recognized as a transfer
on its own side is paired automatically, by its own label in a rule or by hand:
an amount and a date alone would take a refund of the same amount for the other
side, and silently move it out of income. Any other operation of opposite
amount is only offered on the operation's sheet, to link by hand. The two sides
are marked and unmarked together; an operation unpaired by another pairing
stays a transfer, waiting for another side, when a rule made it one.
Changing a transfer's amount makes it a transfer again, so that its pairing and
budget link follow the new amount; unmarking one runs the budget and category
matching again on both sides, since marking cleared their category and budget.
The rules live with the accounts whose operations they match rather than with
the user's other rules, because they say something about those accounts: what
their statements call a transfer to each other.

**A balance read replaces the estimate, and keeps it.** The same movements
(an account's operations when it receives them, what landed on it otherwise) rebuild an account's balance day by day: the latest balance read on
or before a day plus what moved after it up to that day, and before the first
balance, that balance minus what moved from the day to it. `GET
/accounts/{id}/balance-history` returns that timeline, starting no earlier than
the first balance or movement, since nothing is known before. Each balance read
after an earlier one also carries what the earlier one plus the movements in
between `estimated` for its day, in that timeline and in
`GET /accounts/{id}/balances`: the difference is what the movements cannot
explain, interest and market changes on a savings account, a missing operation
on a checking one. Interest and market changes are left out of the estimate on
purpose: they are not in any statement the app reads, and a guessed rate would
make the estimate look surer than it is. The web app derives its month-by-month
net worth from these timelines, taking each account's balance at the end of
every month.

**Same-origin web app.** nginx serves the SPA and proxies `/api/` on the same
origin, so the browser needs no CORS and the API address is a deployment
setting of the web app image rather than a build-time constant.

**Installable app shell, never cached data.** The web app is a PWA: a Workbox
service worker generated by `vite-plugin-pwa`
([vite.config.ts](radinage-webapp/vite.config.ts)) precaches the build output
(scripts, styles, fonts, icons, `index.html`) and answers every navigation
outside `/api` with the cached `index.html`. It caches no `/api` response:
financial data stays on the server and never sits in a browser cache that
outlives the session, at the cost of an installed app that needs the network
to show anything. A new build is installed in the background but only
activated when the user accepts the prompt
([UpdatePrompt.tsx](radinage-webapp/src/components/UpdatePrompt.tsx)): a
silent reload could land in the middle of a form or an import. nginx serves
`sw.js`, `manifest.webmanifest` and `index.html` with `Cache-Control:
no-cache`, so browsers pick up a new service worker as soon as it is deployed.
The PNG icons in [public/](radinage-webapp/public/) are generated from
`logo.svg` ([pwa-assets.config.ts](radinage-webapp/pwa-assets.config.ts)) and
committed, which keeps native image processing out of the image build.

**Viewport-dependent markup is rendered, not hidden.** Where the phone and the
wide-screen layouts show different things (the side bar or the tab bar, the
inline filters or the filters drawer, a spelled-out subtitle or its info
button), the component branches on `useBelowBreakpoint`
([src/lib/hooks.ts](radinage-webapp/src/lib/hooks.ts)) rather than hiding one
variant with Mantine's `hiddenFrom`/`visibleFrom`. jsdom matches CSS media
queries against a fixed 1024px viewport, so CSS-hidden markup cannot be
exercised per viewport in tests; the hook reads `matchMedia`, which tests drive
with `setViewportWidth`
([src/\_\_tests\_\_/viewport.ts](radinage-webapp/src/__tests__/viewport.ts)).
Styling that only rearranges what is on screen (spacing, columns) stays in
responsive props and Tailwind breakpoints.

**Configuration through clap.** Every setting of the API is a
`#[arg(long, env = ...)]` field in
[`radinage-api/src/config.rs`](radinage-api/src/config.rs), giving one typed place
that defines flags, environment variables and defaults together.

## Invariants and constraints

- **Applied migrations are immutable.** `sqlx::migrate!` embeds the migration
  files into the binary and records each one's checksum in the database; the
  API refuses to start when an applied migration's file no longer matches. A
  schema change is always a new, higher-numbered file.
- **Every operation and budget lookup is scoped by the caller's user id.**
  Ownership is enforced in SQL; the few repository methods that take only a
  row id (such as `set_auto_link`) are called on rows already loaded that
  way.
- **No response exposes `user_id`.**
- **Only an imported checking account holds operations.** Recording,
  importing or moving an operation to, and pointing an import profile at,
  another account is refused, and
  an account holding operations or profiles stays an imported checking account.
- **A manual budget link is never overwritten by auto-matching**; only an
  explicit `force` on apply replaces it.
- **A transfer is never with the operation's own account, never split, and has
  no category**; its budget link, if any, is on money put on a savings account
  and to a savings budget sending its money there or to no account in particular. An operation is the other side of one transfer at
  most, and moving it to another account ends its transfer on both sides. An
  account that operations are transfers with keeps its kind.
- **A loan account has terms and any other account has none**, checked when
  the account is written, and **no transfer or transfer rule involves a loan**.
- **A budget names a savings account when it is a savings budget, a loan when it
  is an expense budget, and no account when it is an income budget**; an
  account that budgets name keeps its kind.
- **A split operation's parts sum exactly to its amount**, share its sign and
  number at least two (`validate_splits`). While split, its amount cannot
  change, and neither auto-matching nor a manual link touches it.
- **Recurring budget periods never overlap**, checked by
  `BudgetKind::validate_no_overlap` before writing.
- **The SPA always calls `/api`.** Whatever sits in front of the API must
  either strip that prefix or forward it to an API whose root path is `api`.
- **The service worker never caches or answers an `/api` request.**
- **Both images run as UID/GID 65532** and never as root.

## Limitations

- Multi-statement writes are not transactional: a budget with its periods and
  rules, an import, and a data import each run as independent statements, so a
  failure midway leaves the rows already written.
- Imports run one duplicate-check query per row and one budget and one
  category listing per inserted row; large statements are slow rather than
  failing.
- Duplicate detection is exact on (account, date, amount, label); two
  genuinely distinct operations of one account sharing all three are treated
  as one.
- Changing or resetting a password ends no session and revokes no access
  token: they last until they are revoked or expire.
- A loan's schedule has a fixed rate and constant installments from the
  first month: variable rates, deferred starts and modulated installments are
  not modelled, and only a recorded balance brings the loan back in line.
- The installed app does not work offline: its shell loads, but every page
  needs the API to show data.
