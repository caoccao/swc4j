/*
* Copyright (c) 2024-2027. caoccao.com Sam Cao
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

use std::ffi::CString;
use std::sync::OnceLock;

use anyhow::Result;
use jni::objects::{Global, JClass, JMethodID, JObject, JStaticMethodID, JString};
use jni::strings::{JNIStr, JNIString};
use swc_ext::swc::atoms::{wtf8::{Wtf8, Wtf8Buf}, Wtf8Atom};
use jni::signature::RuntimeMethodSignature;
use jni::Env;

macro_rules! call_as_boolean {
  ($env: ident, $obj: expr, $method: expr, $args: expr, $name: literal) => {
    match unsafe {
      $env.call_method_unchecked(
        $obj,
        $method,
        jni::signature::ReturnType::Primitive(jni::signature::Primitive::Boolean),
        $args,
      )
    } {
      Ok(java_object) => java_object
        .z()
        .map_err(|err| anyhow::anyhow!("Couldn't convert {} because {}", $name, err)),
      Err(err) => Err(anyhow::anyhow!("Couldn't call {} because {}", $name, err)),
    }
  };
}
pub(crate) use call_as_boolean;

macro_rules! call_as_construct {
  ($env: ident, $class: expr, $method: expr, $args: expr, $name: literal) => {
    unsafe { $env.new_object_unchecked($class, $method, $args) }
      .map_err(|err| anyhow::anyhow!("Couldn't construct {} because {}", $name, err))
  };
}
pub(crate) use call_as_construct;

macro_rules! call_as_double {
  ($env: ident, $obj: expr, $method: expr, $args: expr, $name: literal) => {
    match unsafe {
      $env.call_method_unchecked(
        $obj,
        $method,
        jni::signature::ReturnType::Primitive(jni::signature::Primitive::Double),
        $args,
      )
    } {
      Ok(java_object) => java_object
        .d()
        .map_err(|err| anyhow::anyhow!("Couldn't convert {} because {}", $name, err)),
      Err(err) => Err(anyhow::anyhow!("Couldn't call {} because {}", $name, err)),
    }
  };
}
pub(crate) use call_as_double;

macro_rules! call_as_int {
  ($env: ident, $obj: expr, $method: expr, $args: expr, $name: literal) => {
    match unsafe {
      $env.call_method_unchecked(
        $obj,
        $method,
        jni::signature::ReturnType::Primitive(jni::signature::Primitive::Int),
        $args,
      )
    } {
      Ok(java_object) => java_object
        .i()
        .map_err(|err| anyhow::anyhow!("Couldn't convert {} because {}", $name, err)),
      Err(err) => Err(anyhow::anyhow!("Couldn't call {} because {}", $name, err)),
    }
  };
}
pub(crate) use call_as_int;

macro_rules! call_as_object {
  ($env: ident, $obj: expr, $method: expr, $args: expr, $name: literal) => {
    match unsafe { $env.call_method_unchecked($obj, $method, jni::signature::ReturnType::Object, $args) } {
      Ok(java_object) => java_object
        .l()
        .map_err(|err| anyhow::anyhow!("Couldn't convert {} because {}", $name, err)),
      Err(err) => Err(anyhow::anyhow!("Couldn't call {} because {}", $name, err)),
    }
  };
}
pub(crate) use call_as_object;

#[allow(unused_macros)]
macro_rules! call_static_as_boolean {
  ($env: ident, $class: expr, $method: expr, $args: expr, $name: literal) => {
    match unsafe {
      $env.call_static_method_unchecked(
        $class,
        $method,
        jni::signature::ReturnType::Primitive(jni::signature::Primitive::Boolean),
        $args,
      )
    } {
      Ok(java_object) => java_object
        .z()
        .map_err(|err| anyhow::anyhow!("Couldn't convert {} because {}", $name, err)),
      Err(err) => Err(anyhow::anyhow!("Couldn't call {} because {}", $name, err)),
    }
  };
}
#[allow(unused_imports)]
pub(crate) use call_static_as_boolean;

#[allow(unused_macros)]
macro_rules! call_static_as_int {
  ($env: ident, $class: expr, $method: expr, $args: expr, $name: literal) => {
    match unsafe {
      $env.call_static_method_unchecked(
        $class,
        $method,
        jni::signature::ReturnType::Primitive(jni::signature::Primitive::Int),
        $args,
      )
    } {
      Ok(java_object) => java_object
        .i()
        .map_err(|err| anyhow::anyhow!("Couldn't convert {} because {}", $name, err)),
      Err(err) => Err(anyhow::anyhow!("Couldn't call {} because {}", $name, err)),
    }
  };
}
#[allow(unused_imports)]
pub(crate) use call_static_as_int;

macro_rules! call_static_as_object {
  ($env: ident, $class: expr, $method: expr, $args: expr, $name: literal) => {
    match unsafe { $env.call_static_method_unchecked($class, $method, jni::signature::ReturnType::Object, $args) } {
      Ok(java_object) => java_object
        .l()
        .map_err(|err| anyhow::anyhow!("Couldn't convert {} because {}", $name, err)),
      Err(err) => Err(anyhow::anyhow!("Couldn't call {} because {}", $name, err)),
    }
  };
}
pub(crate) use call_static_as_object;

macro_rules! delete_local_optional_ref {
  ($env: expr, $name: expr) => {
    $name.map(|j| $env.delete_local_ref(j));
  };
}
pub(crate) use delete_local_optional_ref;

macro_rules! delete_local_ref {
  ($env: expr, $name: expr) => {
    $env.delete_local_ref($name);
  };
}
pub(crate) use delete_local_ref;

macro_rules! jstring_to_optional_string {
  ($env: ident, $s: expr) => {
    if $s.is_null() {
      Ok(None)
    } else {
      unsafe {
        let jstring = JString::from_raw(&*$env, $s);
        match jstring.try_to_string(&*$env) {
          Ok(s) => Ok(Some(s)),
          Err(err) => Err(anyhow::Error::msg(err)),
        }
      }
    }
  };
}
pub(crate) use jstring_to_optional_string;

macro_rules! jstring_to_string {
  ($env: ident, $s: expr) => {
    match jstring_to_optional_string!($env, $s)? {
      Some(s) => Ok(s),
      None => Ok("".to_owned()),
    }
  };
}
pub(crate) use jstring_to_string;

macro_rules! optional_string_to_jstring {
  ($env: ident, $s: expr) => {
    match $s {
      Some(s) => string_to_jstring!($env, s),
      None => Default::default(),
    }
  };
}
pub(crate) use optional_string_to_jstring;

/// Reads the UTF-16 units directly, including unpaired surrogates.
pub fn jstring_to_wtf8(env: &Env<'_>, value: &JObject<'_>) -> Result<Wtf8Atom> {
  anyhow::ensure!(!value.is_null(), "Expected a Java string");
  let value = env.as_cast::<JString>(value)?;
  Ok(Wtf8Atom::new(Wtf8Buf::from_ill_formed_utf16(&jstring_to_utf16_code_units(env, &value)?)))
}

/// Reject ill-formed source before SWC assigns offsets. Unlike decoded
/// literal values, the source must have a lossless UTF-8 representation.
pub fn jstring_to_source_code(env: &Env<'_>, value: &JString<'_>) -> Result<String> {
  if value.is_null() {
    return Ok(String::new());
  }
  let units = jstring_to_utf16_code_units(env, value)?;
  String::from_utf16(&units).map_err(|_| {
    let offset: usize = char::decode_utf16(units.iter().copied())
      .map_while(Result::ok)
      .map(char::len_utf16)
      .sum();
    anyhow::anyhow!("Unpaired surrogate in source at UTF-16 offset {offset}")
  })
}

fn jstring_to_utf16_code_units(env: &Env<'_>, value: &JString<'_>) -> Result<Vec<u16>> {
  let raw = env.get_raw();
  // Safety: the reference is a non-null java.lang.String. Its length
  // is immutable and the buffer covers exactly that many UTF-16 units.
  let units = unsafe {
    let jni = &(**raw).v1_2;
    let len = (jni.GetStringLength)(raw, value.as_raw());
    let mut units = vec![0; len as usize];
    (jni.GetStringRegion)(raw, value.as_raw(), 0, len, units.as_mut_ptr());
    units
  };
  anyhow::ensure!(!env.exception_check(), "Could not read Java string");
  Ok(units)
}

/// A Java string with the UTF-16 code units of a WTF-8 text, which may have
/// unpaired surrogates, e.g. the value of the JavaScript string `'\ud800'`.
/// A Rust string cannot hold them, but a Java string can.
pub fn wtf8_to_jstring<'local>(env: &mut Env<'local>, text: &Wtf8) -> Result<JString<'local>> {
  // Modified UTF-8 encodes each UTF-16 code unit on its own, and NUL with two
  // bytes, so that there is no NUL in the text.
  let mut bytes = Vec::with_capacity(text.len() + 1);
  for unit in text.to_ill_formed_utf16() {
    match unit {
      0x01..=0x7F => bytes.push(unit as u8),
      0x00 | 0x80..=0x7FF => bytes.extend([0xC0 | (unit >> 6) as u8, 0x80 | (unit & 0x3F) as u8]),
      _ => bytes.extend([
        0xE0 | (unit >> 12) as u8,
        0x80 | ((unit >> 6) & 0x3F) as u8,
        0x80 | (unit & 0x3F) as u8,
      ]),
    }
  }
  let text = CString::new(bytes)?;
  // Safety: the bytes are modified UTF-8.
  let text = unsafe { JNIStr::from_cstr_unchecked(&text) };
  Ok(JString::from_jni_str(env, text)?)
}

macro_rules! string_to_jstring {
  ($env: ident, $s: expr) => {
    match $env.new_string($s) {
      Ok(s) => s,
      Err(_) => Default::default(),
    }
  };
}
pub(crate) use string_to_jstring;

macro_rules! boolean_to_jvalue {
  ($object: expr) => {
    jni::sys::jvalue { z: $object }
  };
}
pub(crate) use boolean_to_jvalue;

#[allow(unused_macros)]
macro_rules! byte_to_jvalue {
  ($object: expr) => {
    jni::sys::jvalue { b: $object as i8 }
  };
}
#[allow(unused_imports)]
pub(crate) use byte_to_jvalue;

#[allow(unused_macros)]
macro_rules! char_to_jvalue {
  ($object: expr) => {
    jni::sys::jvalue { c: $object as char }
  };
}
#[allow(unused_imports)]
pub(crate) use char_to_jvalue;

macro_rules! double_to_jvalue {
  ($object: expr) => {
    jni::sys::jvalue { d: $object as f64 }
  };
}
pub(crate) use double_to_jvalue;

#[allow(unused_macros)]
macro_rules! float_to_jvalue {
  ($object: expr) => {
    jni::sys::jvalue { f: $object as f32 }
  };
}
#[allow(unused_imports)]
pub(crate) use float_to_jvalue;

macro_rules! int_to_jvalue {
  ($object: expr) => {
    jni::sys::jvalue { i: $object as i32 }
  };
}
pub(crate) use int_to_jvalue;

#[allow(unused_macros)]
macro_rules! long_to_jvalue {
  ($object: expr) => {
    jni::sys::jvalue { j: $object as i64 }
  };
}
#[allow(unused_imports)]
pub(crate) use long_to_jvalue;

macro_rules! object_to_jvalue {
  ($object: expr) => {
    jni::sys::jvalue { l: $object.as_raw() }
  };
}
pub(crate) use object_to_jvalue;

macro_rules! optional_object_to_jvalue {
  ($object: expr) => {
    jni::sys::jvalue {
      l: match $object {
        Some(o) => o.as_raw(),
        None => null_mut(),
      },
    }
  };
}
pub(crate) use optional_object_to_jvalue;

#[allow(unused_macros)]
macro_rules! short_to_jvalue {
  ($object: expr) => {
    jni::sys::jvalue { s: $object as i16 }
  };
}
#[allow(unused_imports)]
pub(crate) use short_to_jvalue;

pub trait FromJava<'local> {
  fn from_java(env: &mut Env<'local>, obj: &JObject<'_>) -> Result<Box<Self>>;
}

pub trait ToJava {
  fn to_java<'local, 'a>(&self, env: &mut Env<'local>) -> Result<JObject<'a>>
  where
    'local: 'a;
}

pub struct JavaArrayList {
  #[allow(dead_code)]
  class: Global<JClass<'static>>,
  method_construct: JMethodID,
  method_add: JMethodID,
  method_get: JMethodID,
  method_size: JMethodID,
}

impl JavaArrayList {
  pub fn new<'local>(env: &mut Env<'local>) -> Self {
    let class = env
      .find_class(JNIString::from("java/util/ArrayList"))
      .expect("Couldn't find class ArrayList");
    let class = env.new_global_ref(class).expect("Couldn't globalize class ArrayList");
    let method_construct = env
      .get_method_id(&class, JNIString::from("<init>"), RuntimeMethodSignature::from_str("(I)V").unwrap().method_signature())
      .expect("Couldn't find method ArrayList::new");
    let method_add = env
      .get_method_id(&class, JNIString::from("add"), RuntimeMethodSignature::from_str("(Ljava/lang/Object;)Z").unwrap().method_signature())
      .expect("Couldn't find method ArrayList.add");
    let method_get = env
      .get_method_id(&class, JNIString::from("get"), RuntimeMethodSignature::from_str("(I)Ljava/lang/Object;").unwrap().method_signature())
      .expect("Couldn't find method ArrayList.get");
    let method_size = env
      .get_method_id(&class, JNIString::from("size"), RuntimeMethodSignature::from_str("()I").unwrap().method_signature())
      .expect("Couldn't find method ArrayList.size");
    JavaArrayList {
      class,
      method_construct,
      method_add,
      method_get,
      method_size,
    }
  }

  pub fn construct<'local, 'a>(&self, env: &mut Env<'local>, initial_capacity: usize) -> Result<JObject<'a>>
  where
    'local: 'a,
  {
    let initial_capacity = int_to_jvalue!(initial_capacity);
    call_as_construct!(
      env,
      &self.class,
      self.method_construct,
      &[initial_capacity],
      "ArrayList"
    )
  }

  pub fn add<'local>(&self, env: &mut Env<'local>, obj: &JObject<'_>, element: &JObject<'_>) -> Result<bool> {
    let element = object_to_jvalue!(element);
    call_as_boolean!(env, obj, &self.method_add, &[element], "add()")
  }

  pub fn get<'local, 'a>(&self, env: &mut Env<'local>, obj: &JObject<'_>, index: usize) -> Result<JObject<'a>>
  where
    'local: 'a,
  {
    let index = int_to_jvalue!(index);
    call_as_object!(env, obj, &self.method_get, &[index], "get()")
  }

  pub fn size<'local>(&self, env: &mut Env<'local>, obj: &JObject<'_>) -> Result<usize> {
    call_as_int!(env, obj, &self.method_size, &[], "size()").map(|size| size as usize)
  }
}

pub struct JavaHashMap {
  #[allow(dead_code)]
  class: Global<JClass<'static>>,
  method_construct: JMethodID,
  method_put: JMethodID,
}

impl JavaHashMap {
  pub fn new<'local>(env: &mut Env<'local>) -> Self {
    let class = env
      .find_class(JNIString::from("java/util/HashMap"))
      .expect("Couldn't find class HashMap");
    let class = env.new_global_ref(class).expect("Couldn't globalize class HashMap");
    let method_construct = env
      .get_method_id(&class, JNIString::from("<init>"), RuntimeMethodSignature::from_str("(I)V").unwrap().method_signature())
      .expect("Couldn't find method HashMap::new");
    let method_put = env
      .get_method_id(
        &class,
        JNIString::from("put"),
        RuntimeMethodSignature::from_str("(Ljava/lang/Object;Ljava/lang/Object;)Ljava/lang/Object;").unwrap().method_signature(),
      )
      .expect("Couldn't find method HashMap.put");
    JavaHashMap {
      class,
      method_construct,
      method_put,
    }
  }

  pub fn construct<'local, 'a>(&self, env: &mut Env<'local>, initial_capacity: usize) -> Result<JObject<'a>>
  where
    'local: 'a,
  {
    let initial_capacity = int_to_jvalue!(initial_capacity);
    call_as_construct!(env, &self.class, self.method_construct, &[initial_capacity], "HashMap")
  }

  pub fn put<'local, 'a>(
    &self,
    env: &mut Env<'local>,
    obj: &JObject<'_>,
    key: &JObject<'_>,
    value: &JObject<'_>,
  ) -> Result<JObject<'a>>
  where
    'local: 'a,
  {
    let key = object_to_jvalue!(key);
    let value = object_to_jvalue!(value);
    call_as_object!(env, obj, &self.method_put, &[key, value], "put()")
  }
}

pub struct JavaInteger {
  #[allow(dead_code)]
  class: Global<JClass<'static>>,
  method_value_of: JStaticMethodID,
}

impl JavaInteger {
  pub fn new<'local>(env: &mut Env<'local>) -> Self {
    let class = env
      .find_class(JNIString::from("java/lang/Integer"))
      .expect("Couldn't find class Integer");
    let class = env.new_global_ref(class).expect("Couldn't globalize class Integer");
    let method_value_of = env
      .get_static_method_id(&class, JNIString::from("valueOf"), RuntimeMethodSignature::from_str("(I)Ljava/lang/Integer;").unwrap().method_signature())
      .expect("Couldn't find method Integer.valueOf");
    JavaInteger { class, method_value_of }
  }

  pub fn value_of<'local, 'a>(&self, env: &mut Env<'local>, i: i32) -> Result<JObject<'a>>
  where
    'local: 'a,
  {
    let i = int_to_jvalue!(i);
    call_static_as_object!(env, &self.class, &self.method_value_of, &[i], "valueOf()")
  }
}

pub struct JavaOptional {
  #[allow(dead_code)]
  class: Global<JClass<'static>>,
  method_get: JMethodID,
  method_is_present: JMethodID,
}

impl JavaOptional {
  pub fn new<'local>(env: &mut Env<'local>) -> Self {
    let class = if let Ok(class) = env.find_class(JNIString::from("java/util/Optional")) {
      class
    } else {
      env
        .find_class(JNIString::from("j$/util/Optional"))
        .expect("Couldn't find class Optional")
    };
    let class = env.new_global_ref(class).expect("Couldn't globalize class Optional");
    let method_get = env
      .get_method_id(&class, JNIString::from("get"), RuntimeMethodSignature::from_str("()Ljava/lang/Object;").unwrap().method_signature())
      .expect("Couldn't find method Optional.get");
    let method_is_empty = env
      .get_method_id(&class, JNIString::from("isPresent"), RuntimeMethodSignature::from_str("()Z").unwrap().method_signature())
      .expect("Couldn't find method Optional.isPresent");
    JavaOptional {
      class,
      method_get,
      method_is_present: method_is_empty,
    }
  }

  pub fn get<'local, 'a>(&self, env: &mut Env<'local>, obj: &JObject<'_>) -> Result<JObject<'a>>
  where
    'local: 'a,
  {
    call_as_object!(env, obj, &self.method_get, &[], "get()")
  }

  pub fn is_present<'local>(&self, env: &mut Env<'local>, obj: &JObject<'_>) -> Result<bool> {
    call_as_boolean!(env, obj, &self.method_is_present, &[], "isPresent()")
  }
}

struct JavaURL {
  #[allow(dead_code)]
  class: Global<JClass<'static>>,
  method_to_string: JMethodID,
}

impl JavaURL {
  pub fn new<'local>(env: &mut Env<'local>) -> Self {
    let class = env.find_class(JNIString::from("java/net/URL")).expect("Couldn't find class URL");
    let class = env.new_global_ref(class).expect("Couldn't globalize class URL");
    let method_to_string = env
      .get_method_id(&class, JNIString::from("toString"), RuntimeMethodSignature::from_str("()Ljava/lang/String;").unwrap().method_signature())
      .expect("Couldn't find method URL.toString");
    JavaURL {
      class,
      method_to_string,
    }
  }

  pub fn to_string<'local>(&self, env: &mut Env<'local>, obj: &JObject<'_>) -> Result<String> {
    let url_string = call_as_object!(env, obj, &self.method_to_string, &[], "toString()")?;
    jstring_to_string!(env, *url_string)
  }
}

static JAVA_ARRAY_LIST: OnceLock<JavaArrayList> = OnceLock::new();
static JAVA_HASH_MAP: OnceLock<JavaHashMap> = OnceLock::new();
static JAVA_INTEGER: OnceLock<JavaInteger> = OnceLock::new();
static JAVA_OPTIONAL: OnceLock<JavaOptional> = OnceLock::new();
static JAVA_URL: OnceLock<JavaURL> = OnceLock::new();

pub fn init<'local>(env: &mut Env<'local>) {
  log::debug!("init()");
  unsafe {
    JAVA_ARRAY_LIST.set(JavaArrayList::new(env)).unwrap_unchecked();
    JAVA_HASH_MAP.set(JavaHashMap::new(env)).unwrap_unchecked();
    JAVA_INTEGER.set(JavaInteger::new(env)).unwrap_unchecked();
    JAVA_OPTIONAL.set(JavaOptional::new(env)).unwrap_unchecked();
    JAVA_URL.set(JavaURL::new(env)).unwrap_unchecked();
  }
}

pub fn integer_value_of<'local, 'a>(env: &mut Env<'local>, i: i32) -> Result<JObject<'a>>
where
  'local: 'a,
{
  JAVA_INTEGER.get().unwrap().value_of(env, i)
}

pub fn list_add<'local>(env: &mut Env<'local>, obj: &JObject<'_>, element: &JObject<'_>) -> Result<bool> {
  JAVA_ARRAY_LIST.get().unwrap().add(env, obj, element)
}

pub fn list_get<'local, 'a>(env: &mut Env<'local>, obj: &JObject<'_>, index: usize) -> Result<JObject<'a>>
where
  'local: 'a,
{
  JAVA_ARRAY_LIST.get().unwrap().get(env, obj, index)
}

pub fn list_new<'local, 'a>(env: &mut Env<'local>, initial_capacity: usize) -> Result<JObject<'a>>
where
  'local: 'a,
{
  JAVA_ARRAY_LIST.get().unwrap().construct(env, initial_capacity)
}

pub fn list_size<'local>(env: &mut Env<'local>, obj: &JObject<'_>) -> Result<usize> {
  JAVA_ARRAY_LIST.get().unwrap().size(env, obj)
}

pub fn map_new<'local, 'a>(env: &mut Env<'local>, initial_capacity: usize) -> Result<JObject<'a>>
where
  'local: 'a,
{
  JAVA_HASH_MAP.get().unwrap().construct(env, initial_capacity)
}

pub fn map_put<'local, 'a>(
  env: &mut Env<'local>,
  obj: &JObject<'_>,
  key: &JObject<'_>,
  value: &JObject<'_>,
) -> Result<JObject<'a>>
where
  'local: 'a,
{
  JAVA_HASH_MAP.get().unwrap().put(env, obj, key, value)
}

pub fn url_to_string<'local>(env: &mut Env<'local>, obj: &JObject<'_>) -> Result<String> {
  JAVA_URL.get().unwrap().to_string(env, obj)
}

pub fn optional_get<'local, 'a>(env: &mut Env<'local>, obj: &JObject<'_>) -> Result<JObject<'a>>
where
  'local: 'a,
{
  JAVA_OPTIONAL.get().unwrap().get(env, obj)
}

pub fn optional_is_present<'local>(env: &mut Env<'local>, obj: &JObject<'_>) -> Result<bool> {
  JAVA_OPTIONAL.get().unwrap().is_present(env, obj)
}
