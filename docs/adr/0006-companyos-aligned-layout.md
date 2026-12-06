# ADR 0006: CompanyOS-aligned repository boundaries

- Status: Accepted
- Date: 2026-12-06

## Context

CompanyOS organizes a long-running agent product as a repository-owned system:
application entrypoints live under `apps/`, reusable runtime and domain packages live
under `packages/` or equivalent libraries, and operational knowledge lives beside the
code. PAP already has the correct Rust domain, runtime, and storage crates, but its
control-plane CLI was embedded in the storage crate. That made the application boundary
unclear and encouraged future HTTP, desktop, and worker code to depend directly on
infrastructure.

## Decision

PAP keeps a modular Rust monolith and introduces an explicit application boundary:

- `apps/pap-control-plane` owns command parsing and presentation for bounded control-plane
  inspection.
- `crates/pap-domain` remains pure domain code.
- `crates/pap-runtime` remains the application/runtime contract and synthetic execution
  implementation.
- `crates/pap-storage` remains the SQLite authority and durable state machine.
- Existing `pap-storage` CLI commands remain temporarily for compatibility. New
  application entrypoints must be added under `apps/`; the compatibility binary is not
  a second source of truth.
- Future `providers/`, `tests/`, and client applications are added only when an
  implemented slice needs them. Empty placeholder trees are not created.

This is a structural alignment, not a dependency on CompanyOS code, runtime, license,
connector, model, or cloud service.

## Safety boundary

The new control-plane app only reads bounded events/tasks or acknowledges an existing
Outbox event. It does not submit tasks, execute a Harness, invoke capabilities, access
credentials, or perform external side effects. Task mutation and execution remain
explicitly outside this first application slice.

## Consequences

The repository can add REST/SSE, desktop, mobile, and worker applications without
coupling their entrypoints to SQLite implementation details. The workspace remains a
single local Rust build and preserves GPL-3.0-only, SQLite authority, synthetic-only
validation, and the existing Phase 1 scope.
