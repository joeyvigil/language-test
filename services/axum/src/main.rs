use axum::{
    Json, Router,
    extract::{Query, State},
    http::{StatusCode, header},
    response::IntoResponse,
    routing::{get, post},
};
use deadpool_postgres::{Manager, ManagerConfig, Pool, RecyclingMethod};
use serde::{Deserialize, Serialize};
use tokio_postgres::NoTls;

#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

const SELECT_WORLD: &str = "SELECT id, randomnumber FROM world WHERE id = $1";
const INSERT_ITEM: &str = "INSERT INTO items (name, value) VALUES ($1, $2) RETURNING id, name, value";

#[derive(Serialize)]
struct Message { message: &'static str }

#[derive(Serialize)]
struct World {
    id: i32,
    #[serde(rename = "randomNumber")]
    random_number: i32,
}

#[derive(Deserialize)]
struct NewItem { name: String, value: i32 }

#[derive(Serialize)]
struct Item { id: i64, name: String, value: i32 }

#[derive(Deserialize)]
struct CountParam { count: Option<i64> }

#[derive(Deserialize)]
struct NParam { n: Option<u32> }

#[derive(Serialize)]
struct ComputeResult { n: u32, result: u64 }

type AppError = (StatusCode, &'static str);
const ERR: AppError = (StatusCode::INTERNAL_SERVER_ERROR, "internal error");

fn rand_id() -> i32 { rand::random_range(1..=10000) }

async fn plaintext() -> impl IntoResponse {
    ([(header::CONTENT_TYPE, "text/plain")], "Hello, World!")
}

async fn json() -> Json<Message> { Json(Message { message: "Hello, World!" }) }

async fn single_query(State(pool): State<Pool>) -> Result<Json<World>, AppError> {
    let client = pool.get().await.map_err(|_| ERR)?;
    let stmt = client.prepare_cached(SELECT_WORLD).await.map_err(|_| ERR)?;
    let row = client.query_one(&stmt, &[&rand_id()]).await.map_err(|_| ERR)?;
    Ok(Json(World { id: row.get(0), random_number: row.get(1) }))
}

async fn multiple_queries(State(pool): State<Pool>, Query(q): Query<CountParam>) -> Result<Json<Vec<World>>, AppError> {
    let count = q.count.unwrap_or(1).clamp(1, 500) as usize;
    // One connection, sequential queries, matching the other implementations.
    let client = pool.get().await.map_err(|_| ERR)?;
    let stmt = client.prepare_cached(SELECT_WORLD).await.map_err(|_| ERR)?;
    let mut result = Vec::with_capacity(count);
    for _ in 0..count {
        let row = client.query_one(&stmt, &[&rand_id()]).await.map_err(|_| ERR)?;
        result.push(World { id: row.get(0), random_number: row.get(1) });
    }
    Ok(Json(result))
}

async fn create_item(State(pool): State<Pool>, Json(item): Json<NewItem>) -> Result<(StatusCode, Json<Item>), AppError> {
    let client = pool.get().await.map_err(|_| ERR)?;
    let stmt = client.prepare_cached(INSERT_ITEM).await.map_err(|_| ERR)?;
    let row = client.query_one(&stmt, &[&item.name, &item.value]).await.map_err(|_| ERR)?;
    Ok((StatusCode::CREATED, Json(Item { id: row.get(0), name: row.get(1), value: row.get(2) })))
}

fn fib(n: u32) -> u64 { if n < 2 { n as u64 } else { fib(n - 1) + fib(n - 2) } }

async fn compute(Query(q): Query<NParam>) -> Json<ComputeResult> {
    let n = q.n.unwrap_or(25).clamp(1, 30);
    // black_box stops the compiler from constant-folding or memoizing the work away.
    let result = fib(std::hint::black_box(n));
    Json(ComputeResult { n, result })
}

#[tokio::main]
async fn main() {
    let pool_size: usize = std::env::var("POOL_SIZE").ok().and_then(|v| v.parse().ok()).unwrap_or(16);
    let url = std::env::var("DATABASE_URL").expect("DATABASE_URL must be set");
    let pg_config: tokio_postgres::Config = url.parse().expect("invalid DATABASE_URL");
    let mgr = Manager::from_config(pg_config, NoTls, ManagerConfig { recycling_method: RecyclingMethod::Fast });
    let pool = Pool::builder(mgr).max_size(pool_size).build().expect("failed to build pool");

    // Open every connection up front, matching the other services' fixed-size pools.
    let warm: Vec<_> = futures_join(&pool, pool_size).await;
    drop(warm);

    let app = Router::new()
        .route("/plaintext", get(plaintext))
        .route("/json", get(json))
        .route("/db", get(single_query))
        .route("/queries", get(multiple_queries))
        .route("/items", post(create_item))
        .route("/compute", get(compute))
        .with_state(pool);

    let listener = tokio::net::TcpListener::bind("0.0.0.0:8080").await.unwrap();
    axum::serve(listener, app).await.unwrap();
}

async fn futures_join(pool: &Pool, n: usize) -> Vec<deadpool_postgres::Object> {
    let mut v = Vec::with_capacity(n);
    for _ in 0..n {
        v.push(pool.get().await.expect("failed to connect to Postgres"));
    }
    v
}
