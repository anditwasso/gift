// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M4)

//! Gift v1.0 Protocol/Interface Coherence, Deterministic Method Resolution,
//! and Whole-Program Generic Monomorphization.
//!
//! Pure `std`, zero `unsafe`, zero `HashMap`/`HashSet` (100% deterministic
//! `BTreeMap`/`BTreeSet` ordering), Rust 2024 compatible.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

/// Hard circuit breaker for non-cyclic deep generic instantiation chains.
pub const MAX_MONO_DEPTH: usize = 32;

/// Definition of a Gift v1.0 protocol (interface) and its required method signatures.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct ProtocolDef {
    pub name: String,
    pub methods: BTreeMap<String, Vec<String>>,
}

/// Implementation of a protocol for a target type owned by a specific crate.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct ImplBlock {
    pub protocol: String,
    pub target_type: String,
    pub crate_owner: String,
    pub method_bodies: BTreeMap<String, String>,
}

/// A concrete monomorphized instance of a generic struct or function.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct MonoInstance {
    pub generic_name: String,
    pub type_args: Vec<String>,
    pub mangled_name: String,
    pub emitted_rust: String,
}

/// Kind of generic template registered for whole-program monomorphization.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum GenericKind {
    Struct,
    Function,
}

/// Method definition attached to a generic struct template.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct GenericMethodDef {
    pub params: Vec<(String, String)>,
    pub return_type: String,
    pub body: String,
}

/// Outgoing generic instantiation edge used for transitive monomorphization
/// and static polymorphic recursion cycle detection.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct GenericCallEdge {
    pub callee: String,
    pub type_arg_exprs: Vec<String>,
}

/// A generic struct or function template stored in [`ProtocolRegistry`].
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct GenericTemplate {
    pub name: String,
    pub kind: GenericKind,
    pub type_params: Vec<String>,
    pub fields: BTreeMap<String, String>,
    pub methods: BTreeMap<String, GenericMethodDef>,
    pub fn_params: Vec<(String, String)>,
    pub fn_return_type: String,
    pub fn_body: String,
    pub recursive_calls: Vec<GenericCallEdge>,
}

/// Result of deterministic method resolution for `receiver_type.method_name`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct ResolvedMethod {
    pub protocol: String,
    pub target_type: String,
    pub method_name: String,
    pub param_types: Vec<String>,
    pub body: String,
    pub mangled_symbol: String,
}

/// Errors produced during protocol coherence checking, method resolution,
/// and whole-program generic monomorphization.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CoherenceError {
    /// E-COH-OVERLAP: Duplicate or overlapping protocol implementation.
    DuplicateImpl {
        protocol: String,
        target_type: String,
        existing_target: String,
        existing_owner: String,
        duplicate_owner: String,
    },
    /// E-COH-INCOMPLETE: Protocol implementation omits one or more required methods.
    MissingProtocolMethod {
        protocol: String,
        target_type: String,
        missing_methods: Vec<String>,
    },
    /// E-COH-ORPHAN: Neither the protocol nor the head target type is owned by `impl_crate`.
    OrphanImpl {
        protocol: String,
        target_type: String,
        impl_crate: String,
        protocol_crate: String,
        type_crate: String,
    },
    /// E-COH-AMBIGUOUS: Multiple protocols provide the same method on the receiver type.
    AmbiguousMethodCall {
        receiver_type: String,
        method_name: String,
        candidate_protocols: Vec<String>,
    },
    /// E-TYP-POLY-RECURSION: Unbounded polymorphic recursion cycle detected.
    PolyRecursionCycle {
        generic_name: String,
        cycle_path: Vec<String>,
    },
    /// Referenced protocol has not been registered.
    UnknownProtocol { protocol: String },
    /// Referenced method does not exist on the receiver type.
    UnknownMethod {
        receiver_type: String,
        method_name: String,
    },
    /// Referenced generic struct or function template has not been registered.
    UnknownGeneric { generic_name: String },
    /// Wrong number of type arguments supplied to a generic template.
    ArityMismatch {
        generic_name: String,
        expected: usize,
        found: usize,
    },
}

impl fmt::Display for CoherenceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DuplicateImpl {
                protocol,
                target_type,
                existing_target,
                existing_owner,
                duplicate_owner,
            } => write!(
                f,
                "[E-COH-OVERLAP] duplicate/overlapping impl of protocol `{protocol}` for `{target_type}` in crate `{duplicate_owner}` (conflicts with `{existing_target}` in crate `{existing_owner}`)"
            ),
            Self::MissingProtocolMethod {
                protocol,
                target_type,
                missing_methods,
            } => write!(
                f,
                "[E-COH-INCOMPLETE] impl of protocol `{protocol}` for `{target_type}` is missing required methods: {}",
                missing_methods.join(", ")
            ),
            Self::OrphanImpl {
                protocol,
                target_type,
                impl_crate,
                protocol_crate,
                type_crate,
            } => write!(
                f,
                "[E-COH-ORPHAN] orphan impl of protocol `{protocol}` (crate `{protocol_crate}`) for `{target_type}` (crate `{type_crate}`) in crate `{impl_crate}`"
            ),
            Self::AmbiguousMethodCall {
                receiver_type,
                method_name,
                candidate_protocols,
            } => write!(
                f,
                "[E-COH-AMBIGUOUS] ambiguous method call `{receiver_type}.{method_name}`; candidates: {}",
                candidate_protocols.join(", ")
            ),
            Self::PolyRecursionCycle {
                generic_name,
                cycle_path,
            } => write!(
                f,
                "[E-TYP-POLY-RECURSION] polymorphic recursion cycle detected while monomorphizing `{generic_name}`: {}",
                cycle_path.join(" -> ")
            ),
            Self::UnknownProtocol { protocol } => {
                write!(
                    f,
                    "[E-COH-UNKNOWN-PROTOCOL] protocol `{protocol}` is not registered"
                )
            }
            Self::UnknownMethod {
                receiver_type,
                method_name,
            } => write!(
                f,
                "[E-COH-UNKNOWN-METHOD] no method `{method_name}` found for receiver `{receiver_type}`"
            ),
            Self::UnknownGeneric { generic_name } => {
                write!(
                    f,
                    "[E-MONO-UNKNOWN-GENERIC] generic `{generic_name}` is not registered"
                )
            }
            Self::ArityMismatch {
                generic_name,
                expected,
                found,
            } => write!(
                f,
                "[E-MONO-ARITY] generic `{generic_name}` expects {expected} type argument(s), found {found}"
            ),
        }
    }
}

impl std::error::Error for CoherenceError {}

/// Whole-program registry for Gift v1.0 protocol coherence, deterministic
/// method resolution, and zero-overhead generic monomorphization.
#[derive(Debug, Clone)]
pub struct ProtocolRegistry {
    default_crate: String,
    protocols: BTreeMap<String, ProtocolDef>,
    protocol_owners: BTreeMap<String, String>,
    type_owners: BTreeMap<String, String>,
    /// Keyed by `(protocol_name, normalized_target_type)` for deterministic iteration.
    impls: BTreeMap<(String, String), ImplBlock>,
    /// Generic struct/function templates keyed by template name.
    templates: BTreeMap<String, GenericTemplate>,
    /// Materialized monomorphization cache keyed by `(generic_name, type_args)`.
    mono_cache: BTreeMap<(String, Vec<String>), MonoInstance>,
}

