-- Shared schema for every service.

-- Read workload: 10k rows, read by random id.
CREATE TABLE world (
    id           integer PRIMARY KEY,
    randomnumber integer NOT NULL
);

INSERT INTO world (id, randomnumber)
SELECT g, floor(random() * 10000 + 1)::int
FROM generate_series(1, 10000) AS g;

-- Write workload: POST /items inserts here. Truncated by the bench script between runs.
CREATE TABLE items (
    id         bigserial PRIMARY KEY,
    name       text      NOT NULL,
    value      integer   NOT NULL,
    created_at timestamptz NOT NULL DEFAULT now()
);

ANALYZE world;
