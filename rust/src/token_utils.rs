/*
* Copyright (c) 2024-2026. caoccao.com Sam Cao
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

use std::sync::{Arc, OnceLock};

use anyhow::Result;
use jni::objects::{Global, JClass, JObject, JStaticMethodID};
use jni::signature::RuntimeMethodSignature;
use jni::strings::JNIString;
use jni::Env;
use swc_ext::swc::atoms::Wtf8Atom;
use swc_ext::swc::common::source_map::SmallPos;
use swc_ext::swc::common::Span;
use swc_ext::swc::parser::error::Error;
use swc_ext::swc::parser::{Token, TokenValue};
use swc_ext::TokenAndSpan;

use crate::enums::*;
use crate::jni_utils::*;
use crate::span_utils::ByteToIndexMap;

/* JavaSwc4jTokenFactory Begin */
#[allow(dead_code)]
struct JavaSwc4jTokenFactory {
  class: Global<JClass<'static>>,
  method_create_assign_operator: JStaticMethodID,
  method_create_big_int: JStaticMethodID,
  method_create_binary_operator: JStaticMethodID,
  method_create_error: JStaticMethodID,
  method_create_false: JStaticMethodID,
  method_create_generic_operator: JStaticMethodID,
  method_create_ident_known: JStaticMethodID,
  method_create_ident_other: JStaticMethodID,
  method_create_jsx_tag_name: JStaticMethodID,
  method_create_jsx_tag_text: JStaticMethodID,
  method_create_keyword: JStaticMethodID,
  method_create_null: JStaticMethodID,
  method_create_number: JStaticMethodID,
  method_create_regex: JStaticMethodID,
  method_create_shebang: JStaticMethodID,
  method_create_string: JStaticMethodID,
  method_create_template: JStaticMethodID,
  method_create_true: JStaticMethodID,
  method_create_unknown: JStaticMethodID,
}

