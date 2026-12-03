# language-test

The same REST API implemented in seven stacks, each tuned the way an expert would ship it, then benchmarked under identical constraints.

**Results:** see the charted report at https://joeyvigil.github.io/language-test/ (source: [`docs/index.html`](docs/index.html)). Raw data from the final two passes is in [`results/final/`](results/final/).

| Service | Stack | Key optimizations |
|---|---|---|
| `fastapi` | Python 3.13, FastAPI 0.165, uvicorn 0.55, uvloop 0.21, asyncpg 0.32 | 1 process per core, uvloop, httptools, typed responses (Pydantic serializes straight to bytes), access log off |
| `fastify` | Node 26 LTS, Fastify 5.12, postgres.js 4.2 | `node:cluster` 1 worker per core, response schemas (fast-json-stringify), logger off |
| `axum` | Rust 1.x stable, Axum 0.8.9, Tokio 1.54, tokio-postgres 0.7 + deadpool | cached prepared statements, fat LTO, `codegen-units=1`, `panic=abort`, mimalloc |
| `spring` | Java 25 LTS, Spring Boot 4.2 (MVC), JdbcTemplate, HikariCP | virtual threads, fixed heap, ParallelGC, `ActiveProcessorCount=2`, JMX off |
| `go` | Go 1.27, `net/http` (standard library), pgx 5.13 | static binary, prepared-statement cache, pool 8 |
| `aspnet` | .NET 10 LTS, ASP.NET Core Minimal APIs, Npgsql 11 | slim builder, source-generated JSON, auto-prepared statements, server GC, pool 8 |
| `bun` | Bun 1.4, Elysia 1.4, Bun's built-in Postgres client (`Bun.sql`) | 1 process per core via `SO_REUSEPORT`, pool 4 |

## API contract (identical across services)

| Endpoint | Workload |
|---|---|
| `GET /plaintext` | `Hello, World!` as text/plain: raw HTTP stack overhead |
| `GET /json` | `{"message":"Hello, World!"}`: serialization |
| `GET /db` | one random row from `world`: driver and pool |
| `GET /queries?count=N` | N sequential random rows on one connection (1–500) |
| `POST /items` | parse a JSON body, `INSERT … RETURNING`, respond 201: a write |
| `GET /compute?n=25` | naive recursive fib(n), pure-language CPU work (1–30) |

## Fairness rules

- **One service runs at a time**, against a freshly initialized Postgres 19.
- **CPU pinning** (2-core / 4-thread host): service on CPUs 0–1, Postgres on CPU 2, oha on CPU 3. CPUs 0–1 are hyperthreads of one physical core, so every service gets about one physical core of compute.
- **Same budgets**: 2 CPUs and 1 GiB RAM each. DB pool size is tuned per stack (see the tuning log below).
- **Warmup before every measurement.** This matters most for the JVM's JIT.
- Postgres runs with `fsync=off` / `synchronous_commit=off`, so writes measure the framework, not the disk.

## Tuning log

Each stack got the same treatment: one A/B round of production-realistic changes, keeping only clear wins. A/B runs used the same pinning, 15s measurements, and a 30s warmup for the JVM.

| Stack | Change | Result | Kept? |
|---|---|---|---|
| Fastify | postgres.js 3.4.5 → 4.2.0 | 3.4.5 slowed down under load (`/queries` 620 → 230 req/s within a minute) | ✅ |
| Fastify | DB pool 16 → 4 | `/db` +17%, `/queries` +31%, `/items` +21% (postgres.js pipelines onto fewer connections) | ✅ |
| Fastify | DB pool 4 → 2 | about +6% more, but one connection per process isn't production-realistic | ❌ |
| Fastify | `--max-semi-space-size` 32/64, 3 workers | no gain | ❌ |
| FastAPI | `ORJSONResponse` → typed Pydantic responses | FastAPI's recommended path; orjson is deprecated there | ✅ |
| FastAPI | uvloop 0.23 → 0.21 (Python 3.15 → 3.13) | `/plaintext` +22–28% | ✅ |
| FastAPI | DB pool 16 → 32 | `/db` and `/items` about +8% | ✅ |
| FastAPI | Granian server; plain asyncio loop | no gain or slower | ❌ |
| Axum | sqlx → tokio-postgres + deadpool | `/db` +60%, `/items` +59% | ✅ |
| Axum | DB pool 16 → 8 | about +8–10% | ✅ |
| Axum | `target-cpu=native` | no gain, and less portable | ❌ |
| Spring | DB pool 8/32/64 vs 16 | no consistent winner | ❌ |
| Spring | G1, Generational ZGC vs ParallelGC | ParallelGC best | ❌ |
| Spring | Jetty vs Tomcat | mixed throughput, about 1.7× worse p99 | ❌ |
| Go | DB pool 16 → 8 | `/queries` +10%, `/items` +7% | ✅ |
| Go | `GOGC` 200 / 400 | +2–5%, within noise, and more memory | ❌ |
| ASP.NET | DB pool 16 → 8 | `/queries` +7%, the rest tied | ✅ |
| ASP.NET | Workstation GC vs server GC | mixed (`/db` −6%) | ❌ |
| Bun | DB pool 16 → 4 | `/db` +12%, `/queries` +18%, `/items` +12% | ✅ |
| Bun | 3 workers vs 2 | inconsistent, worse p99 | ❌ |

## Running

Requires Docker, [oha](https://github.com/hatoo/oha), `jq`, `curl` and `taskset`.

```bash
bench/run.sh                    # all services, max-throughput mode
bench/run.sh axum go bun        # a subset
RATE=2000 bench/run.sh          # fixed request rate with latency correction (fair tail latency)
DURATION=60s WARMUP=30s CONCURRENCY=128 bench/run.sh
SKIP_BUILD=1 bench/run.sh       # reuse built images
```

Results go to `results/<timestamp>/`: raw oha JSON per run, `summary.csv`, and `env.txt`.

Regenerate the report from any set of passes (averages them):

```bash
bench/report.py results/<pass1> results/<pass2>   # default: results/final/pass*
```

Run a single service by hand:

```bash
docker compose --profile axum up --build
curl localhost:18080/queries?count=5
```

## Caveats

- **FastAPI pins Python 3.13 and uvloop 0.21 on purpose.** uvloop 0.23 measured about 28% slower on `/plaintext`, and 0.21 has no Python 3.15 wheels. Everything else is on current versions.

- **Single small machine.** The results were measured on an Intel i5-4300U (2 cores / 4 threads). The service's two CPUs share one physical core, and Postgres and the load generator share the other, so they also compete for caches and memory bandwidth. Compare stacks with each other, not with production numbers.
- **Postgres has one core.** Fast stacks will hit Postgres's limit on the DB endpoints before their own. If two stacks tie on `/db`, check Postgres CPU usage before concluding they're equal.
- **Max-throughput mode understates tail latency** (coordinated omission). Use `RATE=` for latency comparisons, at a rate every stack can sustain.
