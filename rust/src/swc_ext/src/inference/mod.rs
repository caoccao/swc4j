/*
* Copyright (c) 2026-2027. caoccao.com Sam Cao
* All rights reserved.

* Licensed under the Apache License, Version 2.0 (the "License");
* you may not use this file except in compliance with the License.
* You may obtain a copy of the License at

* http://www.apache.org/licenses/LICENSE-2.0

* Unless required by applicable law or agreed to in writing, software
* distributed under the License is distributed on an "AS IS" BASIS,
* WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
* See the License for the specific language governing permissions and
* limitations under the License.
*/

//! Infers the types of names as far as they can name a member of a class or
//! a function, as TypeScript does.

mod annotations;
mod argument_places;
mod arguments;
mod builder;
mod calls;
mod candidates;
mod conditions;
mod contexts;
mod declarations;
mod effects;
mod excess;
mod expressions;
mod facts;
mod flow;
mod indexes;
mod iterations;
mod library;
mod library_declarations;
mod library_table;
mod library_types;
mod lists;
mod mappings;
mod members;
mod metadata;
mod narrowing;
mod open_types;
mod overloads;
mod receivers;
mod references;
mod relations;
mod signatures;
mod substitution;
mod templates;
mod types;
mod unions;
mod variances;
mod widening;
mod written_types;

pub(crate) use calls::InferredNames;
pub(crate) use declarations::{
  Base, Binding, Field, FunctionBody, Inference, KeyKind, Names, Parameter, Shape, SignatureOrigin, TypeName, Value,
  Variable, VariableKind, parameter_name, pattern_annotation, variable_names,
};
pub(crate) use flow::{Graph, address};
pub(crate) use library_declarations::{has_member as library_has_member, is_namespace as is_library_namespace};
pub(crate) use library_types::{is_library_alias, library_has_value, library_type, library_type_only, library_value};
pub(crate) use members::{find_members, read_program};
pub(crate) use metadata::{NameKind, RuntimeType};
pub(crate) use narrowing::FlowTypes;
pub(crate) use overloads::skip_assertions;
pub(crate) use receivers::{this_types_of_class, this_types_of_interface};
pub(crate) use references::{pattern_ids, private_name};
pub(crate) use types::{Type, string_name};
pub(crate) use written_types::WrittenTypes;
