//! Installed source-only Rust library Method. This consumes the original
//! Callable/session and captured Target/Profile; a report DTO cannot bind it.
use std::collections::{BTreeMap,BTreeSet,VecDeque};
use serde::Serialize;
use crate::{Artifact,binding::{Budget,DeclarationId,ExportHop,Resolution},body_analysis::{NormalResult,ValueRelation},
    callable_analysis::{CallableAnalysis,CallableIndex},captured_input::{BindingLocation,PreparationNeed},
    header_seeds::HeaderKind,model::{Diagnostic,fail},semantic_types::*,source::Node,
    signature_resolution::{SignatureResolution,SignatureState},type_constraints::{ConstraintMachine,ConstraintState,Relation}};
type Result<T> = std::result::Result<T,Diagnostic>;

#[derive(Debug,Serialize)]
pub struct RustMethodAddress {pub module_id:&'static str,pub export:&'static str,pub implementation_revision:String}
/// The constructor refers to this actual compiled export. Its descriptor is
/// source data, not an alternate route to construct a library binding.
pub struct RustLibraryMethod {_private:()}
pub fn rust_library_method()->RustLibraryMethod {RustLibraryMethod {_private:()}}
impl RustLibraryMethod {
    pub fn address(&self)->RustMethodAddress {RustMethodAddress {module_id:"gift:rust-source-library",export:"emit",implementation_revision:crate::grammar::rules_revision()}}
    pub fn generate(self,analysis:CallableAnalysis)->Result<RustGenerationSession> {emit(analysis)}
}
#[derive(Clone,Copy,Debug,PartialEq,Eq,Serialize)]
#[serde(rename_all="snake_case")]
pub enum RustGenerationState {Complete,Needs,Rejected}
#[derive(Clone,Copy,Debug,PartialEq,Eq,PartialOrd,Ord,Serialize, serde::Deserialize)]
#[serde(rename_all="snake_case")]
pub enum M0BoundaryCategory {UninterpretedDialect,OutsideM0Carrier,UnresolvedInput,SemanticRejection,ResourceLimit}
#[derive(Clone,Debug,PartialEq,Eq,Serialize)]
#[serde(tag="tag",rename_all="snake_case")]
pub enum M0BoundaryVerdict {
    Complete,
    Halted {categories:Vec<M0BoundaryCategory>,needs_count:usize,problems_count:usize},
}
/// Collapses fine-grained internal `Needs*` and problem diagnostics into the 5 closed M0 boundary categories.
pub fn classify_m0_boundary(code:&str)->M0BoundaryCategory {
    if code=="ResourceLimit" {return M0BoundaryCategory::ResourceLimit;}
    if code.contains("Professional")||code.contains("Dialect")||code.contains("NominalEffect")||code.contains("RootBindings") {
        return M0BoundaryCategory::UninterpretedDialect;
    }
    if code.contains("Target")||code.contains("Profile")||code.contains("ExportResolution")||code.contains("OutputRoot")||code.contains("ModuleTypeCheck")||code.contains("ModuleUse")||code.contains("Mapping") {
        return M0BoundaryCategory::UnresolvedInput;
    }
    if code.starts_with("Needs") {return M0BoundaryCategory::OutsideM0Carrier;}
    M0BoundaryCategory::SemanticRejection
}
#[derive(Debug,Serialize)]
pub struct RustTargetProvenance {
    pub target:String,pub binding:BindingLocation,pub profile_id:String,pub profile_revision:String,
    pub profile_source_revision:String,pub profile_locator:String,pub lock_locator:String,pub lock_revision:String,pub node_id:String,
}
#[derive(Debug,Serialize)]
pub struct RustToolchainRequirement {pub id:String,pub revision:String}
#[derive(Debug,Serialize)]
pub struct RustLibraryContext {
    pub crate_name:String,pub edition:String,pub std_profile:String,pub crate_shape:String,pub emit:String,
    pub toolchain_requirements:Vec<RustToolchainRequirement>,pub runtime_requirements:Vec<String>,pub evidence_obligations:Vec<String>,
}
#[derive(Debug,Serialize)]
pub struct RustSourceMapping {
    pub source_module:usize,pub declaration:usize,pub definition:String,pub source_pointer:String,
    pub source_revision:String,pub artifact:String,pub start_line:usize,pub end_line:usize,
}
#[derive(Debug,Serialize)]
pub struct RustExport {
    pub root_id:String,pub export:String,pub rust_name:String,pub root_module:usize,pub declaration:usize,pub route:Vec<ExportHop>,
}
#[derive(Debug,Serialize)]
pub struct RustDeclarationDependency {pub source_module:usize,pub declaration:usize,pub source_revision:String,pub callees:Vec<usize>}
#[derive(Debug,Serialize)]
pub struct RustGenerationResult {
    pub state:RustGenerationState,pub input_basis:String,pub method:RustMethodAddress,
    pub provenance:Option<RustTargetProvenance>,pub context:Option<RustLibraryContext>,pub members_complete:bool,
    pub artifacts:Vec<Artifact>,pub source_map:Vec<RustSourceMapping>,pub exports:Vec<RustExport>,
    pub dependencies:Vec<RustDeclarationDependency>,pub needs:Vec<PreparationNeed>,pub problems:Vec<PreparationNeed>,pub unrequested_checks:Vec<String>,
}
impl RustGenerationResult {
    pub fn m0_boundary_verdict(&self)->M0BoundaryVerdict {
        if self.state==RustGenerationState::Complete {return M0BoundaryVerdict::Complete;}
        let mut set=BTreeSet::new();
        for p in &self.problems {set.insert(if p.code=="ResourceLimit" {M0BoundaryCategory::ResourceLimit} else {M0BoundaryCategory::SemanticRejection});}
        for n in &self.needs {set.insert(classify_m0_boundary(&n.code));}
        M0BoundaryVerdict::Halted {categories:set.into_iter().collect(),needs_count:self.needs.len(),problems_count:self.problems.len()}
    }
}
pub struct RustGenerationSession {resolution:SignatureResolution,result:RustGenerationResult,budget:Budget}
impl RustGenerationSession {
    pub fn result(&self)->&RustGenerationResult {&self.result}
    pub fn resolution(&self)->&SignatureResolution {&self.resolution}
    /// Reporting deliberately terminates semantic continuation. Serialization
    /// still consumes this exact run's remaining allocation/work budget.
    pub(crate) fn into_report_parts(self)->(SignatureResolution,RustGenerationResult,Budget) {(self.resolution,self.result,self.budget)}
}

fn formatted(budget:&mut Budget,args:std::fmt::Arguments<'_>)->Result<String> {
    struct Count(usize);impl std::fmt::Write for Count {fn write_str(&mut self,s:&str)->std::fmt::Result {self.0=self.0.checked_add(s.len()).ok_or(std::fmt::Error)?;Ok(())}}
    let mut count=Count(0);std::fmt::write(&mut count,args).map_err(|_|fail("ResourceLimit","","Rust output size overflow"))?;
    budget.work(count.0/16+1)?;budget.charge(count.0.saturating_mul(2)+64)?;
    let mut value=String::with_capacity(count.0);std::fmt::write(&mut value,args).map_err(|_|fail("OutputFailure","","Rust source formatting failed"))?;Ok(value)
}
fn joined(budget:&mut Budget,values:&[String],separator:&str)->Result<String> {
    let length=values.iter().map(String::len).sum::<usize>()+separator.len()*values.len();budget.work(length/16+1)?;budget.charge(length*2+64)?;Ok(values.join(separator))
}
fn issue(budget:&mut Budget,items:&mut Vec<PreparationNeed>,locator:&str,path:&str,code:&str,message:&str)->Result<()> {
    budget.work(items.len()+locator.len()/16+path.len()/16+message.len()/16+1)?;
    if items.iter().any(|item|item.locator==locator&&item.path==path&&item.code==code&&item.message==message){return Ok(());}
    budget.charge((locator.len()+path.len()+code.len()+message.len())*6+256)?;
    items.push(PreparationNeed::new(locator,path,code,message));Ok(())
}

struct Parameters {public_names:BTreeMap<(String,String),String>,fields:BTreeMap<String,String>}
struct RootExport {root_id:String,name:String,module:usize,declaration:DeclarationId,route:Vec<ExportHop>,spelling:String}
struct RecordLayout {ty:TypeId,source:SourceId,name:String,fields:Vec<(String,String)>}
struct VariantLayout {ty:TypeId,source:SourceId,name:String,cases:Vec<(String,String)>}
struct MonoFunctionInstance {
    declaration:DeclarationId,type_args:Vec<TypeId>,fn_name:String,param_types:Vec<TypeId>,return_ty:TypeId,
    expr_types:BTreeMap<usize,TypeId>,call_targets:BTreeMap<usize,String>,
}
/// No public constructor or mutable report input: the retained Callable is the
/// only producer of this binding. Its plan is target spelling, not semantic IR.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EmitTargetMode { RustOnly, LegacyDualM0 }

