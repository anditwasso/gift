#![forbid(unsafe_code)]
//! Gift Tier-2 Anti-NIH Industrial Compiler Backend powered by Bytecode Alliance Cranelift.
//!
//! Lowers [`gift_ir::module::UpqModule`] GPQ-SSA functions through Cranelift's
//! ISLE instruction selector, `regalloc2` register allocator, and e-graph/LICM
//! mid-end optimizer (`opt_level = "speed"`) to emit native ELF64 `.o` object bytes.
//!
//! When built without `--features cranelift-backend`, a zero-dependency stub is
//! compiled so default 0-dep builds remain warning-free.

use gift_ir::module::UpqModule;

/// Target architecture and OS triple for Cranelift ELF64 object emission.
#[derive(Debug, Copy, Clone, Eq, PartialEq, Hash)]
pub enum CraneliftTarget {
    /// Current host platform triple (`target_lexicon::Triple::host()`).
    Host,
    /// Linux x86-64 ELF64 (`x86_64-unknown-linux-gnu`).
    X86_64Linux,
    /// Linux AArch64 ELF64 (`aarch64-unknown-linux-gnu`).
    AArch64Linux,
    /// Linux RISC-V 64-bit GC ELF64 (`riscv64gc-unknown-linux-gnu`).
    Riscv64Linux,
}

/// Output of a Cranelift module compilation into relocatable object bytes.
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct CraneliftEmitResult {
    /// Emitted ELF64 (or host-native) relocatable `.o` object bytes.
    pub object_bytes: Vec<u8>,
    /// Canonical target triple string used to configure the Cranelift ISA.
    pub target_triple: String,
    /// Number of function bodies defined and lowered into the object file.
    pub functions_compiled: usize,
    /// Cranelift optimization level configured on the ISA (`"speed"`).
    pub opt_level: &'static str,
}

/// Exported C-ABI entry symbol name used by [`compile_module_cranelift_executable_obj`]
/// so host C shims can invoke the Gift `main` entry point without colliding with libc `main`.
pub const CRANELIFT_ENTRY_SYMBOL: &str = "gift_entry_main";

/// Compiles a [`UpqModule`] into relocatable object bytes using Cranelift (`opt_level = "speed"`).
#[cfg(feature = "cranelift-backend")]
pub fn compile_module_cranelift(
    module: &UpqModule,
    target: CraneliftTarget,
) -> Result<CraneliftEmitResult, String> {
    imp::compile_module(module, target, None)
}

/// Zero-dependency stub returned when the `cranelift-backend` feature is disabled.
#[cfg(not(feature = "cranelift-backend"))]
pub fn compile_module_cranelift(
    _module: &UpqModule,
    _target: CraneliftTarget,
) -> Result<CraneliftEmitResult, String> {
    Err(
        "cranelift-backend feature is not enabled; rebuild with --features cranelift-backend"
            .to_string(),
    )
}

/// Compiles a [`UpqModule`] into a host-native relocatable `.o` object ready to link
/// with a C `main` shim, exporting the Gift entry function as [`CRANELIFT_ENTRY_SYMBOL`]
/// (`gift_entry_main`) so it does not clash with libc's `main`.
#[cfg(feature = "cranelift-backend")]
pub fn compile_module_cranelift_executable_obj(module: &UpqModule) -> Result<Vec<u8>, String> {
    imp::compile_module(module, CraneliftTarget::Host, Some(CRANELIFT_ENTRY_SYMBOL))
        .map(|res| res.object_bytes)
}

/// Zero-dependency stub returned when the `cranelift-backend` feature is disabled.
#[cfg(not(feature = "cranelift-backend"))]
pub fn compile_module_cranelift_executable_obj(_module: &UpqModule) -> Result<Vec<u8>, String> {
    Err(
        "cranelift-backend feature is not enabled; rebuild with --features cranelift-backend"
            .to_string(),
    )
}

/// Verified structural summary parsed from a Cranelift-emitted ELF64 relocatable object.
#[cfg(feature = "cranelift-backend")]
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct VerifiedObjectSummary {
    /// Canonical architecture reported by `object::File::architecture` (e.g. `"X86_64"`).
    pub architecture: String,
    /// Size in bytes of the executable `.text` section.
    pub text_bytes: usize,
    /// Sorted list of globally defined (exported) symbol names in the object file.
    pub exported_symbols: Vec<String>,
}

/// Parses and inspects a Cranelift-emitted ELF64 `.o` object file using the `object` crate.
#[cfg(feature = "cranelift-backend")]
pub fn inspect_cranelift_object(bytes: &[u8]) -> Result<VerifiedObjectSummary, String> {
    imp::inspect_object(bytes)
}

#[cfg(feature = "cranelift-backend")]
mod imp {
    use std::collections::BTreeMap;
    use std::str::FromStr;

    use cranelift_codegen::ir::condcodes::IntCC;
    use cranelift_codegen::ir::{AbiParam, Block, InstBuilder, MemFlags, TrapCode, Value, types};
    use cranelift_codegen::isa;
    use cranelift_codegen::settings::{self, Configurable};
    use cranelift_frontend::{FunctionBuilder, FunctionBuilderContext, Variable};
    use cranelift_module::{
        DataDescription, DataId, FuncId, Linkage, Module, default_libcall_names,
    };
    use cranelift_object::{ObjectBuilder, ObjectModule};
    use gift_ir::module::{CmpPred, TY_UNIT, UpqModule};
    use gift_ir::upq::{NodeId, OpCode, OperandEnc, UpqFunctionArena};
    use object::{Object, ObjectSection, ObjectSymbol};
    use target_lexicon::Triple;

    use super::{CraneliftEmitResult, CraneliftTarget, VerifiedObjectSummary};

    const OPT_LEVEL: &str = "speed";

    #[derive(Debug, Clone)]
    struct DeclaredFn {
        func_id: FuncId,
        name: String,
        param_count: usize,
        returns_value: bool,
    }

    const TARGET_TRIPLES: &[(CraneliftTarget, &str)] = &[
        (CraneliftTarget::X86_64Linux, "x86_64-unknown-linux-gnu"),
        (CraneliftTarget::AArch64Linux, "aarch64-unknown-linux-gnu"),
        (CraneliftTarget::Riscv64Linux, "riscv64gc-unknown-linux-gnu"),
    ];

