import { SQL } from 'bun';
import { Elysia, t } from 'elysia';

const WORKERS = Number(process.env.WORKERS ?? 1);
const POOL_PER_WORKER = Math.max(1, Math.floor(Number(process.env.POOL_SIZE ?? 16) / WORKERS));

// Bun is single-threaded: start one process per core, all listening on the same port (SO_REUSEPORT).
if (WORKERS > 1 && !process.env.BENCH_WORKER) {
  const children = Array.from({ length: WORKERS }, () =>
    Bun.spawn(['bun', import.meta.path], {
      env: { ...process.env, BENCH_WORKER: '1' },
      stdout: 'inherit',
      stderr: 'inherit',
    }),
  );
  const code = await Promise.race(children.map((c) => c.exited));
  console.error(`worker exited (${code})`);
  for (const c of children) c.kill();
  process.exit(1);
} else {
  await startWorker();
}

async function startWorker() {
  const sql = new SQL({
    hostname: process.env.DB_HOST,
    port: Number(process.env.DB_PORT ?? 5432),
    username: process.env.DB_USER,
    password: process.env.DB_PASSWORD,
    database: process.env.DB_NAME,
    max: POOL_PER_WORKER,
    prepare: true,
  });

  const randId = () => ((Math.random() * 10000) | 0) + 1;
  const fib = (n: number): number => (n < 2 ? n : fib(n - 1) + fib(n - 2));
  const clamp = (v: number, lo: number, hi: number) => Math.min(Math.max(v, lo), hi);

  new Elysia()
    .get('/plaintext', ({ set }) => {
      set.headers['content-type'] = 'text/plain';
      return 'Hello, World!';
    })
    .get('/json', () => ({ message: 'Hello, World!' }))
    .get('/db', async () => {
      const [row] = await sql`SELECT id, randomnumber FROM world WHERE id = ${randId()}`;
      return { id: row.id, randomNumber: row.randomnumber };
    })
    .get(
      '/queries',
      async ({ query }) => {
        const count = clamp(query.count, 1, 500);
        // Sequential queries, matching the other implementations.
        const result = new Array(count);
        for (let i = 0; i < count; i++) {
          const [row] = await sql`SELECT id, randomnumber FROM world WHERE id = ${randId()}`;
          result[i] = { id: row.id, randomNumber: row.randomnumber };
        }
        return result;
      },
      { query: t.Object({ count: t.Numeric({ default: 1 }) }) },
    )
    .post(
      '/items',
      async ({ body, set }) => {
        const [row] = await sql`
          INSERT INTO items (name, value) VALUES (${body.name}, ${body.value}) RETURNING id, name, value`;
        set.status = 201;
        return { id: Number(row.id), name: row.name, value: row.value };
      },
      { body: t.Object({ name: t.String(), value: t.Integer() }) },
    )
    .get(
      '/compute',
      ({ query }) => {
        const n = clamp(query.n, 1, 30);
        return { n, result: fib(n) };
      },
      { query: t.Object({ n: t.Numeric({ default: 25 }) }) },
    )
    .listen({ hostname: '0.0.0.0', port: 8080, reusePort: true });
}
