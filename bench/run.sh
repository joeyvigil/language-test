#!/usr/bin/env bash
# Benchmarks each service one at a time against a fresh Postgres.
#
# Usage: bench/run.sh [service ...]        (default: all)
# Env:
#   DURATION=20s     measured run length per endpoint
#   WARMUP=15s       warmup per endpoint (results discarded; matters most for the JVM)
#   CONCURRENCY=64   open connections from oha
#   RATE=            if set (req/s), run at a fixed rate with latency correction
#                    instead of max throughput. Use this for fair tail-latency comparison.
#   LOADGEN_CPU=3    core oha is pinned to
#   SKIP_BUILD=1     don't rebuild images
set -euo pipefail

cd "$(dirname "$0")/.."

ALL_SERVICES=(fastapi fastify axum spring go aspnet bun)
if [[ $# -gt 0 ]]; then SERVICES=("$@"); else SERVICES=("${ALL_SERVICES[@]}"); fi

DURATION=${DURATION:-20s}
WARMUP=${WARMUP:-15s}
CONCURRENCY=${CONCURRENCY:-64}
RATE=${RATE:-}
LOADGEN_CPU=${LOADGEN_CPU:-3}
BASE=http://127.0.0.1:${BENCH_PORT:-18080}

# name|method|path|body
ENDPOINTS=(
  "plaintext|GET|/plaintext|"
  "json|GET|/json|"
  "db|GET|/db|"
  "queries|GET|/queries?count=20|"
  "items|POST|/items|{\"name\":\"widget\",\"value\":42}"
  "compute|GET|/compute?n=25|"
)

for bin in docker oha jq curl taskset; do
  command -v "$bin" >/dev/null || { echo "missing dependency: $bin" >&2; exit 1; }
done

STAMP=$(date +%Y%m%d-%H%M%S)
OUT=results/$STAMP
mkdir -p "$OUT"
SUMMARY=$OUT/summary.csv
echo "service,endpoint,mode,rps,p50_ms,p99_ms,p999_ms,success_rate,non_2xx,peak_mem_mib,avg_cpu_pct,startup_s,idle_mem_mib" > "$SUMMARY"

{
  echo "date: $(date -Is)"
  echo "host: $(uname -srm)"
  echo "cpu: $(grep -m1 'model name' /proc/cpuinfo | cut -d: -f2- | xargs)"
  echo "cores: $(nproc)"
  echo "duration=$DURATION warmup=$WARMUP concurrency=$CONCURRENCY rate=${RATE:-max}"
  echo "oha: $(oha --version)"
  echo "docker: $(docker version --format '{{.Server.Version}}')"
} > "$OUT/env.txt"

log() { printf '\033[1;34m[%s]\033[0m %s\n' "$(date +%T)" "$*"; }

mem_mib() {  # docker stats memory → MiB
  docker stats --no-stream --format '{{.MemUsage}}' "$1" | awk '{
    v=$1; u=v; gsub(/[0-9.]/,"",u); gsub(/[^0-9.]/,"",v);
    if (u=="GiB") v*=1024; else if (u=="KiB") v/=1024; else if (u=="B") v/=1048576;
    printf "%.1f", v }'
}

cleanup() { docker compose --profile '*' down -v --remove-orphans >/dev/null 2>&1 || true; }
trap cleanup EXIT

if [[ -z "${SKIP_BUILD:-}" ]]; then
  log "building images: ${SERVICES[*]}"
  for s in "${SERVICES[@]}"; do docker compose --profile "$s" build "$s"; done
fi

for svc in "${SERVICES[@]}"; do
  cleanup
  log "=== $svc ==="

  docker compose up -d --wait postgres >/dev/null
  t0=$(date +%s.%N)
  docker compose --profile "$svc" up -d "$svc" >/dev/null

  # Startup time = container start → first successful response.
  for _ in $(seq 1 600); do
    curl -fs -o /dev/null "$BASE/json" && break
    sleep 0.2
  done
  curl -fs -o /dev/null "$BASE/json" || { log "$svc never became ready"; docker compose logs "$svc" | tail -30; continue; }
  startup=$(awk -v a="$t0" -v b="$(date +%s.%N)" 'BEGIN { printf "%.2f", b - a }')
  cid=$(docker compose ps -q "$svc")
  sleep 2
  idle_mem=$(mem_mib "$cid")
  log "ready in ${startup}s, idle memory ${idle_mem} MiB"

  for ep in "${ENDPOINTS[@]}"; do
    IFS='|' read -r name method path body <<<"$ep"

    args=(--no-tui -c "$CONCURRENCY" -m "$method")
    [[ -n "$body" ]] && args+=(-d "$body" -T application/json)
    mode=max
    if [[ -n "$RATE" ]]; then args+=(-q "$RATE" --latency-correction); mode="rate=$RATE"; fi

    docker compose exec -T postgres psql -qU bench -d bench -c 'TRUNCATE items RESTART IDENTITY' >/dev/null

    log "$svc /$name: warmup $WARMUP"
    taskset -c "$LOADGEN_CPU" oha "${args[@]}" -z "$WARMUP" "$BASE$path" >/dev/null

    log "$svc /$name: measuring $DURATION"
    stats_file=$(mktemp)
    ( while :; do
        docker stats --no-stream --format '{{.CPUPerc}} {{.MemUsage}}' "$cid" >>"$stats_file" 2>/dev/null || true
      done ) &
    sampler=$!

    taskset -c "$LOADGEN_CPU" oha "${args[@]}" -z "$DURATION" --output-format json "$BASE$path" > "$OUT/${svc}_${name}.json"

    kill "$sampler" 2>/dev/null; wait "$sampler" 2>/dev/null || true

    read -r peak_mem avg_cpu < <(awk '{
        c=$1; gsub(/%/,"",c); cpu+=c; n++;
        v=$2; u=v; gsub(/[0-9.]/,"",u); gsub(/[^0-9.]/,"",v);
        if (u=="GiB") v*=1024; else if (u=="KiB") v/=1024; else if (u=="B") v/=1048576;
        if (v>m) m=v
      } END { printf "%.1f %.1f\n", m, (n ? cpu/n : 0) }' "$stats_file")
    rm -f "$stats_file"

    jq -r --arg svc "$svc" --arg ep "$name" --arg mode "$mode" \
          --arg mem "$peak_mem" --arg cpu "$avg_cpu" --arg st "$startup" --arg idle "$idle_mem" '
      def ms: . * 1000 | . * 100 | round / 100;
      [ $svc, $ep, $mode,
        (.summary.requestsPerSec | round),
        (.latencyPercentiles.p50 | ms),
        (.latencyPercentiles.p99 | ms),
        (.latencyPercentiles["p99.9"] | ms),
        .summary.successRate,
        ([.statusCodeDistribution | to_entries[] | select(.key | test("^2") | not) | .value] | add // 0),
        $mem, $cpu, ($st | tonumber | . * 100 | round / 100), $idle
      ] | @csv' "$OUT/${svc}_${name}.json" | tr -d '"' >> "$SUMMARY"

    tail -1 "$SUMMARY"
  done
done

log "done → $SUMMARY"
column -s, -t "$SUMMARY"
