using System.Text.Json.Serialization;
using Npgsql;

const string SelectWorld = "SELECT id, randomnumber FROM world WHERE id = $1";
const string InsertItem = "INSERT INTO items (name, value) VALUES ($1, $2) RETURNING id, name, value";

var builder = WebApplication.CreateSlimBuilder(args);
builder.Logging.ClearProviders();
builder.WebHost.UseUrls("http://0.0.0.0:8080");
// Source-generated JSON: no reflection on the hot path.
builder.Services.ConfigureHttpJsonOptions(o =>
    o.SerializerOptions.TypeInfoResolverChain.Insert(0, AppJsonContext.Default));

string Env(string name, string dflt) => Environment.GetEnvironmentVariable(name) ?? dflt;
var poolSize = int.TryParse(Env("POOL_SIZE", "16"), out var p) && p > 0 ? p : 16;
var connString = new NpgsqlConnectionStringBuilder
{
    Host = Env("DB_HOST", "localhost"),
    Port = int.Parse(Env("DB_PORT", "5432")),
    Username = Env("DB_USER", "bench"),
    Password = Env("DB_PASSWORD", "bench"),
    Database = Env("DB_NAME", "bench"),
    MaxPoolSize = poolSize,
    MinPoolSize = poolSize,
    NoResetOnClose = true,
    // Prepare statements automatically on first use, like the other stacks' drivers.
    MaxAutoPrepare = 10,
    AutoPrepareMinUsages = 1,
}.ConnectionString;
await using var db = NpgsqlDataSource.Create(connString);

var app = builder.Build();

static int RandId() => Random.Shared.Next(1, 10001);

static int Clamp(string? s, int dflt, int lo, int hi) =>
    Math.Clamp(int.TryParse(s, out var v) ? v : dflt, lo, hi);

static long Fib(int n) => n < 2 ? n : Fib(n - 1) + Fib(n - 2);

app.MapGet("/plaintext", () => Results.Text("Hello, World!", "text/plain"));

app.MapGet("/json", () => new Hello("Hello, World!"));

app.MapGet("/db", async () =>
{
    await using var cmd = db.CreateCommand(SelectWorld);
    cmd.Parameters.Add(new NpgsqlParameter<int> { TypedValue = RandId() });
    await using var r = await cmd.ExecuteReaderAsync();
    await r.ReadAsync();
    return new World(r.GetInt32(0), r.GetInt32(1));
});

app.MapGet("/queries", async (string? count) =>
{
    var n = Clamp(count, 1, 1, 500);
    // One connection, sequential queries, matching the other implementations.
    await using var conn = await db.OpenConnectionAsync();
    var result = new World[n];
    for (var i = 0; i < n; i++)
    {
        await using var cmd = new NpgsqlCommand(SelectWorld, conn);
        cmd.Parameters.Add(new NpgsqlParameter<int> { TypedValue = RandId() });
        await using var r = await cmd.ExecuteReaderAsync();
        await r.ReadAsync();
        result[i] = new World(r.GetInt32(0), r.GetInt32(1));
    }
    return result;
});

app.MapPost("/items", async (NewItem item) =>
{
    if (item.Name is null || item.Value is null)
        return Results.BadRequest("body must be {\"name\": string, \"value\": int}");
    await using var cmd = db.CreateCommand(InsertItem);
    cmd.Parameters.Add(new NpgsqlParameter<string> { TypedValue = item.Name });
    cmd.Parameters.Add(new NpgsqlParameter<int> { TypedValue = item.Value.Value });
    await using var r = await cmd.ExecuteReaderAsync();
    await r.ReadAsync();
    return Results.Json(new Item(r.GetInt64(0), r.GetString(1), r.GetInt32(2)), AppJsonContext.Default.Item, statusCode: 201);
});

app.MapGet("/compute", (string? n) =>
{
    var k = Clamp(n, 25, 1, 30);
    return new ComputeResult(k, Fib(k));
});

app.Run();

record Hello(string Message);
record World(int Id, int RandomNumber);
record NewItem(string? Name, int? Value);
record Item(long Id, string Name, int Value);
record ComputeResult(int N, long Result);

[JsonSourceGenerationOptions(PropertyNamingPolicy = JsonKnownNamingPolicy.CamelCase)]
[JsonSerializable(typeof(Hello))]
[JsonSerializable(typeof(World))]
[JsonSerializable(typeof(World[]))]
[JsonSerializable(typeof(NewItem))]
[JsonSerializable(typeof(Item))]
[JsonSerializable(typeof(ComputeResult))]
[JsonSerializable(typeof(string))]
partial class AppJsonContext : JsonSerializerContext;
