//! External bounded hygienic Domain Sugar Profiles (`gift.sugar-profile/1`).
//! Domain-specific idioms live outside the closed M0/M1 control kernel and expand deterministically
//! into standard `.gift` surface items while preserving `SugarFrame` provenance chains.

use std::collections::{BTreeMap, BTreeSet};
use serde::{Deserialize, Serialize};
use crate::model::{Diagnostic, fail};

pub const MAX_SUGAR_DEPTH: usize = 16;
pub const MAX_SUGAR_EXPANSIONS: usize = 512;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SugarProfile {
    pub schema: String,
    pub profile_id: String,
    pub revision: String,
    pub templates: BTreeMap<String, SugarTemplate>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SugarTemplate {
    pub params: Vec<String>,
    pub body_gift: String,
    pub clause_prefix: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SugarFrame {
    pub profile_id: String,
    pub template_name: String,
    pub invoke_line: u32,
    pub invoke_col: u32,
}

#[derive(Clone, Debug, Default)]
pub struct ProfileRegistry {
    profiles: BTreeMap<String, SugarProfile>,
}

impl ProfileRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register_profile(&mut self, profile: SugarProfile) -> Result<(), Diagnostic> {
        if profile.schema != "gift.sugar-profile/1" {
            return Err(fail(
                "InvalidSugarProfile",
                "/schema",
                "Expected schema gift.sugar-profile/1",
            ));
        }
        if profile.profile_id.is_empty() {
            return Err(fail(
                "InvalidSugarProfile",
                "/profile_id",
                "Sugar profile id cannot be empty",
            ));
        }
        self.profiles.insert(profile.profile_id.clone(), profile);
        Ok(())
    }

    pub fn register_json(&mut self, bytes: &[u8]) -> Result<(), Diagnostic> {
        let profile: SugarProfile = serde_json::from_slice(bytes)
            .map_err(|e| fail("InvalidSugarProfile", "", e.to_string()))?;
        self.register_profile(profile)
    }

    pub fn get(&self, profile_id: &str) -> Option<&SugarProfile> {
        self.profiles.get(profile_id)
    }

    /// Deterministically expands a single `@alias.Template { k: v }` invocation with
    /// strict parameter-set verification, hygienic clause renaming, and bounded depth/count.
    pub fn expand_template(
        &self,
        profile_id: &str,
        template_name: &str,
        args: &BTreeMap<String, String>,
        invoke_line: u32,
        invoke_col: u32,
        depth: usize,
        expansion_counter: &mut usize,
    ) -> Result<(String, SugarFrame), Diagnostic> {
        if depth >= MAX_SUGAR_DEPTH {
            return Err(fail(
                "ResourceLimit",
                "",
                "Domain sugar expansion exceeded maximum nesting depth",
            ));
        }
        if *expansion_counter >= MAX_SUGAR_EXPANSIONS {
            return Err(fail(
                "ResourceLimit",
                "",
                "Domain sugar expansion exceeded maximum expansion count",
            ));
        }
        let Some(profile) = self.profiles.get(profile_id) else {
            return Err(fail(
                "NeedsProfileBinding",
                "",
                format!("Unregistered domain sugar profile: {profile_id}"),
            ));
        };
        let Some(template) = profile.templates.get(template_name) else {
            return Err(fail(
                "InvalidSugarInvocation",
                "",
                format!("Unknown template {template_name} in profile {profile_id}"),
            ));
        };
        let expected: BTreeSet<&str> = template.params.iter().map(String::as_str).collect();
        let actual: BTreeSet<&str> = args.keys().map(String::as_str).collect();
        if expected != actual {
            return Err(fail(
                "InvalidSugarInvocation",
                "",
                format!("Template {template_name} parameter set mismatch"),
            ));
        }

        *expansion_counter += 1;
        let exp_id = *expansion_counter;
        let mut rendered = template.body_gift.clone();
        for (k, v) in args {
            let placeholder = format!("${{{k}}}");
            rendered = rendered.replace(&placeholder, v);
        }
        let hygienic_prefix = format!("{}_s{exp_id}", template.clause_prefix);
        rendered = rendered.replace("${__clause_prefix}", &hygienic_prefix);
        let frame = SugarFrame {
            profile_id: profile_id.to_owned(),
            template_name: template_name.to_owned(),
            invoke_line,
            invoke_col,
        };
        Ok((rendered, frame))
    }
}
