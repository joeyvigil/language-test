package main

import (
	"context"
	"encoding/json"
	"log"
	"math/rand/v2"
	"net/http"
	"os"
	"strconv"

	"github.com/jackc/pgx/v5/pgxpool"
)

const (
	selectWorld = "SELECT id, randomnumber FROM world WHERE id = $1"
	insertItem  = "INSERT INTO items (name, value) VALUES ($1, $2) RETURNING id, name, value"
)

type Message struct {
	Message string `json:"message"`
}

type World struct {
	ID           int32 `json:"id"`
	RandomNumber int32 `json:"randomNumber"`
}

type NewItem struct {
	Name  *string `json:"name"`
	Value *int32  `json:"value"`
}

type Item struct {
	ID    int64  `json:"id"`
	Name  string `json:"name"`
	Value int32  `json:"value"`
}

type ComputeResult struct {
	N      int    `json:"n"`
	Result uint64 `json:"result"`
}

var (
	pool      *pgxpool.Pool
	plainBody = []byte("Hello, World!")
)

func randID() int32 { return rand.Int32N(10000) + 1 }

func writeJSON(w http.ResponseWriter, status int, v any) {
	body, err := json.Marshal(v)
	if err != nil {
		http.Error(w, "internal error", http.StatusInternalServerError)
		return
	}
	w.Header().Set("Content-Type", "application/json")
	w.WriteHeader(status)
	w.Write(body)
}

// intParam parses a query parameter, falling back to dflt and clamping to [lo, hi].
func intParam(r *http.Request, name string, dflt, lo, hi int) int {
	v, err := strconv.Atoi(r.URL.Query().Get(name))
	if err != nil {
		v = dflt
	}
	return min(max(v, lo), hi)
}

func plaintext(w http.ResponseWriter, _ *http.Request) {
	w.Header().Set("Content-Type", "text/plain")
	w.Write(plainBody)
}

func jsonHandler(w http.ResponseWriter, _ *http.Request) {
	writeJSON(w, http.StatusOK, Message{Message: "Hello, World!"})
}

func singleQuery(w http.ResponseWriter, r *http.Request) {
	var wd World
	if err := pool.QueryRow(r.Context(), selectWorld, randID()).Scan(&wd.ID, &wd.RandomNumber); err != nil {
		http.Error(w, "internal error", http.StatusInternalServerError)
		return
	}
	writeJSON(w, http.StatusOK, wd)
}

func multipleQueries(w http.ResponseWriter, r *http.Request) {
	count := intParam(r, "count", 1, 1, 500)
	// One connection, sequential queries, matching the other implementations.
	conn, err := pool.Acquire(r.Context())
	if err != nil {
		http.Error(w, "internal error", http.StatusInternalServerError)
		return
	}
	defer conn.Release()
	result := make([]World, count)
	for i := range result {
		if err := conn.QueryRow(r.Context(), selectWorld, randID()).Scan(&result[i].ID, &result[i].RandomNumber); err != nil {
			http.Error(w, "internal error", http.StatusInternalServerError)
			return
		}
	}
	writeJSON(w, http.StatusOK, result)
}

func createItem(w http.ResponseWriter, r *http.Request) {
	var in NewItem
	if err := json.NewDecoder(r.Body).Decode(&in); err != nil || in.Name == nil || in.Value == nil {
		http.Error(w, "body must be {\"name\": string, \"value\": int}", http.StatusBadRequest)
		return
	}
	var it Item
	if err := pool.QueryRow(r.Context(), insertItem, *in.Name, *in.Value).Scan(&it.ID, &it.Name, &it.Value); err != nil {
		http.Error(w, "internal error", http.StatusInternalServerError)
		return
	}
	writeJSON(w, http.StatusCreated, it)
}

func fib(n int) uint64 {
	if n < 2 {
		return uint64(n)
	}
	return fib(n-1) + fib(n-2)
}

func compute(w http.ResponseWriter, r *http.Request) {
	n := intParam(r, "n", 25, 1, 30)
	writeJSON(w, http.StatusOK, ComputeResult{N: n, Result: fib(n)})
}

func main() {
	poolSize, err := strconv.Atoi(os.Getenv("POOL_SIZE"))
	if err != nil || poolSize < 1 {
		poolSize = 16
	}
	cfg, err := pgxpool.ParseConfig(os.Getenv("DATABASE_URL"))
	if err != nil {
		log.Fatalf("invalid DATABASE_URL: %v", err)
	}
	cfg.MaxConns = int32(poolSize)
	cfg.MinConns = int32(poolSize)

	ctx := context.Background()
	pool, err = pgxpool.NewWithConfig(ctx, cfg)
	if err != nil {
		log.Fatalf("failed to create pool: %v", err)
	}
	if err := pool.Ping(ctx); err != nil {
		log.Fatalf("failed to connect to Postgres: %v", err)
	}

	mux := http.NewServeMux()
	mux.HandleFunc("GET /plaintext", plaintext)
	mux.HandleFunc("GET /json", jsonHandler)
	mux.HandleFunc("GET /db", singleQuery)
	mux.HandleFunc("GET /queries", multipleQueries)
	mux.HandleFunc("POST /items", createItem)
	mux.HandleFunc("GET /compute", compute)

	log.Fatal(http.ListenAndServe(":8080", mux))
}