#[allow(dead_code)]
impl JavaSwc4jTokenFactory {
  pub fn new<'local>(env: &mut Env<'local>) -> Self {
    let class = env
      .find_class(JNIString::from("com/caoccao/swc4j/tokens/Swc4jTokenFactory"))
      .expect("Couldn't find class Swc4jTokenFactory");
    let class = env
      .new_global_ref(class)
      .expect("Couldn't globalize class Swc4jTokenFactory");
    let method_create_assign_operator = env
      .get_static_method_id(
        &class,
        JNIString::from("createAssignOperator"),
        RuntimeMethodSignature::from_str("(ILcom/caoccao/swc4j/span/Swc4jSpan;Z)Lcom/caoccao/swc4j/tokens/Swc4jToken;").unwrap().method_signature(),
      )
      .expect("Couldn't find method Swc4jTokenFactory.createAssignOperator");
    let method_create_big_int = env
      .get_static_method_id(
        &class,
        JNIString::from("createBigInt"),
        RuntimeMethodSignature::from_str("(Ljava/lang/String;Lcom/caoccao/swc4j/span/Swc4jSpan;Z)Lcom/caoccao/swc4j/tokens/Swc4jTokenTextValue;").unwrap().method_signature(),
      )
      .expect("Couldn't find method Swc4jTokenFactory.createBigInt");
    let method_create_binary_operator = env
      .get_static_method_id(
        &class,
        JNIString::from("createBinaryOperator"),
        RuntimeMethodSignature::from_str("(ILcom/caoccao/swc4j/span/Swc4jSpan;Z)Lcom/caoccao/swc4j/tokens/Swc4jToken;").unwrap().method_signature(),
      )
      .expect("Couldn't find method Swc4jTokenFactory.createBinaryOperator");
    let method_create_error = env
      .get_static_method_id(
        &class,
        JNIString::from("createError"),
        RuntimeMethodSignature::from_str("(Ljava/lang/String;Ljava/lang/String;Lcom/caoccao/swc4j/span/Swc4jSpan;Z)Lcom/caoccao/swc4j/tokens/Swc4jTokenTextValue;").unwrap().method_signature(),
      )
      .expect("Couldn't find method Swc4jTokenFactory.createError");
    let method_create_false = env
      .get_static_method_id(
        &class,
        JNIString::from("createFalse"),
        RuntimeMethodSignature::from_str("(Lcom/caoccao/swc4j/span/Swc4jSpan;Z)Lcom/caoccao/swc4j/tokens/Swc4jToken;").unwrap().method_signature(),
      )
      .expect("Couldn't find method Swc4jTokenFactory.createFalse");
    let method_create_generic_operator = env
      .get_static_method_id(
        &class,
        JNIString::from("createGenericOperator"),
        RuntimeMethodSignature::from_str("(ILcom/caoccao/swc4j/span/Swc4jSpan;Z)Lcom/caoccao/swc4j/tokens/Swc4jToken;").unwrap().method_signature(),
      )
      .expect("Couldn't find method Swc4jTokenFactory.createGenericOperator");
    let method_create_ident_known = env
      .get_static_method_id(
        &class,
        JNIString::from("createIdentKnown"),
        RuntimeMethodSignature::from_str("(Ljava/lang/String;Lcom/caoccao/swc4j/span/Swc4jSpan;Z)Lcom/caoccao/swc4j/tokens/Swc4jTokenText;").unwrap().method_signature(),
      )
      .expect("Couldn't find method Swc4jTokenFactory.createIdentKnown");
    let method_create_ident_other = env
      .get_static_method_id(
        &class,
        JNIString::from("createIdentOther"),
        RuntimeMethodSignature::from_str("(Ljava/lang/String;Lcom/caoccao/swc4j/span/Swc4jSpan;Z)Lcom/caoccao/swc4j/tokens/Swc4jTokenText;").unwrap().method_signature(),
      )
      .expect("Couldn't find method Swc4jTokenFactory.createIdentOther");
    let method_create_jsx_tag_name = env
      .get_static_method_id(
        &class,
        JNIString::from("createJsxTagName"),
        RuntimeMethodSignature::from_str("(Ljava/lang/String;Lcom/caoccao/swc4j/span/Swc4jSpan;Z)Lcom/caoccao/swc4j/tokens/Swc4jTokenText;").unwrap().method_signature(),
      )
      .expect("Couldn't find method Swc4jTokenFactory.createJsxTagName");
    let method_create_jsx_tag_text = env
      .get_static_method_id(
        &class,
        JNIString::from("createJsxTagText"),
        RuntimeMethodSignature::from_str("(Ljava/lang/String;Ljava/lang/String;Lcom/caoccao/swc4j/span/Swc4jSpan;Z)Lcom/caoccao/swc4j/tokens/Swc4jTokenTextValue;").unwrap().method_signature(),
      )
      .expect("Couldn't find method Swc4jTokenFactory.createJsxTagText");
    let method_create_keyword = env
      .get_static_method_id(
        &class,
        JNIString::from("createKeyword"),
        RuntimeMethodSignature::from_str("(ILcom/caoccao/swc4j/span/Swc4jSpan;Z)Lcom/caoccao/swc4j/tokens/Swc4jToken;").unwrap().method_signature(),
      )
      .expect("Couldn't find method Swc4jTokenFactory.createKeyword");
    let method_create_null = env
      .get_static_method_id(
        &class,
        JNIString::from("createNull"),
        RuntimeMethodSignature::from_str("(Lcom/caoccao/swc4j/span/Swc4jSpan;Z)Lcom/caoccao/swc4j/tokens/Swc4jToken;").unwrap().method_signature(),
      )
      .expect("Couldn't find method Swc4jTokenFactory.createNull");
    let method_create_number = env
      .get_static_method_id(
        &class,
        JNIString::from("createNumber"),
        RuntimeMethodSignature::from_str("(Ljava/lang/String;DLcom/caoccao/swc4j/span/Swc4jSpan;Z)Lcom/caoccao/swc4j/tokens/Swc4jTokenTextValue;").unwrap().method_signature(),
      )
      .expect("Couldn't find method Swc4jTokenFactory.createNumber");
    let method_create_regex = env
      .get_static_method_id(
        &class,
        JNIString::from("createRegex"),
        RuntimeMethodSignature::from_str("(Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;Lcom/caoccao/swc4j/span/Swc4jSpan;Z)Lcom/caoccao/swc4j/tokens/Swc4jTokenTextValueFlags;").unwrap().method_signature(),
      )
      .expect("Couldn't find method Swc4jTokenFactory.createRegex");
    let method_create_shebang = env
      .get_static_method_id(
        &class,
        JNIString::from("createShebang"),
        RuntimeMethodSignature::from_str("(Ljava/lang/String;Ljava/lang/String;Lcom/caoccao/swc4j/span/Swc4jSpan;Z)Lcom/caoccao/swc4j/tokens/Swc4jTokenTextValue;").unwrap().method_signature(),
      )
      .expect("Couldn't find method Swc4jTokenFactory.createShebang");
    let method_create_string = env
      .get_static_method_id(
        &class,
        JNIString::from("createString"),
        RuntimeMethodSignature::from_str("(Ljava/lang/String;Ljava/lang/String;Lcom/caoccao/swc4j/span/Swc4jSpan;Z)Lcom/caoccao/swc4j/tokens/Swc4jTokenTextValue;").unwrap().method_signature(),
      )
      .expect("Couldn't find method Swc4jTokenFactory.createString");
    let method_create_template = env
      .get_static_method_id(
        &class,
        JNIString::from("createTemplate"),
        RuntimeMethodSignature::from_str("(Ljava/lang/String;Ljava/lang/String;Lcom/caoccao/swc4j/span/Swc4jSpan;Z)Lcom/caoccao/swc4j/tokens/Swc4jTokenTextValue;").unwrap().method_signature(),
      )
      .expect("Couldn't find method Swc4jTokenFactory.createTemplate");
    let method_create_true = env
      .get_static_method_id(
        &class,
        JNIString::from("createTrue"),
        RuntimeMethodSignature::from_str("(Lcom/caoccao/swc4j/span/Swc4jSpan;Z)Lcom/caoccao/swc4j/tokens/Swc4jToken;").unwrap().method_signature(),
      )
      .expect("Couldn't find method Swc4jTokenFactory.createTrue");
    let method_create_unknown = env
      .get_static_method_id(
        &class,
        JNIString::from("createUnknown"),
        RuntimeMethodSignature::from_str("(Ljava/lang/String;Lcom/caoccao/swc4j/span/Swc4jSpan;Z)Lcom/caoccao/swc4j/tokens/Swc4jTokenText;").unwrap().method_signature(),
      )
      .expect("Couldn't find method Swc4jTokenFactory.createUnknown");
    JavaSwc4jTokenFactory {
      class,
      method_create_assign_operator,
      method_create_big_int,
      method_create_binary_operator,
      method_create_error,
      method_create_false,
      method_create_generic_operator,
      method_create_ident_known,
      method_create_ident_other,
      method_create_jsx_tag_name,
      method_create_jsx_tag_text,
      method_create_keyword,
      method_create_null,
      method_create_number,
      method_create_regex,
      method_create_shebang,
      method_create_string,
      method_create_template,
      method_create_true,
      method_create_unknown,
    }
  }

  pub fn create_assign_operator<'local, 'a>(
    &self,
    env: &mut Env<'local>,
    token_type: &TokenType,
    span: &JObject<'_>,
    line_break_ahead: bool,
  ) -> Result<JObject<'a>>
  where
    'local: 'a,
  {
    let type_id = int_to_jvalue!(token_type.get_id());
    let span = object_to_jvalue!(span);
    let line_break_ahead = boolean_to_jvalue!(line_break_ahead);
    let return_value = call_static_as_object!(
        env,
        &self.class,
        self.method_create_assign_operator,
        &[type_id, span, line_break_ahead],
        "Swc4jToken create_assign_operator()"
      )?;
    Ok(return_value)
  }

  pub fn create_big_int<'local, 'a>(
    &self,
    env: &mut Env<'local>,
    text: &str,
    span: &JObject<'_>,
    line_break_ahead: bool,
  ) -> Result<JObject<'a>>
  where
    'local: 'a,
  {
    let java_text = string_to_jstring!(env, &text);
    let text = object_to_jvalue!(java_text);
    let span = object_to_jvalue!(span);
    let line_break_ahead = boolean_to_jvalue!(line_break_ahead);
    let return_value = call_static_as_object!(
        env,
        &self.class,
        self.method_create_big_int,
        &[text, span, line_break_ahead],
        "Swc4jTokenTextValue create_big_int()"
      )?;
    delete_local_ref!(env, java_text);
    Ok(return_value)
  }

  pub fn create_binary_operator<'local, 'a>(
    &self,
    env: &mut Env<'local>,
    token_type: &TokenType,
    span: &JObject<'_>,
    line_break_ahead: bool,
  ) -> Result<JObject<'a>>
  where
    'local: 'a,
  {
    let type_id = int_to_jvalue!(token_type.get_id());
    let span = object_to_jvalue!(span);
    let line_break_ahead = boolean_to_jvalue!(line_break_ahead);
    let return_value = call_static_as_object!(
        env,
        &self.class,
        self.method_create_binary_operator,
        &[type_id, span, line_break_ahead],
        "Swc4jToken create_binary_operator()"
      )?;
    Ok(return_value)
  }

  pub fn create_error<'local, 'a>(
    &self,
    env: &mut Env<'local>,
    text: &str,
    error: &Error,
    span: &JObject<'_>,
    line_break_ahead: bool,
  ) -> Result<JObject<'a>>
  where
    'local: 'a,
  {
    let java_text = string_to_jstring!(env, &text);
    let text = object_to_jvalue!(java_text);
    let java_error = string_to_jstring!(env, &format!("{:?}", error));
    let error = object_to_jvalue!(java_error);
    let span = object_to_jvalue!(span);
    let line_break_ahead = boolean_to_jvalue!(line_break_ahead);
    let return_value = call_static_as_object!(
        env,
        &self.class,
        self.method_create_error,
        &[text, error, span, line_break_ahead],
        "Swc4jTokenTextValue create_error()"
      )?;
    delete_local_ref!(env, java_text);
    delete_local_ref!(env, java_error);
    Ok(return_value)
  }

  pub fn create_false<'local, 'a>(
    &self,
    env: &mut Env<'local>,
    span: &JObject<'_>,
    line_break_ahead: bool,
  ) -> Result<JObject<'a>>
  where
    'local: 'a,
  {
    let span = object_to_jvalue!(span);
    let line_break_ahead = boolean_to_jvalue!(line_break_ahead);
    let return_value = call_static_as_object!(
        env,
        &self.class,
        self.method_create_false,
        &[span, line_break_ahead],
        "Swc4jToken create_false()"
      )?;
    Ok(return_value)
  }

  pub fn create_generic_operator<'local, 'a>(
    &self,
    env: &mut Env<'local>,
    token_type: &TokenType,
    span: &JObject<'_>,
    line_break_ahead: bool,
  ) -> Result<JObject<'a>>
  where
    'local: 'a,
  {
    let type_id = int_to_jvalue!(token_type.get_id());
    let span = object_to_jvalue!(span);
    let line_break_ahead = boolean_to_jvalue!(line_break_ahead);
    let return_value = call_static_as_object!(
        env,
        &self.class,
        self.method_create_generic_operator,
        &[type_id, span, line_break_ahead],
        "Swc4jToken create_generic_operator()"
      )?;
    Ok(return_value)
  }

  pub fn create_ident_known<'local, 'a>(
    &self,
    env: &mut Env<'local>,
    text: &str,
    span: &JObject<'_>,
    line_break_ahead: bool,
  ) -> Result<JObject<'a>>
  where
    'local: 'a,
  {
    let java_text = string_to_jstring!(env, &text);
    let text = object_to_jvalue!(java_text);
    let span = object_to_jvalue!(span);
    let line_break_ahead = boolean_to_jvalue!(line_break_ahead);
    let return_value = call_static_as_object!(
        env,
        &self.class,
        self.method_create_ident_known,
        &[text, span, line_break_ahead],
        "Swc4jTokenText create_ident_known()"
      )?;
    delete_local_ref!(env, java_text);
    Ok(return_value)
  }

  pub fn create_ident_other<'local, 'a>(
    &self,
    env: &mut Env<'local>,
    text: &str,
    span: &JObject<'_>,
    line_break_ahead: bool,
  ) -> Result<JObject<'a>>
  where
    'local: 'a,
  {
    let java_text = string_to_jstring!(env, &text);
    let text = object_to_jvalue!(java_text);
    let span = object_to_jvalue!(span);
    let line_break_ahead = boolean_to_jvalue!(line_break_ahead);
    let return_value = call_static_as_object!(
        env,
        &self.class,
        self.method_create_ident_other,
        &[text, span, line_break_ahead],
        "Swc4jTokenText create_ident_other()"
      )?;
    delete_local_ref!(env, java_text);
    Ok(return_value)
  }

  pub fn create_jsx_tag_name<'local, 'a>(
    &self,
    env: &mut Env<'local>,
    text: &str,
    span: &JObject<'_>,
    line_break_ahead: bool,
  ) -> Result<JObject<'a>>
  where
    'local: 'a,
  {
    let java_text = string_to_jstring!(env, &text);
    let text = object_to_jvalue!(java_text);
    let span = object_to_jvalue!(span);
    let line_break_ahead = boolean_to_jvalue!(line_break_ahead);
    let return_value = call_static_as_object!(
        env,
        &self.class,
        self.method_create_jsx_tag_name,
        &[text, span, line_break_ahead],
        "Swc4jTokenText create_jsx_tag_name()"
      )?;
    delete_local_ref!(env, java_text);
    Ok(return_value)
  }

  pub fn create_jsx_tag_text<'local, 'a>(
    &self,
    env: &mut Env<'local>,
    text: &str,
    value: &str,
    span: &JObject<'_>,
    line_break_ahead: bool,
  ) -> Result<JObject<'a>>
  where
    'local: 'a,
  {
    let java_text = string_to_jstring!(env, &text);
    let text = object_to_jvalue!(java_text);
    let java_value = string_to_jstring!(env, &value);
    let value = object_to_jvalue!(java_value);
    let span = object_to_jvalue!(span);
    let line_break_ahead = boolean_to_jvalue!(line_break_ahead);
    let return_value = call_static_as_object!(
        env,
        &self.class,
        self.method_create_jsx_tag_text,
        &[text, value, span, line_break_ahead],
        "Swc4jTokenTextValue create_jsx_tag_text()"
      )?;
    delete_local_ref!(env, java_text);
    delete_local_ref!(env, java_value);
    Ok(return_value)
  }

  pub fn create_keyword<'local, 'a>(
    &self,
    env: &mut Env<'local>,
    token_type: &TokenType,
    span: &JObject<'_>,
    line_break_ahead: bool,
  ) -> Result<JObject<'a>>
  where
    'local: 'a,
  {
    let type_id = int_to_jvalue!(token_type.get_id());
    let span = object_to_jvalue!(span);
    let line_break_ahead = boolean_to_jvalue!(line_break_ahead);
    let return_value = call_static_as_object!(
        env,
        &self.class,
        self.method_create_keyword,
        &[type_id, span, line_break_ahead],
        "Swc4jToken create_keyword()"
      )?;
    Ok(return_value)
  }

  pub fn create_null<'local, 'a>(
    &self,
    env: &mut Env<'local>,
    span: &JObject<'_>,
    line_break_ahead: bool,
  ) -> Result<JObject<'a>>
  where
    'local: 'a,
  {
    let span = object_to_jvalue!(span);
    let line_break_ahead = boolean_to_jvalue!(line_break_ahead);
    let return_value = call_static_as_object!(
        env,
        &self.class,
        self.method_create_null,
        &[span, line_break_ahead],
        "Swc4jToken create_null()"
      )?;
    Ok(return_value)
  }

  pub fn create_number<'local, 'a>(
    &self,
    env: &mut Env<'local>,
    text: &str,
    value: f64,
    span: &JObject<'_>,
    line_break_ahead: bool,
  ) -> Result<JObject<'a>>
  where
    'local: 'a,
  {
    let java_text = string_to_jstring!(env, &text);
    let text = object_to_jvalue!(java_text);
    let value = double_to_jvalue!(value);
    let span = object_to_jvalue!(span);
    let line_break_ahead = boolean_to_jvalue!(line_break_ahead);
    let return_value = call_static_as_object!(
        env,
        &self.class,
        self.method_create_number,
        &[text, value, span, line_break_ahead],
        "Swc4jTokenTextValue create_number()"
      )?;
    delete_local_ref!(env, java_text);
    Ok(return_value)
  }

  pub fn create_regex<'local, 'a>(
    &self,
    env: &mut Env<'local>,
    text: &str,
    value: &str,
    flags: &str,
    span: &JObject<'_>,
    line_break_ahead: bool,
  ) -> Result<JObject<'a>>
  where
    'local: 'a,
  {
    let java_text = string_to_jstring!(env, &text);
    let text = object_to_jvalue!(java_text);
    let java_value = string_to_jstring!(env, &value);
    let value = object_to_jvalue!(java_value);
    let java_flags = string_to_jstring!(env, &flags);
    let flags = object_to_jvalue!(java_flags);
    let span = object_to_jvalue!(span);
    let line_break_ahead = boolean_to_jvalue!(line_break_ahead);
    let return_value = call_static_as_object!(
        env,
        &self.class,
        self.method_create_regex,
        &[text, value, flags, span, line_break_ahead],
        "Swc4jTokenTextValueFlags create_regex()"
      )?;
    delete_local_ref!(env, java_text);
    delete_local_ref!(env, java_value);
    delete_local_ref!(env, java_flags);
    Ok(return_value)
  }

  pub fn create_shebang<'local, 'a>(
    &self,
    env: &mut Env<'local>,
    text: &str,
    value: &str,
    span: &JObject<'_>,
    line_break_ahead: bool,
  ) -> Result<JObject<'a>>
  where
    'local: 'a,
  {
    let java_text = string_to_jstring!(env, &text);
    let text = object_to_jvalue!(java_text);
    let java_value = string_to_jstring!(env, &value);
    let value = object_to_jvalue!(java_value);
    let span = object_to_jvalue!(span);
    let line_break_ahead = boolean_to_jvalue!(line_break_ahead);
    let return_value = call_static_as_object!(
        env,
        &self.class,
        self.method_create_shebang,
        &[text, value, span, line_break_ahead],
        "Swc4jTokenTextValue create_shebang()"
      )?;
    delete_local_ref!(env, java_text);
    delete_local_ref!(env, java_value);
    Ok(return_value)
  }

  pub fn create_string<'local, 'a>(
    &self,
    env: &mut Env<'local>,
    text: &str,
    value: &str,
    span: &JObject<'_>,
    line_break_ahead: bool,
  ) -> Result<JObject<'a>>
  where
    'local: 'a,
  {
    let java_text = string_to_jstring!(env, &text);
    let text = object_to_jvalue!(java_text);
    let java_value = string_to_jstring!(env, &value);
    let value = object_to_jvalue!(java_value);
    let span = object_to_jvalue!(span);
    let line_break_ahead = boolean_to_jvalue!(line_break_ahead);
    let return_value = call_static_as_object!(
        env,
        &self.class,
        self.method_create_string,
        &[text, value, span, line_break_ahead],
        "Swc4jTokenTextValue create_string()"
      )?;
    delete_local_ref!(env, java_text);
    delete_local_ref!(env, java_value);
    Ok(return_value)
  }

  pub fn create_template<'local, 'a>(
    &self,
    env: &mut Env<'local>,
    text: &str,
    value: &Option<String>,
    span: &JObject<'_>,
    line_break_ahead: bool,
  ) -> Result<JObject<'a>>
  where
    'local: 'a,
  {
    let java_text = string_to_jstring!(env, &text);
    let text = object_to_jvalue!(java_text);
    let java_value = optional_string_to_jstring!(env, &value);
    let value = object_to_jvalue!(java_value);
    let span = object_to_jvalue!(span);
    let line_break_ahead = boolean_to_jvalue!(line_break_ahead);
    let return_value = call_static_as_object!(
        env,
        &self.class,
        self.method_create_template,
        &[text, value, span, line_break_ahead],
        "Swc4jTokenTextValue create_template()"
      )?;
    delete_local_ref!(env, java_text);
    delete_local_ref!(env, java_value);
    Ok(return_value)
  }

  pub fn create_true<'local, 'a>(
    &self,
    env: &mut Env<'local>,
    span: &JObject<'_>,
    line_break_ahead: bool,
  ) -> Result<JObject<'a>>
  where
    'local: 'a,
  {
    let span = object_to_jvalue!(span);
    let line_break_ahead = boolean_to_jvalue!(line_break_ahead);
    let return_value = call_static_as_object!(
        env,
        &self.class,
        self.method_create_true,
        &[span, line_break_ahead],
        "Swc4jToken create_true()"
      )?;
    Ok(return_value)
  }

  pub fn create_unknown<'local, 'a>(
    &self,
    env: &mut Env<'local>,
    text: &str,
    span: &JObject<'_>,
    line_break_ahead: bool,
  ) -> Result<JObject<'a>>
  where
    'local: 'a,
  {
    let java_text = string_to_jstring!(env, &text);
    let text = object_to_jvalue!(java_text);
    let span = object_to_jvalue!(span);
    let line_break_ahead = boolean_to_jvalue!(line_break_ahead);
    let return_value = call_static_as_object!(
        env,
        &self.class,
        self.method_create_unknown,
        &[text, span, line_break_ahead],
        "Swc4jTokenText create_unknown()"
      )?;
    delete_local_ref!(env, java_text);
    Ok(return_value)
  }
}
/* JavaSwc4jTokenFactory End */