struct RustLibraryBinding {
    target_mode: EmitTargetMode,
    report:SignatureResolution,budget:Budget,constraints:Option<ConstraintState>,index:CallableIndex,result:RustGenerationResult,
    blocked:bool,m0_carriers:bool,parameters:Parameters,roots:Vec<RootExport>,required:BTreeSet<DeclarationId>,
    selected_modules:BTreeSet<usize>,
    type_names:BTreeMap<TypeId,String>,records:Vec<RecordLayout>,variants:Vec<VariantLayout>,
    active_nominals:Vec<(DeclarationId,TypeId)>,nominal_cache:Vec<(DeclarationId,TypeId,String)>,
    mono_instances:Vec<MonoFunctionInstance>,active_mono_stack:Vec<DeclarationId>,
    mono_expr_types:BTreeMap<usize,TypeId>,mono_call_targets:BTreeMap<usize,String>,
    field_names:BTreeMap<String,String>,variant_cases:BTreeMap<(String,String),String>,
    function_names:BTreeMap<DeclarationId,String>,pure_constants:BTreeMap<DeclarationId,(TypeId,usize,SourceId)>,occupied:BTreeSet<String>,counter:usize,
}
impl RustLibraryBinding {
    fn new(analysis:CallableAnalysis)->Result<Self> {
        let (closed,index)=analysis.into_session();let (report,mut budget,state)=closed.into_session();
        budget.charge(4096)?;
        let input_basis=budget.copy(report.input().basis())?;
        let method=rust_library_method().address();
        let mut unrequested_checks=Vec::new();
        for value in ["rustc-compilation","cargo-build","execution","toolchain-materialization","abi-check"] {unrequested_checks.push(budget.copy(value)?);}
        Ok(Self {report,budget,constraints:Some(state),index,
            result:RustGenerationResult {state:RustGenerationState::Needs,input_basis,method,provenance:None,context:None,members_complete:false,
                artifacts:Vec::new(),source_map:Vec::new(),exports:Vec::new(),dependencies:Vec::new(),needs:Vec::new(),problems:Vec::new(),unrequested_checks},
            blocked:false,target_mode:EmitTargetMode::LegacyDualM0,m0_carriers:false,parameters:Parameters {public_names:BTreeMap::new(),fields:BTreeMap::new()},roots:Vec::new(),required:BTreeSet::new(),selected_modules:BTreeSet::new(),
            type_names:BTreeMap::new(),records:Vec::new(),variants:Vec::new(),active_nominals:Vec::new(),nominal_cache:Vec::new(),mono_instances:Vec::new(),active_mono_stack:Vec::new(),mono_expr_types:BTreeMap::new(),mono_call_targets:BTreeMap::new(),field_names:BTreeMap::new(),variant_cases:BTreeMap::new(),function_names:BTreeMap::new(),pure_constants:BTreeMap::new(),occupied:BTreeSet::new(),counter:0})
    }
    fn solve<T>(&mut self,run:impl FnOnce(&mut ConstraintMachine<'_>)->Result<T>)->Result<T> {
        let state=self.constraints.take().expect("One retained constraint state");
        let mut solver=ConstraintMachine::resume(&mut self.report.types,&mut self.budget,state);
        let result=run(&mut solver);let needs=std::mem::take(&mut solver.needs);self.constraints=Some(solver.into_state());
        for need in needs {
            self.budget.work(self.report.needs.len()+1)?;
            if !self.report.needs.iter().any(|old|old.source==need.source&&old.code==need.code){self.budget.charge(96)?;self.report.needs.push(need);}
        }
        result
    }
    fn need(&mut self,locator:&str,path:&str,code:&str,message:&str,blocking:bool)->Result<()> {
        self.blocked|=blocking;issue(&mut self.budget,&mut self.result.needs,locator,path,code,message)
    }
    fn problem(&mut self,locator:&str,path:&str,code:&str,message:&str)->Result<()> {
        self.blocked=true;issue(&mut self.budget,&mut self.result.problems,locator,path,code,message)
    }
    fn at_need(&mut self,source:SourceId,code:&str,message:&str)->Result<()> {
        let occurrence=self.report.types.source(source);let locator=self.budget.copy(&self.report.input().locators()[occurrence.module.index()])?;
        let path=self.budget.copy(&occurrence.expanded_path)?;self.need(&locator,&path,code,message,true)
    }
    fn identifier(&mut self,value:&str,locator:&str,path:&str)->Result<Option<crate::rust_syntax::RustIdentifier>> {
        match crate::rust_syntax::identifier(value,path,&mut self.budget) {
            Ok(name)=>{
                if name.needs_unicode_conformance {self.need(locator,path,"NeedsRustUnicodeConformance","Identifier spelling is parsed, but acceptance by the selected rustc Unicode version is unqualified",false)?;}
                Ok(Some(name))
            },
            Err(error) if error.code=="ResourceLimit"=>Err(error),
            Err(error)=>{self.need(locator,path,&error.code,&error.message,true)?;Ok(None)},
        }
    }
    fn fresh(&mut self,label:&str)->Result<String> {
        loop {
            self.budget.work(1)?;let name=formatted(&mut self.budget,format_args!("__gift_{label}_{}",self.counter))?;self.counter+=1;
            if !self.occupied.contains(&name) {self.budget.charge(name.len()+96)?;self.occupied.insert(self.budget.copy(&name)?);return Ok(name);}
        }
    }
    fn qualify_m0_pure_constants(&mut self)->Result<()> {
        let mut const_candidates:BTreeMap<DeclarationId,(TypeId,usize,SourceId,BTreeSet<DeclarationId>)>=BTreeMap::new();
        let mut fn_candidates:BTreeMap<DeclarationId,(TypeId,usize,SourceId,BTreeSet<DeclarationId>)>=BTreeMap::new();
        let mut signatures=BTreeMap::new();
        for sig in &self.report.signatures {self.budget.work(1)?;signatures.insert(sig.declaration,sig);}
        let mut header_kinds=BTreeMap::new();
        for h in &self.report.headers {self.budget.work(1)?;header_kinds.insert(h.declaration,&h.kind);}
        for header in &self.report.headers {
            self.budget.work(1)?;
            let declaration=header.declaration;let source=header.source;
            if self.index.get(declaration).is_some() {continue;}
            let is_const=matches!(header.kind,HeaderKind::Constant {..});
            let is_fn=match &header.kind {
                HeaderKind::Function {contract,termination,..}=>contract.is_none()&&termination.as_deref().is_none_or(|m|m=="partial"),
                _=>false,
            };
            if !is_const && !is_fn {continue;}
            let Some(sig)=signatures.get(&declaration) else {continue;};
            if sig.state!=SignatureState::TypeReady||!sig.body_type_checked {continue;}
            let Some(ty)=sig.ty else {continue;};
            let pure_eff=self.report.effects.declarations.get(&declaration).is_some_and(|e|{
                if !matches!(e.state,crate::effect_analysis::EffectState::BodyDerived|crate::effect_analysis::EffectState::Unknown)||!e.may.is_empty() {return false;}
                if is_const {return e.internal.is_empty()&&e.needs.is_empty();}
                let only_local_needs=e.needs.iter().all(|n|n.code=="NeedsLocalStateProjection");
                let only_owned_storage=e.internal.iter().all(|acc|{
                    let occ=self.report.names.lexical.bindings[acc.binding.index()].occurrence;
                    self.report.names.lexical.occurrences[occ.index()].owner==Some(declaration)
                });
                let closure_ok=self.report.effects.closures.iter()
                    .filter(|c|c.code==crate::effect_analysis::CodeIdentity::Declaration(declaration))
                    .all(|c|c.ready&&c.environment.is_empty()&&matches!(c.latent.state,crate::effect_analysis::EffectState::BodyDerived|crate::effect_analysis::EffectState::Unknown)&&c.latent.may.is_empty()&&c.latent.needs.iter().all(|n|n.code=="NeedsLocalStateProjection"));
                only_local_needs&&only_owned_storage&&closure_ok
            });
            if !pure_eff {continue;}
            let has_other_need=self.report.needs.iter().any(|n|{
                self.report.types.source(n.source).owner==Some(declaration)
                    &&!matches!(n.code,"NeedsStaticConstructionQualification"|"NeedsCaptureAndCallableQualification"|"NeedsDirectCalleeCallableQualification"|"NeedsFunctionValueCallableQualification"|"NeedsClosedCallableEnvironment"|"NeedsLocalStateProjection"|"NeedsCollectionValueOperations")
            });
            if has_other_need {continue;}
            let Some(body)=self.report.bodies.declarations.get(&declaration) else {continue;};
            let mut stack=vec![body.expression];let mut visited=BTreeSet::new();
            let mut deps=BTreeSet::new();let mut saw_const_ref=false;let mut ok=true;
            let mut callee_exprs=BTreeSet::new();
            let mut has_ctor_call=false;
            for call in &self.report.bodies.calls {
                if self.report.types.source(call.source).owner==Some(declaration) {
                    callee_exprs.insert(call.callee_value);
                    if let Some(callee)=call.callee {
                        if matches!(self.report.bodies.expressions[call.callee_value].value,ValueRelation::Declaration(actual) if actual==callee)
                            &&matches!(header_kinds.get(&callee),Some(HeaderKind::Function {..})) {
                            deps.insert(callee);
                        } else {ok=false;}
                    } else if matches!(self.report.bodies.expressions[call.callee_value].value,ValueRelation::Constructor {..})
                        && call.arguments.len()<=1 {
                        has_ctor_call=true;
                    } else {ok=false;}
                }
            }
            while let Some(expr)=stack.pop() {
                self.budget.work(1)?;if !visited.insert(expr) {continue;}
                let summary=&self.report.bodies.expressions[expr];
                if summary.state!=crate::body_analysis::BodyState::TypeChecked||!summary.captures.is_empty() {ok=false;break;}
                match summary.value {
                    ValueRelation::Lambda {..}=>{ok=false;break;},
                    ValueRelation::Declaration(target) if !callee_exprs.contains(&expr)=>{
                        if matches!(header_kinds.get(&target),Some(HeaderKind::Constant {..})) {deps.insert(target);saw_const_ref=true;}
                        else {ok=false;break;}
                    },_=>{},
                }
                stack.extend(summary.children.iter().copied());
            }
            if ok {
                let has_collection_need=self.report.needs.iter().map(|n|(n.source,n.code))
                    .chain(self.report.types.needs.iter().map(|n|(n.source,n.code)))
                    .any(|(s,c)|self.report.types.source(s).owner==Some(declaration)&&c=="NeedsCollectionValueOperations");
                let has_local_state=self.report.effects.declarations.get(&declaration).is_some_and(|e|!e.internal.is_empty()||!e.needs.is_empty());
                if is_const {const_candidates.insert(declaration,(ty,body.expression,source,deps));}
                else if saw_const_ref||has_local_state||has_ctor_call||has_collection_need||!deps.is_empty() {fn_candidates.insert(declaration,(ty,body.expression,source,deps));}
            }
        }
        // 1. Kahn acyclicity among constant-to-constant edges
        let mut indeg:BTreeMap<DeclarationId,usize>=BTreeMap::new();
        for (decl,(_,_,_,deps)) in &const_candidates {
            indeg.insert(*decl,deps.iter().filter(|d|const_candidates.contains_key(d)).count());
        }
        let mut q:VecDeque<DeclarationId>=indeg.iter().filter(|(_,deg)|**deg==0).map(|(d,_)|*d).collect();
        let mut acyclic_consts=BTreeSet::new();
        while let Some(d)=q.pop_front() {
            self.budget.work(1)?;acyclic_consts.insert(d);
            for (other,(_,_,_,deps)) in &const_candidates {
                if deps.contains(&d) {
                    if let Some(deg)=indeg.get_mut(other) {
                        *deg-=1;
                        if *deg==0 {q.push_back(*other);}
                    }
                }
            }
        }
        const_candidates.retain(|d,_|acyclic_consts.contains(d));
        // 2. Iteratively prune constants & functions whose dependencies are not in (index U const_candidates U fn_candidates)
        loop {
            self.budget.work(const_candidates.len()+fn_candidates.len()+1)?;
            let valid_set=|d:&DeclarationId|self.index.get(*d).is_some()||const_candidates.contains_key(d)||fn_candidates.contains_key(d);
            let drop_c:Vec<_>=const_candidates.iter().filter(|(_,(_,_,_,deps))|!deps.iter().all(valid_set)).map(|(d,_)|*d).collect();
            let drop_f:Vec<_>=fn_candidates.iter().filter(|(_,(_,_,_,deps))|!deps.iter().all(valid_set)).map(|(d,_)|*d).collect();
            if drop_c.is_empty()&&drop_f.is_empty() {break;}
            for d in drop_c {const_candidates.remove(&d);}
            for d in drop_f {fn_candidates.remove(&d);}
        }
        for (decl,(ty,body,source,_)) in const_candidates {
            self.pure_constants.insert(decl,(ty,body,source));
        }
        for (decl,(ty,body,source,deps)) in fn_candidates {
            let fn_calls=deps.into_iter().filter(|d|!self.pure_constants.contains_key(d)).collect();
            self.index.insert_m0_entry(crate::callable_analysis::CallableEntry {declaration:decl,source,signature:ty,body,direct_calls:fn_calls});
        }
        Ok(())
    }
    fn bind_m0(&mut self,crate_name:&str,root_module_id:Option<&str>)->Result<()> {
        self.m0_carriers=true;
        if self.identifier(crate_name,"","/m0/crateName")?.is_none() {return Ok(());}
        self.result.context=Some(RustLibraryContext {
            crate_name:self.budget.copy(crate_name)?,edition:self.budget.copy("2024")?,
            std_profile:self.budget.copy("std")?,crate_shape:self.budget.copy("library")?,
            emit:self.budget.copy("source")?,toolchain_requirements:Vec::new(),
            runtime_requirements:vec![self.budget.copy("std")?],evidence_obligations:Vec::new(),
        });
        self.qualify_m0_pure_constants()?;
        let mut resolved=Vec::new();
        let mut missing_callable=false;
        for export in &self.report.names.exports {
            self.budget.work(1)?;
            if let Some(target_mod)=root_module_id {
                if self.report.names.modules[export.module.index()].module_id!=target_mod {continue;}
            }
            if let Resolution::Resolved {declaration,route}=&export.resolution {
                if self.index.get(*declaration).is_some()||self.pure_constants.contains_key(declaration) {
                    resolved.push((self.budget.copy(&export.name)?,export.module.index(),*declaration,route.clone()));
                } else {
                    missing_callable=true;
                }
            }
        }
        if resolved.is_empty() && missing_callable {
            return self.need("","/exports","NeedsRustCallableRoot","Exported declaration is outside pure M0 callable subset",true);
        }
        if resolved.is_empty() {
            return self.need("","/exports","NeedsRustOutputRootEntry","No pure callable public export found for M0 crate",true);
        }
        for (name,module,declaration,route) in resolved {
            self.selected_modules.insert(module);
            self.selected_modules.insert(self.report.names.declarations[declaration.index()].module.index());
            for hop in &route {self.selected_modules.insert(hop.module.index());}
            let Some(native)=self.identifier(&name,"","/exports")? else {continue;};
            if self.occupied.contains(&native.key) {self.problem("","/exports","RustPublicNameCollision","Duplicate public export name in M0 crate")?;continue;}
            self.occupied.insert(native.key);
            self.roots.push(RootExport {root_id:self.budget.copy("m0")?,name,module,declaration,route,spelling:native.spelling});
        }
        Ok(())
    }
    fn bind(&mut self)->Result<()> {
        let capture=self.report.input();let Some(selected)=capture.selected_target() else{
            return self.need("","/targets","NeedsSelectedTarget","Generation needs an explicitly prepared Project Target",true);
        };
        let Some(profile)=selected.profile() else{
            let locator=self.budget.copy(capture.root_locator().unwrap_or(""))?;
            return self.need(&locator,"/targets","NeedsCapturedTargetProfile","The selected Target has no complete locked Profile capture",true);
        };
        let target=selected.target().clone();let manifest=profile.manifest().clone();
        let root_locator=self.budget.copy(capture.root_locator().unwrap_or(""))?;
        let target_path=self.budget.copy(selected.source_pointer())?;
        let profile_locator=self.budget.copy(profile.locator())?;
        let coordinate=selected.binding_location();
        self.budget.charge((coordinate.project_scope.len()+coordinate.resolution_domain.len()+coordinate.interpretation.len()+selected.name().len())*6+2048)?;
        let identity=manifest.get("profile").unwrap();
        self.result.provenance=Some(RustTargetProvenance {target:self.budget.copy(selected.name())?,binding:coordinate.clone(),
            profile_id:self.budget.copy(text(identity,"id").unwrap())?,profile_revision:self.budget.copy(text(identity,"revision").unwrap())?,
            profile_source_revision:self.budget.copy(profile.source_revision())?,profile_locator:self.budget.copy(profile.locator())?,
            lock_locator:self.budget.copy(profile.lock_locator())?,lock_revision:self.budget.copy(profile.lock_revision())?,node_id:self.budget.copy(profile.node_id())?});
        let representation=manifest.get("representation").unwrap();
        for (key,expected) in [("language","rust"),("textIndexUnit","unicode-scalar"),("integerMode","other-qualified"),("exceptionModel","panic"),("moduleMode","library")] {
            if text(representation,key)!=Some(expected) {self.need(&profile_locator,"/representation","NeedsRustRepresentationProfile","The installed source Method does not implement this representation contract",true)?;}
        }
        if manifest.get("accepts").and_then(Node::as_array).unwrap().iter().any(|kind|kind.as_str()!=Some("core:function")) {
            self.need(&profile_locator,"/accepts","NeedsRustAcceptedRole","This installed Method accepts qualified function roots only",true)?;
        }
        let refs=manifest.get("loweringRefs").and_then(Node::as_array).unwrap();
        if refs.len()!=1||text(&refs[0],"moduleId")!=Some(self.result.method.module_id)||text(&refs[0],"export")!=Some(self.result.method.export) {
            self.need(&profile_locator,"/loweringRefs","NeedsRustLoweringMethodBinding","All lowering references must resolve to this actual compiled Method export",true)?;
        }
        let members=manifest.get("members").and_then(Node::as_array).unwrap();
        if members.len()!=1||text(&members[0],"role")!=Some("source")||text(&members[0],"pathPattern")!=Some("lib.rs")||members[0].get("required").and_then(Node::as_bool)!=Some(true) {
            self.need(&profile_locator,"/members","NeedsRustMemberLayout","This source-only Method emits one complete crate root lib.rs",true)?;
        }
        let host=manifest.get("host").unwrap();
        if !host.get("effects").and_then(Node::as_array).unwrap().is_empty(){self.need(&profile_locator,"/host/effects","NeedsRustHostRequirement","No host effect is implemented by this pure source emitter",true)?;}
        if text(manifest.get("compatibility").unwrap(),"policy")!=Some("exact")||manifest.get("compatibility").unwrap().get("migrationRequired").and_then(Node::as_bool)!=Some(false) {
            self.need(&profile_locator,"/compatibility","NeedsRustCompatibilityPolicy","This Method implements exact preservation without a migration",true)?;
        }
        let mut requirements=Vec::new();
        for item in manifest.get("toolchainRequirements").and_then(Node::as_array).unwrap() {
            self.budget.charge(128)?;
            requirements.push(RustToolchainRequirement {id:self.budget.copy(text(item,"id").unwrap())?,revision:self.budget.copy(text(item,"revision").unwrap())?});
            if text(item,"id")!=Some("rustc"){self.need(&profile_locator,"/toolchainRequirements","NeedsRustToolchainRequirement","Unknown toolchain requirement is not implemented",true)?;}
        }
        let mut runtime=Vec::new();
        for item in host.get("runtimeRequirements").and_then(Node::as_array).unwrap() {
            let value=item.as_str().unwrap();runtime.push(self.budget.copy(value)?);
            if value!="std" {self.need(&profile_locator,"/host/runtimeRequirements","NeedsRustRuntimeRequirement","Unknown runtime requirement is not implemented",true)?;}
        }
        let mut evidence=Vec::new();
        for item in manifest.get("evidenceObligations").and_then(Node::as_array).unwrap() {
            let value=item.as_str().unwrap();evidence.push(self.budget.copy(value)?);
            match value {
                "source-preservation"|"source-map"=>{},
                "rustc-compilation"|"cargo-build"|"execution"|"abi-check"=>{
                    self.need(&profile_locator,"/evidenceObligations","NeedsRustRequestedCheck","The Profile requests additional evidence beyond emitted source",false)?;
                    self.budget.work(self.result.unrequested_checks.len()+1)?;self.result.unrequested_checks.retain(|check|check!=value);
                },
                _=>self.need(&profile_locator,"/evidenceObligations","NeedsRustEvidenceObligation","The installed Method cannot interpret this evidence obligation",true)?,
            }
        }
        self.parse_parameters(target.get("parameters"),&root_locator,&target_path,requirements,runtime,evidence)?;
        self.select_roots(&target,&root_locator,&target_path)?;
        Ok(())
    }
    fn parse_parameters(&mut self,node:Option<&Node>,locator:&str,path:&str,requirements:Vec<RustToolchainRequirement>,runtime:Vec<String>,evidence:Vec<String>)->Result<()> {
        let Some(parameters)=node.and_then(Node::as_object) else{return self.need(locator,path,"NeedsRustTargetParameters","The source Method needs its explicit typed Target parameters",true);};
        for key in parameters.keys() {
            self.budget.work(1)?;
            if !matches!(key.as_str(),"edition"|"crateName"|"stdProfile"|"crateShape"|"emit"|"publicNameMappings"|"fieldNameMappings") {
                self.problem(locator,path,"InvalidRustTargetParameter","Unknown source Method parameter")?;
            }
        }
        let mut values=Vec::new();
        for (key,accepted) in [("edition",&["2021","2024"][..]),("crateName",&[][..]),("stdProfile",&["std"][..]),("crateShape",&["library"][..]),("emit",&["source"][..])] {
            let Some(value)=parameters.get(key).and_then(Node::as_str) else{self.need(locator,path,"NeedsRustTargetParameters","Required typed Method parameter is missing",true)?;return Ok(());};
            if !accepted.is_empty()&&!accepted.contains(&value){self.need(locator,path,"NeedsRustTargetParameterValue","The installed Method does not support this parameter value",true)?;return Ok(());}
            values.push(self.budget.copy(value)?);
        }
        if self.identifier(&values[1],locator,path)?.is_none(){return Ok(());}
        for (key,public) in [("publicNameMappings",true),("fieldNameMappings",false)] {
            if let Some(items)=parameters.get(key) {
                let Some(items)=items.as_array() else{self.problem(locator,path,"InvalidRustNameMapping","Name mappings must be an array")?;continue;};
                for item in items {
                    self.budget.work(1)?;
                    let Some(fields)=item.as_object() else{self.problem(locator,path,"InvalidRustNameMapping","Mapping is not an object")?;continue;};
                    let expected=if public{&["rootId","export","rustName"][..]}else{&["field","rustName"][..]};
                    if fields.len()!=expected.len()||expected.iter().any(|key|text(item,key).is_none()) {self.problem(locator,path,"InvalidRustNameMapping","Mapping fields must be exact typed strings")?;continue;}
                    let native=self.budget.copy(text(item,"rustName").unwrap())?;
                    if public {
                        let coordinate=(self.budget.copy(text(item,"rootId").unwrap())?,self.budget.copy(text(item,"export").unwrap())?);
                        if self.parameters.public_names.contains_key(&coordinate){self.problem(locator,path,"DuplicateRustNameMapping","A root/export mapping occurs twice")?;}
                        else{self.budget.charge(128)?;self.parameters.public_names.insert(coordinate,native);}
                    }else{
                        let field=self.budget.copy(text(item,"field").unwrap())?;
                        if self.parameters.fields.contains_key(&field){self.problem(locator,path,"DuplicateRustNameMapping","An author field mapping occurs twice")?;}
                        else{self.budget.charge(128)?;self.parameters.fields.insert(field,native);}
                    }
                }
            }
        }
        let mut values=values.into_iter();let edition=values.next().unwrap();let crate_name=values.next().unwrap();
        self.result.context=Some(RustLibraryContext {crate_name,edition,std_profile:values.next().unwrap(),crate_shape:values.next().unwrap(),emit:values.next().unwrap(),
            toolchain_requirements:requirements,runtime_requirements:runtime,evidence_obligations:evidence});Ok(())
    }
    fn select_roots(&mut self,target:&Node,locator:&str,path:&str)->Result<()> {
        let roots=target.get("outputRoots").and_then(Node::as_array).unwrap();let mut identities=BTreeSet::new();
        let mut used_mappings=BTreeSet::new();
        if roots.is_empty(){self.need(locator,path,"NeedsRustOutputRootEntry","An empty root list is not a generated library",true)?;}
        for root in roots {
            self.budget.work(1)?;
            let root_id=match text(root,"rootId") {Some(value)=>self.budget.copy(value)?,None if roots.len()==1=>self.budget.copy("main")?,None=>{self.problem(locator,path,"RustRootIdentity","Multiple roots require stable occurrence IDs")?;continue;}};
            if identities.contains(&root_id){self.problem(locator,path,"RustRootIdentity","Root occurrence IDs must be unique")?;continue;}self.budget.charge(root_id.len()+96)?;identities.insert(self.budget.copy(&root_id)?);
            if root.get("contextBindings").is_some()||root.get("argumentBindings").is_some(){self.need(locator,path,"NeedsRustRootBindings","Component/context bindings need their professional root consumer",true)?;continue;}
            let module_id=text(root,"moduleId").unwrap();let input=self.report.input();let selected=input.selected_target().unwrap();let binding=selected.binding_location();
            let mut candidates=Vec::new();
            for (index,use_id) in input.module_uses().iter().enumerate() {
                self.budget.work(input.project_instances().len()+1)?;
                if use_id.module_id==module_id&&use_id.resolution_domain==binding.resolution_domain&&use_id.interpretation==binding.interpretation&&input.project_instances().iter().any(|project|
                    project.local_ref==use_id.project_instance&&project.logical_project_id.as_deref()==Some(selected.project_id())&&project.candidate_basis==input.basis()&&project.root_locator.as_deref()==input.root_locator()&&project.modules.contains(&index)) {
                    self.budget.charge(32)?;candidates.push(index);
                }
            }
            if candidates.len()!=1 {self.need(locator,path,"NeedsRustRootModuleUse","Root selection does not identify one exact Project/domain ModuleUse",true)?;continue;}
            let module=candidates[0];self.budget.charge(64)?;self.selected_modules.insert(module);let mut selected_exports=Vec::new();
            for export in &self.report.names.exports {
                self.budget.work(1)?;
                if export.module.index()==module&&text(root,"export").is_none_or(|name|name==export.name) {self.budget.charge(32)?;selected_exports.push(export);}
            }
            if selected_exports.is_empty() {
                if text(root,"export").is_some(){self.problem(locator,path,"RustExportNotPublic","The selected name is missing or private; no private fallback is permitted")?;}
                else{self.need(locator,path,"NeedsRustOutputRootEntry","The selected public export set is empty",true)?;}continue;
            }
            // Copy only the compiler-resolved route before mutably continuing.
            let mut resolved=Vec::new();
            for export in selected_exports {
                if let Resolution::Resolved {declaration,route}=&export.resolution {
                    self.budget.charge(256+route.iter().map(|hop|hop.export.len()*6+hop.via_import.as_ref().map_or(0,|alias|alias.len()*6)+128).sum::<usize>())?;
                    resolved.push((self.budget.copy(&export.name)?,*declaration,route.clone()));
                }else{self.blocked=true;issue(&mut self.budget,&mut self.result.needs,locator,path,"NeedsRustPublicExportResolution","A public route remains unresolved")?;}
            }
            for (name,declaration,route) in resolved {
                self.budget.charge((route.len()+1)*64)?;
                self.selected_modules.insert(self.report.names.declarations[declaration.index()].module.index());
                for hop in &route{self.selected_modules.insert(hop.module.index());}
                if self.index.get(declaration).is_none(){self.need(locator,path,"NeedsRustCallableRoot","The selected export has no same-session Callable entry",true)?;continue;}
                let coordinate=(self.budget.copy(&root_id)?,self.budget.copy(&name)?);
                let chosen=match self.parameters.public_names.get(&coordinate){Some(value)=>self.budget.copy(value)?,None=>self.budget.copy(&name)?};
                if self.parameters.public_names.contains_key(&coordinate){self.budget.charge(96)?;used_mappings.insert(coordinate);}
                let Some(native)=self.identifier(&chosen,locator,path)? else{continue;};
                if self.occupied.contains(&native.key){self.problem(locator,path,"RustPublicNameCollision","Selected root occurrences map to the same native public symbol")?;continue;}
                self.budget.charge(256)?;self.occupied.insert(native.key);
                self.roots.push(RootExport {root_id:self.budget.copy(&root_id)?,name,module,declaration,route,spelling:native.spelling});
            }
        }
        for coordinate in self.parameters.public_names.keys() {
            self.budget.work(1)?;
            if !used_mappings.contains(coordinate){self.blocked=true;issue(&mut self.budget,&mut self.result.needs,locator,path,"NeedsRustNameMappingTarget","A mapping has no resolved selected root/export occurrence")?;}
        }
        Ok(())
    }
}
fn text<'a>(node:&'a Node,key:&str)->Option<&'a str> {node.get(key).and_then(Node::as_str)}

