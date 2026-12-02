package bench;

import java.util.ArrayList;
import java.util.List;
import java.util.Map;
import java.util.concurrent.ThreadLocalRandom;

import org.springframework.boot.SpringApplication;
import org.springframework.boot.autoconfigure.SpringBootApplication;
import org.springframework.http.HttpStatus;
import org.springframework.http.MediaType;
import org.springframework.jdbc.core.JdbcTemplate;
import org.springframework.jdbc.core.RowMapper;
import org.springframework.web.bind.annotation.GetMapping;
import org.springframework.web.bind.annotation.PostMapping;
import org.springframework.web.bind.annotation.RequestBody;
import org.springframework.web.bind.annotation.RequestParam;
import org.springframework.web.bind.annotation.ResponseStatus;
import org.springframework.web.bind.annotation.RestController;

@SpringBootApplication
@RestController
public class Application {

    private static final String SELECT_WORLD = "SELECT id, randomnumber FROM world WHERE id = ?";
    private static final String INSERT_ITEM =
            "INSERT INTO items (name, value) VALUES (?, ?) RETURNING id, name, value";

    public record World(int id, int randomNumber) {}
    public record NewItem(String name, int value) {}
    public record Item(long id, String name, int value) {}
    public record ComputeResult(int n, long result) {}

    private static final RowMapper<World> WORLD_MAPPER =
            (rs, i) -> new World(rs.getInt(1), rs.getInt(2));
    private static final RowMapper<Item> ITEM_MAPPER =
            (rs, i) -> new Item(rs.getLong(1), rs.getString(2), rs.getInt(3));

    private static final Map<String, String> HELLO = Map.of("message", "Hello, World!");

    private final JdbcTemplate jdbc;

    public Application(JdbcTemplate jdbc) {
        this.jdbc = jdbc;
    }

    public static void main(String[] args) {
        SpringApplication.run(Application.class, args);
    }

    private static int randId() {
        return ThreadLocalRandom.current().nextInt(1, 10001);
    }

    @GetMapping(value = "/plaintext", produces = MediaType.TEXT_PLAIN_VALUE)
    public String plaintext() {
        return "Hello, World!";
    }

    @GetMapping("/json")
    public Map<String, String> json() {
        return HELLO;
    }

    @GetMapping("/db")
    public World singleQuery() {
        return jdbc.queryForObject(SELECT_WORLD, WORLD_MAPPER, randId());
    }

    @GetMapping("/queries")
    public List<World> multipleQueries(@RequestParam(defaultValue = "1") String count) {
        int n = parseClamped(count, 1, 1, 500);
        // Sequential queries, matching the other implementations.
        List<World> result = new ArrayList<>(n);
        for (int i = 0; i < n; i++) {
            result.add(jdbc.queryForObject(SELECT_WORLD, WORLD_MAPPER, randId()));
        }
        return result;
    }

    @PostMapping("/items")
    @ResponseStatus(HttpStatus.CREATED)
    public Item createItem(@RequestBody NewItem item) {
        return jdbc.queryForObject(INSERT_ITEM, ITEM_MAPPER, item.name(), item.value());
    }

    private static long fib(int n) {
        return n < 2 ? n : fib(n - 1) + fib(n - 2);
    }

    @GetMapping("/compute")
    public ComputeResult compute(@RequestParam(defaultValue = "25") String n) {
        int k = parseClamped(n, 25, 1, 30);
        return new ComputeResult(k, fib(k));
    }

    private static int parseClamped(String s, int dflt, int min, int max) {
        int v;
        try {
            v = Integer.parseInt(s);
        } catch (NumberFormatException e) {
            v = dflt;
        }
        return Math.min(Math.max(v, min), max);
    }
}
