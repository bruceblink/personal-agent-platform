# S4-B Production Supervisor Contract Proposal

> **Status: proposal, not frozen, and not authorization for production implementation.**
> This document is for owner review. It does not change ADR 0008 or authorize a
> production Launcher, process-spawn API, or production task execution.

> **Selected local-trial baseline:** the owner selected Option A for a bounded
> Linux-only local trial. The values and role split below apply only to fixed,
> isolated acceptance probes. They do not freeze the production supervisor
> contract or authorize a production Launcher or external Worker integration.
> Production installation trust, lifecycle semantics, aggregate enforcement,
> and complete process-tree reclamation remain open.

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

The owner selected the following limits for the fixed Linux trial. Main has
accepted a subset for the no-account App Server probe. Production resource
accounting remains open.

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

The fixed probe limits stdout and its decoder stream to 8 MiB, stderr to
1 MiB, each frame to 1 MiB, and the pending queue to eight request frames.
`StdioTransport` checks the stdout budget before decoding. A single 30-second
deadline runs from before helper spawn through the start gate, identity checks,
and `initialize/initialized`. The transport session ceiling is 120 seconds.
The fixed helper uses an exact per-process `RLIMIT_NOFILE` of 128. Other
synthetic paths default to 4 MiB for stdout and the decoder stream, 64 pending
requests, and 256 open files in the ordinary synthetic child profile.

`request_stop` sends SIGKILL directly and allows five seconds to reap the direct
child. The selected two-second cancellation grace and two-second reap
confirmation, cgroup v2 CPU/memory/PID enforcement, and complete descendant
reclamation still require implementation and evidence.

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

The following production choices are proposed for review. The owner can accept
or revise each choice before the corresponding implementation starts.

| Decision | Proposed default | Evidence to require |
| --- | --- | --- |
| Installation and launch | A trusted installer provisions an approved pinned Launcher and App Server release. The Launcher constructs isolation, applies credentials and binds execution to the verified object. Keep update approval separate from launch. | Substitution after verification, wrong entry point, or incomplete isolation rejects launch. Observe the executed identity and credentials after exec. |
| Terminal result and cancellation | Use the durable cancellation revision to settle races. If cancellation commits first, retain late success evidence for reconciliation and keep the attempt on the cancellation path. Publish `Cancelled` only after confirming the stop and cleanup. Publish success after correlating the protocol terminal event and verifying cleanup. Preserve `OutcomeUnknown` when the result or cleanup remains uncertain. | Replay completion before and after the cancellation revision, acknowledge interruption without terminal completion, and exercise EOF before exit. Check that restart preserves the outcome and evidence. |
| Accounting scope | Keep the observer outside the per-run execution scope. Bind the App Server and all descendants to the scope before execution. Approve production limits separately from the trial values. | Observe kernel-enforced limits, overflow rejection, and absence of launch when delegation or required controls are unavailable. |
| Wait and cleanup ownership | One custodian owns wait and reaping. A separate observer checks scope emptiness and fences admissions on evidence loss. Recovery requires an explicit reconciliation record. | Exercise delayed descendants and custodian or observer loss. A direct-child reap and stream EOF alone must never produce a `ResourcesReclaimed` record. |

The fixed probe has main CI evidence for transport, startup/initialize, and
the per-process open-file ceiling. The production freeze gate still requires
resolving the identity/trust root and launch actor,
lifecycle precedence and unknown-state rules, aggregate enforcement, and the
unique-reaper/membership/empty-state observer contract. Record those decisions
in the appropriate ADR/plan before production-supervisor implementation. Until
then, continue only bounded feature-only acceptance probes that do not add
production launch or execution behavior.

The accepted Linux fixed-probe marker
`only_pid1=true census_at_exit=true` is a single procfs census at one point in
time after the direct child exits. It is useful bounded evidence, but does not
prove sustained isolation or `ResourcesReclaimed`.


### Fixed trial CI evidence

The preceding fixed probe with the explicit 1 MiB stderr limit was accepted
on main `669683b0bf2fb62d346121c6a60f4df4142f0517`; [Rust CI 51787586684](https://github.com/bruceblink/personal-agent-platform/actions/runs/51787586684)
has five successful jobs including the actual main-only no-account probe.
Main `a1306d0` passed all five Rust CI jobs. The Linux privileged probe logged
`PAP_TRUSTED_APP_SERVER_TRIAL_NOFILE=PASS soft=128 hard=128 pre_exec_observed=true post_init_observed=true`.
These observations verify the direct child's per-process open-file ceiling at
both points. [Linux privileged job](https://github.com/bruceblink/personal-agent-platform/actions/runs/51822207453/job/160211557791)