impl RustLibraryBinding {
    fn collect(&mut self)->Result<()> {
        let mut queue=VecDeque::new();for root in &self.roots{self.budget.charge(32)?;queue.push_back(root.declaration);}
        while let Some(declaration)=queue.pop_front() {
            self.budget.work(1)?;if self.required.contains(&declaration){continue;}
            self.budget.charge(96)?;self.required.insert(declaration);
            if let Some(entry)=self.index.get(declaration) {
                self.budget.charge(entry.direct_calls.len()*32+128)?;
                queue.extend(entry.direct_calls.iter().copied());
                if self.m0_carriers {
                    let mut exprs=vec![entry.body];let mut seen=BTreeSet::new();
                    while let Some(e)=exprs.pop() {
                        if !seen.insert(e) {continue;}
                        let s=&self.report.bodies.expressions[e];
                        if let ValueRelation::Declaration(target)=s.value {
                            if self.pure_constants.contains_key(&target) {queue.push_back(target);}
                        }
                        exprs.extend(s.children.iter().copied());
                    }
                }
            } else if let Some((_,body,_))=self.pure_constants.get(&declaration).copied() {
                let mut exprs=vec![body];let mut seen=BTreeSet::new();
                while let Some(e)=exprs.pop() {
                    if !seen.insert(e) {continue;}
                    let s=&self.report.bodies.expressions[e];
                    if let ValueRelation::Declaration(target)=s.value {
                        if self.pure_constants.contains_key(&target)||self.index.get(target).is_some() {queue.push_back(target);}
                    }
                    exprs.extend(s.children.iter().copied());
                }
            } else {
                self.need("","","NeedsRustCallableDependency","Direct callee lacks a same-session Callable",true)?;continue;
            }
        }
        self.budget.charge(self.selected_modules.len()*64)?;let mut modules=self.selected_modules.clone();
        for root in &self.roots {self.budget.charge((root.route.len()+1)*64)?;modules.insert(root.module);for hop in &root.route{modules.insert(hop.module.index());}}
        for declaration in &self.required {self.budget.charge(64)?;modules.insert(self.report.names.declarations[declaration.index()].module.index());}
        // Known errors in a required module are not hidden by selecting its
        // Good export. Needs retain their actual dependency/initialization scope.
        for problem in &self.report.problems {
            let module=self.report.names.declarations[problem.declaration.index()].module.index();self.budget.work(1)?;
            if modules.contains(&module) {self.blocked=true;let d=&problem.diagnostic;issue(&mut self.budget,&mut self.result.problems,&self.report.input().locators()[module],&d.path,&d.code,&d.message)?;}
        }
        for problem in &self.report.names.problems {
            self.budget.work(1)?;if modules.contains(&problem.module.index()){self.blocked=true;issue(&mut self.budget,&mut self.result.problems,&self.report.input().locators()[problem.module.index()],&problem.path,problem.code,"Retained module name problem")?;}
        }
        for problem in &self.report.names.lexical.problems {
            let source=&self.report.names.lexical.occurrences[problem.occurrence.index()];self.budget.work(1)?;
            if modules.contains(&source.module.index()){self.blocked=true;issue(&mut self.budget,&mut self.result.problems,&self.report.input().locators()[source.module.index()],&source.expanded_path,problem.code,"Retained lexical problem")?;}
        }
        for problem in &self.report.types.problems {
            let source=self.report.types.source(problem.source);self.budget.work(1)?;
            if modules.contains(&source.module.index()){self.blocked=true;issue(&mut self.budget,&mut self.result.problems,&self.report.input().locators()[source.module.index()],&source.expanded_path,problem.code,"Retained type formation problem")?;}
        }
        for (source,d) in self.report.bodies.problems.iter().map(|p|(p.source,&p.diagnostic)).chain(self.report.effects.problems.iter().map(|p|(p.source,&p.diagnostic))) {
            let source=self.report.types.source(source);self.budget.work(1)?;
            if modules.contains(&source.module.index()){self.blocked=true;issue(&mut self.budget,&mut self.result.problems,&self.report.input().locators()[source.module.index()],&d.path,&d.code,&d.message)?;}
        }
        for need in self.report.input().needs() {
            self.blocked=true;issue(&mut self.budget,&mut self.result.needs,&need.locator,&need.path,&need.code,&need.message)?;
        }
        // The original common typing judgment, not the target representation
        // or unused Callable qualification, owns module typing completion.
        let mut signatures=BTreeMap::new();
        for signature in &self.report.signatures {self.budget.work(1)?;self.budget.charge(96)?;signatures.insert(signature.declaration,signature);}
        let mut pending_typing=BTreeSet::new();
        for header in &self.report.headers {
            self.budget.work(1)?;if !modules.contains(&header.module.index()){continue;}
            let signature=signatures.get(&header.declaration).copied();
            let complete=match &header.kind {
                HeaderKind::Type {..}=>signature.is_some_and(|signature|signature.state==SignatureState::TypeReady),
                HeaderKind::Function {..}|HeaderKind::Constant {..}=>signature.is_some_and(|signature|signature.state==SignatureState::TypeReady&&signature.body_type_checked),
                HeaderKind::Uninterpreted {..}=>continue,
            };
            if complete{continue;}
            self.blocked=true;self.budget.charge(96)?;pending_typing.insert(header.declaration);
            self.budget.work(self.report.needs.len()+self.report.types.needs.len()+1)?;
            let has_need=self.report.needs.iter().any(|need|self.report.types.source(need.source).owner==Some(header.declaration))||
                self.report.types.needs.iter().any(|need|self.report.types.source(need.source).owner==Some(header.declaration));
            if !has_need&&!signature.is_some_and(|signature|signature.state==SignatureState::Rejected) {
                let source=self.report.types.source(header.source);
                issue(&mut self.budget,&mut self.result.needs,&self.report.input().locators()[header.module.index()],&source.expanded_path,
                    "NeedsModuleTypeCheck","A required module declaration has not completed its original common typing judgment")?;
            }
        }
        for need in &self.report.needs {
            self.budget.work(1)?;let source=self.report.types.source(need.source);
            if self.m0_carriers && matches!(need.code,"NeedsStaticConstructionQualification"|"NeedsCaptureAndCallableQualification"|"NeedsDirectCalleeCallableQualification"|"NeedsFunctionValueCallableQualification"|"NeedsClosedCallableEnvironment"|"NeedsLocalStateProjection"|"NeedsCollectionValueOperations")
                && source.owner.is_some_and(|owner|self.pure_constants.contains_key(&owner)||self.index.get(owner).is_some()) {
                continue;
            }
            if source.owner.is_some_and(|owner|self.required.contains(&owner)||pending_typing.contains(&owner))||modules.contains(&source.module.index())&&(source.owner.is_none()||need.code=="NeedsStaticConstructionQualification") {
                self.blocked=true;issue(&mut self.budget,&mut self.result.needs,&self.report.input().locators()[source.module.index()],&source.expanded_path,need.code,"Required semantic obligation remains open")?;
            }
        }
        for need in &self.report.types.needs {
            self.budget.work(1)?;let source=self.report.types.source(need.source);
            if self.m0_carriers && need.code=="NeedsCollectionValueOperations" && source.owner.is_some_and(|owner|self.pure_constants.contains_key(&owner)||self.index.get(owner).is_some()) {
                continue;
            }
            if source.owner.is_some_and(|owner|pending_typing.contains(&owner)) {
                self.blocked=true;issue(&mut self.budget,&mut self.result.needs,&self.report.input().locators()[source.module.index()],&source.expanded_path,need.code,"Required common type formation remains open")?;
            }
        }
        Ok(())
    }
    fn type_name(&mut self,ty:TypeId,source:SourceId)->Result<Option<String>> {
        self.budget.work(1)?;
        if let Some(name)=self.type_names.get(&ty){
            if name.is_empty(){self.at_need(source,"NeedsRustNominalRepresentation","Recursive nominal type requires explicit indirection")?;return Ok(None);}
            return Ok(Some(self.budget.copy(name)?));
        }
        let resolved=if self.m0_carriers {self.solve(|solver|solver.instantiate_concrete(ty,&BTreeMap::new(),source,0))?} else {ty};
        let normalized=self.solve(|solver|solver.normalize(resolved,source))?;
        if let Some(name)=self.type_names.get(&normalized) {
            if name.is_empty(){self.at_need(source,"NeedsRustNominalRepresentation","Recursive nominal type requires explicit indirection")?;return Ok(None);}
            let name=self.budget.copy(name)?;self.budget.charge(96)?;self.type_names.insert(ty,self.budget.copy(&name)?);self.type_names.insert(resolved,self.budget.copy(&name)?);return Ok(Some(name));
        }
        let node=self.solve(|solver|solver.copy_type(normalized))?;
        let name=match node {
            SemanticType::Scalar(scalar) if matches!(scalar.name.as_str(),"bool"|"unit"|"text")||(self.m0_carriers&&scalar.name=="int")=>{
                if scalar.bits.is_some()||scalar.scale.is_some()||scalar.overflow.is_some()||scalar.text_index.is_some()||scalar.rounding.is_some()||scalar.nan_policy.is_some()||scalar.encoding.is_some()||scalar.clock_ref.is_some() {
                    self.at_need(source,"NeedsRustScalarAttributes","Explicit scalar attributes need their exact native representation contract")?;return Ok(None);
                }
                self.budget.copy(match scalar.name.as_str(){"bool"=>"bool","unit"=>"()","int"=>"i64",_=>"::std::string::String"})?
            },
            SemanticType::Option(inner) if self.m0_carriers=>{
                let Some(inner_name)=self.type_name(inner,source)? else {return Ok(None);};
                formatted(&mut self.budget,format_args!("::core::option::Option<{inner_name}>"))?
            },
            SemanticType::Result {ok,error} if self.m0_carriers=>{
                let Some(ok_name)=self.type_name(ok,source)? else {return Ok(None);};
                let Some(err_name)=self.type_name(error,source)? else {return Ok(None);};
                formatted(&mut self.budget,format_args!("::core::result::Result<{ok_name}, {err_name}>"))?
            },
            SemanticType::List(item)|SemanticType::Sequence {item,..}|SemanticType::Bag {item,equality:None} if self.m0_carriers=>{
                let Some(item_name)=self.type_name(item,source)? else {return Ok(None);};
                formatted(&mut self.budget,format_args!("::std::vec::Vec<{item_name}>"))?
            },
            SemanticType::Set {item,equality:None} if self.m0_carriers=>{
                let Some(item_name)=self.type_name(item,source)? else {return Ok(None);};
                formatted(&mut self.budget,format_args!("::std::collections::BTreeSet<{item_name}>"))?
            },
            SemanticType::Map {key,value,equality:None} if self.m0_carriers=>{
                let Some(key_name)=self.type_name(key,source)? else {return Ok(None);};
                let Some(val_name)=self.type_name(value,source)? else {return Ok(None);};
                formatted(&mut self.budget,format_args!("::std::collections::BTreeMap<{key_name}, {val_name}>"))?
            },
            SemanticType::Tuple(arguments) if self.m0_carriers=>{
                let mut items=Vec::new();
                for arg in arguments {
                    let SemanticArgument::Type(item_ty)=arg else {
                        self.at_need(source,"NeedsRustSemanticArgument","Non-type tuple element is outside M0")?;return Ok(None);
                    };
                    let Some(item_name)=self.type_name(item_ty,source)? else {return Ok(None);};
                    items.push(item_name);
                }
                if items.is_empty() {self.budget.copy("()")?}
                else if items.len()==1 {formatted(&mut self.budget,format_args!("({},)",items[0]))?}
                else {let joined_items=joined(&mut self.budget,&items,", ")?;formatted(&mut self.budget,format_args!("({joined_items})"))?}
            },
            SemanticType::Variant(cases) if self.m0_carriers=>{
                for index in 0..self.variants.len() {
                    let prior=self.variants[index].ty;
                    match self.solve(|solver|solver.probe(|solver|solver.unify(normalized,prior,source))) {
                        Ok(Relation::Equal)=>{let name=self.budget.copy(&self.variants[index].name)?;self.budget.charge(192)?;self.type_names.insert(ty,self.budget.copy(&name)?);self.type_names.insert(normalized,self.budget.copy(&name)?);return Ok(Some(name));},
                        Ok(Relation::Needs)=>{self.at_need(source,"NeedsRustStructuralTypeEquality","The native variant layout cannot be unified without unresolved type semantics")?;return Ok(None);},
                        Err(error) if error.code=="TypeMismatch"=>{},Err(error)=>return Err(error),
                    }
                }
                let name=self.fresh("variant")?;let mut native_cases=Vec::new();let mut occupied=BTreeSet::new();
                let occurrence=self.report.types.source(source);let locator=self.budget.copy(&self.report.input().locators()[occurrence.module.index()])?;let path=self.budget.copy(&occurrence.expanded_path)?;
                for (case_name,payload_ty) in cases {
                    let Some(native)=self.identifier(&case_name,&locator,&path)? else {return Ok(None);};
                    if occupied.contains(&native.key){self.problem(&locator,&path,"RustVariantCaseCollision","Two variant constructors map to the same native enum case")?;return Ok(None);}
                    self.budget.charge(native.key.len()+128)?;occupied.insert(native.key);
                    let Some(payload_name)=self.type_name(payload_ty,source)? else {return Ok(None);};
                    self.budget.charge(192)?;self.variant_cases.insert((self.budget.copy(&name)?,self.budget.copy(&case_name)?),self.budget.copy(&native.spelling)?);
                    native_cases.push((native.spelling,payload_name));
                }
                self.budget.charge(192)?;self.variants.push(VariantLayout {ty:normalized,source,name:self.budget.copy(&name)?,cases:native_cases});name
            },
            SemanticType::Record {fields,open,row} if open!=Some(true)&&row.is_none()&&fields.values().all(|field|field.optional!=Some(true)&&field.mutable!=Some(true))=>{
                for index in 0..self.records.len() {
                    let prior=self.records[index].ty;
                    match self.solve(|solver|solver.probe(|solver|solver.unify(normalized,prior,source))) {
                        Ok(Relation::Equal)=>{let name=self.budget.copy(&self.records[index].name)?;self.budget.charge(192)?;self.type_names.insert(ty,self.budget.copy(&name)?);self.type_names.insert(normalized,self.budget.copy(&name)?);return Ok(Some(name));},
                        Ok(Relation::Needs)=>{self.at_need(source,"NeedsRustStructuralTypeEquality","The native record layout cannot be unified without unresolved type semantics")?;return Ok(None);},
                        Err(error) if error.code=="TypeMismatch"=>{},Err(error)=>return Err(error),
                    }
                }
                let name=self.fresh("record")?;let mut native_fields=Vec::new();let mut occupied=BTreeSet::new();
                for (field,value) in fields {
                    let chosen=match self.parameters.fields.get(&field){Some(value)=>self.budget.copy(value)?,None=>self.budget.copy(&field)?};
                    let occurrence=self.report.types.source(source);let locator=self.budget.copy(&self.report.input().locators()[occurrence.module.index()])?;let path=self.budget.copy(&occurrence.expanded_path)?;
                    let Some(native)=self.identifier(&chosen,&locator,&path)? else{return Ok(None);};
                    if occupied.contains(&native.key){self.problem(&locator,&path,"RustFieldNameCollision","Two author fields map to the same native field")?;return Ok(None);}
                    self.budget.charge(native.key.len()+128)?;occupied.insert(native.key);
                    let Some(field_type)=self.type_name(value.ty,source)? else{return Ok(None);};
                    self.budget.charge(192)?;self.field_names.insert(self.budget.copy(&field)?,self.budget.copy(&native.spelling)?);
                    native_fields.push((native.spelling,field_type));
                }
                self.budget.charge(192)?;self.records.push(RecordLayout {ty:normalized,source,name:self.budget.copy(&name)?,fields:native_fields});name
            },
            SemanticType::Declaration {target,..} if self.m0_carriers=>{
                if let Some(declaration)=target.declaration {
                    let is_opaque=self.report.headers.iter().find(|h|h.declaration==declaration).is_some_and(|h|matches!(h.kind,HeaderKind::Type {opaque:Some(true),..}));
                    if !is_opaque {
                        for idx in 0..self.active_nominals.len() {
                            let (act_decl,act_ty)=self.active_nominals[idx];
                            if act_decl==declaration {
                                if let Ok(Relation::Equal)=self.solve(|solver|solver.probe(|solver|solver.unify(normalized,act_ty,source))) {
                                    self.at_need(source,"NeedsRustNominalRepresentation","Recursive nominal type requires explicit indirection")?;
                                    return Ok(None);
                                }
                            }
                        }
                        for idx in 0..self.nominal_cache.len() {
                            let (c_decl,c_ty,_)=self.nominal_cache[idx];
                            if c_decl==declaration {
                                if let Ok(Relation::Equal)=self.solve(|solver|solver.probe(|solver|solver.unify(normalized,c_ty,source))) {
                                    let name=self.budget.copy(&self.nominal_cache[idx].2)?;
                                    self.budget.charge(192)?;
                                    self.type_names.insert(ty,self.budget.copy(&name)?);
                                    self.type_names.insert(resolved,self.budget.copy(&name)?);
                                    self.type_names.insert(normalized,self.budget.copy(&name)?);
                                    return Ok(Some(name));
                                }
                            }
                        }
                        if let Some(body)=self.solve(|solver|solver.declaration_body(normalized,source))? {
                            self.active_nominals.push((declaration,normalized));
                            let resolved_name=self.type_name(body,source)?;
                            self.active_nominals.pop();
                            if let Some(name)=resolved_name {
                                if !name.is_empty() {
                                    self.budget.charge(192)?;
                                    self.nominal_cache.push((declaration,normalized,self.budget.copy(&name)?));
                                    self.type_names.insert(ty,self.budget.copy(&name)?);
                                    self.type_names.insert(resolved,self.budget.copy(&name)?);
                                    self.type_names.insert(normalized,self.budget.copy(&name)?);
                                    return Ok(Some(name));
                                }
                            }
                        }
                    }
                }
                self.at_need(source,"NeedsRustNominalRepresentation","Nominal identity requires a qualified native representation; it cannot become a structural record")?;return Ok(None);
            },
            SemanticType::Declaration {..}|SemanticType::Opaque {..}=>{self.at_need(source,"NeedsRustNominalRepresentation","Nominal identity requires a qualified native representation; it cannot become a structural record")?;return Ok(None);},
            _=>{self.at_need(source,"NeedsRustTypeRepresentation","This installed source Method has no qualified representation for this semantic type")?;return Ok(None);},
        };
        self.budget.charge(192)?;self.type_names.insert(ty,self.budget.copy(&name)?);self.type_names.insert(normalized,self.budget.copy(&name)?);Ok(Some(name))
    }
    fn plan_body_with_subst(&mut self,body_root:usize,subst:&BTreeMap<SemanticBinderId,TypeId>,expr_types:&mut BTreeMap<usize,TypeId>,call_targets:&mut BTreeMap<usize,String>)->Result<()> {
        self.budget.charge(32)?;let mut queue=vec![body_root];let mut visited=BTreeSet::new();
        while let Some(index)=queue.pop() {
            self.budget.work(1)?;if visited.contains(&index){continue;}self.budget.charge(64)?;visited.insert(index);
            let summary=&self.report.bodies.expressions[index];let source=summary.source;let normal=summary.normal;
            let declaration_value=matches!(summary.value,ValueRelation::Declaration(_));
            let ctor_ty=if let ValueRelation::Constructor {ty,..}=summary.value {Some(ty)} else {None};
            let call_idx_opt=if let ValueRelation::Call(c)=summary.value {Some(c)} else {None};
            self.budget.charge(summary.children.len()*32)?;queue.extend(summary.children.iter().copied());
            if let Some(cty)=ctor_ty {
                if self.m0_carriers {
                    let concrete_cty=if subst.is_empty(){cty}else{self.solve(|solver|solver.instantiate_concrete(cty,subst,source,0))?};
                    if !subst.is_empty(){expr_types.insert(index,concrete_cty);}
                    self.type_name(concrete_cty,source)?;
                } else {
                    self.at_need(source,"NeedsRustTypeRepresentation","This installed source Method has no qualified representation for this semantic type")?;
                }
            } else if !declaration_value {
                if let NormalResult::Value(ty)=normal {
                    let concrete_ty=if subst.is_empty(){ty}else{self.solve(|solver|solver.instantiate_concrete(ty,subst,source,0))?};
                    if !subst.is_empty(){expr_types.insert(index,concrete_ty);}
                    self.type_name(concrete_ty,source)?;
                } else if !(self.m0_carriers && normal==NormalResult::NoNormal) {
                    self.at_need(source,"NeedsRustControlExitLowering","Nonlocal/pending normal exits are outside this source Method")?;
                }
            }
            if self.m0_carriers {
                if let Some(call_idx)=call_idx_opt {
                    let (callee_opt,call_fn_ty,call_args,call_mapping,call_source)={
                        let c=&self.report.bodies.calls[call_idx];
                        (c.callee,c.function_type,c.arguments.clone(),c.source_to_formal.clone(),c.source)
                    };
                    if let Some(callee_decl)=callee_opt {
                        let callee_binders=self.report.headers.iter().find(|h|h.declaration==callee_decl).and_then(|h|match &h.kind {
                            HeaderKind::Function {binders,..}=>Some(binders.clone()),_=>None,
                        }).unwrap_or_default();
                        if !callee_binders.is_empty() {
                            if let Some(mono_name)=self.specialize_generic_call(callee_decl,&callee_binders,call_fn_ty,&call_args,&call_mapping,index,call_source,subst)? {
                                call_targets.insert(call_idx,mono_name);
                            }
                        }
                    }
                }
            }
        }
        Ok(())
    }
    fn specialize_generic_call(&mut self,callee_decl:DeclarationId,callee_binders:&[SemanticBinderId],call_fn_ty:TypeId,call_args:&[usize],call_mapping:&[usize],call_expr_idx:usize,call_source:SourceId,caller_subst:&BTreeMap<SemanticBinderId,TypeId>)->Result<Option<String>> {
        let Some((callee_sig_ty,callee_source,callee_body))=self.index.get(callee_decl).map(|e|(e.signature,e.source,e.body)) else {
            self.at_need(call_source,"NeedsRustCallableDependency","Generic callee lacks a same-session Callable")?;return Ok(None);
        };
        let has_non_in_mode=self.report.headers.iter().find(|h|h.declaration==callee_decl).is_some_and(|h|matches!(&h.kind,HeaderKind::Function {parameters,..} if parameters.iter().any(|p|p.mode.as_deref().is_some_and(|m|m!="in"))));
        if has_non_in_mode {
            self.at_need(callee_source,"NeedsRustParameterPassingMode","Borrow/move/out parameter contracts need their own qualified lowering")?;return Ok(None);
        }
        let norm_sig=self.solve(|solver|solver.normalize(callee_sig_ty,callee_source))?;
        let SemanticType::Function(callee_orig_fn)=self.solve(|solver|solver.copy_type(norm_sig))? else {
            self.at_need(callee_source,"NeedsRustFunctionSignature","Callable signature is not a formed function")?;return Ok(None);
        };
        let concrete_call_fn_ty=self.solve(|solver|solver.instantiate_concrete(call_fn_ty,caller_subst,call_source,0))?;
        let SemanticType::Function(inst_call_fn)=self.solve(|solver|solver.copy_type(concrete_call_fn_ty))? else {
            self.at_need(call_source,"NeedsRustFunctionSignature","Call site signature is not a formed function")?;return Ok(None);
        };
        let target_set:BTreeSet<SemanticBinderId>=callee_binders.iter().copied().collect();
        let mut callee_subst:BTreeMap<SemanticBinderId,TypeId>=BTreeMap::new();
        for (p_pat,p_conc) in callee_orig_fn.parameters.iter().zip(&inst_call_fn.parameters) {
            if let (SemanticArgument::Type(pat_ty),SemanticArgument::Type(conc_ty))=(p_pat,p_conc) {
                self.solve(|solver|solver.match_type_binders(*pat_ty,*conc_ty,&target_set,&mut callee_subst,call_source,0))?;
            }
        }
        for (source_order,&arg_expr_idx) in call_args.iter().enumerate() {
            if let Some(&slot)=call_mapping.get(source_order) {
                if let Some(SemanticArgument::Type(pat_ty))=callee_orig_fn.parameters.get(slot) {
                    if let NormalResult::Value(arg_ty)=self.report.bodies.expressions[arg_expr_idx].normal {
                        let conc_arg_ty=self.solve(|solver|solver.instantiate_concrete(arg_ty,caller_subst,call_source,0))?;
                        self.solve(|solver|solver.match_type_binders(*pat_ty,conc_arg_ty,&target_set,&mut callee_subst,call_source,0))?;
                    }
                }
            }
        }
        self.solve(|solver|solver.match_type_binders(callee_orig_fn.returns,inst_call_fn.returns,&target_set,&mut callee_subst,call_source,0))?;
        if let NormalResult::Value(ret_ty)=self.report.bodies.expressions[call_expr_idx].normal {
            let conc_ret_ty=self.solve(|solver|solver.instantiate_concrete(ret_ty,caller_subst,call_source,0))?;
            self.solve(|solver|solver.match_type_binders(callee_orig_fn.returns,conc_ret_ty,&target_set,&mut callee_subst,call_source,0))?;
        }
        let mut type_args=Vec::with_capacity(callee_binders.len());
        for &binder_id in callee_binders {
            let Some(&raw_ty)=callee_subst.get(&binder_id) else {
                self.at_need(call_source,"NeedsRustGenericRepresentation","Generic call site leaves a type parameter unconstrained")?;return Ok(None);
            };
            let conc_ty=self.solve(|solver|solver.instantiate_concrete(raw_ty,caller_subst,call_source,0))?;
            let is_unres=self.solve(|solver|solver.unresolved(conc_ty))?;
            let has_free=self.solve(|solver|solver.has_free_type_parameter(conc_ty,0))?;
            if is_unres||has_free {
                self.at_need(call_source,"NeedsRustGenericRepresentation","Generic type argument is not a closed monomorphic type")?;return Ok(None);
            }
            callee_subst.insert(binder_id,conc_ty);
            type_args.push(conc_ty);
        }
        for idx in 0..self.mono_instances.len() {
            if self.mono_instances[idx].declaration==callee_decl && self.mono_instances[idx].type_args.len()==type_args.len() {
                let mut all_equal=true;
                for arg_idx in 0..type_args.len() {
                    let a=type_args[arg_idx];let b=self.mono_instances[idx].type_args[arg_idx];
                    let eq=matches!(self.solve(|solver|solver.probe(|solver|solver.unify(a,b,call_source))),Ok(Relation::Equal));
                    if !eq {all_equal=false;break;}
                }
                if all_equal {
                    return Ok(Some(self.budget.copy(&self.mono_instances[idx].fn_name)?));
                }
            }
        }
        if self.active_mono_stack.contains(&callee_decl) {
            self.at_need(call_source,"NeedsRustGenericRepresentation","Polymorphic recursion is outside M0 finite monomorphization")?;
            return Ok(None);
        }
        let header_param_tys:Vec<TypeId>=self.report.headers.iter().find(|h|h.declaration==callee_decl).and_then(|h|match &h.kind {
            HeaderKind::Function {parameters,..}=>Some(parameters.iter().map(|p|p.ty).collect()),_=>None,
        }).unwrap_or_default();
        let mut param_types=Vec::with_capacity(header_param_tys.len());
        for p_ty in header_param_tys {
            let conc_p_ty=self.solve(|solver|solver.instantiate_concrete(p_ty,&callee_subst,callee_source,0))?;
            if self.type_name(conc_p_ty,callee_source)?.is_none() {return Ok(None);}
            param_types.push(conc_p_ty);
        }
        let return_ty=self.solve(|solver|solver.instantiate_concrete(callee_orig_fn.returns,&callee_subst,callee_source,0))?;
        if self.type_name(return_ty,callee_source)?.is_none() {return Ok(None);}
        let fn_name=self.fresh("mono_fn")?;
        let inst_idx=self.mono_instances.len();
        self.mono_instances.push(MonoFunctionInstance {
            declaration:callee_decl,type_args,fn_name:self.budget.copy(&fn_name)?,param_types,return_ty,
            expr_types:BTreeMap::new(),call_targets:BTreeMap::new(),
        });
        self.active_mono_stack.push(callee_decl);
        let mut expr_types=BTreeMap::new();
        let mut call_targets=BTreeMap::new();
        self.plan_body_with_subst(callee_body,&callee_subst,&mut expr_types,&mut call_targets)?;
        self.active_mono_stack.pop();
        self.mono_instances[inst_idx].expr_types=expr_types;
        self.mono_instances[inst_idx].call_targets=call_targets;
        if !self.result.dependencies.iter().any(|d|d.declaration==callee_decl.index()) {
            let seed=&self.report.names.declarations[callee_decl.index()];let module=seed.module.index();
            let entry=self.index.get(callee_decl).unwrap();self.budget.charge(entry.direct_calls.len()*32+256)?;
            self.result.dependencies.push(RustDeclarationDependency {source_module:module,declaration:callee_decl.index(),source_revision:self.budget.copy(&self.report.names.modules[module].source_revision)?,callees:entry.direct_calls.iter().map(|id|id.index()).collect()});
        }
        Ok(Some(fn_name))
    }
    fn plan(&mut self)->Result<()> {
        self.budget.charge(self.required.len()*32)?;let required=self.required.iter().copied().collect::<Vec<_>>();
        let mut mono_bodies=Vec::new();
        for declaration in required {
            if let Some(&(ty,body,source))=self.pure_constants.get(&declaration) {
                self.type_name(ty,source)?;
                let name=self.fresh("const")?;self.budget.charge(96)?;self.function_names.insert(declaration,name);
                let mut queue=vec![body];let mut visited=BTreeSet::new();let mut deps=BTreeSet::new();
                while let Some(index)=queue.pop() {
                    self.budget.work(1)?;if !visited.insert(index){continue;}
                    let summary=&self.report.bodies.expressions[index];let source=summary.source;let normal=summary.normal;
                    let decl_target=if let ValueRelation::Declaration(target)=summary.value {Some(target.index())} else {None};
                    self.budget.charge(summary.children.len()*32)?;queue.extend(summary.children.iter().copied());
                    if let Some(t)=decl_target {deps.insert(t);}
                    else if let NormalResult::Value(ty)=normal{self.type_name(ty,source)?;}
                    else{self.at_need(source,"NeedsRustControlExitLowering","Nonlocal/pending normal exits are outside this source Method")?;}
                }
                let seed=&self.report.names.declarations[declaration.index()];let module=seed.module.index();
                self.result.dependencies.push(RustDeclarationDependency {source_module:module,declaration:declaration.index(),source_revision:self.budget.copy(&self.report.names.modules[module].source_revision)?,callees:deps.into_iter().collect()});
                continue;
            }
            let entry=self.index.get(declaration).unwrap();let (ty,source,body)=(entry.signature,entry.source,entry.body);
            let has_non_in=self.report.headers.iter().find(|header|header.declaration==declaration).is_some_and(|header|matches!(&header.kind,HeaderKind::Function {parameters,..} if parameters.iter().any(|parameter|parameter.mode.as_deref().is_some_and(|mode|mode!="in"))));
            let ty=self.solve(|solver|solver.normalize(ty,source))?;
            let node=self.solve(|solver|solver.copy_type(ty))?;
            let SemanticType::Function(function)=node else{self.at_need(source,"NeedsRustFunctionSignature","Callable signature is not a formed function")?;continue;};
            if !function.binders.is_empty() {
                if !self.m0_carriers || self.roots.iter().any(|r|r.declaration==declaration) {
                    self.at_need(source,"NeedsRustGenericRepresentation","This source Method needs a monomorphic instantiated signature")?;
                }
                continue;
            }
            if has_non_in {
                self.at_need(source,"NeedsRustParameterPassingMode","Borrow/move/out parameter contracts need their own qualified lowering")?;
            }
            for argument in &function.parameters {
                if let SemanticArgument::Type(ty)=argument{self.type_name(*ty,source)?;}else{self.at_need(source,"NeedsRustSemanticArgument","Runtime parameter expansion is not lowered")?;}
            }
            self.type_name(function.returns,source)?;
            let name=self.fresh("function")?;self.budget.charge(96)?;self.function_names.insert(declaration,name);
            mono_bodies.push((declaration,body));
        }
        let mut expr_types=BTreeMap::new();
        let mut call_targets=BTreeMap::new();
        for (declaration,body) in mono_bodies {
            self.plan_body_with_subst(body,&BTreeMap::new(),&mut expr_types,&mut call_targets)?;
            let seed=&self.report.names.declarations[declaration.index()];let module=seed.module.index();
            let entry=self.index.get(declaration).unwrap();self.budget.charge(entry.direct_calls.len()*32+256)?;
            self.result.dependencies.push(RustDeclarationDependency {source_module:module,declaration:declaration.index(),source_revision:self.budget.copy(&self.report.names.modules[module].source_revision)?,callees:entry.direct_calls.iter().map(|id|id.index()).collect()});
        }
        self.mono_expr_types=expr_types;
        self.mono_call_targets=call_targets;
        for name in self.parameters.fields.keys() {
            self.budget.work(1)?;
            if !self.field_names.contains_key(name) {self.blocked=true;issue(&mut self.budget,&mut self.result.needs,"","/parameters/fieldNameMappings","NeedsRustFieldMappingTarget","A field mapping has no supported structural field occurrence")?;}
        }
        Ok(())
    }
    fn source_map(&mut self,declaration:DeclarationId,start_line:usize,end_line:usize)->Result<()> {
        let src_id=self.index.get(declaration).map(|e|e.source).or_else(||self.pure_constants.get(&declaration).map(|c|c.2)).unwrap();
        let source=self.report.types.source(src_id);let seed=&self.report.names.declarations[declaration.index()];
        let pointer=source.origin.as_ref().map(|origin|origin.pointer.as_str()).unwrap_or(&source.expanded_path);
        self.budget.charge(256)?;
        self.result.source_map.push(RustSourceMapping {source_module:source.module.index(),declaration:declaration.index(),definition:self.budget.copy(&seed.name)?,
            source_pointer:self.budget.copy(pointer)?,source_revision:self.budget.copy(&self.report.names.modules[source.module.index()].source_revision)?,
            artifact:self.budget.copy("lib.rs")?,start_line,end_line});Ok(())
    }
    fn source(&mut self)->Result<()> {
        let Some(context)=self.result.context.as_ref() else{return Ok(());};
        let crate_literal=crate::rust_syntax::text_literal(&context.crate_name,&mut self.budget)?;
        let mut output=formatted(&mut self.budget,format_args!("#![crate_name = {crate_literal}]\n#![crate_type = \"lib\"]\n#![forbid(unsafe_code)]\n\n"))?;
        let mut line=output.bytes().filter(|byte|*byte==b'\n').count()+1;
        for index in 0..self.records.len() {
            let record=&self.records[index];let source=record.source;
            let mut fields=Vec::new();for (name,ty) in &record.fields{fields.push(formatted(&mut self.budget,format_args!("pub {name}: {ty}"))?);}
            let fields=joined(&mut self.budget,&fields,", ")?;
            let derive=if self.m0_carriers {"#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]"} else {"#[derive(Clone)]"};
            let value=formatted(&mut self.budget,format_args!("{derive}\npub struct {} {{ {fields} }}\n\n",record.name))?;
            let start=line;line+=value.bytes().filter(|byte|*byte==b'\n').count();append(&mut self.budget,&mut output,&value)?;
            if let Some(owner)=self.report.types.source(source).owner{self.source_map(owner,start,line-1)?;}
        }
        for index in 0..self.variants.len() {
            let variant=&self.variants[index];let source=variant.source;
            let mut arms=Vec::new();
            for (case_name,payload_ty) in &variant.cases {
                arms.push(formatted(&mut self.budget,format_args!("{case_name}({payload_ty})"))?);
            }
            let arms=joined(&mut self.budget,&arms,", ")?;
            let value=formatted(&mut self.budget,format_args!("#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]\npub enum {} {{ {arms} }}\n\n",variant.name))?;
            let start=line;line+=value.bytes().filter(|byte|*byte==b'\n').count();append(&mut self.budget,&mut output,&value)?;
            if let Some(owner)=self.report.types.source(source).owner{self.source_map(owner,start,line-1)?;}
        }
        self.budget.charge(self.required.len()*32)?;let declarations=self.required.iter().copied().collect::<Vec<_>>();
        for declaration in declarations {
            if let Some(&(ty,body,src_id))=self.pure_constants.get(&declaration) {
                let returns=self.budget.copy(self.type_names.get(&ty).expect("Planned constant type"))?;
                let body={let mut emitter=ExpressionEmitter {report:&self.report,types:&self.type_names,fields:&self.field_names,variant_cases:&self.variant_cases,functions:&self.function_names,pure_constants:&self.pure_constants,expr_type_overrides:Some(&self.mono_expr_types),call_target_overrides:Some(&self.mono_call_targets),m0_carriers:self.m0_carriers,budget:&mut self.budget};emitter.expression(body)};
                let body=match body {Ok(body)=>body,Err(error) if error.code=="ResourceLimit"=>return Err(error),Err(error)=>{
                    self.at_need(src_id,&error.code,&error.message)?;continue;
                }};
                let start=line;
                let value=formatted(&mut self.budget,format_args!("fn {}() -> {returns} {{ {body} }}\n\n",self.function_names[&declaration]))?;
                line+=value.bytes().filter(|byte|*byte==b'\n').count();append(&mut self.budget,&mut output,&value)?;self.source_map(declaration,start,line-1)?;
                continue;
            }
            if !self.function_names.contains_key(&declaration) {continue;}
            let header=self.report.headers.iter().find(|header|header.declaration==declaration).unwrap();let HeaderKind::Function {parameters,..}=&header.kind else{unreachable!()};
            self.budget.charge(parameters.len()*64)?;let parameter_data=parameters.iter().map(|parameter|(parameter.binding,parameter.ty)).collect::<Vec<_>>();
            let entry=self.index.get(declaration).unwrap();let (signature,body)=(entry.signature,entry.body);
            let SemanticType::Function(function)=self.report.types.get(signature) else{unreachable!()};
            let returns=self.budget.copy(self.type_names.get(&function.returns).expect("Planned return type"))?;
            let mut parameters=Vec::new();
            for (binding,ty) in &parameter_data {parameters.push(formatted(&mut self.budget,format_args!("__gift_b_{}: {}",binding.index(),self.type_names[ty]))?);}
            let parameters=joined(&mut self.budget,&parameters,", ")?;
            let raw_decl_name=self.report.names.declarations.get(declaration.index()).map(|d|d.name.as_str()).unwrap_or("");
            let body=if self.m0_carriers && raw_decl_name.starts_with("__gift_prim_") {
                let v0=parameter_data.first().map(|(b,_)|format!("__gift_b_{}", b.index())).unwrap_or_default();
                let v1=parameter_data.get(1).map(|(b,_)|format!("__gift_b_{}", b.index())).unwrap_or_default();
                match raw_decl_name {
                    "__gift_prim_neg"=>formatted(&mut self.budget,format_args!("(-({v0}))")),
                    "__gift_prim_add"=>formatted(&mut self.budget,format_args!("(({v0}) + ({v1}))")),
                    "__gift_prim_sub"=>formatted(&mut self.budget,format_args!("(({v0}) - ({v1}))")),
                    "__gift_prim_mul"=>formatted(&mut self.budget,format_args!("(({v0}) * ({v1}))")),
                    "__gift_prim_lt"=>formatted(&mut self.budget,format_args!("(({v0}) < ({v1}))")),
                    "__gift_prim_le"=>formatted(&mut self.budget,format_args!("(({v0}) <= ({v1}))")),
                    "__gift_prim_gt"=>formatted(&mut self.budget,format_args!("(({v0}) > ({v1}))")),
                    "__gift_prim_ge"=>formatted(&mut self.budget,format_args!("(({v0}) >= ({v1}))")),
                    "__gift_prim_eq"=>formatted(&mut self.budget,format_args!("(({v0}) == ({v1}))")),
                    "__gift_prim_ne"=>formatted(&mut self.budget,format_args!("(({v0}) != ({v1}))")),
                    _=>{let mut emitter=ExpressionEmitter {report:&self.report,types:&self.type_names,fields:&self.field_names,variant_cases:&self.variant_cases,functions:&self.function_names,pure_constants:&self.pure_constants,expr_type_overrides:Some(&self.mono_expr_types),call_target_overrides:Some(&self.mono_call_targets),m0_carriers:self.m0_carriers,budget:&mut self.budget};emitter.expression(body)},
                }
            } else {let mut emitter=ExpressionEmitter {report:&self.report,types:&self.type_names,fields:&self.field_names,variant_cases:&self.variant_cases,functions:&self.function_names,pure_constants:&self.pure_constants,expr_type_overrides:Some(&self.mono_expr_types),call_target_overrides:Some(&self.mono_call_targets),m0_carriers:self.m0_carriers,budget:&mut self.budget};emitter.expression(body)};
            let body=match body {Ok(body)=>body,Err(error) if error.code=="ResourceLimit"=>return Err(error),Err(error)=>{
                self.at_need(self.index.get(declaration).unwrap().source,&error.code,&error.message)?;continue;
            }};
            let start=line;
            let value=formatted(&mut self.budget,format_args!("fn {}({parameters}) -> {returns} {{ {body} }}\n\n",self.function_names[&declaration]))?;
            line+=value.bytes().filter(|byte|*byte==b'\n').count();append(&mut self.budget,&mut output,&value)?;self.source_map(declaration,start,line-1)?;
        }
        for inst_idx in 0..self.mono_instances.len() {
            let declaration=self.mono_instances[inst_idx].declaration;
            let fn_name=self.budget.copy(&self.mono_instances[inst_idx].fn_name)?;
            let return_ty=self.mono_instances[inst_idx].return_ty;
            let param_types=self.mono_instances[inst_idx].param_types.clone();
            let header=self.report.headers.iter().find(|header|header.declaration==declaration).unwrap();
            let HeaderKind::Function {parameters,..}=&header.kind else{unreachable!()};
            self.budget.charge(parameters.len()*64)?;
            let bindings:Vec<_>=parameters.iter().map(|p|p.binding).collect();
            let entry=self.index.get(declaration).unwrap();let (src_id,body)=(entry.source,entry.body);
            let returns=self.budget.copy(self.type_names.get(&return_ty).expect("Planned monomorphized return type"))?;
            let mut param_strs=Vec::new();
            for (binding,ty) in bindings.iter().copied().zip(param_types) {
                param_strs.push(formatted(&mut self.budget,format_args!("__gift_b_{}: {}",binding.index(),self.type_names[&ty]))?);
            }
            let parameters_joined=joined(&mut self.budget,&param_strs,", ")?;
            let raw_mono_name=self.report.names.declarations.get(declaration.index()).map(|d|d.name.as_str()).unwrap_or("");
            let body_res=if self.m0_carriers && (raw_mono_name=="__gift_prim_eq" || raw_mono_name=="__gift_prim_ne") && bindings.len()==2 {
                let v0=format!("__gift_b_{}", bindings[0].index());
                let v1=format!("__gift_b_{}", bindings[1].index());
                let op=if raw_mono_name=="__gift_prim_eq" {"=="} else {"!="};
                formatted(&mut self.budget,format_args!("(({v0}) {op} ({v1}))"))
            } else {
                let inst=&self.mono_instances[inst_idx];
                let mut emitter=ExpressionEmitter {
                    report:&self.report,types:&self.type_names,fields:&self.field_names,variant_cases:&self.variant_cases,
                    functions:&self.function_names,pure_constants:&self.pure_constants,
                    expr_type_overrides:Some(&inst.expr_types),call_target_overrides:Some(&inst.call_targets),
                    m0_carriers:self.m0_carriers,budget:&mut self.budget,
                };
                emitter.expression(body)
            };
            let body_code=match body_res {Ok(b)=>b,Err(error) if error.code=="ResourceLimit"=>return Err(error),Err(error)=>{
                self.at_need(src_id,&error.code,&error.message)?;continue;
            }};
            let start=line;
            let value=formatted(&mut self.budget,format_args!("fn {fn_name}({parameters_joined}) -> {returns} {{ {body_code} }}\n\n"))?;
            line+=value.bytes().filter(|byte|*byte==b'\n').count();append(&mut self.budget,&mut output,&value)?;self.source_map(declaration,start,line-1)?;
        }
        for index in 0..self.roots.len() {
            let root=&self.roots[index];let declaration=root.declaration;
            if let Some(&(ty,_,_))=self.pure_constants.get(&declaration) {
                let start=line;
                let value=formatted(&mut self.budget,format_args!("pub fn {}() -> {} {{ {}() }}\n\n",root.spelling,self.type_names[&ty],self.function_names[&declaration]))?;
                line+=value.bytes().filter(|byte|*byte==b'\n').count();append(&mut self.budget,&mut output,&value)?;
                self.budget.charge(root.route.iter().map(|hop|hop.export.len()*6+hop.via_import.as_ref().map_or(0,|alias|alias.len()*6)+192).sum::<usize>()+256)?;
                self.result.exports.push(RustExport {root_id:self.budget.copy(&root.root_id)?,export:self.budget.copy(&root.name)?,
                    rust_name:self.budget.copy(root.spelling.strip_prefix("r#").unwrap())?,root_module:root.module,declaration:declaration.index(),route:root.route.clone()});
                self.source_map(declaration,start,line-1)?;
                continue;
            }
            let header=self.report.headers.iter().find(|header|header.declaration==declaration).unwrap();
            let HeaderKind::Function {parameters,..}=&header.kind else{unreachable!()};let mut arguments=Vec::new();let mut signature=Vec::new();
            for (position,parameter) in parameters.iter().enumerate() {
                let name=formatted(&mut self.budget,format_args!("__gift_argument_{position}"))?;
                signature.push(formatted(&mut self.budget,format_args!("{name}: {}",self.type_names[&parameter.ty]))?);arguments.push(name);
            }
            let entry=self.index.get(declaration).unwrap();let SemanticType::Function(function)=self.report.types.get(entry.signature) else{unreachable!()};
            let arguments=joined(&mut self.budget,&arguments,", ")?;let signature=joined(&mut self.budget,&signature,", ")?;
            let start=line;
            let value=formatted(&mut self.budget,format_args!("pub fn {}({signature}) -> {} {{ {}({arguments}) }}\n\n",root.spelling,self.type_names[&function.returns],self.function_names[&declaration]))?;
            line+=value.bytes().filter(|byte|*byte==b'\n').count();append(&mut self.budget,&mut output,&value)?;
            self.budget.charge(root.route.iter().map(|hop|hop.export.len()*6+hop.via_import.as_ref().map_or(0,|alias|alias.len()*6)+192).sum::<usize>()+256)?;
            self.result.exports.push(RustExport {root_id:self.budget.copy(&root.root_id)?,export:self.budget.copy(&root.name)?,
                rust_name:self.budget.copy(root.spelling.strip_prefix("r#").unwrap())?,root_module:root.module,declaration:declaration.index(),route:root.route.clone()});
            self.source_map(declaration,start,line-1)?;
        }
        if !self.blocked {
            self.budget.charge(128)?;
            self.result.artifacts.push(Artifact {path:self.budget.copy("lib.rs")?,content:output});
            if self.m0_carriers && self.target_mode == EmitTargetMode::LegacyDualM0 {
                if let Ok(js_content)=self.emit_m0_js_module() {
                    self.result.artifacts.push(Artifact {path:self.budget.copy("index.mjs")?,content:js_content});
                }
            }
            self.result.members_complete=true;
        }
        else{self.result.source_map.clear();self.result.exports.clear();}
        Ok(())
    }
    fn emit_m0_js_module(&mut self)->Result<String> {
        let mut out=self.budget.copy("// Generated by Gift M0 Dual-Target Emitter (design-converged CallableAnalysis)\n")?;
        let declarations=self.required.iter().copied().collect::<Vec<_>>();
        for declaration in declarations {
            if let Some(&(_,body,_))=self.pure_constants.get(&declaration) {
                let expr={let mut em=JsExpressionEmitter {report:&self.report,fields:&self.field_names,functions:&self.function_names,pure_constants:&self.pure_constants,call_target_overrides:Some(&self.mono_call_targets),budget:&mut self.budget};em.expression(body)?};
                let line=formatted(&mut self.budget,format_args!("function {}() {{ return {expr}; }}\n",self.function_names[&declaration]))?;
                append(&mut self.budget,&mut out,&line)?;
                continue;
            }
            if !self.function_names.contains_key(&declaration) {continue;}
            let header=self.report.headers.iter().find(|header|header.declaration==declaration).unwrap();
            let HeaderKind::Function {parameters,..}=&header.kind else{continue;};
            let mut params=Vec::new();
            for p in parameters {params.push(formatted(&mut self.budget,format_args!("__gift_b_{}",p.binding.index()))?);}
            let params=joined(&mut self.budget,&params,", ")?;
            let entry=self.index.get(declaration).unwrap();
            let expr={let mut em=JsExpressionEmitter {report:&self.report,fields:&self.field_names,functions:&self.function_names,pure_constants:&self.pure_constants,call_target_overrides:Some(&self.mono_call_targets),budget:&mut self.budget};em.expression(entry.body)?};
            let line=formatted(&mut self.budget,format_args!("function {}({params}) {{ return {expr}; }}\n",self.function_names[&declaration]))?;
            append(&mut self.budget,&mut out,&line)?;
        }
        for inst_idx in 0..self.mono_instances.len() {
            let declaration=self.mono_instances[inst_idx].declaration;
            let fn_name=self.budget.copy(&self.mono_instances[inst_idx].fn_name)?;
            let header=self.report.headers.iter().find(|header|header.declaration==declaration).unwrap();
            let HeaderKind::Function {parameters,..}=&header.kind else{continue;};
            let mut params=Vec::new();
            for p in parameters {params.push(formatted(&mut self.budget,format_args!("__gift_b_{}",p.binding.index()))?);}
            let params=joined(&mut self.budget,&params,", ")?;
            let entry=self.index.get(declaration).unwrap();
            let expr={
                let inst=&self.mono_instances[inst_idx];
                let mut em=JsExpressionEmitter {report:&self.report,fields:&self.field_names,functions:&self.function_names,pure_constants:&self.pure_constants,call_target_overrides:Some(&inst.call_targets),budget:&mut self.budget};
                em.expression(entry.body)?
            };
            let line=formatted(&mut self.budget,format_args!("function {fn_name}({params}) {{ return {expr}; }}\n"))?;
            append(&mut self.budget,&mut out,&line)?;
        }
        for root in &self.roots {
            let declaration=root.declaration;
            let export_name=root.spelling.strip_prefix("r#").unwrap_or(&root.spelling);
            if self.pure_constants.contains_key(&declaration) {
                let line=formatted(&mut self.budget,format_args!("export function {export_name}() {{ return {}(); }}\n",self.function_names[&declaration]))?;
                append(&mut self.budget,&mut out,&line)?;
                continue;
            }
            let header=self.report.headers.iter().find(|header|header.declaration==declaration).unwrap();
            let HeaderKind::Function {parameters,..}=&header.kind else{continue;};
            let mut args=Vec::new();
            for (pos,_) in parameters.iter().enumerate() {args.push(formatted(&mut self.budget,format_args!("__gift_arg_{pos}"))?);}
            let args_str=joined(&mut self.budget,&args,", ")?;
            let line=formatted(&mut self.budget,format_args!("export function {export_name}({args_str}) {{ return {}({args_str}); }}\n",self.function_names[&declaration]))?;
            append(&mut self.budget,&mut out,&line)?;
        }
        Ok(out)
    }
    fn finish(mut self)->RustGenerationSession {
        self.result.state=if !self.result.problems.is_empty(){RustGenerationState::Rejected}else if self.result.members_complete&&self.result.needs.is_empty(){RustGenerationState::Complete}else{RustGenerationState::Needs};
        RustGenerationSession {resolution:self.report,result:self.result,budget:self.budget}
    }
}
fn append(budget:&mut Budget,output:&mut String,value:&str)->Result<()> {budget.work(value.len()/16+1)?;budget.charge(value.len().saturating_mul(2)+64)?;output.push_str(value);Ok(())}