impl Default for ProtocolRegistry {
    fn default() -> Self {
        Self::new("main")
    }
}

impl ProtocolRegistry {
    /// Creates a new registry whose default local crate is `default_crate`.
    pub fn new(default_crate: impl Into<String>) -> Self {
        Self {
            default_crate: default_crate.into(),
            protocols: BTreeMap::new(),
            protocol_owners: BTreeMap::new(),
            type_owners: BTreeMap::new(),
            impls: BTreeMap::new(),
            templates: BTreeMap::new(),
            mono_cache: BTreeMap::new(),
        }
    }

    /// Registers a protocol owned by the registry's default local crate.
    pub fn register_protocol(&mut self, def: ProtocolDef) {
        let owner = self.default_crate.clone();
        self.register_protocol_in_crate(def, owner);
    }

    /// Registers a protocol owned by an explicit `crate_owner`.
    pub fn register_protocol_in_crate(&mut self, def: ProtocolDef, crate_owner: impl Into<String>) {
        let name = def.name.clone();
        self.protocols.insert(name.clone(), def);
        self.protocol_owners.insert(name, crate_owner.into());
    }

    /// Registers the owning crate for a nominal type (used by the orphan rule).
    pub fn register_type_owner(
        &mut self,
        type_name: impl Into<String>,
        crate_owner: impl Into<String>,
    ) {
        self.type_owners
            .insert(normalize_type_str(&type_name.into()), crate_owner.into());
    }

    /// Returns a registered protocol definition by name.
    pub fn get_protocol(&self, name: &str) -> Option<&ProtocolDef> {
        self.protocols.get(name)
    }

    /// Returns all registered impl blocks in deterministic `(protocol, target_type)` order.
    pub fn impls(&self) -> &BTreeMap<(String, String), ImplBlock> {
        &self.impls
    }

    /// Returns all materialized monomorphized instances in deterministic order.
    pub fn mono_instances(&self) -> &BTreeMap<(String, Vec<String>), MonoInstance> {
        &self.mono_cache
    }

    /// Registers an [`ImplBlock`] after enforcing:
    ///
    ///   1. Protocol existence
    ///
    ///   2. Orphan rule (`impl_crate` must own either the protocol or the head target type)
    ///   3. Completeness (every protocol method is implemented)
    ///   4. Coherence / non-overlap (no duplicate or unifiable overlapping impls)
    pub fn register_impl(&mut self, mut block: ImplBlock) -> Result<(), CoherenceError> {
        let protocol_def = self
            .protocols
            .get(&block.protocol)
            .ok_or_else(|| CoherenceError::UnknownProtocol {
                protocol: block.protocol.clone(),
            })?
            .clone();

        block.target_type = normalize_type_str(&block.target_type);

        // 1. Orphan rule check (per-crate head nominal ownership, zero fundamental wrappers).
        let protocol_crate = self
            .protocol_owners
            .get(&block.protocol)
            .cloned()
            .unwrap_or_else(|| "external".to_string());
        let type_crate = self.resolve_type_owner(&block.target_type);

        if block.crate_owner != protocol_crate && block.crate_owner != type_crate {
            return Err(CoherenceError::OrphanImpl {
                protocol: block.protocol,
                target_type: block.target_type,
                impl_crate: block.crate_owner,
                protocol_crate,
                type_crate,
            });
        }

        // 2. Completeness check: every protocol method must be implemented.
        let mut missing_methods = Vec::new();
        for required_method in protocol_def.methods.keys() {
            if !block.method_bodies.contains_key(required_method) {
                missing_methods.push(required_method.clone());
            }
        }
        if !missing_methods.is_empty() {
            return Err(CoherenceError::MissingProtocolMethod {
                protocol: block.protocol,
                target_type: block.target_type,
                missing_methods,
            });
        }

        // 3. Coherence / overlap check using first-order Robinson unification.
        let new_term = parse_type_term(&block.target_type);
        for ((existing_proto, existing_target), existing_block) in &self.impls {
            if existing_proto != &block.protocol {
                continue;
            }
            let existing_term = parse_type_term(existing_target);
            if terms_overlap(&existing_term, &new_term) {
                return Err(CoherenceError::DuplicateImpl {
                    protocol: block.protocol,
                    target_type: block.target_type,
                    existing_target: existing_target.clone(),
                    existing_owner: existing_block.crate_owner.clone(),
                    duplicate_owner: block.crate_owner,
                });
            }
        }

        self.impls
            .insert((block.protocol.clone(), block.target_type.clone()), block);
        Ok(())
    }

    /// Deterministically resolves `receiver_type.method_name` across all registered
    /// protocol implementations. Rejects ambiguous calls when two or more protocols
    /// provide the same method for `receiver_type`.
    pub fn resolve_method(
        &self,
        receiver_type: &str,
        method_name: &str,
    ) -> Result<ResolvedMethod, CoherenceError> {
        let normalized_receiver = normalize_type_str(receiver_type);
        let receiver_term = parse_type_term(&normalized_receiver);
        let mut matches: Vec<ResolvedMethod> = Vec::new();

        for ((proto_name, _), block) in &self.impls {
            let Some(proto_def) = self.protocols.get(proto_name) else {
                continue;
            };
            let Some(param_sig) = proto_def.methods.get(method_name) else {
                continue;
            };
            let pattern_term = parse_type_term(&block.target_type);
            let Some(bindings) = match_type_pattern(&pattern_term, &receiver_term) else {
                continue;
            };
            let raw_body = block
                .method_bodies
                .get(method_name)
                .cloned()
                .unwrap_or_default();
            let substituted_params = param_sig
                .iter()
                .map(|p| substitute_type_params(p, &bindings))
                .collect();
            let substituted_body = substitute_type_params(&raw_body, &bindings);
            let mangled_symbol =
                mangle_method_symbol(&normalized_receiver, proto_name, method_name);

            matches.push(ResolvedMethod {
                protocol: proto_name.clone(),
                target_type: normalized_receiver.clone(),
                method_name: method_name.to_string(),
                param_types: substituted_params,
                body: substituted_body,
                mangled_symbol,
            });
        }

        match matches.len() {
            0 => Err(CoherenceError::UnknownMethod {
                receiver_type: normalized_receiver,
                method_name: method_name.to_string(),
            }),
            1 => Ok(matches.remove(0)),
            _ => {
                let candidate_protocols = matches.into_iter().map(|m| m.protocol).collect();
                Err(CoherenceError::AmbiguousMethodCall {
                    receiver_type: normalized_receiver,
                    method_name: method_name.to_string(),
                    candidate_protocols,
                })
            }
        }
    }