impl JavaSwc4jTokenFactory {
  /// Calls a factory method with the text, the value, the span and whether a
  /// line break is ahead, where the value may have unpaired surrogates.
  fn create_with_value<'local, 'a>(
    &self,
    env: &mut Env<'local>,
    method: JStaticMethodID,
    text: &str,
    value: Option<&Wtf8Atom>,
    span: &JObject<'_>,
    line_break_ahead: bool,
  ) -> Result<JObject<'a>>
  where
    'local: 'a,
  {
    let java_text = string_to_jstring!(env, &text);
    let text = object_to_jvalue!(java_text);
    let java_value = match value {
      Some(value) => JObject::from(wtf8_to_jstring(env, value)?),
      None => JObject::null(),
    };
    let value = object_to_jvalue!(java_value);
    let span = object_to_jvalue!(span);
    let line_break_ahead = boolean_to_jvalue!(line_break_ahead);
    let return_value = call_static_as_object!(
        env,
        &self.class,
        method,
        &[text, value, span, line_break_ahead],
        "Swc4jTokenTextValue create_with_value()"
      )?;
    delete_local_ref!(env, java_text);
    delete_local_ref!(env, java_value);
    Ok(return_value)
  }
}

static JAVA_TOKEN_FACTORY: OnceLock<JavaSwc4jTokenFactory> = OnceLock::new();

