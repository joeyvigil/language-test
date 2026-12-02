import cluster from 'node:cluster';
import process from 'node:process';
import Fastify from 'fastify';
import postgres from 'postgres';

const WORKERS = Number(process.env.WORKERS ?? 1);
const POOL_PER_WORKER = Math.max(1, Math.floor(Number(process.env.POOL_SIZE ?? 16) / WORKERS));

// Node is single-threaded: fork one worker process per core, sharing the listen socket.
if (cluster.isPrimary && WORKERS > 1) {
  for (let i = 0; i < WORKERS; i++) cluster.fork();
  cluster.on('exit', (w, code) => {
    console.error(`worker ${w.process.pid} exited (${code})`);
    process.exit(1);
  });
} else {
  await startWorker();
}

async function startWorker() {
  const sql = postgres({
    host: process.env.DB_HOST,
    port: Number(process.env.DB_PORT ?? 5432),
    user: process.env.DB_USER,
    password: process.env.DB_PASSWORD,
    database: process.env.DB_NAME,
    max: POOL_PER_WORKER,
    prepare: true,
  });

  const app = Fastify({ logger: false });

  const randId = () => (Math.random() * 10000 | 0) + 1;

  // Response schemas let Fastify compile a serializer (fast-json-stringify) instead of JSON.stringify.
  const worldSchema = {
    type: 'object',
    properties: { id: { type: 'integer' }, randomNumber: { type: 'integer' } },
  };
  const itemSchema = {
    type: 'object',
    properties: { id: { type: 'integer' }, name: { type: 'string' }, value: { type: 'integer' } },
  };

  app.get('/plaintext', (req, reply) => {
    reply.header('content-type', 'text/plain').send('Hello, World!');
  });

  app.get('/json', {
    schema: { response: { 200: { type: 'object', properties: { message: { type: 'string' } } } } },
  }, () => ({ message: 'Hello, World!' }));

  app.get('/db', { schema: { response: { 200: worldSchema } } }, async () => {
    const [row] = await sql`SELECT id, randomnumber FROM world WHERE id = ${randId()}`;
    return { id: row.id, randomNumber: row.randomnumber };
  });

  app.get('/queries', {
    schema: {
      querystring: { type: 'object', properties: { count: { type: 'integer', default: 1 } } },
      response: { 200: { type: 'array', items: worldSchema } },
    },
  }, async (req) => {
    const count = Math.min(Math.max(req.query.count, 1), 500);
    // Sequential queries, matching the other implementations.
    const result = new Array(count);
    for (let i = 0; i < count; i++) {
      const [row] = await sql`SELECT id, randomnumber FROM world WHERE id = ${randId()}`;
      result[i] = { id: row.id, randomNumber: row.randomnumber };
    }
    return result;
  });

  app.post('/items', {
    schema: {
      body: {
        type: 'object',
        required: ['name', 'value'],
        properties: { name: { type: 'string' }, value: { type: 'integer' } },
      },
      response: { 201: itemSchema },
    },
  }, async (req, reply) => {
    const { name, value } = req.body;
    const [row] = await sql`
      INSERT INTO items (name, value) VALUES (${name}, ${value}) RETURNING id, name, value`;
    reply.code(201);
    return { id: Number(row.id), name: row.name, value: row.value };
  });

  const fib = (n) => (n < 2 ? n : fib(n - 1) + fib(n - 2));

  app.get('/compute', {
    schema: {
      querystring: { type: 'object', properties: { n: { type: 'integer', default: 25 } } },
      response: { 200: { type: 'object', properties: { n: { type: 'integer' }, result: { type: 'integer' } } } },
    },
  }, (req) => {
    const n = Math.min(Math.max(req.query.n, 1), 30);
    return { n, result: fib(n) };
  });

  await app.listen({ host: '0.0.0.0', port: 8080 });
}