    pub(super) fn compile_module(
        module: &UpqModule,
        target: CraneliftTarget,
        entry_symbol_alias: Option<&str>,
    ) -> Result<CraneliftEmitResult, String> {
        if module.functions.is_empty() {
            return Err("UpqModule contains no functions to compile".to_string());
        }

        let triple = resolve_triple(target)?;
        let target_triple = triple.to_string();

        let mut flag_builder = settings::builder();
        flag_builder
            .set("opt_level", OPT_LEVEL)
            .map_err(|e| format!("failed to set Cranelift opt_level={OPT_LEVEL}: {e}"))?;
        flag_builder
            .set("is_pic", "true")
            .map_err(|e| format!("failed to set Cranelift is_pic=true: {e}"))?;
        let flags = settings::Flags::new(flag_builder);

        let isa_builder = isa::lookup(triple)
            .map_err(|e| format!("unsupported Cranelift target `{target_triple}`: {e}"))?;
        let target_isa = isa_builder
            .finish(flags)
            .map_err(|e| format!("failed to build Cranelift ISA `{target_triple}`: {e}"))?;

        let obj_name = if module.name.is_empty() {
            "gift_module".to_string()
        } else {
            module.name.clone()
        };
        let obj_builder = ObjectBuilder::new(target_isa, obj_name, default_libcall_names())
            .map_err(|e| format!("failed to create Cranelift ObjectBuilder: {e}"))?;
        let mut obj_module = ObjectModule::new(obj_builder);

        let declared = declare_all_functions(module, &mut obj_module, entry_symbol_alias)?;
        let uses_agg = module.functions.iter().any(|f| {
            f.nodes
                .iter()
                .any(|n| matches!(n.opcode(), Some(OpCode::StructNew | OpCode::TupleNew)))
        });
        let agg_arena_id: Option<DataId> = if uses_agg {
            let id = obj_module
                .declare_data("__gift_agg_arena", Linkage::Local, true, false)
                .map_err(|e| format!("failed to declare aggregate BSS arena: {e}"))?;
            let mut desc = DataDescription::new();
            desc.define_zeroinit(65_536);
            obj_module
                .define_data(id, &desc)
                .map_err(|e| format!("failed to define aggregate BSS arena: {e}"))?;
            Some(id)
        } else {
            None
        };

        let mut ctx = obj_module.make_context();
        let mut fn_builder_ctx = FunctionBuilderContext::new();
        let mut functions_compiled = 0usize;

        for arena in &module.functions {
            if !arena.validate() {
                return Err(format!(
                    "UpqFunctionArena fn_def_id={} failed structural validation",
                    arena.fn_def_id
                ));
            }
            let decl = declared.get(&arena.fn_def_id).ok_or_else(|| {
                format!(
                    "missing Cranelift declaration for fn_def_id={}",
                    arena.fn_def_id
                )
            })?;

            ctx.func.signature = build_signature(&obj_module, decl.param_count, decl.returns_value);

            lower_function(
                arena,
                decl,
                &declared,
                agg_arena_id,
                &mut obj_module,
                &mut ctx.func,
                &mut fn_builder_ctx,
            )?;

            obj_module
                .define_function(decl.func_id, &mut ctx)
                .map_err(|e| format!("Cranelift failed to define `{}`: {e}", decl.name))?;
            obj_module.clear_context(&mut ctx);
            functions_compiled += 1;
        }

        let product = obj_module.finish();
        let object_bytes = product
            .emit()
            .map_err(|e| format!("failed to emit Cranelift object bytes: {e}"))?;

        Ok(CraneliftEmitResult {
            object_bytes,
            target_triple,
            functions_compiled,
            opt_level: OPT_LEVEL,
        })
    }

    fn resolve_triple(target: CraneliftTarget) -> Result<Triple, String> {
        if target == CraneliftTarget::Host {
            return Ok(Triple::host());
        }
        let spec = TARGET_TRIPLES
            .iter()
            .find_map(|&(t, s)| (t == target).then_some(s))
            .ok_or_else(|| format!("unsupported Cranelift target `{target:?}`"))?;
        Triple::from_str(spec).map_err(|e| format!("invalid Cranelift triple `{spec}`: {e}"))
    }

    fn build_signature(
        obj_module: &ObjectModule,
        param_count: usize,
        returns_value: bool,
    ) -> cranelift_codegen::ir::Signature {
        let mut sig = obj_module.make_signature();
        for _ in 0..param_count {
            sig.params.push(AbiParam::new(types::I64));
        }
        if returns_value {
            sig.returns.push(AbiParam::new(types::I64));
        }
        sig
    }

    fn resolve_param_count(sig_param_count: u32, arena: Option<&UpqFunctionArena>) -> usize {
        let mut count = sig_param_count;
        if let Some(a) = arena {
            for node in &a.nodes {
                if node.opcode() == Some(OpCode::Param) {
                    count = count.max(node.a.saturating_add(1));
                }
            }
        }
        count as usize
    }

    fn declare_one(
        obj_module: &mut ObjectModule,
        name: &str,
        param_count: usize,
        returns_value: bool,
        linkage: Linkage,
    ) -> Result<DeclaredFn, String> {
        let clif_sig = build_signature(obj_module, param_count, returns_value);
        let func_id = obj_module
            .declare_function(name, linkage, &clif_sig)
            .map_err(|e| format!("failed to declare function `{name}`: {e}"))?;
        Ok(DeclaredFn {
            func_id,
            name: name.to_string(),
            param_count,
            returns_value,
        })
    }