pub fn init<'local>(env: &mut Env<'local>) {
  log::debug!("init()");
  unsafe {
    JAVA_TOKEN_FACTORY
      .set(JavaSwc4jTokenFactory::new(env))
      .unwrap_unchecked();
  }
}

/// A token with the fields that swc4j passes to Java.
#[derive(Debug, Clone)]
pub enum Swc4jToken {
  AssignOperator(TokenType),
  BigInt { raw: String },
  BinaryOperator(TokenType),
  Error { text: String, error: Error },
  False,
  GenericOperator(TokenType),
  /// A word with a special meaning in some places, such as `async` or `type`.
  IdentKnown(String),
  IdentOther(String),
  JsxTagName(String),
  /// The value may have unpaired surrogates, as JavaScript strings may.
  JsxTagText { raw: String, value: Wtf8Atom },
  Keyword(TokenType),
  Null,
  Num { raw: String, value: f64 },
  Regex { text: String, value: String, flags: String },
  Shebang { text: String, value: String },
  /// The value may have unpaired surrogates, e.g. the value of `'\ud800'`.
  Str { raw: String, value: Wtf8Atom },
  /// The cooked text may have unpaired surrogates, e.g. the value of `` `\ud800` ``.
  Template { raw: String, cooked: Option<Wtf8Atom> },
  True,
  Unknown { text: String },
}

