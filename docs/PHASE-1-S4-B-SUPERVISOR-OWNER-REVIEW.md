# S4-B Production Supervisor Contract Proposal

> **Status: proposal, not frozen, and not authorization for production implementation.**
> This document is for owner review. It does not change ADR 0008 or authorize a
> production Launcher, process-spawn API, or production task execution.

> **Selected local-trial baseline:** the owner selected Option A for a bounded
> Linux-only local trial. The values and role split below apply only to fixed,
> isolated acceptance probes. They do not freeze the production supervisor
> contract or authorize a production Launcher or PAP-Ramag Worker. Production
> installation trust, lifecycle semantics, aggregate enforcement, and complete
> process-tree reclamation remain open.

The existing fixed helper probes establish bounded evidence for individual
properties. They do not define the complete production supervisor contract.
Before implementation, the owner should decide and freeze the contracts below.
The recommendations describe evidence that should be reviewable and testable;
they do not select the owner's unresolved identities, values, or mechanisms.

## 1. Trusted Launcher and installation identity

**Recommended principle:** launch only a fixed, owner-trusted installation
whose identity is bound to the object actually used for execution. Define a
trust root for installation and updates, and verify the pinned version and
installation identity immediately before use. Keep executable, argv, cwd,
environment, inherited descriptors, and credential setup as closed sets, as
required by ADR 0008. Any mismatch or incomplete identity check must reject the
launch.

For the selected local trial, use only the exact fixed fixture digest supplied
by the test setup and verify that the sealed object is the object actually
executed. This is a reproducibility input, not a release trust root or a rule
that production Workers cannot update. Runtime worker discovery and artifact
release/update trust are separate concerns; neither registry discovery nor a
self-reported capability snapshot authenticates executable bytes.

**Production owner decisions remain required:** who installs and updates the
Launcher and how that identity is trusted; which actor constructs the
namespaces and lowers UID/GID/groups; which namespace, root/cwd, and descriptor
boundary is required; and whether a separate trusted Guardian/Custodian
participates in launch or observation. Do not infer these choices from the
current acceptance helper.

**Reviewable evidence:** positive and negative tests bind the trusted
installation to the executed object and reject changed/replaced identities,
unexpected credentials, namespace/root/cwd, or descriptors. A configuration
object or pre-exec check alone is not evidence of the post-exec identity.

## 2. Lifecycle and `OutcomeUnknown`

**Recommended principle:** freeze an explicit state machine for protocol
initialization, requests and notifications, interrupt acknowledgement, turn
terminal events, stdout/stderr EOF and drain, direct-child exit/wait, deadlines,
cancellation, and completion races. Specify which observations are required
for every externally visible terminal result and how simultaneous or late
events are resolved. An interrupt acknowledgement is not a turn terminal;
turn terminal is not process exit; process exit is not resource reclamation.

If the supervisor cannot prove which side effect or lifecycle transition
occurred, preserve `OutcomeUnknown`. A deadline, lost supervisor, ambiguous
race, or unproven stop/reap must not be rewritten as success or `Cancelled`.
Any retry behavior for `OutcomeUnknown` must follow the existing domain
contract, not infer that no side effect occurred.

For the selected local trial, one short-lived custodian exclusively owns the
direct child and performs the actual wait/reap. A guardian may observe and
fence, but does not take over reaping. Loss of either role or missing custody
evidence yields `OutcomeUnknown`, denies new trial calls, and does not
automatically transfer ownership or restore authorization. Cancellation gets
a 2-second grace period, then force-stop; allow 2 seconds to confirm direct
child reaping. If it is not confirmed, retain `OutcomeUnknown`.

**Production owner decisions remain required:** event precedence and allowed
transitions; whether a result can be reported before complete resource
reclamation evidence; which additional failures produce `OutcomeUnknown`; and
how restart/recovery records that state. The trial rule above is not proof of
full descendant-tree reclamation.

**Reviewable evidence:** deterministic transition tests for each event order,
including acknowledgement without terminal completion, EOF before/after child
exit, cancellation racing completion, and timeout while the child's state is
uncertain. Invalid or missing evidence must fail closed.

## 3. Numerical budgets and enforcement

**Recommended principle:** define finite budgets before production launch and
enforce them at the scope the contract claims. Use monotonic deadlines for
elapsed time. Do not describe per-process RLIMITs or current probe defaults as
aggregate limits.

The owner selected the following **trial-only** profile. These are target
acceptance limits, not production aggregate-resource guarantees. The current
feature-only candidate implements a subset for the fixed
no-account App Server probe; its regression tests still require CI acceptance.

| Budget | Selected Linux local-trial value |
| --- | --- |
| Time | startup/initialize 30 s; one run at most 120 s; 2 s cancel grace before force-stop; then 2 s to confirm direct-child reaping |
| Protocol and output | maximum frame 1 MiB; stdout 8 MiB; stderr 1 MiB; at most 8 queued frames; overflow or unavailable enforcement fails closed |
| Compute and kernel resources | Linux cgroup v2 `cpu.max=200000 100000` (2 CPU quota), `memory.max=1 GiB`, `pids.max=32`; per-process `RLIMIT_NOFILE=128` |