struct ExpressionEmitter<'a> {
    report:&'a SignatureResolution,types:&'a BTreeMap<TypeId,String>,fields:&'a BTreeMap<String,String>,variant_cases:&'a BTreeMap<(String,String),String>,functions:&'a BTreeMap<DeclarationId,String>,pure_constants:&'a BTreeMap<DeclarationId,(TypeId,usize,SourceId)>,expr_type_overrides:Option<&'a BTreeMap<usize,TypeId>>,call_target_overrides:Option<&'a BTreeMap<usize,String>>,m0_carriers:bool,budget:&'a mut Budget,
}
impl ExpressionEmitter<'_> {
    fn expr_ty(&self,index:usize)->Option<TypeId> {
        if let Some(ty)=self.expr_type_overrides.and_then(|m|m.get(&index).copied()) {return Some(ty);}
        match self.report.bodies.expressions[index].normal {NormalResult::Value(ty)=>Some(ty),_=>None}
    }
    fn expression(&mut self,index:usize)->Result<String> {
        self.budget.work(1)?;let report=self.report;let summary=&report.bodies.expressions[index];let source=report.types.source(summary.source);
        let unsupported=||fail("NeedsRustExpressionLowering",&source.expanded_path,"This checked expression has no lowering in the installed Rust source Method");
        match &summary.value {
            ValueRelation::Binding(binding)=>formatted(self.budget,format_args!("__gift_b_{}.clone()",binding.index())),
            ValueRelation::Declaration(target) if self.m0_carriers && self.pure_constants.contains_key(target)=>{
                formatted(self.budget,format_args!("{}()",self.functions[target]))
            },
            ValueRelation::Let {binding,initializer,continuation}=>{
                let initializer=self.expression(*initializer)?;let continuation=self.expression(*continuation)?;
                formatted(self.budget,format_args!("{{ let __gift_b_{} = {initializer}; {continuation} }}",binding.index()))
            },
            ValueRelation::Choose(branches) if source.syntax.get("op").or_else(||source.syntax.get("tag")).and_then(Node::as_str)==Some("if")&&branches.len()==2&&summary.children.len()==3=>{
                let condition=self.expression(summary.children[0])?;let yes=self.expression(branches[0])?;let no=self.expression(branches[1])?;
                formatted(self.budget,format_args!("{{ let __gift_condition_{index} = {condition}; if __gift_condition_{index} {{ {yes} }} else {{ {no} }} }}"))
            },
            ValueRelation::Record(fields)=>{
                let Some(ty)=self.expr_ty(index) else{return Err(unsupported());};let mut statements=String::new();let mut members=Vec::new();
                for (position,(name,expression)) in fields.iter().enumerate() {
                    let value=self.expression(*expression)?;let statement=formatted(self.budget,format_args!("let __gift_member_{index}_{position} = {value}; "))?;append(self.budget,&mut statements,&statement)?;
                    members.push(formatted(self.budget,format_args!("{}: __gift_member_{index}_{position}",self.fields[name]))?);
                }
                let members=joined(self.budget,&members,", ")?;formatted(self.budget,format_args!("{{ {statements} {} {{ {members} }} }}",self.types[&ty]))
            },
            ValueRelation::Field {receiver,name}=>{
                let value=self.expression(*receiver)?;formatted(self.budget,format_args!("{{ let __gift_receiver_{index} = {value}; __gift_receiver_{index}.{}.clone() }}",self.fields[name]))
            },
            ValueRelation::RecordUpdate {receiver,fields} if self.m0_carriers=>{
                let Some(ty)=self.expr_ty(index) else{return Err(unsupported());};
                let recv_expr=self.expression(*receiver)?;
                let mut statements=formatted(self.budget,format_args!("let __gift_base_{index} = {recv_expr}; "))?;
                let mut members=Vec::new();
                for (position,(name,expression)) in fields.iter().enumerate() {
                    let value=self.expression(*expression)?;
                    let statement=formatted(self.budget,format_args!("let __gift_upd_{index}_{position} = {value}; "))?;
                    append(self.budget,&mut statements,&statement)?;
                    members.push(formatted(self.budget,format_args!("{}: __gift_upd_{index}_{position}",self.fields[name]))?);
                }
                members.push(formatted(self.budget,format_args!("..__gift_base_{index}"))?);
                let members=joined(self.budget,&members,", ")?;
                formatted(self.budget,format_args!("{{ {statements} {} {{ {members} }} }}",self.types[&ty]))
            },
            ValueRelation::Region {bindings,result} if self.m0_carriers=>{
                let mut statements=String::new();
                for (binding,initializer) in bindings {
                    let init_expr=self.expression(*initializer)?;
                    let stmt=formatted(self.budget,format_args!("let __gift_b_{} = {init_expr}; ",binding.index()))?;
                    append(self.budget,&mut statements,&stmt)?;
                }
                let res_expr=self.expression(*result)?;
                formatted(self.budget,format_args!("{{ {statements} {res_expr} }}"))
            },
            ValueRelation::Call(call_idx)=>{
                let call=&report.bodies.calls[*call_idx];
                if self.m0_carriers && call.callee.is_none() {
                    if let ValueRelation::Constructor {ty,name}=&report.bodies.expressions[call.callee_value].value {
                        let cty=self.expr_type_overrides.and_then(|m|m.get(&call.callee_value).copied()).unwrap_or(*ty);
                        let enum_name=self.types.get(&cty).ok_or_else(unsupported)?;
                        let case_name=self.variant_cases.get(&(enum_name.clone(),name.clone())).ok_or_else(unsupported)?;
                        let payload_expr=if call.arguments.is_empty() {
                            self.budget.copy("()")?
                        } else if call.arguments.len()==1 {
                            self.expression(call.arguments[0])?
                        } else {
                            return Err(unsupported());
                        };
                        return formatted(self.budget,format_args!("{enum_name}::{case_name}({payload_expr})"));
                    }
                }
                let Some(declaration)=call.callee else{return Err(unsupported());};
                let callee_fn=self.call_target_overrides.and_then(|m|m.get(call_idx)).or_else(||self.functions.get(&declaration)).ok_or_else(unsupported)?;
                self.budget.charge(call.arguments.len()*64+64)?;let mut formal=vec![String::new();call.arguments.len()];let mut statements=String::new();
                for (source_order,argument) in call.arguments.iter().enumerate() {
                    let value=self.expression(*argument)?;let name=formatted(self.budget,format_args!("__gift_call_{index}_{source_order}"))?;
                    let statement=formatted(self.budget,format_args!("let {name} = {value}; "))?;append(self.budget,&mut statements,&statement)?;
                    let slot=call.source_to_formal[source_order];if slot>=formal.len()||!formal[slot].is_empty(){return Err(fail("RustLoweringInvariant",&source.expanded_path,"CallFact is not a formal permutation"));}formal[slot]=name;
                }
                if formal.iter().any(String::is_empty){return Err(fail("RustLoweringInvariant",&source.expanded_path,"Missing formal slot"));}
                let arguments=joined(self.budget,&formal,", ")?;formatted(self.budget,format_args!("{{ {statements} {callee_fn}({arguments}) }}"))
            },
            ValueRelation::Assign {binding,value} if self.m0_carriers=>{
                let val_expr=self.expression(*value)?;
                formatted(self.budget,format_args!("{{ __gift_b_{} = {val_expr}; () }}",binding.index()))
            },
            ValueRelation::Loop {condition,body} if self.m0_carriers=>{
                let cond_expr=self.expression(*condition)?;
                let body_expr=self.expression(*body)?;
                formatted(self.budget,format_args!("{{ while {cond_expr} {{ let _ = {body_expr}; }} () }}"))
            },
            ValueRelation::Choose(branches) if self.m0_carriers && source.syntax.get("op").and_then(Node::as_str)==Some("if") && (branches.len()==1 || (branches.len()==2 && source.syntax.get("else").is_some()))=>{
                let condition=self.expression(summary.children[0])?;
                let yes=self.expression(branches[0])?;
                if branches.len()==2 {
                    let no=self.expression(branches[1])?;
                    formatted(self.budget,format_args!("{{ if {condition} {{ let _ = {yes}; }} else {{ let _ = {no}; }} () }}"))
                } else {
                    formatted(self.budget,format_args!("{{ if {condition} {{ let _ = {yes}; }} () }}"))
                }
            },
            ValueRelation::Forward(child) if self.m0_carriers=>{
                if source.syntax.get("op").and_then(Node::as_str)==Some("return") {
                    let val_expr=self.expression(*child)?;
                    formatted(self.budget,format_args!("return {val_expr}"))
                } else {
                    self.expression(*child)
                }
            },
            ValueRelation::Sequence {steps,result}=>{
                let mut statements=String::new();
                for step in steps {
                    if Some(*step)==*result{continue;}
                    let step_summary=&report.bodies.expressions[*step];
                    let value=match &step_summary.value {
                        ValueRelation::Initialize {binding,initializer}=>{
                            let initializer=self.expression(*initializer)?;
                            let is_mut=self.m0_carriers && report.names.lexical.bindings[binding.index()].mutable;
                            let kw=if is_mut {"let mut"} else {"let"};
                            formatted(self.budget,format_args!("{kw} __gift_b_{} = {initializer}; ",binding.index()))?
                        },
                        ValueRelation::Assign {binding,value} if self.m0_carriers=>{
                            let val_expr=self.expression(*value)?;
                            formatted(self.budget,format_args!("__gift_b_{} = {val_expr}; ",binding.index()))?
                        },
                        ValueRelation::Loop {condition,body} if self.m0_carriers=>{
                            let cond_expr=self.expression(*condition)?;
                            let body_expr=self.expression(*body)?;
                            formatted(self.budget,format_args!("while {cond_expr} {{ let _ = {body_expr}; }} "))?
                        },
                        _=>{
                            let step_op=report.types.source(step_summary.source).syntax.get("op").and_then(Node::as_str).unwrap_or("");
                            if self.m0_carriers && matches!(step_op,"break"|"continue"|"return") {
                                let ctrl=self.expression(*step)?;
                                formatted(self.budget,format_args!("{ctrl}; "))?
                            } else {
                                let value=self.expression(*step)?;
                                formatted(self.budget,format_args!("let _ = {value}; "))?
                            }
                        }
                    };
                    append(self.budget,&mut statements,&value)?;
                }
                let result=match result {Some(result)=>self.expression(*result)?,None=>self.budget.copy("()")?};formatted(self.budget,format_args!("{{ {statements} {result} }}"))
            },
            ValueRelation::Variant {name,payload} if self.m0_carriers=>{
                let Some(ty)=self.expr_ty(index) else{return Err(unsupported());};
                let enum_name=self.types.get(&ty).ok_or_else(unsupported)?;
                let case_name=self.variant_cases.get(&(enum_name.clone(),name.clone())).ok_or_else(unsupported)?;
                let payload_expr=self.expression(*payload)?;
                formatted(self.budget,format_args!("{enum_name}::{case_name}({payload_expr})"))
            },
            ValueRelation::Match {subject,arms} if self.m0_carriers=>{
                let Some(subj_ty)=self.expr_ty(*subject) else{return Err(unsupported());};
                let enum_name=self.types.get(&subj_ty).ok_or_else(unsupported)?;
                let is_list=enum_name.starts_with("::std::vec::Vec<");
                let subj_expr=self.expression(*subject)?;
                if is_list {
                    let mut chain=self.budget.copy("unreachable!()")?;
                    for (arm_source,body_idx) in arms.iter().rev() {
                        let arm_node=&report.types.source(*arm_source).syntax;
                        let body_expr=self.expression(*body_idx)?;
                        let Some(pat)=arm_node.get("pattern") else {return Err(unsupported());};
                        match pat.get("tag").and_then(Node::as_str).unwrap_or("") {
                            "wildcard"=>chain=formatted(self.budget,format_args!("{{ {body_expr} }}"))?,
                            "bind"=>{
                                let bind_var=report.bodies.pattern_values.iter().find(|pv|pv.arm==*arm_source&&pv.projection.is_empty())
                                    .map(|pv|format!("__gift_b_{}",pv.binding.index()))
                                    .unwrap_or_else(||"_".into());
                                chain=formatted(self.budget,format_args!("{{ let {bind_var} = __gift_match_{index}.clone(); {body_expr} }}"))?;
                            },
                            "empty-list"=>{
                                chain=formatted(self.budget,format_args!("if __gift_match_{index}.is_empty() {{ {body_expr} }} else {{ {chain} }}"))?;
                            },
                            "cons"=>{
                                let head_var=report.bodies.pattern_values.iter().find(|pv|pv.arm==*arm_source&&pv.projection==vec![crate::body_analysis::ValueProjection::Head])
                                    .map(|pv|format!("__gift_b_{}",pv.binding.index()))
                                    .unwrap_or_else(||"_".into());
                                let tail_var=report.bodies.pattern_values.iter().find(|pv|pv.arm==*arm_source&&pv.projection==vec![crate::body_analysis::ValueProjection::Tail])
                                    .map(|pv|format!("__gift_b_{}",pv.binding.index()))
                                    .unwrap_or_else(||"_".into());
                                chain=formatted(self.budget,format_args!("if !__gift_match_{index}.is_empty() {{ let {head_var} = __gift_match_{index}[0].clone(); let {tail_var} = __gift_match_{index}[1..].to_vec(); {body_expr} }} else {{ {chain} }}"))?;
                            },
                            _=>return Err(unsupported()),
                        }
                    }
                    return formatted(self.budget,format_args!("{{ let __gift_match_{index} = {subj_expr}; {chain} }}"));
                }
                let mut rendered_arms=Vec::new();
                for (arm_source,body_idx) in arms {
                    let arm_node=&report.types.source(*arm_source).syntax;
                    let body_expr=self.expression(*body_idx)?;
                    if let Some(ctor)=arm_node.get("constructor").and_then(Node::as_str) {
                        let case_name=self.variant_cases.get(&(enum_name.clone(),ctor.to_owned())).ok_or_else(unsupported)?;
                        let bind_var=report.bodies.pattern_values.iter().find(|pv|pv.arm==*arm_source)
                            .map(|pv|format!("__gift_b_{}",pv.binding.index()))
                            .unwrap_or_else(||"_".into());
                        rendered_arms.push(formatted(self.budget,format_args!("{enum_name}::{case_name}({bind_var}) => {{ {body_expr} }}"))?);
                    } else if let Some(pat)=arm_node.get("pattern") {
                        match pat.get("tag").and_then(Node::as_str).unwrap_or("") {
                            "wildcard"=>rendered_arms.push(formatted(self.budget,format_args!("_ => {{ {body_expr} }}"))?),
                            "bind"=>{
                                let bind_var=report.bodies.pattern_values.iter().find(|pv|pv.arm==*arm_source)
                                    .map(|pv|format!("__gift_b_{}",pv.binding.index()))
                                    .unwrap_or_else(||"_".into());
                                rendered_arms.push(formatted(self.budget,format_args!("{bind_var} => {{ {body_expr} }}"))?);
                            },
                            "constructor"=>{
                                let ctor=pat.get("constructor").and_then(|c|c.get("name")).and_then(Node::as_str).unwrap_or("");
                                let case_name=self.variant_cases.get(&(enum_name.clone(),ctor.to_owned())).ok_or_else(unsupported)?;
                                let bind_var=report.bodies.pattern_values.iter().find(|pv|pv.arm==*arm_source)
                                    .map(|pv|format!("__gift_b_{}",pv.binding.index()))
                                    .unwrap_or_else(||"_".into());
                                rendered_arms.push(formatted(self.budget,format_args!("{enum_name}::{case_name}({bind_var}) => {{ {body_expr} }}"))?);
                            },
                            _=>return Err(unsupported()),
                        }
                    } else {
                        return Err(unsupported());
                    }
                }
                let joined_arms=joined(self.budget,&rendered_arms,", ")?;
                formatted(self.budget,format_args!("{{ let __gift_match_{index} = {subj_expr}; match __gift_match_{index} {{ {joined_arms} }} }}"))
            },
            ValueRelation::List {items,tail} if self.m0_carriers=>{
                let mut parts=Vec::new();
                for item in items {parts.push(self.expression(*item)?);}
                let vec_lit=if parts.is_empty(){self.budget.copy("::std::vec::Vec::new()")?}else{
                    let joined_items=joined(self.budget,&parts,", ")?;
                    formatted(self.budget,format_args!("::std::vec![{joined_items}]"))?
                };
                if let Some(tail_idx)=tail {
                    let tail_expr=self.expression(*tail_idx)?;
                    formatted(self.budget,format_args!("{{ let mut __gift_vec_{index} = {vec_lit}; __gift_vec_{index}.extend({tail_expr}); __gift_vec_{index} }}"))
                } else {
                    Ok(vec_lit)
                }
            },
            ValueRelation::Unknown if self.m0_carriers && matches!(source.syntax.get("op").and_then(Node::as_str),Some("break"|"continue"))=>{
                self.budget.copy(source.syntax.get("op").and_then(Node::as_str).unwrap())
            },
            ValueRelation::Data=>{
                let op_tag=source.syntax.get("op").or_else(||source.syntax.get("tag")).and_then(Node::as_str).unwrap_or("");
                if self.m0_carriers && op_tag=="return" && summary.children.is_empty() {
                    return self.budget.copy("return ()");
                }
                if self.m0_carriers && op_tag=="unary" && summary.children.len()==1 {
                    let operator=source.syntax.get("operator").and_then(Node::as_str).unwrap_or("");
                    let operand=self.expression(summary.children[0])?;
                    return match operator {
                        "!"=>formatted(self.budget,format_args!("(!({operand}))")),
                        "-"=>formatted(self.budget,format_args!("(-({operand}))")),
                        "+"=>formatted(self.budget,format_args!("({operand})")),
                        _=>Err(unsupported()),
                    };
                }
                if self.m0_carriers && op_tag=="binary" && summary.children.len()==2 {
                    let operator=source.syntax.get("operator").and_then(Node::as_str).unwrap_or("");
                    let left=self.expression(summary.children[0])?;
                    let right=self.expression(summary.children[1])?;
                    return match operator {
                        "+"|"-"|"*"|"=="|"!="|"<"|"<="|">"|">="|"&&"|"||"=>formatted(self.budget,format_args!("(({left}) {operator} ({right}))")),
                        _=>Err(unsupported()),
                    };
                }
                let Some(ty)=self.expr_ty(index) else{return Err(unsupported());};let spelling=self.types.get(&ty).ok_or_else(unsupported)?;
                match spelling.as_str() {
                    "()" if summary.children.is_empty()=>self.budget.copy("()"),
                    "bool"=>match source.syntax.get("value").and_then(Node::as_bool){Some(value)=>self.budget.copy(if value{"true"}else{"false"}),None=>Err(unsupported())},
                    "i64"=>{
                        let parsed=source.syntax.get("value").and_then(|v|match v.kind() {
                            crate::source::Kind::Number(n)=>n.as_i64(),
                            crate::source::Kind::String(s)=>s.parse::<i64>().ok(),
                            _=>None,
                        });
                        match parsed {
                            Some(n)=>formatted(self.budget,format_args!("{n}i64")),
                            None=>Err(unsupported()),
                        }
                    },
                    "::std::string::String"=>{let Some(value)=source.syntax.get("value").and_then(Node::as_str) else{return Err(unsupported());};let literal=crate::rust_syntax::text_literal(value,self.budget)?;formatted(self.budget,format_args!("::std::string::String::from({literal})"))},
                    _=>Err(unsupported()),
                }
            },
            _=>Err(unsupported()),
        }
    }
}