    /// Explicitly resolves `<receiver_type as protocol>::method_name` to disambiguate
    /// overlapping method names from distinct protocols.
    pub fn resolve_qualified_method(
        &self,
        protocol: &str,
        receiver_type: &str,
        method_name: &str,
    ) -> Result<ResolvedMethod, CoherenceError> {
        let proto_def =
            self.protocols
                .get(protocol)
                .ok_or_else(|| CoherenceError::UnknownProtocol {
                    protocol: protocol.to_string(),
                })?;
        let param_sig =
            proto_def
                .methods
                .get(method_name)
                .ok_or_else(|| CoherenceError::UnknownMethod {
                    receiver_type: normalize_type_str(receiver_type),
                    method_name: method_name.to_string(),
                })?;

        let normalized_receiver = normalize_type_str(receiver_type);
        let receiver_term = parse_type_term(&normalized_receiver);

        for ((proto_name, _), block) in &self.impls {
            if proto_name != protocol {
                continue;
            }
            let pattern_term = parse_type_term(&block.target_type);
            if let Some(bindings) = match_type_pattern(&pattern_term, &receiver_term) {
                let raw_body = block
                    .method_bodies
                    .get(method_name)
                    .cloned()
                    .unwrap_or_default();
                return Ok(ResolvedMethod {
                    protocol: protocol.to_string(),
                    target_type: normalized_receiver.clone(),
                    method_name: method_name.to_string(),
                    param_types: param_sig
                        .iter()
                        .map(|p| substitute_type_params(p, &bindings))
                        .collect(),
                    body: substitute_type_params(&raw_body, &bindings),
                    mangled_symbol: mangle_method_symbol(
                        &normalized_receiver,
                        protocol,
                        method_name,
                    ),
                });
            }
        }

        Err(CoherenceError::UnknownMethod {
            receiver_type: normalized_receiver,
            method_name: method_name.to_string(),
        })
    }

    /// Registers a generic struct or function template for whole-program monomorphization.
    pub fn register_generic_template(&mut self, template: GenericTemplate) {
        let name = template.name.clone();
        if template.kind == GenericKind::Struct {
            self.type_owners
                .entry(name.clone())
                .or_insert_with(|| self.default_crate.clone());
        }
        self.templates.insert(name, template);
    }

    /// Convenience helper for registering a generic `struct` template.
    pub fn register_generic_struct(
        &mut self,
        name: impl Into<String>,
        type_params: Vec<String>,
        fields: BTreeMap<String, String>,
        methods: BTreeMap<String, GenericMethodDef>,
        recursive_calls: Vec<GenericCallEdge>,
    ) {
        self.register_generic_template(GenericTemplate {
            name: name.into(),
            kind: GenericKind::Struct,
            type_params,
            fields,
            methods,
            fn_params: Vec::new(),
            fn_return_type: String::new(),
            fn_body: String::new(),
            recursive_calls,
        });
    }

    /// Convenience helper for registering a generic `fn` template.
    pub fn register_generic_function(
        &mut self,
        name: impl Into<String>,
        type_params: Vec<String>,
        fn_params: Vec<(String, String)>,
        fn_return_type: impl Into<String>,
        fn_body: impl Into<String>,
        recursive_calls: Vec<GenericCallEdge>,
    ) {
        self.register_generic_template(GenericTemplate {
            name: name.into(),
            kind: GenericKind::Function,
            type_params,
            fields: BTreeMap::new(),
            methods: BTreeMap::new(),
            fn_params,
            fn_return_type: fn_return_type.into(),
            fn_body: fn_body.into(),
            recursive_calls,
        });
    }

    /// Runs static polymorphic recursion analysis across all registered generic templates.
    /// Rejects any cyclic parameter flow where a type parameter is wrapped inside a
    /// type constructor (strictly positive weight cycle in the parameter flow graph).
    pub fn check_poly_recursion_all(&self) -> Result<(), CoherenceError> {
        for name in self.templates.keys() {
            self.check_poly_recursion_for(name)?;
        }
        Ok(())
    }

    /// Monomorphizes a single generic struct or function with concrete `type_args`
    /// (plus all transitive generic callees) into deterministic mangled zero-overhead
    /// Rust code, rejecting any polymorphic recursion cycle.
    pub fn monomorphize(
        &mut self,
        generic_name: &str,
        type_args: &[String],
    ) -> Result<MonoInstance, CoherenceError> {
        let normalized_args: Vec<String> =
            type_args.iter().map(|a| normalize_type_str(a)).collect();
        let mut active_stack: Vec<(String, Vec<String>)> = Vec::new();
        self.monomorphize_recursive(generic_name, &normalized_args, &mut active_stack)?;

        let key = (generic_name.to_string(), normalized_args);
        self.mono_cache
            .get(&key)
            .cloned()
            .ok_or_else(|| CoherenceError::UnknownGeneric {
                generic_name: generic_name.to_string(),
            })
    }

    /// Whole-program monomorphization from a set of root instantiations
    /// (e.g., `[("Vault", vec!["i128"]), ("Ledger", vec!["u64"])]`).
    /// Returns all materialized [`MonoInstance`]s in deterministic sorted order.
    pub fn monomorphize_program(
        &mut self,
        roots: &[(String, Vec<String>)],
    ) -> Result<Vec<MonoInstance>, CoherenceError> {
        self.check_poly_recursion_all()?;
        for (name, args) in roots {
            let _ = self.monomorphize(name, args)?;
        }
        Ok(self.mono_cache.values().cloned().collect())
    }

    fn resolve_type_owner(&self, normalized_target: &str) -> String {
        let term = parse_type_term(normalized_target);
        match term {
            TypeTerm::Var(_) => "uncovered_type_param".to_string(),
            TypeTerm::App { name, .. } => {
                if let Some(owner) = self.type_owners.get(&name) {
                    return owner.clone();
                }
                if let Some((prefix, _)) = name.split_once("::") {
                    return prefix.to_string();
                }
                if is_builtin_primitive(&name) {
                    return "std".to_string();
                }
                "external".to_string()
            }
        }
    }

