# Release Notes

## 3.0.0

* Changed the group ID from `com.caoccao.javet` to `com.caoccao.swc4j`
* Replaced deno_ast with `swc_ext`, swc4j's own crate on top of swc
* Upgraded swc to the crates of swc_core v88.0.0, e.g. swc_ecma_parser v48.1.1 and swc_ecma_ast v31.0.1
* Upgraded ES decorators to the current version of the proposal, as in TypeScript 5
* Changed legacy decorators and their metadata to the behavior of TypeScript 5
* Renamed Javet Sanitizer to swc4j Sanitizer, and the `JavetSanitizer*` classes to `Sanitizer*`
* Fixed bugs in token values, spans, the syntax tree after HTML-style comments, error messages, plugins, the sanitizer, TypeScript CommonJS output, `varDeclImports`, the precompile JSX transform and the code generation of the bytecode compiler
* Extended the bytecode compiler with accessors, module variables, typed objects, lists and maps, type arguments, type guards, function references, object literals for interfaces and the JavaScript semantics of text, errors, bit operators and regular expressions
* See [Migrate from v2 to v3](migration/migrate_from_v2_to_v3.md) for the migration steps and all changes

## 2.4.0

* Upgraded deno_ast to v0.54.0
* Added `Swc4jAstFunctionBody` as the body of `Swc4jAstFunction`, `Swc4jAstConstructor` and `Swc4jAstArrowExpr`
* Added `Swc4jAstTsThisParam` and `thisParam` to `Swc4jAstFunction` for the TypeScript `this` parameter, which is no longer in `params`
* Added `bodyCtxt` to `Swc4jAstSwitchStmt`
* Added `visitFunctionBody()` and `visitTsThisParam()` to `ISwc4jAstVisitor`
* Changed `ISwc4jAstBlockStmtOrExpr` to `ISwc4jAstArrowFunctionBody`
* Changed `Swc4jAstGetterProp` and `Swc4jAstSetterProp` to hold a `Swc4jAstFunction`
* Changed minified `NaN`, `Infinity` and `-Infinity` number literals to `0/0`, `1/0` and `-1/0`
* Changed top-level `await` in a script to be a syntax error

## 2.3.0

* Fixed bytecode compiler errors
  * Fixed the source code being out of scope so that errors carry the line, column and source line
  * Stopped wrapping compiler errors in `Failed to generate method: <name>`
  * Reported unresolved identifiers and enum member name collisions at compile time
  * Reported array methods on unsupported element types at compile time
* Fixed bytecode compiler code generation
  * Fixed `max_stack` being hard coded to 10
  * Fixed the stack map frames of shift, `dup_x*` and `long`/`double` argument instructions
  * Fixed local variable indexes above 255 by emitting the `wide` form
  * Fixed the exception handler range so that a `finally` that throws runs once
  * Fixed the boxing of ternary branches of mixed types
  * Fixed `++` and `--` on a variable captured by a lambda
  * Fixed `++` and `--` on a list element of a non `Integer` type
  * Fixed list and map element assignment to evaluate to the assigned value
  * Fixed calls to a TypeScript interface method to use `invokeinterface`
* Fixed bytecode compiler type resolution
  * Fixed constructors and methods of TypeScript classes being linked with the raw argument types
  * Fixed enum member access
  * Fixed return type inference to consider returns in loops, switches and try statements
  * Fixed integer literals outside the `int` range to be inferred as `long`
  * Fixed `Boolean` arguments not matching `boolean` parameters
  * Fixed destructuring parameter defaults and the element index that follows them
  * Fixed labeled blocks and labels that leaked to the next loop
  * Fixed tagged templates with a rest parameter or a wrapper return type
  * Fixed classes visible only through the configured parent class loader not being importable
* Fixed bytecode compiler JavaScript semantics
  * Fixed `split()` dropping trailing empty strings
  * Fixed `join()` rendering `null` as `"null"`
  * Fixed `sort()` and `toSorted()` on an array to compare elements as strings
  * Fixed numeric object literal keys being truncated to integers
  * Fixed `JSON.stringify()` of a Java array, a `Map` or a `Collection`
* Fixed `ByteCodeRunner.getDefaultClass()` ignoring the package prefix
* Fixed `ByteArrayClassLoader` to delegate to its parent and to be parallel capable
* Fixed native thread panic when throwing Java core exceptions via JNI
* Fixed panic in `ExprOrSpread` when spread operator has trailing whitespace

## 2.2.0

* Upgraded deno_ast to v0.53.3
* Upgraded rust toolchain to v1.97.1

## 2.1.0

* Upgraded deno_ast to v0.53.1
* Upgraded rust toolchain to v1.94.0
* Added bytecode compiler
* Added `Markdown` to `Swc4jMediaType`
* Changed `JSXAttrValue::Lit` to `JSXAttrValue::Str`

## 2.0.0