struct JsExpressionEmitter<'a> {
    report:&'a SignatureResolution,fields:&'a BTreeMap<String,String>,functions:&'a BTreeMap<DeclarationId,String>,
    pure_constants:&'a BTreeMap<DeclarationId,(TypeId,usize,SourceId)>,call_target_overrides:Option<&'a BTreeMap<usize,String>>,budget:&'a mut Budget,
}
impl JsExpressionEmitter<'_> {
    fn expression(&mut self,index:usize)->Result<String> {
        self.budget.work(1)?;let report=self.report;let summary=&report.bodies.expressions[index];let source=report.types.source(summary.source);
        let unsupported=||fail("NeedsJsExpressionLowering",&source.expanded_path,"Unsupported M0 JS expression");
        match &summary.value {
            ValueRelation::Binding(binding)=>formatted(self.budget,format_args!("__gift_b_{}",binding.index())),
            ValueRelation::Declaration(target) if self.pure_constants.contains_key(target)=>formatted(self.budget,format_args!("{}()",self.functions[target])),
            ValueRelation::Let {binding,initializer,continuation}=>{
                let init=self.expression(*initializer)?;let cont=self.expression(*continuation)?;
                formatted(self.budget,format_args!("((__gift_b_{}) => ({cont}))({init})",binding.index()))
            },
            ValueRelation::Region {bindings,result}=>{
                let mut stmts=String::new();
                for (b,init) in bindings {
                    let val=self.expression(*init)?;
                    let s=formatted(self.budget,format_args!("const __gift_b_{} = {val}; ",b.index()))?;
                    append(self.budget,&mut stmts,&s)?;
                }
                let res=self.expression(*result)?;
                formatted(self.budget,format_args!("(() => {{ {stmts}return {res}; }})()"))
            },
            ValueRelation::Choose(branches) if source.syntax.get("op").or_else(||source.syntax.get("tag")).and_then(Node::as_str)==Some("if")&&branches.len()==2&&summary.children.len()==3=>{
                let cond=self.expression(summary.children[0])?;let yes=self.expression(branches[0])?;let no=self.expression(branches[1])?;
                formatted(self.budget,format_args!("(({cond}) ? ({yes}) : ({no}))"))
            },
            ValueRelation::Choose(branches) if source.syntax.get("op").and_then(Node::as_str)==Some("if")=>{
                let cond=self.expression(summary.children[0])?;let yes=self.expression(branches[0])?;
                if branches.len()==2 {
                    let no=self.expression(branches[1])?;
                    formatted(self.budget,format_args!("if ({cond}) {{ {yes}; }} else {{ {no}; }}"))
                } else {
                    formatted(self.budget,format_args!("if ({cond}) {{ {yes}; }}"))
                }
            },
            ValueRelation::Record(fields)=>{
                let mut members=Vec::new();
                for (name,expr) in fields {
                    let val=self.expression(*expr)?;
                    let f_key=self.fields.get(name).map(|s|s.strip_prefix("r#").unwrap_or(s)).unwrap_or(name);
                    let key_lit=serde_json::to_string(f_key).unwrap();
                    members.push(formatted(self.budget,format_args!("{key_lit}: {val}"))?);
                }
                let members=joined(self.budget,&members,", ")?;
                formatted(self.budget,format_args!("Object.freeze({{ {members} }})"))
            },
            ValueRelation::RecordUpdate {receiver,fields}=>{
                let recv=self.expression(*receiver)?;
                let mut members=vec![formatted(self.budget,format_args!("...({recv})"))?];
                for (name,expr) in fields {
                    let val=self.expression(*expr)?;
                    let f_key=self.fields.get(name).map(|s|s.strip_prefix("r#").unwrap_or(s)).unwrap_or(name);
                    let key_lit=serde_json::to_string(f_key).unwrap();
                    members.push(formatted(self.budget,format_args!("{key_lit}: {val}"))?);
                }
                let members=joined(self.budget,&members,", ")?;
                formatted(self.budget,format_args!("Object.freeze({{ {members} }})"))
            },
            ValueRelation::Field {receiver,name}=>{
                let recv=self.expression(*receiver)?;
                let f_key=self.fields.get(name).map(|s|s.strip_prefix("r#").unwrap_or(s)).unwrap_or(name);
                let key_lit=serde_json::to_string(f_key).unwrap();
                formatted(self.budget,format_args!("({recv})[{key_lit}]"))
            },
            ValueRelation::Variant {name,payload}=>{
                let p=self.expression(*payload)?;
                let tag_lit=serde_json::to_string(name).unwrap();
                formatted(self.budget,format_args!("Object.freeze({{ tag: {tag_lit}, value: {p} }})"))
            },
            ValueRelation::Match {subject,arms}=>{
                let subj=self.expression(*subject)?;
                let mut branches=String::new();
                for (arm_source,body_idx) in arms {
                    let arm_node=&report.types.source(*arm_source).syntax;
                    let body=self.expression(*body_idx)?;
                    if let Some(ctor)=arm_node.get("constructor").and_then(Node::as_str) {
                        let tag_lit=serde_json::to_string(ctor).unwrap();
                        let bind_var=report.bodies.pattern_values.iter().find(|pv|pv.arm==*arm_source)
                            .map(|pv|format!("const __gift_b_{} = __gift_m.value; ",pv.binding.index()))
                            .unwrap_or_default();
                        let s=formatted(self.budget,format_args!("if (__gift_m.tag === {tag_lit}) {{ {bind_var}return {body}; }} "))?;
                        append(self.budget,&mut branches,&s)?;
                    } else if let Some(pat)=arm_node.get("pattern") {
                        match pat.get("tag").and_then(Node::as_str).unwrap_or("") {
                            "wildcard"=>{let s=formatted(self.budget,format_args!("return {body}; "))?;append(self.budget,&mut branches,&s)?;},
                            "bind"=>{
                                let bind_var=report.bodies.pattern_values.iter().find(|pv|pv.arm==*arm_source)
                                    .map(|pv|format!("const __gift_b_{} = __gift_m; ",pv.binding.index()))
                                    .unwrap_or_default();
                                let s=formatted(self.budget,format_args!("{{ {bind_var}return {body}; }} "))?;
                                append(self.budget,&mut branches,&s)?;
                            },
                            "empty-list"=>{
                                let s=formatted(self.budget,format_args!("if (__gift_m.length === 0) {{ return {body}; }} "))?;
                                append(self.budget,&mut branches,&s)?;
                            },
                            "cons"=>{
                                let head_var=report.bodies.pattern_values.iter().find(|pv|pv.arm==*arm_source&&pv.projection==vec![crate::body_analysis::ValueProjection::Head])
                                    .map(|pv|format!("const __gift_b_{} = __gift_m[0]; ",pv.binding.index())).unwrap_or_default();
                                let tail_var=report.bodies.pattern_values.iter().find(|pv|pv.arm==*arm_source&&pv.projection==vec![crate::body_analysis::ValueProjection::Tail])
                                    .map(|pv|format!("const __gift_b_{} = __gift_m.slice(1); ",pv.binding.index())).unwrap_or_default();
                                let s=formatted(self.budget,format_args!("if (__gift_m.length > 0) {{ {head_var}{tail_var}return {body}; }} "))?;
                                append(self.budget,&mut branches,&s)?;
                            },
                            "constructor"=>{
                                let ctor=pat.get("constructor").and_then(|c|c.get("name")).and_then(Node::as_str).unwrap_or("");
                                let tag_lit=serde_json::to_string(ctor).unwrap();
                                let bind_var=report.bodies.pattern_values.iter().find(|pv|pv.arm==*arm_source)
                                    .map(|pv|format!("const __gift_b_{} = __gift_m.value; ",pv.binding.index())).unwrap_or_default();
                                let s=formatted(self.budget,format_args!("if (__gift_m.tag === {tag_lit}) {{ {bind_var}return {body}; }} "))?;
                                append(self.budget,&mut branches,&s)?;
                            },
                            _=>return Err(unsupported()),
                        }
                    }
                }
                formatted(self.budget,format_args!("((__gift_m) => {{ {branches} }})({subj})"))
            },
            ValueRelation::List {items,tail}=>{
                let mut parts=Vec::new();
                for item in items {parts.push(self.expression(*item)?);}
                if let Some(t)=tail {
                    let t_expr=self.expression(*t)?;
                    parts.push(formatted(self.budget,format_args!("...({t_expr})"))?);
                }
                let joined_items=joined(self.budget,&parts,", ")?;
                formatted(self.budget,format_args!("Object.freeze([{joined_items}])"))
            },
            ValueRelation::Call(call_idx)=>{
                let call=&report.bodies.calls[*call_idx];
                if call.callee.is_none() {
                    if let ValueRelation::Constructor {name,..}=&report.bodies.expressions[call.callee_value].value {
                        let tag_lit=serde_json::to_string(name).unwrap();
                        let p=if call.arguments.is_empty(){self.budget.copy("null")?}else{self.expression(call.arguments[0])?};
                        return formatted(self.budget,format_args!("Object.freeze({{ tag: {tag_lit}, value: {p} }})"));
                    }
                }
                let Some(declaration)=call.callee else{return Err(unsupported());};
                let callee_fn=self.call_target_overrides.and_then(|m|m.get(call_idx)).or_else(||self.functions.get(&declaration)).ok_or_else(unsupported)?;
                let mut formal=vec![String::new();call.arguments.len()];
                for (source_order,argument) in call.arguments.iter().enumerate() {
                    formal[call.source_to_formal[source_order]]=self.expression(*argument)?;
                }
                let args=joined(self.budget,&formal,", ")?;
                formatted(self.budget,format_args!("{callee_fn}({args})"))
            },
            ValueRelation::Assign {binding,value}=>{
                let val=self.expression(*value)?;
                formatted(self.budget,format_args!("(__gift_b_{} = {val})",binding.index()))
            },
            ValueRelation::Loop {condition,body}=>{
                let cond=self.expression(*condition)?;let b=self.expression(*body)?;
                formatted(self.budget,format_args!("while ({cond}) {{ {b}; }}"))
            },
            ValueRelation::Forward(child)=>{
                if source.syntax.get("op").and_then(Node::as_str)==Some("return") {
                    let v=self.expression(*child)?;
                    formatted(self.budget,format_args!("return {v}"))
                } else {
                    self.expression(*child)
                }
            },
            ValueRelation::Sequence {steps,result}=>{
                let mut statements=String::new();
                for step in steps {
                    if Some(*step)==*result{continue;}
                    let step_summary=&report.bodies.expressions[*step];
                    let s=match &step_summary.value {
                        ValueRelation::Initialize {binding,initializer}=>{
                            let init=self.expression(*initializer)?;
                            let kw=if report.names.lexical.bindings[binding.index()].mutable {"let"} else {"const"};
                            formatted(self.budget,format_args!("{kw} __gift_b_{} = {init}; ",binding.index()))?
                        },
                        ValueRelation::Assign {binding,value}=>{
                            let v=self.expression(*value)?;
                            formatted(self.budget,format_args!("__gift_b_{} = {v}; ",binding.index()))?
                        },
                        ValueRelation::Loop {condition,body}=>{
                            let c=self.expression(*condition)?;let b=self.expression(*body)?;
                            formatted(self.budget,format_args!("while ({c}) {{ {b}; }} "))?
                        },
                        _=>{
                            let v=self.expression(*step)?;
                            formatted(self.budget,format_args!("{v}; "))?
                        }
                    };
                    append(self.budget,&mut statements,&s)?;
                }
                let res=match result {Some(r)=>self.expression(*r)?,None=>self.budget.copy("null")?};
                formatted(self.budget,format_args!("(() => {{ {statements}return {res}; }})()"))
            },
            ValueRelation::Unknown if matches!(source.syntax.get("op").and_then(Node::as_str),Some("break"|"continue"))=>{
                self.budget.copy(source.syntax.get("op").and_then(Node::as_str).unwrap())
            },
            ValueRelation::Data=>{
                let op_tag=source.syntax.get("op").or_else(||source.syntax.get("tag")).and_then(Node::as_str).unwrap_or("");
                if op_tag=="return" && summary.children.is_empty() {return self.budget.copy("return null");}
                if op_tag=="unary" && summary.children.len()==1 {
                    let op=source.syntax.get("operator").and_then(Node::as_str).unwrap_or("");
                    let v=self.expression(summary.children[0])?;
                    return formatted(self.budget,format_args!("({op}({v}))"));
                }
                if op_tag=="binary" && summary.children.len()==2 {
                    let op=source.syntax.get("operator").and_then(Node::as_str).unwrap_or("");
                    let l=self.expression(summary.children[0])?;let r=self.expression(summary.children[1])?;
                    return formatted(self.budget,format_args!("(({l}) {op} ({r}))"));
                }
                if let Some(b)=source.syntax.get("value").and_then(Node::as_bool) {
                    return self.budget.copy(if b{"true"}else{"false"});
                }
                let parsed_int=source.syntax.get("value").and_then(|v|match v.kind() {
                    crate::source::Kind::Number(n)=>n.as_i64(),
                    crate::source::Kind::String(s) if source.syntax.get("type").and_then(|t|t.get("name").or(Some(t))).and_then(Node::as_str).is_some_and(|tn|tn.eq_ignore_ascii_case("int"))=>s.parse::<i64>().ok(),
                    _=>None,
                });
                if let Some(n)=parsed_int {
                    return formatted(self.budget,format_args!("{n}n"));
                }
                if let Some(s)=source.syntax.get("value").and_then(Node::as_str) {
                    let lit=serde_json::to_string(s).unwrap();
                    return self.budget.copy(&lit);
                }
                self.budget.copy("null")
            },
            _=>Err(unsupported()),
        }
    }
}