This profile applies only to the fixed Linux local acceptance path. Fail closed
if required Linux facilities (cgroup v2 delegation, pidfd, `clone3`, executable
sealed memfd, or the selected isolation capabilities) are unavailable. Do not
fall back to path execution or silently omit a limit. Capability-specific
budgets may be narrower than the 120-second outer run ceiling.

**Implementation status:** the feature-only candidate adds a
cumulative stdout counter to `StdioTransport`; it checks the configured limit
before calling the decoder and fails closed with `StdoutLimit`. The fixed
no-account App Server probe selects stdout and decoder stream limits of 8 MiB,
keeps the per-frame limit at 1 MiB, and selects at most 8 queued request frames.
The same 30-second absolute deadline now runs from the fixed App Server start
gate through launch identity checks and `initialize/initialized`; the existing
120-second session ceiling remains unchanged. Deterministic exact-8-MiB and
8-MiB-plus-one tests have been added. They have not been run locally, and CI
acceptance is pending; local fmt, workspace check, and Clippy are compile and
lint checks, not test results.

The other paths retain stricter defaults: `TransportLimits` stdout and
`DecodeLimits` stream defaults are each 4 MiB, while the decoder's configurable
maximum is 8 MiB. The main App Server probe still sets stderr to 64 KiB, which
is below the selected 1 MiB trial ceiling; the default pending-request queue is
64 frames, while that probe explicitly uses 8. `request_stop` currently sends
SIGKILL without a graceful-cancel interval, and direct-child reaping uses a
5-second budget. The synthetic child profile observes per-process RLIMITs of
120 CPU seconds, 64 MiB file size, zero core size, 256 open files, and 2 GiB
address space; this is not aggregate cgroup enforcement. The selected 2-second
cancel/reap timing, `RLIMIT_NOFILE=128`, and cgroup v2 CPU/memory/PID
enforcement remain unimplemented. Do not infer descendant-tree reclamation
from the direct-child reaper budget.

Production aggregate CPU/memory/PID/FD enforcement, scope/accounting rules, and
unavailable-mechanism behavior still require separate review and evidence.

The contract should say when accounting begins and ends, whether limits include
the supervisor/Guardian, and what evidence shows that the selected kernel
mechanism enforced each limit. Limit exhaustion or unavailable enforcement must
have a specified fail-closed result; it must not silently disable the budget.

## 4. Unique reaper and descendant reclamation

**Recommended principle:** assign exactly one authority to own child wait/reap
and reaper state transitions. Define an enforceable membership containing all
descendants, including a rule preventing them from escaping that membership.
The owner should choose the concrete mechanism and trusted actors; a PID
namespace census or direct-child wait by itself is not proof that every
descendant was terminated and reaped.

Define the termination order, who drains and closes both output streams, who
waits for each child, and what independently observable evidence establishes
that the full membership is empty. The owner must decide how an observer can
prove emptiness if PID 1 cannot prove its own post-exit state, including whether
a trusted Guardian/Custodian is required. Publish success or `Cancelled` only
after the frozen completion conditions and reclamation evidence hold. If a
descendant remains, the observer is lost, or emptiness cannot be proved, retain
an unknown/non-success outcome.

**Reviewable evidence:** exercise zero, one, and multiple descendants; delayed
exit; failed termination; stream EOF ordering; reaper errors; and observer loss.
Assert that success is impossible until every required wait and the selected
full-membership-empty evidence have succeeded.

## Owner review and freeze gate

The owner has selected the bounded Linux local-trial profile above. The
feature-only candidate implements the transport and startup/initialize subset;
run its isolated acceptance regressions and obtain CI evidence before counting
that subset accepted. Record any further enforcement delta. The production
freeze gate still requires resolving the identity/trust root and launch actor,
lifecycle precedence and unknown-state rules, aggregate enforcement, and the
unique-reaper/membership/empty-state observer contract. Record those decisions
in the appropriate ADR/plan before production-supervisor implementation. Until
then, continue only bounded feature-only acceptance probes that do not add
production launch or execution behavior.

The accepted Linux fixed-probe marker
`only_pid1=true census_at_exit=true` is a single procfs census at one point in
time after the direct child exits. It is useful bounded evidence, but does not
prove sustained isolation or `ResourcesReclaimed`.


### 2026-12-25 trial-only nofile candidate

The preceding fixed probe with the explicit 1 MiB stderr limit was accepted
on main `669683b0bf2fb62d346121c6a60f4df4142f0517`; [Rust CI 51787586684](https://github.com/bruceblink/personal-agent-platform/actions/runs/51787586684)
has five successful jobs including the actual main-only no-account probe.
The new candidate binds the selected 128 soft/hard `RLIMIT_NOFILE` profile to
the trusted fixed App Server helper and to its retained direct-child owner.
The existing default synthetic child profile stays at 256. Both trial
application and subsequent observations require exact values and preserve
all other resource and credential checks. This is a per-process ceiling,
not aggregate FD accounting. Linux regression and privileged main probe
evidence for this new candidate remain pending; no production freeze or
J1-A/S4-B closure follows. The new marker, if actually emitted, is limited
to pre-exec and post-initialize profile observations.
