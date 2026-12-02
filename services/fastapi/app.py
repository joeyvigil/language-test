import os
import random
from contextlib import asynccontextmanager

import asyncpg
from fastapi import FastAPI, Query
from fastapi.responses import PlainTextResponse
from pydantic import BaseModel, Field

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


# No docs/OpenAPI routes. Endpoints declare return types, so FastAPI serializes
# responses straight to JSON bytes via Pydantic's Rust core (its recommended fast path).
app = FastAPI(lifespan=lifespan, docs_url=None, redoc_url=None, openapi_url=None)


class Message(BaseModel):
    message: str


class World(BaseModel):
    id: int
    random_number: int = Field(serialization_alias="randomNumber")


class NewItem(BaseModel):
    name: str
    value: int


class Item(BaseModel):
    id: int
    name: str
    value: int


class ComputeResult(BaseModel):
    n: int
    result: int


def rand_id() -> int:
    return random.randint(1, 10000)


@app.get("/plaintext", response_class=PlainTextResponse)
async def plaintext() -> PlainTextResponse:
    return PlainTextResponse(b"Hello, World!")


@app.get("/json")
async def json_endpoint() -> Message:
    return Message(message="Hello, World!")


@app.get("/db", response_model_by_alias=True)
async def single_query() -> World:
    async with pool.acquire() as conn:
        row = await conn.fetchrow(SELECT_WORLD, rand_id())
    return World(id=row[0], random_number=row[1])


@app.get("/queries", response_model_by_alias=True)
async def multiple_queries(count: int = Query(1)) -> list[World]:
    count = min(max(count, 1), 500)
    async with pool.acquire() as conn:
        stmt = await conn.prepare(SELECT_WORLD)
        result = []
        for _ in range(count):
            row = await stmt.fetchrow(rand_id())
            result.append(World(id=row[0], random_number=row[1]))
    return result


@app.post("/items", status_code=201)
async def create_item(item: NewItem) -> Item:
    async with pool.acquire() as conn:
        row = await conn.fetchrow(INSERT_ITEM, item.name, item.value)
    return Item(id=row[0], name=row[1], value=row[2])


def fib(n: int) -> int:
    return n if n < 2 else fib(n - 1) + fib(n - 2)


@app.get("/compute")
async def compute(n: int = Query(25)) -> ComputeResult:
    # Deliberately pure-language CPU work (no native libs).
    # Plain `def` endpoints would run in a threadpool, which the GIL makes no faster.
    n = min(max(n, 1), 30)
    return ComputeResult(n=n, result=fib(n))