/// The text of a byte range given in swc positions, which start at 1.
fn source_slice(source_text: &str, lo: u32, hi: u32) -> &str {
  source_text
    .get((lo as usize).saturating_sub(1)..(hi as usize).saturating_sub(1))
    .unwrap_or_default()
}

/// Converts a captured token to the token that Java receives.
///
/// The words that were known identifiers before 3.0.0 stay known, and the
/// words that swc added to its list, `constructor`, `out`, `override` and
/// `module`, stay other identifiers. A reserved word written with Unicode
/// escapes is an identifier, except `let` and `yield`, which keep their type.
///
/// The text of a token is its own text, without an HTML-style comment that
/// the lexer skipped before it and that its span includes.
pub fn to_swc4j_token(source_text: &str, token_and_span: &TokenAndSpan) -> Swc4jToken {
  let token = token_and_span.token;
  let (lo, hi) = (token_and_span.text_span.lo.to_u32(), token_and_span.text_span.hi.to_u32());
  let text = source_slice(source_text, lo, hi);
  let word = match &token_and_span.value {
    Some(TokenValue::Word(word)) => Some(word.to_string()),
    _ => None,
  };
  if let Some(token_type) = TokenType::parse_by_keyword(token) {
    return match word {
      Some(word) if !matches!(token, Token::Let | Token::Yield) => Swc4jToken::IdentOther(word),
      _ => Swc4jToken::Keyword(token_type),
    };
  }
  if let Some(token_type) = TokenType::parse_by_binary_operator(token) {
    return Swc4jToken::BinaryOperator(token_type);
  }
  if let Some(token_type) = TokenType::parse_by_assign_operator(token) {
    return Swc4jToken::AssignOperator(token_type);
  }
  if let Some(token_type) = TokenType::parse_by_generic_operator(token) {
    return Swc4jToken::GenericOperator(token_type);
  }
  let value = token_and_span.value.as_ref();
  match token {
    Token::Null | Token::True | Token::False if word.is_some() => Swc4jToken::IdentOther(word.unwrap_or_default()),
    Token::Null => Swc4jToken::Null,
    Token::True => Swc4jToken::True,
    Token::False => Swc4jToken::False,
    Token::Constructor | Token::Out | Token::Override | Token::Module | Token::Ident => {
      Swc4jToken::IdentOther(word.unwrap_or_else(|| text.to_owned()))
    }
    token if token.is_known_ident() => Swc4jToken::IdentKnown(word.unwrap_or_else(|| text.to_owned())),
    Token::Str => Swc4jToken::Str {
      raw: text.to_owned(),
      value: match value {
        Some(TokenValue::Str(value)) => value.clone(),
        _ => text.into(),
      },
    },
    Token::Num => Swc4jToken::Num {
      raw: text.to_owned(),
      value: match value {
        Some(TokenValue::Num(value)) => *value,
        _ => f64::NAN,
      },
    },
    Token::BigInt => Swc4jToken::BigInt { raw: text.to_owned() },
    Token::Regex => {
      // The value is the position of the closing slash.
      let end = match value {
        Some(TokenValue::Regex(end)) => end.to_u32(),
        _ => hi,
      };
      Swc4jToken::Regex {
        text: text.to_owned(),
        value: source_slice(source_text, lo + 1, end).to_owned(),
        flags: source_slice(source_text, end + 1, hi).to_owned(),
      }
    }
    Token::Template => Swc4jToken::Template {
      raw: text.to_owned(),
      cooked: match value {
        Some(TokenValue::Template(Ok(cooked))) => Some(cooked.clone()),
        Some(TokenValue::Template(Err(_))) => None,
        _ => Some(text.into()),
      },
    },
    Token::Shebang => Swc4jToken::Shebang {
      text: text.to_owned(),
      value: text.get(2..).unwrap_or_default().to_owned(),
    },
    Token::JSXName => Swc4jToken::JsxTagName(text.to_owned()),
    Token::JSXText => Swc4jToken::JsxTagText {
      raw: text.to_owned(),
      value: match value {
        Some(TokenValue::JsxText(value)) => value.clone(),
        _ => text.into(),
      },
    },
    Token::Error => match value {
      Some(TokenValue::Error(error)) => Swc4jToken::Error {
        text: text.to_owned(),
        error: error.clone(),
      },
      _ => Swc4jToken::Unknown { text: text.to_owned() },
    },
    _ => Swc4jToken::Unknown { text: text.to_owned() },
  }
}