    fn monomorphize_recursive(
        &mut self,
        generic_name: &str,
        type_args: &[String],
        active_stack: &mut Vec<(String, Vec<String>)>,
    ) -> Result<(), CoherenceError> {
        let key = (generic_name.to_string(), type_args.to_vec());
        if self.mono_cache.contains_key(&key) {
            return Ok(());
        }

        // 1. Static polymorphic recursion check on the parameter flow graph.
        self.check_poly_recursion_for(generic_name)?;

        let template = self
            .templates
            .get(generic_name)
            .ok_or_else(|| CoherenceError::UnknownGeneric {
                generic_name: generic_name.to_string(),
            })?
            .clone();

        if template.type_params.len() != type_args.len() {
            return Err(CoherenceError::ArityMismatch {
                generic_name: generic_name.to_string(),
                expected: template.type_params.len(),
                found: type_args.len(),
            });
        }

        // 2. Monomorphic recursion check: exact `(generic_name, type_args)` already on stack
        //    is finite and valid (e.g., `Node<i128>` -> `Node<i128>`).
        if active_stack
            .iter()
            .any(|(n, a)| n == generic_name && a == type_args)
        {
            return Ok(());
        }

        // 3. Dynamic polymorphic recursion & circuit breaker guard.
        let current_size: usize = type_args
            .iter()
            .map(|a| type_term_size(&parse_type_term(a)))
            .sum();
        if let Some(pos) = active_stack.iter().position(|(n, _)| n == generic_name) {
            let prev_size: usize = active_stack[pos]
                .1
                .iter()
                .map(|a| type_term_size(&parse_type_term(a)))
                .sum();
            if current_size > prev_size {
                let mut cycle_path: Vec<String> = active_stack[pos..]
                    .iter()
                    .map(|(n, a)| format_instantiation(n, a))
                    .collect();
                cycle_path.push(format_instantiation(generic_name, type_args));
                return Err(CoherenceError::PolyRecursionCycle {
                    generic_name: generic_name.to_string(),
                    cycle_path,
                });
            }
        }

        if active_stack.len() >= MAX_MONO_DEPTH {
            let mut cycle_path: Vec<String> = active_stack
                .iter()
                .map(|(n, a)| format_instantiation(n, a))
                .collect();
            cycle_path.push(format_instantiation(generic_name, type_args));
            return Err(CoherenceError::PolyRecursionCycle {
                generic_name: generic_name.to_string(),
                cycle_path,
            });
        }

        active_stack.push((generic_name.to_string(), type_args.to_vec()));

        let mut bindings: BTreeMap<String, String> = BTreeMap::new();
        for (param, arg) in template.type_params.iter().zip(type_args.iter()) {
            bindings.insert(param.clone(), arg.clone());
        }

        // 4. Transitively monomorphize outgoing generic call/field edges.
        for edge in &template.recursive_calls {
            let concrete_callee_args: Vec<String> = edge
                .type_arg_exprs
                .iter()
                .map(|expr| normalize_type_str(&substitute_type_params(expr, &bindings)))
                .collect();
            if let Err(err) =
                self.monomorphize_recursive(&edge.callee, &concrete_callee_args, active_stack)
            {
                active_stack.pop();
                return Err(err);
            }
        }

        active_stack.pop();

        // 5. Emit deterministic mangled zero-overhead Rust code.
        let mangled_name = mangle_generic_name(generic_name, type_args);
        let emitted_rust = match template.kind {
            GenericKind::Struct => {
                self.emit_struct_rust(&template, type_args, &bindings, &mangled_name)
            }
            GenericKind::Function => emit_function_rust(&template, &bindings, &mangled_name),
        };

        self.mono_cache.insert(
            key,
            MonoInstance {
                generic_name: generic_name.to_string(),
                type_args: type_args.to_vec(),
                mangled_name,
                emitted_rust,
            },
        );
        Ok(())
    }

    fn emit_struct_rust(
        &self,
        template: &GenericTemplate,
        type_args: &[String],
        bindings: &BTreeMap<String, String>,
        mangled_name: &str,
    ) -> String {
        let mut out = String::new();
        out.push_str("#[derive(Debug, Clone, PartialEq, Eq)]\n");
        out.push_str(&format!("pub struct {mangled_name} {{\n"));
        for (field_name, field_ty) in &template.fields {
            let concrete_ty = substitute_type_params(field_ty, bindings);
            out.push_str(&format!("    pub {field_name}: {concrete_ty},\n"));
        }
        out.push_str("}\n");

        // Collect inherent methods from template + matching protocol impl methods.
        let concrete_receiver = format_instantiation(&template.name, type_args);
        let receiver_term = parse_type_term(&concrete_receiver);

        let mut proto_methods: BTreeMap<String, (Vec<String>, String)> = BTreeMap::new();
        for ((proto_name, _), block) in &self.impls {
            let Some(proto_def) = self.protocols.get(proto_name) else {
                continue;
            };
            let pattern_term = parse_type_term(&block.target_type);
            let Some(proto_bindings) = match_type_pattern(&pattern_term, &receiver_term) else {
                continue;
            };
            for (method_name, param_sig) in &proto_def.methods {
                let raw_body = block
                    .method_bodies
                    .get(method_name)
                    .cloned()
                    .unwrap_or_default();
                let concrete_params: Vec<String> = param_sig
                    .iter()
                    .map(|p| substitute_type_params(p, &proto_bindings))
                    .collect();
                let concrete_body = substitute_type_params(&raw_body, &proto_bindings);
                let lowered_name = format!("{}_{}", sanitize_ident(proto_name), method_name);
                proto_methods.insert(lowered_name, (concrete_params, concrete_body));
            }
        }

        if !template.methods.is_empty() || !proto_methods.is_empty() {
            out.push_str(&format!("\nimpl {mangled_name} {{\n"));
            for (method_name, method_def) in &template.methods {
                let params_str: Vec<String> = method_def
                    .params
                    .iter()
                    .map(|(pname, pty)| {
                        if pname == "self" || pname == "&self" || pname == "&mut self" {
                            pname.clone()
                        } else {
                            let concrete_ty = substitute_type_params(pty, bindings);
                            format!("{pname}: {concrete_ty}")
                        }
                    })
                    .collect();
                let ret_ty = substitute_type_params(&method_def.return_type, bindings);
                let body = substitute_type_params(&method_def.body, bindings);
                if ret_ty.is_empty() || ret_ty == "()" {
                    out.push_str(&format!(
                        "    #[inline]\n    pub fn {method_name}({}) {{\n        {body}\n    }}\n",
                        params_str.join(", ")
                    ));
                } else {
                    out.push_str(&format!(
                        "    #[inline]\n    pub fn {method_name}({}) -> {ret_ty} {{\n        {body}\n    }}\n",
                        params_str.join(", ")
                    ));
                }
            }

            for (lowered_name, (param_types, body)) in &proto_methods {
                let mut params_str = vec!["&self".to_string()];
                for (idx, pty) in param_types.iter().enumerate() {
                    params_str.push(format!("arg{idx}: {pty}"));
                }
                out.push_str(&format!(
                    "    #[inline]\n    pub fn {lowered_name}({}) {{\n        {body}\n    }}\n",
                    params_str.join(", ")
                ));
            }
            out.push_str("}\n");
        }

        out
    }