/// Actual compiled Method export. Captured manifests select this function's
/// address; they cannot assert that it, Callable or a target toolchain is ready.
pub fn emit(analysis:CallableAnalysis)->Result<RustGenerationSession> {
    let mut binding=RustLibraryBinding::new(analysis)?;binding.bind()?;binding.collect()?;
    if !binding.blocked {binding.plan()?;}
    if !binding.blocked {binding.source()?;}
    Ok(binding.finish())
}

/// Closed M0 Rust library emitter: bypasses TargetProfile lock ceremony and lowers the
/// full closed M0 carrier set (unit, bool, i64, String, Option, Result, Vec, immutable Record).
pub fn emit_m0_crate(analysis:CallableAnalysis,crate_name:&str)->Result<RustGenerationSession> {
    emit_m0_workspace_crate(analysis,crate_name,None)
}
pub fn emit_m0_workspace_crate(analysis:CallableAnalysis,crate_name:&str,root_module_id:Option<&str>)->Result<RustGenerationSession> {
    let mut binding=RustLibraryBinding::new(analysis)?;binding.bind_m0(crate_name,root_module_id)?;binding.collect()?;
    if !binding.blocked {binding.plan()?;}
    if !binding.blocked {binding.source()?;}
    Ok(binding.finish())
}


