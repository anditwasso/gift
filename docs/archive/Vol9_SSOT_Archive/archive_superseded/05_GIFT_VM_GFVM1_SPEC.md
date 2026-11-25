# 05. `gift-vm` (`GFVM1` / `GFPLG1`) Bytecode VM Specification

Unifies 3 critical roles in one `#![forbid(unsafe_code)]` engine: (1) `<=50ms` `gift dev` & `gift test`, (2) `std.plugin` multi-tenant hot-reload (`GFPLG1`), and (3) Path C zero-`rustc` DDC differential compilation oracle.

- **ISA (`GFVM1`)**: 16-byte fixed-width register instructions (`Instr { op, flags, aux, dst, a, b }`) over flat `u32` register windows (`LocalId(k) -> regs[reg_base + k]`). Covers `LoadConst/Move/Copy`, checked deterministic arithmetic (`CheckedAdd/Sub/Mul`, `DivEuclid/RemEuclid`), aggregates, `ChargeFuel`, `SwitchTag`, `BoundedFold`, `IntrinsicCall`, `YieldHostCall` (`VmStep::Done | YieldHost | Trap`).
- **Zero-Drift Value Representation**: Shares exact `#![no_std]` `gift-core-axioms::kernels` (`ScaledI64`, `BoundedStr`, `BoundedVec`, SoA `BoundedMap`, `StaticDfaView`, `GFCBOR1`) with AOT `rustc`. `ValueSlot::WallTime(i64)` / `LogicalMono(u64)` / `EpochMillis(i64)` / `CoreErr(24B)`.
- **Weighted Fuel + Static `WCF_upper`**: Single `ChargeFuel` at basic-block entry + pre-execution proportional intrinsic costs; acyclic Zone A call/CFG DAG yields exact topological `WCF_upper` proven never to trap with `OutOfFuel` when `fuel >= WCF_upper`.
- **Safe Pooled Bump Arena**: `SafeBumpSlab` with `mark`/`rewind` and `reset_o1(zeroize_on_tenant_switch)`, pooled via `crossbeam_queue::ArrayQueue`, hot-reloaded atomically via `arc_swap::ArcSwap<CompiledModule>`.
- **Forward Simulation Bisimulation**: Identical `(State_GFCBOR1, Event_GFCBOR1, HostReplies)` across Path A (`rustc`/LLVM) and Path C (`gift-vm`) must emit bit-identical `next_state_cbor`, `StepDecision`, and `BLAKE3("GIFT:VM:TRACE:V1\0")`.
