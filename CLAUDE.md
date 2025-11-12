# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Overview

This is a Cargo workspace containing PostgreSQL client libraries for Rust. The repository provides both asynchronous (`tokio-postgres`) and synchronous (`postgres`) clients, along with supporting crates for types, protocols, and TLS implementations.

## Workspace Structure

The workspace contains 9 member crates with a clear dependency hierarchy:

- **tokio-postgres**: Asynchronous PostgreSQL client (core implementation)
- **postgres**: Synchronous wrapper around tokio-postgres that blocks on futures using a tokio Runtime
- **postgres-types**: Type conversions between Rust and PostgreSQL types (enums, domains, composites, newtypes)
- **postgres-protocol**: Low-level protocol implementation for message serialization/deserialization
- **postgres-derive**: Procedural macros for deriving `ToSql` and `FromSql` traits
- **postgres-openssl**: TLS support via openssl
- **postgres-native-tls**: TLS support via native-tls
- **codegen**: Code generation utilities
- **postgres-derive-test**: Tests for the derive macros

## Building and Testing

### Prerequisites

Tests require a running PostgreSQL instance. Use Docker:

```bash
docker-compose up -d      # Start PostgreSQL in background
cargo test                # Run all tests
docker-compose stop       # Stop PostgreSQL when done
```

The docker-compose.yml configures PostgreSQL 18 on port 5433 with the postgres/postgres credentials.

### Common Commands

```bash
# Build all workspace members
cargo build

# Build with all features
cargo build --all-features

# Run tests (requires docker-compose up -d first)
cargo test

# Run tests for a specific crate
cargo test -p tokio-postgres
cargo test -p postgres

# Run a specific test
cargo test --test main -- test_name

# Build documentation
cargo doc --all-features --no-deps

# Run benchmarks (tokio-postgres only)
cargo bench -p tokio-postgres
```

### Test Organization

- Tests in `tokio-postgres/tests/test/` are integration tests that require a live database
- Tests use the connection string configured by the docker setup
- Test files are organized by feature: `main.rs` (general), `binary_copy.rs`, `parse.rs`, `runtime.rs`, `types/*`

## Architecture

### Client-Connection Split

Both `tokio-postgres` and `postgres` use a split architecture:

1. **Client**: The API surface that users interact with to execute queries
2. **Connection**: Performs actual I/O with the database, must be polled/spawned separately

In `tokio-postgres`, the `Connection` is a `Future` that must be spawned on an executor. In `postgres`, the synchronous `Client` wraps both and handles the runtime internally.

### Async Flow (tokio-postgres)

- Queries return futures that do nothing until polled
- Requests are executed in the order they are first polled, not created
- **Pipelining**: Multiple queries can be sent without waiting for previous responses (use `future::try_join`)
- Communication between Client and Connection happens via mpsc channels (`Responses` struct)

### Protocol Layers

1. **postgres-protocol**: Wire format (message framing, serialization)
2. **tokio-postgres**: Client logic, connection management, query execution
3. **postgres**: Blocking wrapper using `tokio::Runtime`

### Type System

The `postgres-types` crate provides the `ToSql` and `FromSql` traits. The derive macros support:

- **Enums**: Map to PostgreSQL enums (exact name matching)
- **Domains**: Map to single-field tuple structs
- **Newtypes**: Use `#[postgres(transparent)]` to delegate to inner type
- **Composites**: Map to Rust structs (field names must match)

Type conversions are modular with feature flags for external crate support (`with-chrono-0_4`, `with-uuid-1`, etc).

### TLS Architecture

TLS is implemented through trait abstraction:
- `MakeTlsConnect` and `TlsConnect` traits allow pluggable TLS implementations
- `NoTls` type for unencrypted connections
- External crates (`postgres-openssl`, `postgres-native-tls`) provide concrete implementations

## Development Notes

### Release Configuration

The workspace uses `debug = 2` in release profile for better debugging while maintaining optimizations.

### Feature Flags

- Default feature `runtime` in tokio-postgres enables tokio networking (can be disabled for custom runtimes)
- Type support features are opt-in to minimize dependencies
- The `derive` feature in postgres-types enables procedural macro support

### Connection Configuration

Both crates use a `Config` builder pattern for connection parameters (host, port, user, password, SSL mode, etc). Connection strings are parsed into `Config` objects.

### Error Handling

Errors flow through the `Error` type (re-exported from tokio-postgres). Database errors include `SqlState` codes for precise error matching.

### Row Access

- Rows are accessed by index or column name using the `get()` method
- Row data is referenced (zero-copy where possible) until the Row is dropped
- Use `RowIter` for iterating synchronously in the `postgres` crate

## Code Conventions

- Minimum Rust version: 1.81
- Library crates have `test = false` to use integration tests only
- Error context uses the `log` crate for tracing
- Connection protocol assumes `client_encoding = UTF8`
