# language-test

The same REST API implemented in four stacks, each tuned the way an expert would ship it, then benchmarked under identical constraints.

| Service | Stack | Key optimizations |
|---|---|---|
| `fastapi` | Python 3.13, FastAPI 0.165, uvicorn 0.55, uvloop 0.21, asyncpg 0.32 | 1 process per core, uvloop, httptools, typed responses (Pydantic serializes straight to bytes), access log off |
| `fastify` | Node 26 LTS, Fastify 5.12, postgres.js 4.2 | `node:cluster` 1 worker per core, response schemas (fast-json-stringify), logger off |
| `axum` | Rust 1.x stable, Axum 0.8.9, Tokio 1.54, tokio-postgres 0.7 + deadpool | cached prepared statements, fat LTO, `codegen-units=1`, `panic=abort`, mimalloc |
| `spring` | Java 25 LTS, Spring Boot 4.2 (MVC), JdbcTemplate, HikariCP | virtual threads, fixed heap, ParallelGC, `ActiveProcessorCount=2`, JMX off |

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
- **CPU pinning** (4-core host): service on cores 0–1, Postgres on core 2, oha on core 3.
- **Same budgets**: 2 CPUs, 1 GiB RAM, 16 DB connections in total (split across workers for Python and Node).
- **Warmup before every measurement.** This matters most for the JVM's JIT.
- Postgres runs with `fsync=off` / `synchronous_commit=off`, so writes measure the framework, not the disk.

## Running

Requires Docker, [oha](https://github.com/hatoo/oha), `jq`, `curl` and `taskset`.

```bash
bench/run.sh                    # all services, max-throughput mode
bench/run.sh axum spring        # a subset
RATE=2000 bench/run.sh          # fixed request rate with latency correction (fair tail latency)
DURATION=60s WARMUP=30s CONCURRENCY=128 bench/run.sh
SKIP_BUILD=1 bench/run.sh       # reuse built images
```

Results go to `results/<timestamp>/`: raw oha JSON per run, `summary.csv`, and `env.txt`.

Run a single service by hand:

```bash
docker compose --profile axum up --build
curl localhost:18080/queries?count=5
```

## Caveats

- **FastAPI pins Python 3.13 and uvloop 0.21 on purpose.** uvloop 0.23 measured about 28% slower on `/plaintext`, and 0.21 has no Python 3.15 wheels. Everything else is on current versions.

- **Single machine.** The load generator and Postgres compete with the service for memory bandwidth and caches, even when pinned. Compare relative numbers, not absolutes.
- **Postgres has one core.** Fast stacks will hit Postgres's limit on the DB endpoints before their own. If two stacks tie on `/db`, check Postgres CPU usage before concluding they're equal.
- **Max-throughput mode understates tail latency** (coordinated omission). Use `RATE=` for latency comparisons, at a rate every stack can sustain.