#[derive(Debug,Serialize)]
pub struct M0ModuleEmitReport<'a> {
    pub schema:&'static str,
    pub verdict:M0BoundaryVerdict,
    pub result:&'a RustGenerationResult,
}

/// Pure single-module M0 compiler entry point (`gift-author-kernel --emit-m0` over stdin/stdout):
/// validates a `gift.author-module/design-converged` JSON payload, runs full lexical/type/body/effect/callable
/// analysis, and emits the closed M0 Rust crate + 5-way `M0BoundaryVerdict` JSON report.
pub fn emit_m0_module_json(input_bytes:&[u8])->Result<Vec<u8>> {
    let value:serde_json::Value=serde_json::from_slice(input_bytes).map_err(|e|fail("InvalidAuthorSource","",e.to_string()))?;
    let mut raw_modules:Vec<Vec<u8>>=Vec::new();
    let mut root_module:Option<String>=None;
    let mut crate_name="gift_m0_crate".to_owned();
    if value.get("schema").and_then(serde_json::Value::as_str)==Some("gift.m0-workspace/1") {
        let Some(mods)=value.get("modules").and_then(serde_json::Value::as_array) else {
            return Err(fail("InvalidAuthorSource","/modules","M0 workspace requires a modules array"));
        };
        if mods.is_empty() {return Err(fail("InvalidAuthorSource","/modules","M0 workspace modules array cannot be empty"));}
        for m in mods {
            let bytes=serde_json::to_vec(m).map_err(|e|fail("InvalidAuthorSource","/modules",e.to_string()))?;
            crate::reader::read(&bytes)?;
            raw_modules.push(bytes);
        }
        root_module=value.get("rootModuleId").and_then(serde_json::Value::as_str).map(str::to_owned);
        if let Some(cn)=value.get("crateName").and_then(serde_json::Value::as_str) {crate_name=cn.to_owned();}
    } else {
        crate::reader::read(input_bytes)?;
        raw_modules.push(input_bytes.to_vec());
    }
    let project=br#"{"schema":"gift.project/design-converged","projectId":"project:m0","sourceScopes":[{"root":"src","kind":"semantic","editSource":{"mode":"file"}}],"targets":{}}"#;
    let fixed=crate::captured_input::FixedContext::new("physical:m0","resolver:m0")?;
    let mut prep=crate::project_input::Preparation::new(project,"gift.project.json",fixed)?;
    let mut entries=Vec::new();
    let mut facts=Vec::new();
    for (idx,m_bytes) in raw_modules.iter().enumerate() {
        let fname=format!("module-{idx}.json");
        entries.push(crate::project_input::DirectoryEntry {name:fname.clone(),kind:crate::project_input::EntryKind::File,byte_length:m_bytes.len() as u64});
        facts.push(crate::project_input::CaptureObservation::File {path:format!("src/{fname}"),outcome:crate::project_input::CaptureOutcome::Found,bytes:m_bytes.clone()});
    }
    facts.insert(0,crate::project_input::CaptureObservation::Directory {path:"src".into(),outcome:crate::project_input::CaptureOutcome::Complete,entries});
    let status=prep.advance(&facts)?;
    if status.state!=crate::project_input::PreparationState::Prepared {
        return Err(fail("UnresolvedInput","/imports","M0 workspace emission has uncaptured or ambiguous module imports"));
    }
    let prepared=crate::signature_resolution::prepare_input(prep.finish()?)?;
    let callable=prepared.close_analysis(crate::effect_analysis::EffectLimits::default())?.freeze_callables()?;
    let session=emit_m0_workspace_crate(callable,&crate_name,root_module.as_deref())?;
    let res=session.result();
    let report=M0ModuleEmitReport {schema:"gift.m0-rust-emission/1",verdict:res.m0_boundary_verdict(),result:res};
    serde_json::to_vec(&report).map_err(|e|fail("OutputFailure","",e.to_string()))
}

pub fn emit_m1_rust_only_crate(analysis:CallableAnalysis,crate_name:&str,root_module_id:Option<&str>)->Result<RustGenerationSession> {
    let mut binding=RustLibraryBinding::new(analysis)?;
    binding.target_mode=EmitTargetMode::RustOnly;
    binding.bind_m0(crate_name,root_module_id)?;
    binding.collect()?;
    if !binding.blocked {binding.plan()?;}
    if !binding.blocked {binding.source()?;}
    Ok(binding.finish())
}

fn emit_m0_module_json_with_mode(input_bytes:&[u8], mode:EmitTargetMode)->Result<Vec<u8>> {
    let value:serde_json::Value=serde_json::from_slice(input_bytes).map_err(|e|fail("InvalidAuthorSource","",e.to_string()))?;
    let mut raw_modules:Vec<Vec<u8>>=Vec::new();
    let mut root_module:Option<String>=None;
    let mut crate_name="gift_m0_crate".to_owned();
    if value.get("schema").and_then(serde_json::Value::as_str)==Some("gift.m0-workspace/1") {
        let Some(mods)=value.get("modules").and_then(serde_json::Value::as_array) else {
            return Err(fail("InvalidAuthorSource","/modules","M0 workspace requires a modules array"));
        };
        if mods.is_empty() {return Err(fail("InvalidAuthorSource","/modules","M0 workspace modules array cannot be empty"));}
        for m in mods {
            let bytes=serde_json::to_vec(m).map_err(|e|fail("InvalidAuthorSource","/modules",e.to_string()))?;
            crate::reader::read(&bytes)?;
            raw_modules.push(bytes);
        }
        root_module=value.get("rootModuleId").and_then(serde_json::Value::as_str).map(str::to_owned);
        if let Some(cn)=value.get("crateName").and_then(serde_json::Value::as_str) {crate_name=cn.to_owned();}
    } else {
        crate::reader::read(input_bytes)?;
        raw_modules.push(input_bytes.to_vec());
    }
    let project=br#"{"schema":"gift.project/design-converged","projectId":"project:m0","sourceScopes":[{"root":"src","kind":"semantic","editSource":{"mode":"file"}}],"targets":{}}"#;
    let fixed=crate::captured_input::FixedContext::new("physical:m0","resolver:m0")?;
    let mut prep=crate::project_input::Preparation::new(project,"gift.project.json",fixed)?;
    let mut entries=Vec::new();
    let mut facts=Vec::new();
    for (idx,m_bytes) in raw_modules.iter().enumerate() {
        let fname=format!("module-{idx}.json");
        entries.push(crate::project_input::DirectoryEntry {name:fname.clone(),kind:crate::project_input::EntryKind::File,byte_length:m_bytes.len() as u64});
        facts.push(crate::project_input::CaptureObservation::File {path:format!("src/{fname}"),outcome:crate::project_input::CaptureOutcome::Found,bytes:m_bytes.clone()});
    }
    facts.insert(0,crate::project_input::CaptureObservation::Directory {path:"src".into(),outcome:crate::project_input::CaptureOutcome::Complete,entries});
    let status=prep.advance(&facts)?;
    if status.state!=crate::project_input::PreparationState::Prepared {
        return Err(fail("UnresolvedInput","/imports","M0 workspace emission has uncaptured or ambiguous module imports"));
    }
    let prepared=crate::signature_resolution::prepare_input(prep.finish()?)?;
    let callable=prepared.close_analysis(crate::effect_analysis::EffectLimits::default())?.freeze_callables()?;
    let session=match mode {
        EmitTargetMode::LegacyDualM0 => emit_m0_workspace_crate(callable,&crate_name,root_module.as_deref())?,
        EmitTargetMode::RustOnly => emit_m1_rust_only_crate(callable,&crate_name,root_module.as_deref())?,
    };
    let res=session.result();
    let report=M0ModuleEmitReport {schema:"gift.m0-rust-emission/1",verdict:res.m0_boundary_verdict(),result:res};
    serde_json::to_vec(&report).map_err(|e|fail("OutputFailure","",e.to_string()))
}

pub fn emit_m0_rust_only_module_json(input_bytes:&[u8])->Result<Vec<u8>> {
    emit_m0_module_json_with_mode(input_bytes, EmitTargetMode::RustOnly)
}

pub use crate::surface::{DlfClass, DlfProofCertificate};

/// Finite R6 resource limits for M1 closed-module effect analysis.
pub const M1_EFFECT_WORK_LIMIT: usize = 1_000_000;
pub const M1_EFFECT_BYTES_LIMIT: usize = 64 * 1024 * 1024;

/// Authoritative DLF 3-way formal certifier.
/// Produces a bit-identical `DlfProofCertificate` (exclusively `BTreeMap`/`BTreeSet`)
/// witnessing whether a `.gift` module lies in `ExecutableDeterministic`,
/// `PureDeclarativeContract`, or must honestly halt as `HaltedOutsideDlf`.
pub fn certify_dlf(
    desugared: &crate::surface::DesugaredSurface,
    calm_report: &crate::diagram::CalmReport,
    verdict: &M0BoundaryVerdict,
    has_external_mus: bool,
    pre_diag_count: usize,
) -> DlfProofCertificate {
    let mut halt_reasons = BTreeSet::new();

    let fragment_non_empty = desugared.has_contract_declarations();
    if !fragment_non_empty {
        halt_reasons.insert("empty_vacuous_module".to_owned());
    }

    let holes_all_resolved = desugared.obligations.holes.is_empty();
    if !holes_all_resolved {
        halt_reasons.insert("unresolved_decide_holes".to_owned());
    }

    let mus_conflict_free = !has_external_mus;
    if !mus_conflict_free {
        halt_reasons.insert("external_mus_conflict".to_owned());
    }

    let calm_coordination_closed = calm_report.all_coordination_points_authorized;
    if !calm_coordination_closed {
        halt_reasons.insert("unprotected_calm_coordination".to_owned());
    }

    let a4_r5_authority_orthogonality = calm_coordination_closed
        && desugared.obligations.obligations.iter().all(|o| !o.authority_grant);
    if !a4_r5_authority_orthogonality {
        halt_reasons.insert("r5_a4_authority_orthogonality_violation".to_owned());
    }

    let mixed_exec_decl_absent = !(desugared.has_callable_exports()
        && !desugared.obligations.declarative_transitions.is_empty());
    if !mixed_exec_decl_absent {
        halt_reasons.insert("mixed_declarative_and_executable_fragment".to_owned());
    }

    let verdict_has_resource_limit = matches!(
        verdict,
        M0BoundaryVerdict::Halted { categories, .. }
            if categories.contains(&M0BoundaryCategory::ResourceLimit)
    );
    let verdict_has_outside_carrier = matches!(
        verdict,
        M0BoundaryVerdict::Halted { categories, .. }
            if categories.contains(&M0BoundaryCategory::OutsideM0Carrier)
    );
    let r6_budget_within_limits = desugared.source_bytes <= crate::MAX_SOURCE_BYTES
        && desugared.sugar_expansions_used <= crate::sugar_profile::MAX_SUGAR_EXPANSIONS
        && desugared.max_sugar_depth_used <= crate::sugar_profile::MAX_SUGAR_DEPTH
        && !verdict_has_resource_limit;
    if !r6_budget_within_limits {
        halt_reasons.insert("r6_resource_limit_exceeded".to_owned());
    }

    let a1_discrete_exact_carrier = !verdict_has_outside_carrier;
    if !a1_discrete_exact_carrier {
        halt_reasons.insert("a1_outside_discrete_carrier".to_owned());
    }

    let semantic_and_type_clean = *verdict == M0BoundaryVerdict::Complete && pre_diag_count == 0;
    if !semantic_and_type_clean {
        if pre_diag_count > 0 {
            halt_reasons.insert("pre_lowering_semantic_or_type_error".to_owned());
        }
        if let M0BoundaryVerdict::Halted { categories, .. } = verdict {
            if categories.is_empty() {
                halt_reasons.insert("m0_boundary_halted".to_owned());
            } else {
                for cat in categories {
                    let tag = match cat {
                        M0BoundaryCategory::UninterpretedDialect => "m0_uninterpreted_dialect",
                        M0BoundaryCategory::OutsideM0Carrier => "a1_outside_discrete_carrier",
                        M0BoundaryCategory::UnresolvedInput => "m0_unresolved_input",
                        M0BoundaryCategory::SemanticRejection => "m0_semantic_rejection",
                        M0BoundaryCategory::ResourceLimit => "r6_resource_limit_exceeded",
                    };
                    halt_reasons.insert(tag.to_owned());
                }
            }
        }
    }

    let dlf_class = if !halt_reasons.is_empty() {
        DlfClass::HaltedOutsideDlf
    } else if desugared.has_callable_exports() {
        DlfClass::ExecutableDeterministic
    } else {
        DlfClass::PureDeclarativeContract
    };

    let is_halted = dlf_class == DlfClass::HaltedOutsideDlf;
    let is_executable = dlf_class == DlfClass::ExecutableDeterministic;
    let is_pure_declarative = dlf_class == DlfClass::PureDeclarativeContract;
    let partition_exclusivity = (is_executable as u8) + (is_pure_declarative as u8) + (is_halted as u8) == 1;
    let halting_biconditional = is_halted == !halt_reasons.is_empty();
    let three_way_partition_sound = partition_exclusivity && halting_biconditional;

    let mut structural_counts = BTreeMap::new();
    structural_counts.insert("callable_exports".to_owned(), desugared.callable_export_count);
    structural_counts.insert("declarative_transitions".to_owned(), desugared.obligations.declarative_transitions.len());
    structural_counts.insert("designs".to_owned(), desugared.architecture_facts.designs.len());
    structural_counts.insert("enums".to_owned(), desugared.architecture_facts.enums.len());
    structural_counts.insert("extern_capabilities".to_owned(), desugared.obligations.extern_capabilities.len());
    structural_counts.insert("obligations".to_owned(), desugared.obligations.obligations.len());
    structural_counts.insert("records".to_owned(), desugared.architecture_facts.records.len());
    structural_counts.insert("states".to_owned(), desugared.architecture_facts.states.len());
    structural_counts.insert("transitions_total".to_owned(), desugared.architecture_facts.transitions.len());
    structural_counts.insert("unresolved_holes".to_owned(), desugared.obligations.holes.len());

    let mut invariants = BTreeMap::new();
    invariants.insert("a1_discrete_exact_carrier".to_owned(), a1_discrete_exact_carrier);
    invariants.insert("a4_r5_authority_orthogonality".to_owned(), a4_r5_authority_orthogonality);
    invariants.insert("calm_coordination_closed".to_owned(), calm_coordination_closed);
    invariants.insert("fragment_non_empty".to_owned(), fragment_non_empty);
    invariants.insert("holes_all_resolved".to_owned(), holes_all_resolved);
    invariants.insert("mixed_exec_decl_absent".to_owned(), mixed_exec_decl_absent);
    invariants.insert("mus_conflict_free".to_owned(), mus_conflict_free);
    invariants.insert("r6_budget_within_limits".to_owned(), r6_budget_within_limits);
    invariants.insert("semantic_and_type_clean".to_owned(), semantic_and_type_clean);
    invariants.insert("three_way_partition_sound".to_owned(), three_way_partition_sound);

    let mut r6_budget = BTreeMap::new();
    r6_budget.insert("effect_bytes_limit".to_owned(), M1_EFFECT_BYTES_LIMIT);
    r6_budget.insert("effect_work_limit".to_owned(), M1_EFFECT_WORK_LIMIT);
    r6_budget.insert("max_sugar_depth_limit".to_owned(), crate::sugar_profile::MAX_SUGAR_DEPTH);
    r6_budget.insert("max_sugar_depth_used".to_owned(), desugared.max_sugar_depth_used);
    r6_budget.insert("source_bytes_limit".to_owned(), crate::MAX_SOURCE_BYTES);
    r6_budget.insert("source_bytes_used".to_owned(), desugared.source_bytes);
    r6_budget.insert("sugar_expansions_limit".to_owned(), crate::sugar_profile::MAX_SUGAR_EXPANSIONS);
    r6_budget.insert("sugar_expansions_used".to_owned(), desugared.sugar_expansions_used);

    let unresolved_hole_ids: BTreeSet<String> = desugared
        .obligations
        .holes
        .iter()
        .map(|h| h.clause_id.clone())
        .collect();
    let unprotected_calm_subjects: BTreeSet<String> = calm_report
        .unprotected_coordination_points
        .iter()
        .cloned()
        .collect();
    let declarative_transition_names: BTreeSet<String> = desugared
        .obligations
        .declarative_transitions
        .iter()
        .map(|t| t.name.clone())
        .collect();
    let extern_capability_names: BTreeSet<String> = desugared
        .obligations
        .extern_capabilities
        .iter()
        .map(|c| c.name.clone())
        .collect();

    DlfProofCertificate {
        schema: "gift.dlf-proof-certificate/1".to_owned(),
        dlf_class,
        is_halted,
        is_executable,
        is_pure_declarative,
        structural_counts,
        invariants,
        halt_reasons,
        r6_budget,
        unresolved_hole_ids,
        unprotected_calm_subjects,
        declarative_transition_names,
        extern_capability_names,
    }
}

pub fn classify_dlf(
    desugared: &crate::surface::DesugaredSurface,
    verdict: &M0BoundaryVerdict,
    has_external_mus: bool,
    pre_diag_count: usize,
) -> DlfClass {
    let calm_report = crate::diagram::build_calm_report(desugared);
    certify_dlf(desugared, &calm_report, verdict, has_external_mus, pre_diag_count).dlf_class
}

#[derive(Debug, Serialize)]
pub struct M1GiftCompileReport {
    pub schema: &'static str,
    pub verdict: M0BoundaryVerdict,
    pub dlf_class: DlfClass,
    pub dlf_certificate: DlfProofCertificate,
    pub artifacts: Vec<Artifact>,
    pub origin_map: crate::surface::OriginMap,
    pub diagnostics: Vec<crate::blame::BusinessDiagnostic>,
    pub unresolved_holes: Vec<crate::surface::UnresolvedHoleRecord>,
    pub architecture_graph: crate::diagram::ArchitectureGraph,
}

fn split_top_level_generic_args(inner: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut depth = 0usize;
    let mut start = 0usize;
    for (idx, ch) in inner.char_indices() {
        match ch {
            '<' => depth += 1,
            '>' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => {
                parts.push(inner[start..idx].trim());
                start = idx + 1;
            }
            _ => {}
        }
    }
    if start <= inner.len() {
        parts.push(inner[start..].trim());
    }
    parts
}