    fn declare_all_functions(
        module: &UpqModule,
        obj_module: &mut ObjectModule,
        entry_symbol_alias: Option<&str>,
    ) -> Result<BTreeMap<u64, DeclaredFn>, String> {
        let mut declared = BTreeMap::new();
        let has_named_main = module.fn_sigs.iter().any(|s| s.name == "main");
        let mut entry_mapped = false;

        for fn_sig in &module.fn_sigs {
            let arena = module.find_fn_by_id(fn_sig.fn_def_id);
            let param_count = resolve_param_count(fn_sig.param_count, arena);
            let is_entry = entry_symbol_alias.is_some()
                && arena.is_some()
                && (fn_sig.name == "main"
                    || (!has_named_main && module.entry_fn_id == Some(fn_sig.fn_def_id)));
            let export_name = match entry_symbol_alias {
                Some(alias) if is_entry => {
                    entry_mapped = true;
                    alias
                }
                _ => fn_sig.name.as_str(),
            };
            let returns_value = is_entry || fn_sig.ret_type != TY_UNIT;
            let linkage = if arena.is_some() {
                Linkage::Export
            } else {
                Linkage::Import
            };
            let decl = declare_one(obj_module, export_name, param_count, returns_value, linkage)?;
            declared.insert(fn_sig.fn_def_id, decl);
        }

        for arena in &module.functions {
            if declared.contains_key(&arena.fn_def_id) {
                continue;
            }
            let is_entry = entry_symbol_alias.is_some()
                && !entry_mapped
                && module.entry_fn_id == Some(arena.fn_def_id);
            let fallback_name = format!("gift_fn_{}", arena.fn_def_id);
            let export_name = match entry_symbol_alias {
                Some(alias) if is_entry => {
                    entry_mapped = true;
                    alias
                }
                _ => fallback_name.as_str(),
            };
            let param_count = resolve_param_count(0, Some(arena));
            let decl = declare_one(obj_module, export_name, param_count, true, Linkage::Export)?;
            declared.insert(arena.fn_def_id, decl);
        }

        if let Some(alias) = entry_symbol_alias
            && !entry_mapped
        {
            return Err(format!(
                "UpqModule has no `main` or entry function to export as `{alias}`"
            ));
        }

        Ok(declared)
    }

    fn map_cmp_pred(pred: CmpPred) -> IntCC {
        match pred {
            CmpPred::Eq => IntCC::Equal,
            CmpPred::Ne => IntCC::NotEqual,
            CmpPred::LtS => IntCC::SignedLessThan,
            CmpPred::LeS => IntCC::SignedLessThanOrEqual,
            CmpPred::GtS => IntCC::SignedGreaterThan,
            CmpPred::GeS => IntCC::SignedGreaterThanOrEqual,
            CmpPred::LtU => IntCC::UnsignedLessThan,
            CmpPred::LeU => IntCC::UnsignedLessThanOrEqual,
            CmpPred::GtU => IntCC::UnsignedGreaterThan,
            CmpPred::GeU => IntCC::UnsignedGreaterThanOrEqual,
        }
    }

    fn resolve_block(
        clif_blocks: &[Block],
        idx: usize,
        fn_name: &str,
        role: &str,
    ) -> Result<Block, String> {
        clif_blocks
            .get(idx)
            .copied()
            .ok_or_else(|| format!("{role} target BlockId({idx}) out of bounds in `{fn_name}`"))
    }

    fn node_var(
        arena: &UpqFunctionArena,
        node_idx: usize,
        operand: u32,
    ) -> Result<Variable, String> {
        let idx = operand as usize;
        if idx >= arena.nodes.len() {
            return Err(format!(
                "operand NodeId({operand}) out of bounds (node_count={}) at fn_def_id={} node {node_idx}",
                arena.nodes.len(),
                arena.fn_def_id
            ));
        }
        Ok(Variable::from_u32(operand))
    }

    fn collect_phi_copies(
        arena: &UpqFunctionArena,
        from_block: u32,
        target_block: usize,
    ) -> Result<Vec<(Variable, Variable)>, String> {
        let Some(span) = arena.block_spans.get(target_block) else {
            return Ok(Vec::new());
        };
        let start = span.node_start as usize;
        let end = start + (span.node_len as usize);
        let mut copies = Vec::new();
        for node_idx in start..end {
            let node = arena.nodes[node_idx];
            if node.opcode() != Some(OpCode::Phi) {
                break;
            }
            if matches!(node.meta_decoded().operand_enc(), OperandEnc::ExtSlice)
                && let Some(pairs) = arena.ext_slice(node.a, node.b)
            {
                let dst_var = Variable::from_u32(
                    u32::try_from(node_idx).map_err(|_| "node index exceeds u32".to_string())?,
                );
                for pair in pairs.as_chunks::<2>().0 {
                    if pair[0] == from_block {
                        let src_var = node_var(arena, node_idx, pair[1])?;
                        copies.push((dst_var, src_var));
                    }
                }
            }
        }
        Ok(copies)
    }

    fn emit_parallel_phi_copies(
        builder: &mut FunctionBuilder<'_>,
        copies: &[(Variable, Variable)],
    ) {
        if copies.is_empty() {
            return;
        }
        let values: Vec<(Variable, Value)> = copies
            .iter()
            .map(|&(dst, src)| (dst, builder.use_var(src)))
            .collect();
        for (dst, val) in values {
            builder.def_var(dst, val);
        }
    }