    /// Static polymorphic recursion detector using a weighted Parameter Flow Graph `G_param`.
    /// Nodes are `(generic_name, param_index)`.
    /// Edge weights: `0` when parameter `p_i` flows unchanged (`tau_j == p_i`),
    /// or `+1` when parameter `p_i` is strictly wrapped in a constructor (`tau_j == C<...p_i...>`).
    /// Any reachable cycle with strictly positive total weight is rejected as `PolyRecursionCycle`.
    fn check_poly_recursion_for(&self, start_name: &str) -> Result<(), CoherenceError> {
        let Some(start_tpl) = self.templates.get(start_name) else {
            return Ok(());
        };

        // Build adjacency list over reachable templates from `start_name`.
        let mut reachable: BTreeSet<String> = BTreeSet::new();
        let mut queue: Vec<String> = vec![start_tpl.name.clone()];
        while let Some(curr) = queue.pop() {
            if !reachable.insert(curr.clone()) {
                continue;
            }
            if let Some(tpl) = self.templates.get(&curr) {
                for edge in &tpl.recursive_calls {
                    if !reachable.contains(&edge.callee)
                        && self.templates.contains_key(&edge.callee)
                    {
                        queue.push(edge.callee.clone());
                    }
                }
            }
        }

        // Build parameter-flow edges: (src_fn, src_idx) -> Vec<(dst_fn, dst_idx, weight)>
        let mut param_edges: BTreeMap<(String, usize), Vec<(String, usize, i32)>> = BTreeMap::new();
        for fn_name in &reachable {
            let Some(tpl) = self.templates.get(fn_name) else {
                continue;
            };
            for call in &tpl.recursive_calls {
                if !reachable.contains(&call.callee) {
                    continue;
                }
                for (dst_idx, arg_expr) in call.type_arg_exprs.iter().enumerate() {
                    let arg_term = parse_type_term(&normalize_type_str(arg_expr));
                    for (src_idx, param_name) in tpl.type_params.iter().enumerate() {
                        if let Some(weight) = param_flow_weight(param_name, &arg_term) {
                            param_edges
                                .entry((fn_name.clone(), src_idx))
                                .or_default()
                                .push((call.callee.clone(), dst_idx, weight));
                        }
                    }
                }
            }
        }

        // For each node `(fn_name, param_idx)`, DFS for a cycle back to itself with total weight > 0.
        let all_nodes: Vec<(String, usize)> = param_edges.keys().cloned().collect();
        for origin in all_nodes {
            let mut visited: BTreeSet<(String, usize)> = BTreeSet::new();
            let mut path: Vec<String> = vec![origin.0.clone()];
            if let Some(cycle_path) =
                dfs_positive_cycle(&origin, &origin, 0, &param_edges, &mut visited, &mut path)
            {
                return Err(CoherenceError::PolyRecursionCycle {
                    generic_name: start_name.to_string(),
                    cycle_path,
                });
            }
        }

        Ok(())
    }
}

fn emit_function_rust(
    template: &GenericTemplate,
    bindings: &BTreeMap<String, String>,
    mangled_name: &str,
) -> String {
    let params_str: Vec<String> = template
        .fn_params
        .iter()
        .map(|(pname, pty)| {
            let concrete_ty = substitute_type_params(pty, bindings);
            format!("{pname}: {concrete_ty}")
        })
        .collect();
    let ret_ty = substitute_type_params(&template.fn_return_type, bindings);
    let body = substitute_type_params(&template.fn_body, bindings);

    if ret_ty.is_empty() || ret_ty == "()" {
        format!(
            "#[inline]\npub fn {mangled_name}({}) {{\n    {body}\n}}\n",
            params_str.join(", ")
        )
    } else {
        format!(
            "#[inline]\npub fn {mangled_name}({}) -> {ret_ty} {{\n    {body}\n}}\n",
            params_str.join(", ")
        )
    }
}

fn dfs_positive_cycle(
    origin: &(String, usize),
    current: &(String, usize),
    acc_weight: i32,
    edges: &BTreeMap<(String, usize), Vec<(String, usize, i32)>>,
    visited: &mut BTreeSet<(String, usize)>,
    path: &mut Vec<String>,
) -> Option<Vec<String>> {
    let neighbors = edges.get(current)?;
    for (next_fn, next_idx, weight) in neighbors {
        let next_node = (next_fn.clone(), *next_idx);
        let next_weight = acc_weight + *weight;
        if &next_node == origin {
            if next_weight > 0 {
                let mut cycle = path.clone();
                cycle.push(next_fn.clone());
                return Some(cycle);
            }
            continue;
        }
        if visited.insert(next_node.clone()) {
            path.push(next_fn.clone());
            if let Some(found) =
                dfs_positive_cycle(origin, &next_node, next_weight, edges, visited, path)
            {
                return Some(found);
            }
            path.pop();
            visited.remove(&next_node);
        }
    }
    None
}

/// Computes the parameter flow edge weight from `param_name` into `arg_term`:
///
///   `Some(0)` if `arg_term` is identically `Var(param_name)`
///
///   `Some(1)` if `param_name` appears strictly inside a type constructor `App { .. }`
///
///   `None` if `param_name` does not occur in `arg_term`.
fn param_flow_weight(param_name: &str, arg_term: &TypeTerm) -> Option<i32> {
    match arg_term {
        TypeTerm::Var(v) => {
            if v == param_name {
                Some(0)
            } else {
                None
            }
        }
        TypeTerm::App { name, args } => {
            if name == param_name && args.is_empty() {
                return Some(0);
            }
            if args.iter().any(|a| term_contains_ident(a, param_name)) {
                Some(1)
            } else {
                None
            }
        }
    }
}

fn term_contains_ident(term: &TypeTerm, ident: &str) -> bool {
    match term {
        TypeTerm::Var(v) => v == ident,
        TypeTerm::App { name, args } => {
            name == ident || args.iter().any(|a| term_contains_ident(a, ident))
        }
    }
}

/// Deterministically mangles a generic name and its concrete type arguments
/// into a valid, collision-free Rust identifier.
pub fn mangle_generic_name(generic_name: &str, type_args: &[String]) -> String {
    let base = sanitize_ident(generic_name);
    if type_args.is_empty() {
        return format!("gift_mono__{base}");
    }
    let args_part: Vec<String> = type_args
        .iter()
        .map(|arg| sanitize_type_arg(&normalize_type_str(arg)))
        .collect();
    format!("gift_mono__{base}__{}", args_part.join("__"))
}

/// Deterministically mangles a resolved protocol method symbol.
pub fn mangle_method_symbol(receiver_type: &str, protocol: &str, method_name: &str) -> String {
    format!(
        "gift_call__{}__{}__{}",
        sanitize_type_arg(&normalize_type_str(receiver_type)),
        sanitize_ident(protocol),
        sanitize_ident(method_name)
    )
}

fn format_instantiation(name: &str, args: &[String]) -> String {
    if args.is_empty() {
        name.to_string()
    } else {
        format!("{name}<{}>", args.join(", "))
    }
}

fn sanitize_ident(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' {
            out.push(ch);
        } else {
            out.push('_');
        }
    }
    out
}

fn sanitize_type_arg(input: &str) -> String {
    let mut out = String::with_capacity(input.len() + 8);
    let mut chars = input.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '<' => out.push_str("_L_"),
            '>' => out.push_str("_R_"),
            ',' => out.push_str("_C_"),
            '&' => out.push_str("_Ref_"),
            '[' => out.push_str("_ArrL_"),
            ']' => out.push_str("_ArrR_"),
            '(' => out.push_str("_TupL_"),
            ')' => out.push_str("_TupR_"),
            ':' => {
                if chars.peek() == Some(&':') {
                    chars.next();
                    out.push_str("_P_");
                } else {
                    out.push('_');
                }
            }
            c if c.is_ascii_alphanumeric() || c == '_' => out.push(c),
            c if c.is_ascii_whitespace() => {}
            _ => out.push('_'),
        }
    }
    if out.is_empty() {
        "unit".to_string()
    } else {
        out
    }
}

fn normalize_type_str(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut prev_comma = false;
    for ch in input.chars() {
        if ch.is_ascii_whitespace() {
            continue;
        }
        if prev_comma {
            out.push(' ');
            prev_comma = false;
        }
        out.push(ch);
        if ch == ',' {
            prev_comma = true;
        }
    }
    out
}

