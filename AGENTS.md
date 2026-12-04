# budget — agent guide

Part of **Philandz** (Rust microservices + Next.js). Each service is its own git repo; they sit side by side and build against `../protobuf` and `../libs`.

## What this service does

Budgets (standard, saving, sharing, debt, invest), members and roles, saving funds, asset portfolio, debt schedules and reminders.

- Ports on the homelab: grpc `50103`, http `9103`. Health: `GET /health` on the HTTP port.
- Contract: `../protobuf/` (budget.proto). External REST goes through the **gateway**; add the route there too or it only works in ProxyHttp mode.

## Commands

```bash
cargo build            # build.rs regenerates proto code
cargo run              # reads env (DATABASE_URL, *_GRPC_URL, ports)
cargo test             # unit + integration (integration needs DATABASE_URL)
cargo clippy -- -D warnings
cargo fmt --check
```

## Rules that apply here

- **Git flow:** only `develop`, `sandbox`, `main`. Commit to `develop`; `develop → sandbox → main` by PR. Never create feature branches; CI (`branch-policy.yml`) rejects them.
- **Commits:** `<type>(<scope>): <subject>`, types `feat fix docs refactor test chore ci`. Small commits, one concern each.
- **Proto-first:** change the contract in the `protobuf` repo (canonical) before handlers. `build.rs` prefers `../protobuf`; a local `protobuf/` copy is only a fallback and must not drift (`scripts/check-proto-drift.sh` in the parent folder).
- **Migrations:** additive only (new tables/columns/indexes, nullable or with defaults). Never rewrite or delete data in a migration. All services share one MySQL and one `_sqlx_migrations` table, so a migration version must be unique across **every** repo: use `YYYYMMDDHHMMSS` of now and check the other repos.
- **Layout:** `main.rs` entry only · `handler/` thin · `manager/biz/` rules · `manager/repository/` all SQL · `manager/validate/` · `manager/client/` outbound gRPC · `converters/`. Shared code goes to `libs/`, never copied.
- **Org scope:** every query of a Life OS service filters by `org_id`; a user outside the org gets 404 (ADR-0001).
- **Secrets:** never commit `.env` or credentials; deploy secrets live in Kubernetes Secrets.
- **Before you say done:** `cargo fmt --check`, `cargo clippy -- -D warnings`, `cargo test` (integration tests need `DATABASE_URL`).

## Where to read first

- `../infra/.ai/spec/adr/` — ADR-0001 org as workspace, 0002 modules/routes, 0003 time and reminders, 0004 lunar calendar, 0005 app shell, 0006 theme tokens.
- `../infra/.ai/skills/` — service structure, proto style, gateway routing, agent lifecycle (Plan → Implement → Test → Validate).
- `../infra/.ai/tasks/plans/` — the plan behind the code you touch.
- `../infra/deploy/<service>/` — how it runs on the homelab (env, ports, probes).