pub fn token_and_spans_to_java_list<'local, 'a>(
  env: &mut Env<'local>,
  map: &ByteToIndexMap,
  source_text: &str,
  token_and_spans: Option<Arc<Vec<TokenAndSpan>>>,
) -> Result<JObject<'a>>
where
  'local: 'a,
{
  let Some(token_and_spans) = token_and_spans else {
    return Ok(Default::default());
  };
  let java_token_factory = JAVA_TOKEN_FACTORY.get().unwrap();
  let list = list_new(env, token_and_spans.len())?;
  for token_and_span in token_and_spans.iter() {
    let line_break_ahead = token_and_span.had_line_break;
    let span: &Span = &token_and_span.span;
    let java_span_ex = map.get_span_ex_by_span(span).to_java(env)?;
    let java_token = match to_swc4j_token(source_text, token_and_span) {
      Swc4jToken::AssignOperator(token_type) => {
        java_token_factory.create_assign_operator(env, &token_type, &java_span_ex, line_break_ahead)
      }
      Swc4jToken::BigInt { raw } => java_token_factory.create_big_int(env, &raw, &java_span_ex, line_break_ahead),
      Swc4jToken::BinaryOperator(token_type) => {
        java_token_factory.create_binary_operator(env, &token_type, &java_span_ex, line_break_ahead)
      }
      Swc4jToken::Error { text, error } => {
        java_token_factory.create_error(env, &text, &error, &java_span_ex, line_break_ahead)
      }
      Swc4jToken::False => java_token_factory.create_false(env, &java_span_ex, line_break_ahead),
      Swc4jToken::GenericOperator(token_type) => {
        java_token_factory.create_generic_operator(env, &token_type, &java_span_ex, line_break_ahead)
      }
      Swc4jToken::IdentKnown(text) => java_token_factory.create_ident_known(env, &text, &java_span_ex, line_break_ahead),
      Swc4jToken::IdentOther(text) => java_token_factory.create_ident_other(env, &text, &java_span_ex, line_break_ahead),
      Swc4jToken::JsxTagName(text) => java_token_factory.create_jsx_tag_name(env, &text, &java_span_ex, line_break_ahead),
      Swc4jToken::JsxTagText { raw, value } => java_token_factory.create_with_value(
        env,
        java_token_factory.method_create_jsx_tag_text,
        &raw,
        Some(&value),
        &java_span_ex,
        line_break_ahead,
      ),
      Swc4jToken::Keyword(token_type) => {
        java_token_factory.create_keyword(env, &token_type, &java_span_ex, line_break_ahead)
      }
      Swc4jToken::Null => java_token_factory.create_null(env, &java_span_ex, line_break_ahead),
      Swc4jToken::Num { raw, value } => {
        java_token_factory.create_number(env, &raw, value, &java_span_ex, line_break_ahead)
      }
      Swc4jToken::Regex { text, value, flags } => {
        java_token_factory.create_regex(env, &text, &value, &flags, &java_span_ex, line_break_ahead)
      }
      Swc4jToken::Shebang { text, value } => {
        java_token_factory.create_shebang(env, &text, &value, &java_span_ex, line_break_ahead)
      }
      Swc4jToken::Str { raw, value } => java_token_factory.create_with_value(
        env,
        java_token_factory.method_create_string,
        &raw,
        Some(&value),
        &java_span_ex,
        line_break_ahead,
      ),
      Swc4jToken::Template { raw, cooked } => java_token_factory.create_with_value(
        env,
        java_token_factory.method_create_template,
        &raw,
        cooked.as_ref(),
        &java_span_ex,
        line_break_ahead,
      ),
      Swc4jToken::True => java_token_factory.create_true(env, &java_span_ex, line_break_ahead),
      Swc4jToken::Unknown { text } => {
        eprintln!("Unknown {:?}", token_and_span.token);
        java_token_factory.create_unknown(env, &text, &java_span_ex, line_break_ahead)
      }
    }?;
    list_add(env, &list, &java_token)?;
    delete_local_ref!(env, java_token);
    delete_local_ref!(env, java_span_ex);
  }
  Ok(list)
}