fn is_builtin_primitive(name: &str) -> bool {
    matches!(
        name,
        "i8" | "i16"
            | "i32"
            | "i64"
            | "i128"
            | "isize"
            | "u8"
            | "u16"
            | "u32"
            | "u64"
            | "u128"
            | "usize"
            | "f32"
            | "f64"
            | "bool"
            | "char"
            | "str"
            | "String"
            | "Option"
            | "Result"
            | "Vec"
            | "Box"
            | "()"
    )
}

/// Token-safe identifier substitution (preserves string literals and larger identifiers).
pub fn substitute_type_params(input: &str, bindings: &BTreeMap<String, String>) -> String {
    if bindings.is_empty() {
        return input.to_string();
    }
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '"' {
            out.push(ch);
            let mut escaped = false;
            for lit_ch in chars.by_ref() {
                out.push(lit_ch);
                if escaped {
                    escaped = false;
                } else if lit_ch == '\\' {
                    escaped = true;
                } else if lit_ch == '"' {
                    break;
                }
            }
            continue;
        }
        if ch.is_ascii_alphabetic() || ch == '_' {
            let mut ident = String::new();
            ident.push(ch);
            while let Some(&next_ch) = chars.peek() {
                if next_ch.is_ascii_alphanumeric() || next_ch == '_' {
                    ident.push(next_ch);
                    chars.next();
                } else {
                    break;
                }
            }
            if let Some(replacement) = bindings.get(&ident) {
                out.push_str(replacement);
            } else {
                out.push_str(&ident);
            }
        } else {
            out.push(ch);
        }
    }
    out
}

// ---------------------------------------------------------------------------
// First-order Type Term AST, Parsing, Matching, and Robinson Unification
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
enum TypeTerm {
    Var(String),
    App { name: String, args: Vec<TypeTerm> },
}

fn is_type_var_name(name: &str) -> bool {
    let bytes = name.as_bytes();
    if name == "_" {
        return true;
    }
    if bytes.len() == 1 && bytes[0].is_ascii_uppercase() {
        return true;
    }
    if bytes.len() == 2 && bytes[0].is_ascii_uppercase() && bytes[1].is_ascii_digit() {
        return true;
    }
    false
}

fn parse_type_term(input: &str) -> TypeTerm {
    let trimmed = input.trim();
    if trimmed.ends_with('>')
        && let Some(lt_idx) = trimmed.find('<')
    {
        let head = trimmed[..lt_idx].trim().to_string();
        let inner = &trimmed[lt_idx + 1..trimmed.len() - 1];
        let args = split_top_level_args(inner)
            .into_iter()
            .filter(|s| !s.is_empty())
            .map(|s| parse_type_term(&s))
            .collect();
        return TypeTerm::App { name: head, args };
    }
    if is_type_var_name(trimmed) {
        TypeTerm::Var(trimmed.to_string())
    } else {
        TypeTerm::App {
            name: trimmed.to_string(),
            args: Vec::new(),
        }
    }
}

fn split_top_level_args(input: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut current = String::new();
    let mut depth: usize = 0;
    for ch in input.chars() {
        match ch {
            '<' | '(' | '[' => {
                depth += 1;
                current.push(ch);
            }
            '>' | ')' | ']' => {
                depth = depth.saturating_sub(1);
                current.push(ch);
            }
            ',' if depth == 0 => {
                parts.push(current.trim().to_string());
                current.clear();
            }
            _ => current.push(ch),
        }
    }
    if !current.trim().is_empty() {
        parts.push(current.trim().to_string());
    }
    parts
}

fn type_term_size(term: &TypeTerm) -> usize {
    match term {
        TypeTerm::Var(_) => 1,
        TypeTerm::App { args, .. } => 1 + args.iter().map(type_term_size).sum::<usize>(),
    }
}

fn format_type_term(term: &TypeTerm) -> String {
    match term {
        TypeTerm::Var(v) => v.clone(),
        TypeTerm::App { name, args } => {
            if args.is_empty() {
                name.clone()
            } else {
                let rendered: Vec<String> = args.iter().map(format_type_term).collect();
                format!("{name}<{}>", rendered.join(", "))
            }
        }
    }
}

fn rename_vars(term: &TypeTerm, prefix: &str) -> TypeTerm {
    match term {
        TypeTerm::Var(v) => TypeTerm::Var(format!("{prefix}::{v}")),
        TypeTerm::App { name, args } => TypeTerm::App {
            name: name.clone(),
            args: args.iter().map(|a| rename_vars(a, prefix)).collect(),
        },
    }
}

fn apply_subst(term: &TypeTerm, subst: &BTreeMap<String, TypeTerm>) -> TypeTerm {
    match term {
        TypeTerm::Var(v) => match subst.get(v) {
            Some(bound) => apply_subst(bound, subst),
            None => TypeTerm::Var(v.clone()),
        },
        TypeTerm::App { name, args } => TypeTerm::App {
            name: name.clone(),
            args: args.iter().map(|a| apply_subst(a, subst)).collect(),
        },
    }
}

fn occurs_in(var: &str, term: &TypeTerm, subst: &BTreeMap<String, TypeTerm>) -> bool {
    match apply_subst(term, subst) {
        TypeTerm::Var(v) => v == var,
        TypeTerm::App { args, .. } => args.iter().any(|a| occurs_in(var, a, subst)),
    }
}

fn unify_terms(lhs: &TypeTerm, rhs: &TypeTerm, subst: &mut BTreeMap<String, TypeTerm>) -> bool {
    let a = apply_subst(lhs, subst);
    let b = apply_subst(rhs, subst);
    match (a, b) {
        (TypeTerm::Var(v1), TypeTerm::Var(v2)) if v1 == v2 => true,
        (TypeTerm::Var(v), other) | (other, TypeTerm::Var(v)) => {
            if occurs_in(&v, &other, subst) {
                false
            } else {
                subst.insert(v, other);
                true
            }
        }
        (TypeTerm::App { name: n1, args: a1 }, TypeTerm::App { name: n2, args: a2 }) => {
            if n1 != n2 || a1.len() != a2.len() {
                return false;
            }
            a1.iter()
                .zip(a2.iter())
                .all(|(x, y)| unify_terms(x, y, subst))
        }
    }
}

/// Returns `true` iff two impl target type terms can unify (indicating overlap).
fn terms_overlap(a: &TypeTerm, b: &TypeTerm) -> bool {
    let left = rename_vars(a, "L");
    let right = rename_vars(b, "R");
    let mut subst = BTreeMap::new();
    unify_terms(&left, &right, &mut subst)
}

/// One-way pattern match from an impl target pattern (e.g. `Vault<T>`) against
/// a concrete receiver type (e.g. `Vault<i128>`), returning type-var bindings.
fn match_type_pattern(pattern: &TypeTerm, concrete: &TypeTerm) -> Option<BTreeMap<String, String>> {
    let mut bindings = BTreeMap::new();
    if match_pattern_inner(pattern, concrete, &mut bindings) {
        Some(bindings)
    } else {
        None
    }
}