    fn lower_function(
        arena: &UpqFunctionArena,
        decl: &DeclaredFn,
        declared: &BTreeMap<u64, DeclaredFn>,
        agg_arena_id: Option<DataId>,
        obj_module: &mut ObjectModule,
        func: &mut cranelift_codegen::ir::Function,
        fn_builder_ctx: &mut FunctionBuilderContext,
    ) -> Result<(), String> {
        let mut builder = FunctionBuilder::new(func, fn_builder_ctx);

        let block_count = if arena.block_spans.is_empty() {
            1
        } else {
            arena.block_spans.len()
        };
        let clif_blocks: Vec<Block> = (0..block_count).map(|_| builder.create_block()).collect();

        builder.append_block_params_for_function_params(clif_blocks[0]);
        let entry_params: Vec<Value> = builder.block_params(clif_blocks[0]).to_vec();

        let node_count = u32::try_from(arena.nodes.len())
            .map_err(|_| format!("node count exceeds u32 in `{}`", decl.name))?;
        for idx in 0..node_count {
            builder.declare_var(Variable::from_u32(idx), types::I64);
        }

        let block_ranges: Vec<(usize, usize)> = if arena.block_spans.is_empty() {
            vec![(0, arena.nodes.len())]
        } else {
            arena
                .block_spans
                .iter()
                .map(|span| {
                    let start = span.node_start as usize;
                    (start, start + (span.node_len as usize))
                })
                .collect()
        };

        for (blk_idx, &(start, end)) in block_ranges.iter().enumerate() {
            builder.switch_to_block(clif_blocks[blk_idx]);
            let cur_block = u32::try_from(blk_idx)
                .map_err(|_| format!("block index exceeds u32 in `{}`", decl.name))?;
            let mut terminated = false;

            for node_idx in start..end {
                if terminated {
                    break;
                }
                let node = arena.nodes[node_idx];
                let op = node.opcode().ok_or_else(|| {
                    format!(
                        "invalid UPQ opcode {:#04x} in `{}` node {node_idx}",
                        node.op, decl.name
                    )
                })?;
                let dst_var = Variable::from_u32(
                    u32::try_from(node_idx)
                        .map_err(|_| format!("node index exceeds u32 in `{}`", decl.name))?,
                );

                match op {
                    OpCode::Nop
                    | OpCode::Phi
                    | OpCode::Assume
                    | OpCode::ProofWitness
                    | OpCode::GhostEval
                    | OpCode::CostTick
                    | OpCode::PotentialShift
                    | OpCode::EndLoan
                    | OpCode::Drop
                    | OpCode::Fence => {}

                    OpCode::ConstUnit | OpCode::ZeroInit | OpCode::StackSlot => {
                        let z = builder.ins().iconst(types::I64, 0);
                        builder.def_var(dst_var, z);
                    }

                    OpCode::Param => {
                        let param_idx = node.a as usize;
                        let &val = entry_params.get(param_idx).ok_or_else(|| {
                            format!(
                                "Param({param_idx}) out of bounds (param_count={}) in `{}`",
                                entry_params.len(),
                                decl.name
                            )
                        })?;
                        builder.def_var(dst_var, val);
                    }

                    OpCode::ConstInt => {
                        let imm = node.imm64().unwrap_or_else(|| u64::from(node.a)) as i64;
                        let val = builder.ins().iconst(types::I64, imm);
                        builder.def_var(dst_var, val);
                    }

                    OpCode::ConstBool => {
                        let imm = i64::from(node.a != 0);
                        let val = builder.ins().iconst(types::I64, imm);
                        builder.def_var(dst_var, val);
                    }

                    OpCode::IAdd
                    | OpCode::ISub
                    | OpCode::IMul
                    | OpCode::IDivS
                    | OpCode::IDivU
                    | OpCode::IRemS
                    | OpCode::IRemU
                    | OpCode::BitAnd
                    | OpCode::BitOr
                    | OpCode::BitXor
                    | OpCode::Shl
                    | OpCode::ShrS
                    | OpCode::ShrU => {
                        let lhs_var = node_var(arena, node_idx, node.a)?;
                        let rhs_var = node_var(arena, node_idx, node.b)?;
                        let lhs = builder.use_var(lhs_var);
                        let rhs = builder.use_var(rhs_var);
                        let res = match op {
                            OpCode::IAdd => builder.ins().iadd(lhs, rhs),
                            OpCode::ISub => builder.ins().isub(lhs, rhs),
                            OpCode::IMul => builder.ins().imul(lhs, rhs),
                            OpCode::IDivS => builder.ins().sdiv(lhs, rhs),
                            OpCode::IDivU => builder.ins().udiv(lhs, rhs),
                            OpCode::IRemS => builder.ins().srem(lhs, rhs),
                            OpCode::IRemU => builder.ins().urem(lhs, rhs),
                            OpCode::BitAnd => builder.ins().band(lhs, rhs),
                            OpCode::BitOr => builder.ins().bor(lhs, rhs),
                            OpCode::BitXor => builder.ins().bxor(lhs, rhs),
                            OpCode::Shl => builder.ins().ishl(lhs, rhs),
                            OpCode::ShrS => builder.ins().sshr(lhs, rhs),
                            OpCode::ShrU => builder.ins().ushr(lhs, rhs),
                            _ => unreachable!(),
                        };
                        builder.def_var(dst_var, res);
                    }

                    OpCode::INeg | OpCode::BitNot => {
                        let src = builder.use_var(node_var(arena, node_idx, node.a)?);
                        let res = match op {
                            OpCode::INeg => builder.ins().ineg(src),
                            OpCode::BitNot => builder.ins().bnot(src),
                            _ => unreachable!(),
                        };
                        builder.def_var(dst_var, res);
                    }

                    OpCode::Load
                    | OpCode::SExt
                    | OpCode::ZExt
                    | OpCode::Trunc
                    | OpCode::BitCast
                    | OpCode::Dup => {
                        let src_var = node_var(arena, node_idx, node.a)?;
                        let src = builder.use_var(src_var);
                        builder.def_var(dst_var, src);
                    }

                    OpCode::Store => {
                        let target_var = node_var(arena, node_idx, node.a)?;
                        let val_var = node_var(arena, node_idx, node.b)?;
                        let val = builder.use_var(val_var);
                        builder.def_var(target_var, val);
                    }

                    OpCode::ICmp => {
                        let pred = CmpPred::from_u32(node.c).ok_or_else(|| {
                            format!(
                                "invalid ICmp predicate {} in `{}` node {node_idx}",
                                node.c, decl.name
                            )
                        })?;
                        let lhs_var = node_var(arena, node_idx, node.a)?;
                        let rhs_var = node_var(arena, node_idx, node.b)?;
                        let lhs = builder.use_var(lhs_var);
                        let rhs = builder.use_var(rhs_var);
                        let cmp_i8 = builder.ins().icmp(map_cmp_pred(pred), lhs, rhs);
                        let res = builder.ins().uextend(types::I64, cmp_i8);
                        builder.def_var(dst_var, res);
                    }

                    OpCode::Select | OpCode::CtSelect => {
                        let cond = builder.use_var(node_var(arena, node_idx, node.a)?);
                        let then_val = builder.use_var(node_var(arena, node_idx, node.b)?);
                        let else_val = builder.use_var(node_var(arena, node_idx, node.c)?);
                        let cond_bool = builder.ins().icmp_imm(IntCC::NotEqual, cond, 0);
                        let res = if op == OpCode::Select {
                            builder.ins().select(cond_bool, then_val, else_val)
                        } else {
                            // Constant-time branchless bitwise select:
                            // mask = 0 - (cond != 0); (then_val & mask) | (else_val & ~mask)
                            let cond_u64 = builder.ins().uextend(types::I64, cond_bool);
                            let mask = builder.ins().ineg(cond_u64);
                            let not_mask = builder.ins().bnot(mask);
                            let masked_then = builder.ins().band(then_val, mask);
                            let masked_else = builder.ins().band(else_val, not_mask);
                            builder.ins().bor(masked_then, masked_else)
                        };
                        builder.def_var(dst_var, res);
                    }

                    OpCode::StructNew | OpCode::TupleNew => {
                        let data_id = agg_arena_id.ok_or_else(|| {
                            format!("missing aggregate BSS arena in `{}`", decl.name)
                        })?;
                        let field_ids: Vec<u32> = match node.meta_decoded().operand_enc() {
                            OperandEnc::ExtSlice => arena
                                .ext_slice(node.a, node.b)
                                .ok_or_else(|| {
                                    format!(
                                        "invalid aggregate ext_operands slice ({}, {}) in `{}`",
                                        node.a, node.b, decl.name
                                    )
                                })?
                                .to_vec(),
                            _ => {
                                let mut inline = Vec::new();
                                if node.b != 0 || node.c != 0 {
                                    if node.b != NodeId::NONE.raw() {
                                        inline.push(node.b);
                                    }
                                    if node.c != 0 && node.c != NodeId::NONE.raw() {
                                        inline.push(node.c);
                                    }
                                }
                                inline
                            }
                        };
                        let gv = obj_module.declare_data_in_func(data_id, builder.func);
                        let base_ptr = builder.ins().global_value(types::I64, gv);
                        let cursor = builder.ins().load(types::I64, MemFlags::new(), base_ptr, 0);
                        let alloc_bytes =
                            i64::try_from(field_ids.len().max(1).saturating_mul(8))
                                .map_err(|_| format!("aggregate too large in `{}`", decl.name))?;
                        let next_cursor = builder.ins().iadd_imm(cursor, alloc_bytes);
                        builder
                            .ins()
                            .store(MemFlags::new(), next_cursor, base_ptr, 0);
                        let data_start = builder.ins().iadd_imm(base_ptr, 8);
                        let ptr = builder.ins().iadd(data_start, cursor);
                        for (i, field_id) in field_ids.into_iter().enumerate() {
                            let fvar = node_var(arena, node_idx, field_id)?;
                            let fval = builder.use_var(fvar);
                            let off = i32::try_from(i.saturating_mul(8))
                                .map_err(|_| format!("field offset overflow in `{}`", decl.name))?;
                            builder.ins().store(MemFlags::new(), fval, ptr, off);
                        }
                        builder.def_var(dst_var, ptr);
                    }

                    OpCode::StructProj | OpCode::TupleProj => {
                        let base_var = node_var(arena, node_idx, node.a)?;
                        let base_ptr = builder.use_var(base_var);
                        let off =
                            i32::try_from((node.b as usize).saturating_mul(8)).map_err(|_| {
                                format!("projection offset overflow in `{}`", decl.name)
                            })?;
                        let val = builder
                            .ins()
                            .load(types::I64, MemFlags::new(), base_ptr, off);
                        builder.def_var(dst_var, val);
                    }

                    OpCode::Jump => {
                        let target_idx = node.a as usize;
                        let target_blk =
                            resolve_block(&clif_blocks, target_idx, &decl.name, "Jump")?;
                        let copies = collect_phi_copies(arena, cur_block, target_idx)?;
                        emit_parallel_phi_copies(&mut builder, &copies);
                        builder.ins().jump(target_blk, &[]);
                        terminated = true;
                    }

                    OpCode::Branch => {
                        let cond_var = node_var(arena, node_idx, node.a)?;
                        let then_idx = node.b as usize;
                        let else_idx = node.c as usize;
                        let then_blk =
                            resolve_block(&clif_blocks, then_idx, &decl.name, "Branch then")?;
                        let else_blk =
                            resolve_block(&clif_blocks, else_idx, &decl.name, "Branch else")?;

                        let then_copies = collect_phi_copies(arena, cur_block, then_idx)?;
                        let else_copies = collect_phi_copies(arena, cur_block, else_idx)?;
                        let cond = builder.use_var(cond_var);

                        let then_edge = if then_copies.is_empty() {
                            then_blk
                        } else {
                            builder.create_block()
                        };
                        let else_edge = if else_copies.is_empty() {
                            else_blk
                        } else {
                            builder.create_block()
                        };

                        builder.ins().brif(cond, then_edge, &[], else_edge, &[]);

                        if !then_copies.is_empty() {
                            builder.switch_to_block(then_edge);
                            emit_parallel_phi_copies(&mut builder, &then_copies);
                            builder.ins().jump(then_blk, &[]);
                        }
                        if !else_copies.is_empty() {
                            builder.switch_to_block(else_edge);
                            emit_parallel_phi_copies(&mut builder, &else_copies);
                            builder.ins().jump(else_blk, &[]);
                        }
                        terminated = true;
                    }

                    OpCode::Call | OpCode::TailCall => {
                        let callee_id = u64::from(node.a);
                        let callee = declared.get(&callee_id).ok_or_else(|| {
                            format!(
                                "unresolved callee fn_def_id={callee_id} called from `{}`",
                                decl.name
                            )
                        })?;
                        let arg_ids: Vec<u32> = match node.meta_decoded().operand_enc() {
                            OperandEnc::ExtSlice => arena
                                .ext_slice(node.b, node.c)
                                .ok_or_else(|| {
                                    format!(
                                        "invalid ext_operands slice ({}, {}) in `{}`",
                                        node.b, node.c, decl.name
                                    )
                                })?
                                .to_vec(),
                            _ => [node.b, node.c]
                                .into_iter()
                                .take(callee.param_count)
                                .filter(|&id| id != NodeId::NONE.raw())
                                .collect(),
                        };
                        if arg_ids.len() != callee.param_count {
                            return Err(format!(
                                "call arity mismatch in `{}` calling `{}`: expected {}, got {}",
                                decl.name,
                                callee.name,
                                callee.param_count,
                                arg_ids.len()
                            ));
                        }
                        let mut arg_vals = Vec::with_capacity(arg_ids.len());
                        for arg_id in arg_ids {
                            let arg_var = node_var(arena, node_idx, arg_id)?;
                            arg_vals.push(builder.use_var(arg_var));
                        }
                        let local_callee =
                            obj_module.declare_func_in_func(callee.func_id, builder.func);
                        let call_inst = builder.ins().call(local_callee, &arg_vals);
                        let ret_val = match builder.inst_results(call_inst).first().copied() {
                            Some(v) => v,
                            None => builder.ins().iconst(types::I64, 0),
                        };
                        builder.def_var(dst_var, ret_val);

                        if op == OpCode::TailCall {
                            if decl.returns_value {
                                builder.ins().return_(&[ret_val]);
                            } else {
                                builder.ins().return_(&[]);
                            }
                            terminated = true;
                        }
                    }

                    OpCode::Return => {
                        if decl.returns_value {
                            let ret_val = if node.a == NodeId::NONE.raw() {
                                builder.ins().iconst(types::I64, 0)
                            } else {
                                let ret_var = node_var(arena, node_idx, node.a)?;
                                builder.use_var(ret_var)
                            };
                            builder.ins().return_(&[ret_val]);
                        } else {
                            builder.ins().return_(&[]);
                        }
                        terminated = true;
                    }

                    OpCode::Assert => {
                        let cond_var = node_var(arena, node_idx, node.a)?;
                        let cond = builder.use_var(cond_var);
                        builder.ins().trapz(cond, TrapCode::unwrap_user(1));
                    }

                    OpCode::Trap | OpCode::Unreachable | OpCode::EffAbort => {
                        builder.ins().trap(TrapCode::unwrap_user(1));
                        terminated = true;
                    }

                    other => {
                        return Err(format!(
                            "unsupported UPQ opcode {} in `{}` node {node_idx}",
                            other.name(),
                            decl.name
                        ));
                    }
                }
            }

            if !terminated {
                if blk_idx + 1 < clif_blocks.len() {
                    let copies = collect_phi_copies(arena, cur_block, blk_idx + 1)?;
                    emit_parallel_phi_copies(&mut builder, &copies);
                    builder.ins().jump(clif_blocks[blk_idx + 1], &[]);
                } else if decl.returns_value {
                    let zero = builder.ins().iconst(types::I64, 0);
                    builder.ins().return_(&[zero]);
                } else {
                    builder.ins().return_(&[]);
                }
            }
        }

        builder.seal_all_blocks();
        builder.finalize();
        Ok(())
    }

