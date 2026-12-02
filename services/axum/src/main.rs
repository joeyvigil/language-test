use axum::{
    extract::{Query, State},
    http::{header, StatusCode},
    response::IntoResponse,
    routing::{get, post},
    Json, Router,
};
use rand::Rng;
use serde::{Deserialize, Serialize};
use sqlx::{postgres::PgPoolOptions, PgPool};

#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

const SELECT_WORLD: &str = "SELECT id, randomnumber FROM world WHERE id = $1";
const INSERT_ITEM: &str = "INSERT INTO items (name, value) VALUES ($1, $2) RETURNING id, name, value";

#[derive(Serialize)]
struct Message {
    message: &'static str,
}

#[derive(Serialize, sqlx::FromRow)]
struct World {
    id: i32,
    #[serde(rename = "randomNumber")]
    #[sqlx(rename = "randomnumber")]
    random_number: i32,
}

#[derive(Deserialize)]
struct NewItem {
    name: String,
    value: i32,
}

#[derive(Serialize, sqlx::FromRow)]
struct Item {
    id: i64,
    name: String,
    value: i32,
}

#[derive(Deserialize)]
struct CountParam {
    count: Option<i64>,
}

#[derive(Deserialize)]
struct NParam {
    n: Option<u32>,
}

#[derive(Serialize)]
struct ComputeResult {
    n: u32,
    result: u64,
}

fn rand_id() -> i32 {
    rand::thread_rng().gen_range(1..=10000)
}

async fn plaintext() -> impl IntoResponse {
    ([(header::CONTENT_TYPE, "text/plain")], "Hello, World!")
}

async fn json() -> Json<Message> {
    Json(Message { message: "Hello, World!" })
}

async fn single_query(State(pool): State<PgPool>) -> Result<Json<World>, StatusCode> {
    sqlx::query_as::<_, World>(SELECT_WORLD)
        .bind(rand_id())
        .fetch_one(&pool)
        .await
        .map(Json)
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)
}

async fn multiple_queries(
    State(pool): State<PgPool>,
    Query(q): Query<CountParam>,
) -> Result<Json<Vec<World>>, StatusCode> {
    let count = q.count.unwrap_or(1).clamp(1, 500) as usize;
    // One connection, sequential queries, matching the other implementations.
    let mut conn = pool.acquire().await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let mut result = Vec::with_capacity(count);
    for _ in 0..count {
        let w = sqlx::query_as::<_, World>(SELECT_WORLD)
            .bind(rand_id())
            .fetch_one(&mut *conn)
            .await
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
        result.push(w);
    }
    Ok(Json(result))
}

async fn create_item(
    State(pool): State<PgPool>,
    Json(item): Json<NewItem>,
) -> Result<(StatusCode, Json<Item>), StatusCode> {
    sqlx::query_as::<_, Item>(INSERT_ITEM)
        .bind(item.name)
        .bind(item.value)
        .fetch_one(&pool)
        .await
        .map(|row| (StatusCode::CREATED, Json(row)))
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)
}

fn fib(n: u32) -> u64 {
    if n < 2 {
        n as u64
    } else {
        fib(n - 1) + fib(n - 2)
    }
}

async fn compute(Query(q): Query<NParam>) -> Json<ComputeResult> {
    let n = q.n.unwrap_or(25).clamp(1, 30);
    // black_box stops the compiler from constant-folding or memoizing the work away.
    let result = fib(std::hint::black_box(n));
    Json(ComputeResult { n, result })
}

#[tokio::main]
async fn main() {
    let pool_size: u32 = std::env::var("POOL_SIZE").ok().and_then(|v| v.parse().ok()).unwrap_or(16);
    let url = std::env::var("DATABASE_URL").expect("DATABASE_URL must be set");

    let pool = PgPoolOptions::new()
        .min_connections(pool_size)
        .max_connections(pool_size)
        .connect(&url)
        .await
        .expect("failed to connect to Postgres");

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
