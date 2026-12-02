import os
import random
from contextlib import asynccontextmanager

import asyncpg
from fastapi import FastAPI, Query
from fastapi.responses import ORJSONResponse, PlainTextResponse
from pydantic import BaseModel

WORKERS = int(os.environ.get("WORKERS", "1"))
POOL_PER_WORKER = max(1, int(os.environ.get("POOL_SIZE", "16")) // WORKERS)

SELECT_WORLD = "SELECT id, randomnumber FROM world WHERE id = $1"
INSERT_ITEM = "INSERT INTO items (name, value) VALUES ($1, $2) RETURNING id, name, value"

pool: asyncpg.Pool | None = None


@asynccontextmanager
async def lifespan(_app: FastAPI):
    global pool
    pool = await asyncpg.create_pool(
        dsn=os.environ["DATABASE_URL"],
        min_size=POOL_PER_WORKER,
        max_size=POOL_PER_WORKER,
    )
    yield
    await pool.close()


app = FastAPI(
    lifespan=lifespan,
    default_response_class=ORJSONResponse,
    docs_url=None,
    redoc_url=None,
    openapi_url=None,
)


def rand_id() -> int:
    return random.randint(1, 10000)


@app.get("/plaintext", response_class=PlainTextResponse)
async def plaintext() -> PlainTextResponse:
    return PlainTextResponse(b"Hello, World!")


@app.get("/json")
async def json_endpoint() -> ORJSONResponse:
    return ORJSONResponse({"message": "Hello, World!"})


@app.get("/db")
async def single_query() -> ORJSONResponse:
    async with pool.acquire() as conn:
        row = await conn.fetchrow(SELECT_WORLD, rand_id())
    return ORJSONResponse({"id": row[0], "randomNumber": row[1]})


@app.get("/queries")
async def multiple_queries(count: int = Query(1)) -> ORJSONResponse:
    count = min(max(count, 1), 500)
    async with pool.acquire() as conn:
        stmt = await conn.prepare(SELECT_WORLD)
        result = []
        for _ in range(count):
            row = await stmt.fetchrow(rand_id())
            result.append({"id": row[0], "randomNumber": row[1]})
    return ORJSONResponse(result)


class NewItem(BaseModel):
    name: str
    value: int


@app.post("/items", status_code=201)
async def create_item(item: NewItem) -> ORJSONResponse:
    async with pool.acquire() as conn:
        row = await conn.fetchrow(INSERT_ITEM, item.name, item.value)
    return ORJSONResponse({"id": row[0], "name": row[1], "value": row[2]}, status_code=201)


def fib(n: int) -> int:
    return n if n < 2 else fib(n - 1) + fib(n - 2)


@app.get("/compute")
async def compute(n: int = Query(25)) -> ORJSONResponse:
    # Deliberately pure-language CPU work (no native libs).
    # Plain `def` endpoints would run in a threadpool, which the GIL makes no faster.
    n = min(max(n, 1), 30)
    return ORJSONResponse({"n": n, "result": fib(n)})