    pub(super) fn inspect_object(bytes: &[u8]) -> Result<VerifiedObjectSummary, String> {
        let obj_file = object::File::parse(bytes)
            .map_err(|e| format!("failed to parse Cranelift object bytes: {e}"))?;

        let architecture = format!("{:?}", obj_file.architecture());

        let text_section = obj_file
            .section_by_name(".text")
            .or_else(|| obj_file.section_by_name("__text"))
            .ok_or_else(|| "emitted object is missing `.text` section".to_string())?;
        let text_bytes = usize::try_from(text_section.size())
            .map_err(|_| "`.text` section size exceeds usize".to_string())?;

        let mut exported_symbols = Vec::new();
        for sym in obj_file.symbols() {
            if sym.is_definition()
                && sym.is_global()
                && let Ok(name) = sym.name()
                && !name.is_empty()
            {
                exported_symbols.push(name.to_string());
            }
        }
        exported_symbols.sort();
        exported_symbols.dedup();

        Ok(VerifiedObjectSummary {
            architecture,
            text_bytes,
            exported_symbols,
        })
    }
}

#[cfg(test)]
mod tests {
    use gift_ir::module::{CfgBuilder, CmpPred, IrFnSig, TY_BOOL, TY_I64, TY_UNIT, UpqModule};
    use gift_ir::span::DebugSpan;
    use gift_ir::upq::{
        MultGrade, NodeFlags, NodeMeta, OpCode, OperandEnc, UnwindTier, UpqNode, ZoneTag,
    };

