# mini-redis

## Group Name

Ok(Group)

## Group Members

| Name | NetID |
| --- | --- |
| Avery Weng | zweng9 |
| Ruotian Yang | alberty5 |
| Houlin Huang | houlinh2 |

## Project Introduction

`mini-redis` is a simplified Redis-style key-value store written in Rust. It provides a multi-threaded TCP server, a command-line TCP client, and a local terminal REPL supporting `SET` (with optional `EX` expiration), `GET`, and `DEL`. Multiple clients can connect concurrently and share the same state, with optional file-backed persistence across server restarts.

For build and usage instructions, see **[RUN.md](RUN.md)**.

### Implemented Features

1. **Core key-value operations:** `SET <key> <value> [EX <seconds>]`, `GET <key>`, and `DEL <key>` (case-insensitive command names and `EX` flag; case-sensitive keys).
2. **Key expiration (TTL):** Lazy expiration removes expired keys upon access and filters them out when persisting or reloading from disk.
3. **Concurrent TCP server:** Spawns a dedicated thread per client connection and shares state safely across threads via `Arc<Mutex<Storage<P>>>`.
4. **Pluggable persistence:** Generic `Persist` trait supporting both in-memory (`NoPersist`) and file-backed (`FilePersist`) storage, using atomic write-and-rename (`.tmp` file) to prevent corruption.
5. **Graceful error handling:** Invalid commands, bad arguments, invalid UTF-8 input, and persistence I/O failures return structured `(error) ...` replies without crashing the server.

### Why This Project

Redis is widely used in industry, and building a simplified version is a natural fit for Rust: a concurrent key-value server exercises core language features including enums, ownership, structs, traits, generics, error handling with `Result`, and thread-safe shared state.

## Technical Overview

1. **`src/command.rs`** — Parses raw text lines into a typed `Command` enum (`Set`, `Get`, `Del`). Invalid inputs (empty lines, unknown commands, wrong argument counts, bad options, or invalid TTL values) return a custom `ParseError` so the server replies cleanly instead of panicking.
2. **`src/storage.rs`** — Implements `Storage<P: Persist>` backed by a `HashMap` with lazy key expiration. Defines the `Persist` trait along with two implementations: `NoPersist` (in-memory only) and `FilePersist` (saves entries with Unix millisecond timestamps via a temporary file rename and skips expired entries on reload).
3. **`src/executor.rs`** — Executes parsed `Command` values against `Storage<P>` and formats protocol responses (`OK`, `(nil)`, `1`/`0`, or `(error) ...`). Exposes `handle_line` as the shared entry point for both the TCP server and local REPL.
4. **`src/server.rs`** — Runs the TCP accept loop with `std::net::TcpListener`, spawns one thread per client, locks the shared `Arc<Mutex<Storage<P>>>` per command, and handles client disconnects and invalid UTF-8 input without affecting other connections.
5. **`src/bin/server.rs`** — Server CLI binary accepting optional `--addr HOST:PORT` (default `127.0.0.1:6379`) and `--file PATH` flags.
6. **`src/bin/client.rs`** — Interactive TCP client binary that connects to the server (default `127.0.0.1:6379`), sends user commands, prints responses, and exits on `quit` or `exit`.
7. **`src/bin/local.rs`** — Standalone local REPL binary that executes commands directly against an in-memory `Storage` instance without networking.
8. **`tests/server_integration.rs`** — End-to-end integration test suite verifying TCP communication, TTL expiration, multi-client data sharing, concurrent client load, invalid UTF-8 and disconnect recovery, persistence across server restarts, and the compiled CLI client binary.

## Challenges & Solutions

1. **Learning Rust networking and concurrency:** `std::net`, threads, `Arc`, and `Mutex` were beyond our regular coursework, so we modeled the server as a thread-per-connection loop sharing `Arc<Mutex<Storage<P>>>` with a `Send + 'static` bound on `Persist`.
2. **Supporting both in-memory and file-backed storage cleanly:** Introducing the generic `Persist` trait allowed `Storage`, `executor`, and `server` to stay decoupled from storage backends and made failure paths easy to unit-test with a mock implementation.
3. **Preventing data corruption and handling TTL on disk:** `FilePersist` converts monotonic `Instant` deadlines to Unix timestamps when saving, writes to a `.tmp` file before atomically renaming it into place, and discards already-expired entries on reload.
4. **Testing multi-client and CLI behavior reliably:** Integration tests bind to `127.0.0.1:0` (OS-assigned ephemeral ports) and use process-scoped temporary database files to avoid port or file collisions when tests run in parallel.

## Timeline

### Checkpoint 1 (11/09 – 11/13)

- Defined the `Command` enum and `Storage` struct (with TTL support).
- Implemented the command parser (including `EX`) and in-memory store with unit tests.
- Built the local terminal REPL (`src/bin/local.rs`) so `SET`/`GET`/`DEL` work end to end.

### Checkpoint 2 (11/30 – 12/04)

- Implemented the multi-threaded TCP server (`Arc<Mutex<...>>`) and CLI client.
- Added key expiration (TTL) and pluggable file persistence (`NoPersist` and `FilePersist`).
- Added integration tests covering concurrent clients, error recovery, and persistence.

### Final Submission (12/07)

- Cleaned up code, ran `cargo clippy`, expanded unit and integration test coverage, and completed documentation (`README.md` and `RUN.md`).

## Future Improvements

- Background expiry cleanup task in addition to lazy expiration.
- Support for additional data types (lists, hashes, sets) and commands.
- Pub/Sub messaging and Redis Serialization Protocol (RESP) compatibility.

## References

- [Redis documentation](https://redis.io/docs/)
- [The Rust Programming Language](https://doc.rust-lang.org/book/)
- [Tokio's mini-redis tutorial](https://tokio.rs/tokio/tutorial)