fn gift_type_to_rust(ty: &str, referenced_nominals: &mut BTreeSet<String>) -> String {
    let t = ty.trim();
    match t {
        "Int" => "i64".to_owned(),
        "Bool" => "bool".to_owned(),
        "Text" => "String".to_owned(),
        "Unit" => "()".to_owned(),
        _ => {
            if let Some(inner) = t.strip_prefix("List<").and_then(|x| x.strip_suffix('>')) {
                format!("Vec<{}>", gift_type_to_rust(inner, referenced_nominals))
            } else if let Some(inner) = t.strip_prefix("Optional<").and_then(|x| x.strip_suffix('>')) {
                format!("Option<{}>", gift_type_to_rust(inner, referenced_nominals))
            } else if let Some(inner) = t.strip_prefix("Result<").and_then(|x| x.strip_suffix('>')) {
                let parts = split_top_level_generic_args(inner);
                if parts.len() == 2 {
                    format!(
                        "Result<{}, {}>",
                        gift_type_to_rust(parts[0], referenced_nominals),
                        gift_type_to_rust(parts[1], referenced_nominals)
                    )
                } else {
                    "Result<(), String>".to_owned()
                }
            } else if let Some(inner) = t.strip_prefix("Map<").and_then(|x| x.strip_suffix('>')) {
                let parts = split_top_level_generic_args(inner);
                if parts.len() == 2 {
                    format!(
                        "std::collections::BTreeMap<{}, {}>",
                        gift_type_to_rust(parts[0], referenced_nominals),
                        gift_type_to_rust(parts[1], referenced_nominals)
                    )
                } else {
                    "std::collections::BTreeMap<String, String>".to_owned()
                }
            } else {
                referenced_nominals.insert(t.to_owned());
                t.to_owned()
            }
        }
    }
}

fn to_snake_case_ident(name: &str) -> String {
    let mut out = String::new();
    for (idx, ch) in name.chars().enumerate() {
        if ch.is_ascii_uppercase() {
            if idx > 0 { out.push('_'); }
            out.push(ch.to_ascii_lowercase());
        } else {
            out.push(ch);
        }
    }
    out
}

fn render_extern_capabilities_trait(
    caps: &[crate::surface::ExternCapabilityRecord],
    existing_source: &str,
) -> String {
    if caps.is_empty() {
        return String::new();
    }
    let mut nominals = BTreeSet::new();
    let mut linear_leases = BTreeSet::new();
    let mut methods = Vec::new();
    for cap in caps {
        let mut params = vec!["&self".to_owned()];
        for (pname, pty) in &cap.params {
            params.push(format!("{pname}: {}", gift_type_to_rust(pty, &mut nominals)));
        }
        if cap.linear_authorities.len() == 1 {
            let auth = &cap.linear_authorities[0];
            linear_leases.insert(auth.clone());
            params.push(format!("lease: {auth}Lease"));
        } else {
            for auth in &cap.linear_authorities {
                linear_leases.insert(auth.clone());
                let arg_name = format!("lease_{}", to_snake_case_ident(auth));
                params.push(format!("{arg_name}: {auth}Lease"));
            }
        }
        let ret = gift_type_to_rust(&cap.returns, &mut nominals);
        let eff_doc = if cap.effects.is_empty() { "pure".to_owned() } else { cap.effects.join(", ") };
        let auth_doc = if cap.authorities.is_empty() && cap.linear_authorities.is_empty() {
            "none".to_owned()
        } else {
            let mut parts: Vec<String> = cap.authorities.clone();
            for la in &cap.linear_authorities {
                parts.push(format!("linear:{la}"));
            }
            parts.join(", ")
        };
        let fn_name = to_snake_case_ident(&cap.name);
        methods.push(format!(
            "    /// Extern capability `{}` | effects: [{}] | authorities: [{}]\n    fn {fn_name}({}) -> {ret};",
            cap.name, eff_doc, auth_doc, params.join(", ")
        ));
    }
    let mut out = String::from("\n// --- M1 Extern Capability Escape Hatch (Zero-AI Pure-Deterministic Boundary) ---\n");
    for nom in nominals {
        let has_struct = existing_source.contains(&format!("pub struct {nom}"));
        let has_enum = existing_source.contains(&format!("pub enum {nom}"));
        let has_type = existing_source.contains(&format!("pub type {nom}"));
        if !has_struct && !has_enum && !has_type {
            out.push_str(&format!("#[derive(Clone, Debug, PartialEq, Eq)]\npub struct {nom};\n"));
        }
    }
    for auth in &linear_leases {
        let lease_ty = format!("{auth}Lease");
        if !existing_source.contains(&format!("pub struct {lease_ty}")) {
            out.push_str(&format!(
                "/// Single-use affine authority lease for `{auth}` (move-only: intentionally no `Clone` or `Copy`).\n                 #[derive(Debug)]\n                 pub struct {lease_ty} {{\n                     _private: (),\n                 }}\n                 impl {lease_ty} {{\n                     /// Host-runtime boundary constructor minting a single-use affine lease.\n                     #[inline]\n                     pub const fn mint_host_lease() -> Self {{\n                         Self {{ _private: () }}\n                     }}\n                 }}\n"
            ));
        }
    }
    out.push_str("pub trait GiftCapabilities {\n");
    for m in methods {
        out.push_str(&m);
        out.push('\n');
    }
    out.push_str("}\n");
    out
}

fn render_pure_declarative_lib_rs(desugared: &crate::surface::DesugaredSurface) -> String {
    let mut out = String::from(
        "// Generated by gift-author-kernel (M1 Pure-Deterministic Rust-Only, Zero-AI-Inside-Compiler)\n"
    );
    let mut nominals = BTreeSet::new();
    let mut defined_types = BTreeSet::new();
    for (rname, fields) in &desugared.architecture_facts.record_decls {
        defined_types.insert(rname.clone());
        out.push_str(&format!("#[derive(Clone, Debug, PartialEq, Eq)]\npub struct {rname} {{\n"));
        for (fname, fty) in fields {
            out.push_str(&format!("    pub {fname}: {},\n", gift_type_to_rust(fty, &mut nominals)));
        }
        out.push_str("}\n");
    }
    for (ename, variants) in &desugared.architecture_facts.enum_decls {
        defined_types.insert(ename.clone());
        out.push_str(&format!("#[derive(Clone, Debug, PartialEq, Eq)]\npub enum {ename} {{\n"));
        for (vname, payload) in variants {
            if let Some(pty) = payload {
                out.push_str(&format!("    {vname}({}),\n", gift_type_to_rust(pty, &mut nominals)));
            } else {
                out.push_str(&format!("    {vname},\n"));
            }
        }
        out.push_str("}\n");
    }
    for (sname, fields) in &desugared.architecture_facts.state_decls {
        if defined_types.insert(sname.clone()) {
            out.push_str(&format!("#[derive(Clone, Debug, PartialEq, Eq)]\npub struct {sname} {{\n"));
            for (fname, fty) in fields {
                out.push_str(&format!("    pub {fname}: {},\n", gift_type_to_rust(fty, &mut nominals)));
            }
            out.push_str("}\n");
        }
    }
    if !desugared.obligations.declarative_transitions.is_empty() {
        let mut tr_methods = Vec::new();
        for tr in &desugared.obligations.declarative_transitions {
            let mut params = vec!["&self".to_owned()];
            for (pname, pty) in &tr.params {
                params.push(format!("{pname}: {}", gift_type_to_rust(pty, &mut nominals)));
            }
            let ret = gift_type_to_rust(&tr.returns, &mut nominals);
            let fn_name = to_snake_case_ident(&tr.name);
            tr_methods.push(format!("    fn {fn_name}({}) -> {ret};", params.join(", ")));
        }
        for nom in &nominals {
            if !defined_types.contains(nom) {
                out.push_str(&format!("#[derive(Clone, Debug, PartialEq, Eq)]\npub struct {nom};\n"));
            }
        }
        out.push_str("pub trait DeclarativeTransitions {\n");
        for m in tr_methods {
            out.push_str(&m);
            out.push('\n');
        }
        out.push_str("}\n");
    }
    out.push_str(&render_extern_capabilities_trait(&desugared.obligations.extern_capabilities, &out));
    out
}

#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct M1CompileRequestEnvelope {
    schema: String,
    locator: Option<String>,
    crate_name: Option<String>,
    source: String,
    #[serde(default)]
    profiles: Vec<crate::sugar_profile::SugarProfile>,
    #[serde(default)]
    hole_bindings: BTreeMap<String, serde_json::Value>,
    #[serde(default)]
    external_mus: Vec<crate::blame::ExternalMusConflict>,
}

/// M1 Single-Target (Rust-Only) `.gift` Human Surface compiler entry point (`--compile-gift`).
pub fn compile_gift_request_json(input_bytes: &[u8]) -> Result<Vec<u8>> {
    if input_bytes.len() > crate::MAX_SOURCE_BYTES {
        return Err(fail("ResourceLimit", "", "Gift request input exceeds R6 compiler byte budget"));
    }
    let trimmed = std::str::from_utf8(input_bytes)
        .map_err(|e| fail("InvalidGiftSyntax", "", e.to_string()))?
        .trim_start();
    let (locator, crate_name, source, profiles_vec, hole_bindings, external_mus) = if trimmed.starts_with('{') {
        let env: M1CompileRequestEnvelope = serde_json::from_str(trimmed)
            .map_err(|e| fail("InvalidGiftRequest", "", e.to_string()))?;
        if env.schema != "gift.m1-compile-request/1" {
            return Err(fail("InvalidGiftRequest", "/schema", "Expected schema gift.m1-compile-request/1"));
        }
        (
            env.locator.unwrap_or_else(|| "module.gift".to_owned()),
            env.crate_name.unwrap_or_else(|| "gift_m1_crate".to_owned()),
            env.source,
            env.profiles,
            env.hole_bindings,
            env.external_mus,
        )
    } else {
        ("stdin.gift".to_owned(), "gift_m1_crate".to_owned(), trimmed.to_owned(), Vec::new(), BTreeMap::new(), Vec::new())
    };
    if source.len() > crate::MAX_SOURCE_BYTES {
        return Err(fail("ResourceLimit", "/source", "Gift source exceeds R6 compiler byte budget"));
    }

    let mut registry = crate::sugar_profile::ProfileRegistry::new();
    for p in profiles_vec {
        registry.register_profile(p)?;
    }

    let desugared = crate::surface::parse_and_desugar(&source, &locator, &registry, &hole_bindings)?;
    let architecture_graph = crate::diagram::project_architecture_graph(&desugared, &external_mus);
    let lifter = crate::blame::ConflictLifter::new(&desugared.origin_map, &desugared.obligations);

    // Honest halting short-circuit: empty/vacuous module, mixed declarative/executable fragment,
    // unresolved decide/hole, external MUS, or unprotected CALM coordination point.
    let is_empty_module = !desugared.has_contract_declarations();
    let is_mixed_fragment = desugared.has_callable_exports()
        && !desugared.obligations.declarative_transitions.is_empty();
    let calm_violations = !architecture_graph.calm_report.all_coordination_points_authorized;
    if is_empty_module
        || is_mixed_fragment
        || !desugared.obligations.holes.is_empty()
        || !external_mus.is_empty()
        || calm_violations
    {
        let mut category_set = BTreeSet::new();
        if is_empty_module || is_mixed_fragment || !desugared.obligations.holes.is_empty() {
            category_set.insert(M0BoundaryCategory::UnresolvedInput);
        }
        if !external_mus.is_empty() || calm_violations {
            category_set.insert(M0BoundaryCategory::SemanticRejection);
        }
        let mut diagnostics = lifter.lift_all(None, &external_mus);
        if is_empty_module {
            diagnostics.push(lifter.lift_empty_module(&locator));
        }
        if is_mixed_fragment {
            diagnostics.extend(lifter.lift_mixed_declarative_executable());
        }
        diagnostics.extend(lifter.lift_calm_violations(&architecture_graph.calm_report));
        let problems_count = external_mus.len()
            + architecture_graph.calm_report.unprotected_coordination_points.len();
        let verdict = M0BoundaryVerdict::Halted {
            categories: category_set.into_iter().collect(),
            needs_count: diagnostics.len(),
            problems_count,
        };
        let dlf_certificate = certify_dlf(
            &desugared,
            &architecture_graph.calm_report,
            &verdict,
            !external_mus.is_empty(),
            0,
        );
        let dlf_class = dlf_certificate.dlf_class;
        let report = M1GiftCompileReport {
            schema: "gift.m1-rust-compile/1",
            verdict,
            dlf_class,
            dlf_certificate,
            artifacts: Vec::new(),
            origin_map: desugared.origin_map,
            diagnostics,
            unresolved_holes: desugared.obligations.holes,
            architecture_graph,
        };
        return serde_json::to_vec(&report).map_err(|e| fail("OutputFailure", "", e.to_string()));
    }

    // Run full closed M0/M1 analysis pipeline in RustOnly mode
    crate::reader::read(&desugared.design_converged_json)?;
    let project = br#"{"schema":"gift.project/design-converged","projectId":"project:m1","sourceScopes":[{"root":"src","kind":"semantic","editSource":{"mode":"file"}}],"targets":{}}"#;
    let fixed = crate::captured_input::FixedContext::new("physical:m1", "resolver:m1")?;
    let mut prep = crate::project_input::Preparation::new(project, "gift.project.json", fixed)?;
    let entries = vec![crate::project_input::DirectoryEntry {
        name: "surface.json".into(),
        kind: crate::project_input::EntryKind::File,
        byte_length: desugared.design_converged_json.len() as u64,
    }];
    let facts = vec![
        crate::project_input::CaptureObservation::Directory {
            path: "src".into(),
            outcome: crate::project_input::CaptureOutcome::Complete,
            entries,
        },
        crate::project_input::CaptureObservation::File {
            path: "src/surface.json".into(),
            outcome: crate::project_input::CaptureOutcome::Found,
            bytes: desugared.design_converged_json.clone(),
        },
    ];
    let status = prep.advance(&facts)?;
    if status.state != crate::project_input::PreparationState::Prepared {
        let diagnostics: Vec<_> = status.needs.iter().map(|n| lifter.lift_need(n)).collect();
        let verdict = M0BoundaryVerdict::Halted {
            categories: vec![M0BoundaryCategory::UnresolvedInput],
            needs_count: diagnostics.len(),
            problems_count: 0,
        };
        let dlf_certificate = certify_dlf(&desugared, &architecture_graph.calm_report, &verdict, false, 0);
        let dlf_class = dlf_certificate.dlf_class;
        let report = M1GiftCompileReport {
            schema: "gift.m1-rust-compile/1",
            verdict,
            dlf_class,
            dlf_certificate,
            artifacts: Vec::new(),
            origin_map: desugared.origin_map,
            diagnostics,
            unresolved_holes: Vec::new(),
            architecture_graph,
        };
        return serde_json::to_vec(&report).map_err(|e| fail("OutputFailure", "", e.to_string()));
    }

    let prepared = crate::signature_resolution::prepare_input(prep.finish()?)?;
    let m1_limits = crate::effect_analysis::EffectLimits {
        work: M1_EFFECT_WORK_LIMIT,
        bytes: M1_EFFECT_BYTES_LIMIT,
    };
    let closed = prepared.close_analysis(m1_limits)?;
    let mut pre_diags: Vec<crate::blame::BusinessDiagnostic> = Vec::new();
    for p in &closed.resolution().problems {
        pre_diags.push(lifter.lift_diagnostic(&p.diagnostic));
    }
    for p in &closed.resolution().types.problems {
        let ptr = &closed.resolution().types.source(p.source).expanded_path;
        let diag = crate::model::fail(p.code, ptr, p.code);
        pre_diags.push(lifter.lift_diagnostic(&diag));
    }

    // Pure-declarative CTO L0 contract (no callable exports, types validated cleanly)
    if !desugared.has_callable_exports() && pre_diags.is_empty() {
        let verdict = M0BoundaryVerdict::Complete;
        let dlf_certificate = certify_dlf(&desugared, &architecture_graph.calm_report, &verdict, false, 0);
        let dlf_class = dlf_certificate.dlf_class;
        let artifacts = if dlf_class == DlfClass::PureDeclarativeContract {
            vec![Artifact { path: "lib.rs".to_owned(), content: render_pure_declarative_lib_rs(&desugared) }]
        } else {
            Vec::new()
        };
        let report = M1GiftCompileReport {
            schema: "gift.m1-rust-compile/1",
            verdict,
            dlf_class,
            dlf_certificate,
            artifacts,
            origin_map: desugared.origin_map,
            diagnostics: Vec::new(),
            unresolved_holes: Vec::new(),
            architecture_graph,
        };
        return serde_json::to_vec(&report).map_err(|e| fail("OutputFailure", "", e.to_string()));
    }

    let callable = closed.freeze_callables()?;
    let session = emit_m1_rust_only_crate(callable, &crate_name, None)?;
    let res = session.result();
    let pre_diag_count = pre_diags.len();
    let mut verdict = res.m0_boundary_verdict();
    if pre_diag_count > 0 && verdict == M0BoundaryVerdict::Complete {
        let mut cat_set: BTreeSet<M0BoundaryCategory> = pre_diags.iter().map(|d| d.category).collect();
        if cat_set.is_empty() {
            cat_set.insert(M0BoundaryCategory::SemanticRejection);
        }
        verdict = M0BoundaryVerdict::Halted {
            categories: cat_set.into_iter().collect(),
            needs_count: pre_diag_count,
            problems_count: pre_diag_count,
        };
    }
    let mut diagnostics = pre_diags;
    diagnostics.extend(lifter.lift_all(Some(res), &[]));
    let dlf_certificate = certify_dlf(&desugared, &architecture_graph.calm_report, &verdict, false, pre_diag_count);
    let dlf_class = dlf_certificate.dlf_class;
    let mut artifacts = if verdict == M0BoundaryVerdict::Complete && dlf_class != DlfClass::HaltedOutsideDlf {
        res.artifacts.clone()
    } else {
        Vec::new()
    };
    if !artifacts.is_empty() && !desugared.obligations.extern_capabilities.is_empty() {
        if let Some(lib_art) = artifacts.iter_mut().find(|a| a.path == "lib.rs") {
            let cap_block = render_extern_capabilities_trait(&desugared.obligations.extern_capabilities, &lib_art.content);
            lib_art.content.push_str(&cap_block);
        }
    }
    let report = M1GiftCompileReport {
        schema: "gift.m1-rust-compile/1",
        verdict,
        dlf_class,
        dlf_certificate,
        artifacts,
        origin_map: desugared.origin_map,
        diagnostics,
        unresolved_holes: Vec::new(),
        architecture_graph,
    };
    serde_json::to_vec(&report).map_err(|e| fail("OutputFailure", "", e.to_string()))
}

fn project_gift_input_to_graph(default_locator: &str, input_bytes: &[u8]) -> Result<crate::diagram::ArchitectureGraph> {
    if input_bytes.len() > crate::MAX_SOURCE_BYTES {
        return Err(fail("ResourceLimit", "", "Gift diff source exceeds the compiler input budget"));
    }
    let trimmed = std::str::from_utf8(input_bytes)
        .map_err(|e| fail("InvalidGiftSyntax", "", e.to_string()))?
        .trim_start();
    let (locator, source, profiles_vec, hole_bindings, external_mus) = if trimmed.starts_with('{') {
        let env: M1CompileRequestEnvelope = serde_json::from_str(trimmed)
            .map_err(|e| fail("InvalidGiftRequest", "", e.to_string()))?;
        if env.schema != "gift.m1-compile-request/1" {
            return Err(fail("InvalidGiftRequest", "/schema", "Expected schema gift.m1-compile-request/1"));
        }
        (
            env.locator.unwrap_or_else(|| default_locator.to_owned()),
            env.source,
            env.profiles,
            env.hole_bindings,
            env.external_mus,
        )
    } else {
        (default_locator.to_owned(), trimmed.to_owned(), Vec::new(), BTreeMap::new(), Vec::new())
    };
    let mut registry = crate::sugar_profile::ProfileRegistry::new();
    for p in profiles_vec {
        registry.register_profile(p)?;
    }
    let desugared = crate::surface::parse_and_desugar(&source, &locator, &registry, &hole_bindings)?;
    Ok(crate::diagram::project_architecture_graph(&desugared, &external_mus))
}

/// Deterministic `.gift` architecture graph diff entry point (`--diff-gift <old.gift> <new.gift>`).
/// Calls `diagram::diff_architecture_graphs` using pure `BTreeMap`/`BTreeSet` structures
/// to guarantee bit-identical JSON output across invocations.
pub fn diff_gift_sources_json(
    old_locator: &str,
    old_bytes: &[u8],
    new_locator: &str,
    new_bytes: &[u8],
) -> Result<Vec<u8>> {
    let old_graph = project_gift_input_to_graph(old_locator, old_bytes)?;
    let new_graph = project_gift_input_to_graph(new_locator, new_bytes)?;
    let diff = crate::diagram::diff_architecture_graphs(&old_graph, &new_graph);
    serde_json::to_vec(&diff).map_err(|e| fail("OutputFailure", "", e.to_string()))
}