* Upgraded JDK to v17
* Upgraded Android NDK to r29
* Added `ISwc4jLibLoadingListener`
* Added `getLibLoadingListener()`, `setLibLoadingListener()` to `Swc4jLibLoader`

## 1.8.0

* Upgraded deno_ast to v0.51.0
* Supported new media types: Jsonc and Json5

## 1.7.1

* Upgraded deno_ast to v0.50.3
* Upgraded Rust edition to 2024

## 1.7.0

* Upgraded deno_ast to v0.50.0
* Upgraded rust toolchain to v1.89.0
* Refactored `Swc4jTranspileOptions`
  * Added `Swc4jDecoratorsTranspileOption decorators`
  * Added `Swc4jJsxRuntimeOption jsx`
  * Removed `boolean emitMetadata`
  * Removed `boolean jsxAutomatic`
  * Removed `boolean jsxDevelopment`
  * Removed `String jsxFactory`
  * Removed `String jsxFragmentFactory`
  * Removed `String jsxImportSource`
  * Removed `boolean precomileJsx`
  * Removed `List<String> precomileJsxDynamicProps`
  * Removed `List<String> precomileJsxSkipElements`
  * Removed `boolean transformJsx`
  * Removed `boolean useDecoratorsProposal`
  * Removed `boolean useTsDecorators`
* Added `Swc4jDecoratorsTranspileOption`
  * Added `Swc4jDecoratorsTranspileOptionEcma`
  * Added `Swc4jDecoratorsTranspileOptionLegacyTypeScript`
  * Added `Swc4jDecoratorsTranspileOptionNone`
* Added `Swc4jJsxRuntimeOption`
  * Added `Swc4jJsxRuntimeOptionAutomatic`
  * Added `Swc4jJsxRuntimeOptionClassic`
  * Added `Swc4jJsxRuntimeOptionPrecompile`

## 1.6.0

* Upgraded deno_ast to v0.47.0
* Upgraded Android NDK to r27c
* Supported 16K page size for Android
* Changed library packaging process.

## 1.5.0

* Upgraded deno_ast to v0.46.6

## 1.4.0

* Upgraded deno_ast to v0.46.2
* Upgraded rust toolchain to v1.85.1
* Replaced mutable static with `OnceLock`

## 1.3.0

* Upgraded deno_ast to v0.44.0
* Upgraded rust toolchain to v1.82.0
* Added `find()` to `ISwc4jAst`
* Added `getMinusCount()` to `Swc4jAstNumber`
* Added `getBangCount()`, `getLogicalOperatorCount()`, `getParentBinExpr()` to `Swc4jAstBinExpr`
* Added `getOppositeOperator()`, `isLogicalOperator()`, `isLogicalCompareOperator()`, `isLogicalConditionOperator()` to `Swc4jAstBinaryOp`

## 1.2.0

* Upgraded deno_ast to v0.43.3
* Removed `TsBuildInfo` from `Swc4jMediaType`
* Added `Css` to `Swc4jMediaType`
* Added `verbatimModuleSyntax` to `Swc4jTranspileOptions`
* Added `Swc4jModuleKind` to `Swc4jTranspileOptions`

## 1.1.0

* Upgraded deno_ast to v0.42.2
* Upgraded rust toolchain to v1.81.0

## 1.0.0

* Upgraded deno_ast to v0.42.0
* Revised internal error handling by relaying exception in `parse()`, `transform()`, `transpile()`
* Enhanced logging in rust lib
* Supported Android

## 0.11.0

* Upgraded deno_ast to v0.41.1
* Revised internal error handling
* Added `IdentName`

## 0.10.0

* Upgraded deno_ast to v0.40.0
* Upgraded rust toolchain to v1.79.0
* Replaced `debug_print` with `log`
* Fixed extra line separators in JsxText

## 0.9.0

* Upgraded deno_ast to v0.39.0
* Added `create()` to AST types

## 0.8.0

* Added `replaceNode()` to `ISwc4jAst`
* Added coercion to primitive AST types
* Added experimental JsFuck decoder
* Added plugin ES2015 transform spread

## 0.7.0

* Upgraded deno_ast to v0.38.1
* Added Sanitizer
  * Added anonymous function checker
  * Added module checker
  * Added module function checker
  * Added single statement checker
  * Added statement list checker
* Fix span for BindingIdent

## 0.6.0

* Supported plugins

## 0.5.0

* Supported `transform()`
* Supported Windows arm64 and Linux arm64

## 0.4.0

* Upgraded deno_ast to v0.37.0
* Updated specifier from String to URL
* Supported comments.

## 0.3.0

* Upgraded deno_ast to v0.36.1
* Fixed null pointer exception in AstNewExpr

## 0.2.0

* Fully supported `parse()` with AST, tokens available
* Fully supported `transpile()` with AST, tokens available

## 0.1.0

* Partially supported `transpile()` with JS, TS, JSX, TSX, etc.