    #[cfg(feature = "cranelift-backend")]
    use super::inspect_cranelift_object;
    use super::{CraneliftTarget, compile_module_cranelift};

    fn pure_meta(enc: OperandEnc) -> NodeMeta {
        NodeMeta::pack(
            ZoneTag::ZoneA,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            enc,
        )
    }

    fn term_meta() -> NodeMeta {
        NodeMeta::pack(
            ZoneTag::ZoneA,
            UnwindTier::NoUnwind,
            MultGrade::Zero,
            OperandEnc::Inline3,
        )
    }

    fn const_i64(val: i64) -> UpqNode {
        UpqNode::with_imm64(
            OpCode::ConstInt,
            ZoneTag::ZoneA,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
            val as u64,
            0,
        )
    }

    fn build_fib_module() -> UpqModule {
        let mut module = UpqModule::new("fib_cranelift_test");
        module.intern_default_types();

        let fn_id: u64 = 1;
        let mut cfg = CfgBuilder::new();
        let b_entry = cfg.new_block();
        let b_base = cfg.new_block();
        let b_rec = cfg.new_block();

        cfg.switch_to_block(b_entry);
        let n = cfg.emit(
            UpqNode::new(
                OpCode::Param,
                pure_meta(OperandEnc::Inline3),
                NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
                0,
                0,
                0,
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let c1 = cfg.emit(const_i64(1), TY_I64, DebugSpan::DUMMY);
        let cmp = cfg.emit(
            UpqNode::new(
                OpCode::ICmp,
                pure_meta(OperandEnc::Inline3),
                NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
                n.raw(),
                c1.raw(),
                CmpPred::LeS.as_u32(),
            ),
            TY_BOOL,
            DebugSpan::DUMMY,
        );
        cfg.emit(
            UpqNode::new(
                OpCode::Branch,
                term_meta(),
                NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED),
                cmp.raw(),
                b_base.raw(),
                b_rec.raw(),
            ),
            TY_UNIT,
            DebugSpan::DUMMY,
        );

        cfg.switch_to_block(b_base);
        cfg.emit(
            UpqNode::new(
                OpCode::Return,
                term_meta(),
                NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED),
                n.raw(),
                0,
                0,
            ),
            TY_UNIT,
            DebugSpan::DUMMY,
        );

        cfg.switch_to_block(b_rec);
        let n1 = cfg.emit(
            UpqNode::new(
                OpCode::ISub,
                pure_meta(OperandEnc::Inline3),
                NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
                n.raw(),
                c1.raw(),
                0,
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let f1 = cfg.emit(
            UpqNode::new(
                OpCode::Call,
                NodeMeta::pack(
                    ZoneTag::ZoneA,
                    UnwindTier::NoUnwind,
                    MultGrade::Unrestricted,
                    OperandEnc::Inline3,
                ),
                NodeFlags::EMPTY,
                fn_id as u32,
                n1.raw(),
                0,
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let c2 = cfg.emit(const_i64(2), TY_I64, DebugSpan::DUMMY);
        let n2 = cfg.emit(
            UpqNode::new(
                OpCode::ISub,
                pure_meta(OperandEnc::Inline3),
                NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
                n.raw(),
                c2.raw(),
                0,
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let f2 = cfg.emit(
            UpqNode::new(
                OpCode::Call,
                NodeMeta::pack(
                    ZoneTag::ZoneA,
                    UnwindTier::NoUnwind,
                    MultGrade::Unrestricted,
                    OperandEnc::Inline3,
                ),
                NodeFlags::EMPTY,
                fn_id as u32,
                n2.raw(),
                0,
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let sum = cfg.emit(
            UpqNode::new(
                OpCode::IAdd,
                pure_meta(OperandEnc::Inline3),
                NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
                f1.raw(),
                f2.raw(),
                0,
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        cfg.emit(
            UpqNode::new(
                OpCode::Return,
                term_meta(),
                NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED),
                sum.raw(),
                0,
                0,
            ),
            TY_UNIT,
            DebugSpan::DUMMY,
        );

        cfg.add_edge(b_entry, b_base);
        cfg.add_edge(b_entry, b_rec);
        let arena = cfg.finish(fn_id, 1);

        module.fn_sigs.push(IrFnSig {
            fn_def_id: fn_id,
            name: String::from("fib"),
            param_count: 1,
            param_types: vec![TY_I64],
            ret_type: TY_I64,
            zone: ZoneTag::ZoneA,
            forbid_cow_clone: true,
            declared_effects: Vec::new(),
            unwind_tier: UnwindTier::NoUnwind,
        });
        module.functions.push(arena);
        module.entry_fn_id = Some(fn_id);
        module
    }

    #[cfg(feature = "cranelift-backend")]
    #[test]
    fn cranelift_emits_elf64_object_for_fib() {
        let module = build_fib_module();
        let result = compile_module_cranelift(&module, CraneliftTarget::X86_64Linux)
            .expect("Cranelift x86_64 compilation should succeed");

        assert!(
            result.object_bytes.starts_with(b"\x7fELF"),
            "emitted object must begin with ELF64 magic"
        );
        assert_eq!(result.functions_compiled, 1);
        assert_eq!(result.opt_level, "speed");
        assert!(result.target_triple.contains("x86_64"));
    }

    #[cfg(feature = "cranelift-backend")]
    #[test]
    fn inspect_cranelift_object_verifies_text_arch_and_fib_symbol() {
        let module = build_fib_module();
        let result = compile_module_cranelift(&module, CraneliftTarget::X86_64Linux)
            .expect("Cranelift x86_64 compilation should succeed");

        let summary = inspect_cranelift_object(&result.object_bytes)
            .expect("object::File::parse should inspect emitted Cranelift ELF64 object");

        assert!(
            summary.text_bytes > 0,
            "emitted .text section must be non-empty"
        );
        assert!(
            ["X86_64", "Aarch64", "Riscv64"].contains(&summary.architecture.as_str()),
            "expected X86_64, Aarch64, or Riscv64 architecture, got {}",
            summary.architecture
        );
        assert!(
            summary.exported_symbols.contains(&String::from("fib")),
            "exported symbols must include `fib`, got {:?}",
            summary.exported_symbols
        );
        assert!(
            inspect_cranelift_object(b"invalid-object-bytes").is_err(),
            "corrupted object bytes must return an error"
        );
    }

    #[cfg(not(feature = "cranelift-backend"))]
    #[test]
    fn cranelift_stub_reports_disabled_feature_cleanly() {
        let module = build_fib_module();
        let err = compile_module_cranelift(&module, CraneliftTarget::X86_64Linux)
            .expect_err("stub must return Err when cranelift-backend feature is disabled");

        assert!(err.contains("cranelift-backend"));
        assert!(err.contains("--features cranelift-backend"));
    }

    #[cfg(feature = "cranelift-backend")]
    #[test]
    fn cranelift_compiles_and_executes_struct_return_and_ct_select() {
        let mut module = UpqModule::new("clif_struct_ct_test");
        module.intern_default_types();
        let pf = NodeFlags::EMPTY.with(NodeFlags::IS_PURE);
        let tf = NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED);

        // fn make_ledger(a, b, c) -> Ledger
        let mut mk = CfgBuilder::new();
        let b0 = mk.new_block();
        mk.switch_to_block(b0);
        let p0 = mk.emit(
            UpqNode::new(OpCode::Param, pure_meta(OperandEnc::Inline3), pf, 0, 0, 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let p1 = mk.emit(
            UpqNode::new(OpCode::Param, pure_meta(OperandEnc::Inline3), pf, 1, 0, 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let p2 = mk.emit(
            UpqNode::new(OpCode::Param, pure_meta(OperandEnc::Inline3), pf, 2, 0, 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let (off, len) = mk.push_ext_operands(&[p0.raw(), p1.raw(), p2.raw()]);
        let st = mk.emit(
            UpqNode::new(
                OpCode::StructNew,
                pure_meta(OperandEnc::ExtSlice),
                pf,
                off,
                len,
                0,
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        mk.emit(
            UpqNode::new(OpCode::Return, term_meta(), tf, st.raw(), 0, 0),
            TY_UNIT,
            DebugSpan::DUMMY,
        );

        // fn test_entry(flag) -> i64: builds Ledger(1000, 400, 1400), selects field 1 (400) if flag!=0 else field 0 (1000)
        let mut en = CfgBuilder::new();
        let eb0 = en.new_block();
        en.switch_to_block(eb0);
        let flag = en.emit(
            UpqNode::new(OpCode::Param, pure_meta(OperandEnc::Inline3), pf, 0, 0, 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let c1000 = en.emit(const_i64(1000), TY_I64, DebugSpan::DUMMY);
        let c400 = en.emit(const_i64(400), TY_I64, DebugSpan::DUMMY);
        let c1400 = en.emit(const_i64(1400), TY_I64, DebugSpan::DUMMY);
        let (aoff, alen) = en.push_ext_operands(&[c1000.raw(), c400.raw(), c1400.raw()]);
        let led = en.emit(
            UpqNode::new(
                OpCode::Call,
                pure_meta(OperandEnc::ExtSlice),
                NodeFlags::EMPTY,
                1,
                aoff,
                alen,
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let f0 = en.emit(
            UpqNode::new(
                OpCode::StructProj,
                pure_meta(OperandEnc::Inline3),
                pf,
                led.raw(),
                0,
                0,
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let f1 = en.emit(
            UpqNode::new(
                OpCode::StructProj,
                pure_meta(OperandEnc::Inline3),
                pf,
                led.raw(),
                1,
                0,
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let sel = en.emit(
            UpqNode::new(
                OpCode::CtSelect,
                pure_meta(OperandEnc::Inline3),
                pf,
                flag.raw(),
                f1.raw(),
                f0.raw(),
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        en.emit(
            UpqNode::new(OpCode::Return, term_meta(), tf, sel.raw(), 0, 0),
            TY_UNIT,
            DebugSpan::DUMMY,
        );

        module.fn_sigs.push(IrFnSig {
            fn_def_id: 1,
            name: String::from("make_ledger"),
            param_count: 3,
            param_types: vec![TY_I64, TY_I64, TY_I64],
            ret_type: TY_I64,
            zone: ZoneTag::ZoneA,
            forbid_cow_clone: true,
            declared_effects: Vec::new(),
            unwind_tier: UnwindTier::NoUnwind,
        });
        module.fn_sigs.push(IrFnSig {
            fn_def_id: 2,
            name: String::from("test_entry"),
            param_count: 1,
            param_types: vec![TY_I64],
            ret_type: TY_I64,
            zone: ZoneTag::ZoneA,
            forbid_cow_clone: true,
            declared_effects: Vec::new(),
            unwind_tier: UnwindTier::NoUnwind,
        });
        module.functions.extend([mk.finish(1, 1), en.finish(2, 1)]);
        module.entry_fn_id = Some(2);

        let res = compile_module_cranelift(&module, CraneliftTarget::Host)
            .expect("Cranelift compilation of StructNew/StructProj/CtSelect must succeed");
        let summary = inspect_cranelift_object(&res.object_bytes).expect("inspect object");
        assert!(
            summary
                .exported_symbols
                .contains(&String::from("test_entry"))
        );

        #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
        {
            let pid = std::process::id();
            let obj_path = std::path::PathBuf::from(format!("/var/tmp/gift_clif_{pid}.o"));
            let c_path = std::path::PathBuf::from(format!("/var/tmp/gift_clif_{pid}.c"));
            let bin_path = std::path::PathBuf::from(format!("/var/tmp/gift_clif_{pid}.bin"));
            std::fs::write(&obj_path, &res.object_bytes).expect("write .o");
            std::fs::write(
                &c_path,
                "extern long long test_entry(long long);\nint main(void){ return (test_entry(1)==400 && test_entry(0)==1000) ? 0 : 1; }\n",
            )
            .expect("write .c");
            let status = std::process::Command::new("cc")
                .args([
                    c_path.to_str().unwrap(),
                    obj_path.to_str().unwrap(),
                    "-o",
                    bin_path.to_str().unwrap(),
                ])
                .status()
                .expect("link with cc");
            assert!(status.success(), "cc link failed");
            let run = std::process::Command::new(&bin_path)
                .status()
                .expect("run clif binary");
            let _ = std::fs::remove_file(&obj_path);
            let _ = std::fs::remove_file(&c_path);
            let _ = std::fs::remove_file(&bin_path);
            assert!(
                run.success(),
                "Cranelift StructNew/StructProj/CtSelect runtime verification failed"
            );
        }
    }

    #[cfg(feature = "cranelift-backend")]
    #[test]
    fn cranelift_executable_obj_exports_gift_entry_main_without_clashing() {
        let mut module = UpqModule::new("clif_exe_entry_test");
        module.intern_default_types();
        let tf = NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED);

        let mut cfg = CfgBuilder::new();
        let b0 = cfg.new_block();
        cfg.switch_to_block(b0);
        let c42 = cfg.emit(const_i64(42), TY_I64, DebugSpan::DUMMY);
        cfg.emit(
            UpqNode::new(OpCode::Return, term_meta(), tf, c42.raw(), 0, 0),
            TY_UNIT,
            DebugSpan::DUMMY,
        );

        module.fn_sigs.push(IrFnSig {
            fn_def_id: 1,
            name: String::from("main"),
            param_count: 0,
            param_types: Vec::new(),
            ret_type: TY_I64,
            zone: ZoneTag::ZoneA,
            forbid_cow_clone: true,
            declared_effects: Vec::new(),
            unwind_tier: UnwindTier::NoUnwind,
        });
        module.functions.push(cfg.finish(1, 0));
        module.entry_fn_id = Some(1);

        let obj = super::compile_module_cranelift_executable_obj(&module)
            .expect("Cranelift executable object compilation should succeed");
        let summary = inspect_cranelift_object(&obj).expect("inspect executable object");
        assert!(
            summary
                .exported_symbols
                .contains(&String::from(super::CRANELIFT_ENTRY_SYMBOL)),
            "expected `{}` in exported symbols, got {:?}",
            super::CRANELIFT_ENTRY_SYMBOL,
            summary.exported_symbols
        );
        assert!(
            !summary.exported_symbols.contains(&String::from("main")),
            "executable object must not export `main` directly (would clash with C shim)"
        );
    }
}