fn match_pattern_inner(
    pattern: &TypeTerm,
    concrete: &TypeTerm,
    bindings: &mut BTreeMap<String, String>,
) -> bool {
    match (pattern, concrete) {
        (TypeTerm::Var(v), target) => {
            let rendered = format_type_term(target);
            if v == "_" {
                return true;
            }
            if let Some(existing) = bindings.get(v) {
                existing == &rendered
            } else {
                bindings.insert(v.clone(), rendered);
                true
            }
        }
        (TypeTerm::App { name: pn, args: pa }, TypeTerm::App { name: cn, args: ca }) => {
            if pn != cn || pa.len() != ca.len() {
                return false;
            }
            pa.iter()
                .zip(ca.iter())
                .all(|(p, c)| match_pattern_inner(p, c, bindings))
        }
        (TypeTerm::App { .. }, TypeTerm::Var(_)) => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_protocol(name: &str, methods: &[(&str, &[&str])]) -> ProtocolDef {
        let mut map = BTreeMap::new();
        for (mname, params) in methods {
            map.insert(
                (*mname).to_string(),
                params.iter().map(|p| (*p).to_string()).collect(),
            );
        }
        ProtocolDef {
            name: name.to_string(),
            methods: map,
        }
    }

    fn make_impl(
        protocol: &str,
        target_type: &str,
        crate_owner: &str,
        bodies: &[(&str, &str)],
    ) -> ImplBlock {
        let mut method_bodies = BTreeMap::new();
        for (mname, body) in bodies {
            method_bodies.insert((*mname).to_string(), (*body).to_string());
        }
        ImplBlock {
            protocol: protocol.to_string(),
            target_type: target_type.to_string(),
            crate_owner: crate_owner.to_string(),
            method_bodies,
        }
    }

    #[test]
    fn coherence_accepts_local_protocol_and_local_type() {
        let mut reg = ProtocolRegistry::new("fin_core");
        reg.register_protocol_in_crate(
            make_protocol("Auditable", &[("checksum", &[]), ("tag", &["u64"])]),
            "fin_core",
        );
        reg.register_type_owner("Vault", "fin_core");

        let impl_block = make_impl(
            "Auditable",
            "Vault<i128>",
            "fin_core",
            &[("checksum", "self.balance"), ("tag", "arg0")],
        );
        assert!(reg.register_impl(impl_block).is_ok());
    }

    #[test]
    fn coherence_rejects_missing_protocol_method() {
        let mut reg = ProtocolRegistry::new("fin_core");
        reg.register_protocol(make_protocol(
            "Settlement",
            &[("commit", &["i128"]), ("rollback", &[])],
        ));
        reg.register_type_owner("Ledger", "fin_core");

        let incomplete = make_impl(
            "Settlement",
            "Ledger<u64>",
            "fin_core",
            &[("commit", "arg0")],
        );
        let err = reg.register_impl(incomplete).unwrap_err();
        assert_eq!(
            err,
            CoherenceError::MissingProtocolMethod {
                protocol: "Settlement".to_string(),
                target_type: "Ledger<u64>".to_string(),
                missing_methods: vec!["rollback".to_string()],
            }
        );
    }

    #[test]
    fn coherence_rejects_duplicate_and_overlapping_impls() {
        let mut reg = ProtocolRegistry::new("fin_core");
        reg.register_protocol(make_protocol("Serializable", &[("encode", &[])]));
        reg.register_type_owner("Vault", "fin_core");

        // Register generic impl `Vault<T>`.
        let generic_impl = make_impl("Serializable", "Vault<T>", "fin_core", &[("encode", "0")]);
        assert!(reg.register_impl(generic_impl).is_ok());

        // Overlapping specialized impl `Vault<i128>` must be rejected.
        let overlap = make_impl(
            "Serializable",
            "Vault<i128>",
            "fin_core",
            &[("encode", "1")],
        );
        let err = reg.register_impl(overlap).unwrap_err();
        assert!(matches!(
            err,
            CoherenceError::DuplicateImpl {
                ref protocol,
                ref target_type,
                ref existing_target,
                ..
            } if protocol == "Serializable"
                && target_type == "Vault<i128>"
                && existing_target == "Vault<T>"
        ));
    }

    #[test]
    fn coherence_rejects_orphan_impl_for_foreign_protocol_and_foreign_type() {
        let mut reg = ProtocolRegistry::new("app_crate");
        reg.register_protocol_in_crate(make_protocol("Display", &[("fmt", &[])]), "std");
        reg.register_type_owner("RemoteLedger", "dep_crate");

        // Neither `Display` (std) nor `RemoteLedger` (dep_crate) is owned by `app_crate`.
        let orphan = make_impl("Display", "RemoteLedger", "app_crate", &[("fmt", "\"x\"")]);
        let err = reg.register_impl(orphan).unwrap_err();
        assert_eq!(
            err,
            CoherenceError::OrphanImpl {
                protocol: "Display".to_string(),
                target_type: "RemoteLedger".to_string(),
                impl_crate: "app_crate".to_string(),
                protocol_crate: "std".to_string(),
                type_crate: "dep_crate".to_string(),
            }
        );

        // Implementing foreign `Display` for a local type `LocalVault` is legal.
        reg.register_type_owner("LocalVault", "app_crate");
        let valid = make_impl("Display", "LocalVault", "app_crate", &[("fmt", "\"ok\"")]);
        assert!(reg.register_impl(valid).is_ok());

        // Blanket impl of foreign protocol for uncovered `T` is rejected as orphan.
        let blanket_orphan = make_impl("Display", "T", "app_crate", &[("fmt", "\"bad\"")]);
        assert!(matches!(
            reg.register_impl(blanket_orphan),
            Err(CoherenceError::OrphanImpl { .. })
        ));
    }

    #[test]
    fn deterministic_method_resolution_and_ambiguity_rejection() {
        let mut reg = ProtocolRegistry::new("fin_core");
        reg.register_protocol(make_protocol("FormatterA", &[("render", &["T"])]));
        reg.register_protocol(make_protocol("FormatterB", &[("render", &["T"])]));
        reg.register_protocol(make_protocol("BalanceOps", &[("net_worth", &[])]));
        reg.register_type_owner("Vault", "fin_core");

        reg.register_impl(make_impl(
            "BalanceOps",
            "Vault<T>",
            "fin_core",
            &[("net_worth", "self.balance")],
        ))
        .unwrap();

        let resolved = reg.resolve_method("Vault<i128>", "net_worth").unwrap();
        assert_eq!(resolved.protocol, "BalanceOps");
        assert_eq!(resolved.target_type, "Vault<i128>");
        assert_eq!(resolved.body, "self.balance");
        assert_eq!(
            resolved.mangled_symbol,
            "gift_call__Vault_L_i128_R___BalanceOps__net_worth"
        );

        // Register two protocols with the same method name `render` on `Vault<i128>`.
        reg.register_impl(make_impl(
            "FormatterB",
            "Vault<i128>",
            "fin_core",
            &[("render", "arg0 + 2")],
        ))
        .unwrap();
        reg.register_impl(make_impl(
            "FormatterA",
            "Vault<i128>",
            "fin_core",
            &[("render", "arg0 + 1")],
        ))
        .unwrap();

        // Ambiguous unqualified call must report candidates in deterministic sorted order.
        let err = reg.resolve_method("Vault<i128>", "render").unwrap_err();
        assert_eq!(
            err,
            CoherenceError::AmbiguousMethodCall {
                receiver_type: "Vault<i128>".to_string(),
                method_name: "render".to_string(),
                candidate_protocols: vec!["FormatterA".to_string(), "FormatterB".to_string()],
            }
        );

        // Qualified resolution disambiguates cleanly.
        let disambiguated = reg
            .resolve_qualified_method("FormatterA", "Vault<i128>", "render")
            .unwrap();
        assert_eq!(disambiguated.protocol, "FormatterA");
        assert_eq!(disambiguated.body, "arg0 + 1");
    }

    #[test]
    fn monomorphizes_vault_i128_and_ledger_u64_deterministically() {
        let mut reg = ProtocolRegistry::new("fin_core");

        let mut vault_fields = BTreeMap::new();
        vault_fields.insert("balance".to_string(), "T".to_string());
        let mut vault_methods = BTreeMap::new();
        vault_methods.insert(
            "deposit".to_string(),
            GenericMethodDef {
                params: vec![
                    ("&mut self".to_string(), String::new()),
                    ("amount".to_string(), "T".to_string()),
                ],
                return_type: "T".to_string(),
                body: "self.balance += amount; self.balance".to_string(),
            },
        );
        reg.register_generic_struct(
            "Vault",
            vec!["T".to_string()],
            vault_fields,
            vault_methods,
            Vec::new(),
        );

        let mut ledger_fields = BTreeMap::new();
        ledger_fields.insert("seq".to_string(), "S".to_string());
        ledger_fields.insert("total".to_string(), "S".to_string());
        let mut ledger_methods = BTreeMap::new();
        ledger_methods.insert(
            "record".to_string(),
            GenericMethodDef {
                params: vec![
                    ("&mut self".to_string(), String::new()),
                    ("delta".to_string(), "S".to_string()),
                ],
                return_type: "S".to_string(),
                body: "self.seq += 1; self.total += delta; self.total".to_string(),
            },
        );
        reg.register_generic_struct(
            "Ledger",
            vec!["S".to_string()],
            ledger_fields,
            ledger_methods,
            Vec::new(),
        );

        let instances = reg
            .monomorphize_program(&[
                ("Vault".to_string(), vec!["i128".to_string()]),
                ("Ledger".to_string(), vec!["u64".to_string()]),
                // Duplicate root should deduplicate cleanly.
                ("Vault".to_string(), vec!["i128".to_string()]),
            ])
            .unwrap();

        assert_eq!(instances.len(), 2);
        // BTreeMap ordering puts Ledger before Vault.
        assert_eq!(instances[0].generic_name, "Ledger");
        assert_eq!(instances[0].mangled_name, "gift_mono__Ledger__u64");
        assert!(
            instances[0]
                .emitted_rust
                .contains("pub struct gift_mono__Ledger__u64")
        );
        assert!(instances[0].emitted_rust.contains("pub seq: u64,"));
        assert!(
            instances[0]
                .emitted_rust
                .contains("pub fn record(&mut self, delta: u64) -> u64")
        );

        assert_eq!(instances[1].generic_name, "Vault");
        assert_eq!(instances[1].mangled_name, "gift_mono__Vault__i128");
        assert!(
            instances[1]
                .emitted_rust
                .contains("pub struct gift_mono__Vault__i128")
        );
        assert!(instances[1].emitted_rust.contains("pub balance: i128,"));
        assert!(
            instances[1]
                .emitted_rust
                .contains("pub fn deposit(&mut self, amount: i128) -> i128")
        );
    }

    #[test]
    fn rejects_direct_and_mutual_polymorphic_recursion_cycles() {
        let mut reg = ProtocolRegistry::new("fin_core");

        // Direct polymorphic recursion: `grow_forever<T>` calls `grow_forever<Option<T>>`.
        reg.register_generic_function(
            "grow_forever",
            vec!["T".to_string()],
            vec![("x".to_string(), "T".to_string())],
            "usize",
            "1",
            vec![GenericCallEdge {
                callee: "grow_forever".to_string(),
                type_arg_exprs: vec!["Option<T>".to_string()],
            }],
        );

        let direct_err = reg
            .monomorphize("grow_forever", &["i128".to_string()])
            .unwrap_err();
        assert!(matches!(
            direct_err,
            CoherenceError::PolyRecursionCycle {
                ref generic_name,
                ref cycle_path,
            } if generic_name == "grow_forever" && cycle_path.len() >= 2
        ));

        // Mutual polymorphic recursion: `ping<T>` -> `pong<Vec<T>>` -> `ping<T>`.
        let mut mutual_reg = ProtocolRegistry::new("fin_core");
        mutual_reg.register_generic_function(
            "ping",
            vec!["T".to_string()],
            vec![("v".to_string(), "T".to_string())],
            "u64",
            "0",
            vec![GenericCallEdge {
                callee: "pong".to_string(),
                type_arg_exprs: vec!["Vec<T>".to_string()],
            }],
        );
        mutual_reg.register_generic_function(
            "pong",
            vec!["U".to_string()],
            vec![("v".to_string(), "U".to_string())],
            "u64",
            "0",
            vec![GenericCallEdge {
                callee: "ping".to_string(),
                type_arg_exprs: vec!["U".to_string()],
            }],
        );

        let mutual_err = mutual_reg
            .monomorphize("ping", &["u64".to_string()])
            .unwrap_err();
        assert!(matches!(
            mutual_err,
            CoherenceError::PolyRecursionCycle {
                ref generic_name,
                ..
            } if generic_name == "ping"
        ));
    }

    #[test]
    fn allows_monomorphic_self_recursion_and_deduplicates() {
        let mut reg = ProtocolRegistry::new("fin_core");
        // Valid monomorphic recursion: `sum_chain<T>` calls `sum_chain<T>` with identical `T`.
        reg.register_generic_function(
            "sum_chain",
            vec!["T".to_string()],
            vec![("acc".to_string(), "T".to_string())],
            "T",
            "acc",
            vec![GenericCallEdge {
                callee: "sum_chain".to_string(),
                type_arg_exprs: vec!["T".to_string()],
            }],
        );

        let inst = reg
            .monomorphize("sum_chain", &["i128".to_string()])
            .unwrap();
        assert_eq!(inst.mangled_name, "gift_mono__sum_chain__i128");
        assert!(
            inst.emitted_rust
                .contains("pub fn gift_mono__sum_chain__i128(acc: i128) -> i128")
        );
    }

    #[test]
    fn token_safe_substitution_preserves_larger_identifiers_and_strings() {
        let mut bindings = BTreeMap::new();
        bindings.insert("T".to_string(), "i128".to_string());
        let src = "let Total: T = \"T stays literal\";";
        let out = substitute_type_params(src, &bindings);
        assert_eq!(out, "let Total: i128 = \"T stays literal\";");
    }
}
