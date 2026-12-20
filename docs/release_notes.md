# Release Notes

## 3.0.0

* Changed the group ID from `com.caoccao.javet` to `com.caoccao.swc4j`
  * Changed the package `com.caoccao.javet.swc4j` to `com.caoccao.swc4j`
  * Changed the package `com.caoccao.javet.sanitizer` to `com.caoccao.swc4j.sanitizer`
  * Changed the module name `com.caoccao.javet.swc4j` to `com.caoccao.swc4j`
  * Renamed Javet Sanitizer to swc4j Sanitizer, and the `JavetSanitizer*` classes to `Sanitizer*`, e.g. `JavetSanitizerOptions` to `SanitizerOptions`
* Replaced deno_ast with `swc_ext`, swc4j's own crate on top of swc
  * Removed the 24 swc crates that only deno_ast needed, such as `swc_bundler` and the `swc_ecma_compat_*` crates
* Upgraded swc to the crates of swc_core v88.0.0, e.g. swc_ecma_parser v48.1.1 and swc_ecma_ast v31.0.1
  * The automatic JSX runtime removes an unused `React` import, as TypeScript does
  * JSX directives such as `/** @jsx h */` count before any top-level statement, not only the first one. With the classic runtime, the factory they name is used and its import is kept. With the automatic runtime, `@jsx` and `@jsxFrag` there now fail, as they already did before the first statement
* Changed token capture to swc's current parser instead of `swc_ecma_lexer`, which is no longer maintained, so that `captureTokens` no longer changes the parse result
  * The syntax tree, the parse mode and the error messages are the same as without `captureTokens`, e.g. a script with top-level `await` is a module
  * Some code that failed to parse now parses, e.g. `import defer` with import attributes, or `cl\u0061ss` as a property name, whose token is an identifier
  * Some code that parsed now fails, e.g. `yield` written with a Unicode escape in a generator
  * A numeric separator right after `0x`, `0o` or `0b` in a BigInt no longer crashes the parser
  * `<T,>` in `.tsx` files is no longer a JSX tag, a backslash before a non-ASCII character no longer garbles a string, large hexadecimal numbers have the right value, and a template with line terminators no longer marks the next token as after a line break
  * An identifier right after an HTML-style comment (`<!--`) has the comment in its name, as it already had without `captureTokens`. This is a bug in swc
* Fixed `import x = A.B.C` in CommonJS output, which lost its last name
* Fixed the precompile JSX transform, which crashed on a dynamic property with an expression as its value
* Migration from 2.x
  * Change the group ID of `swc4j` and of each platform artifact
  * Replace `com.caoccao.javet.swc4j` with `com.caoccao.swc4j` and `com.caoccao.javet.sanitizer` with `com.caoccao.swc4j.sanitizer`
  * Replace `JavetSanitizer` with `Sanitizer` in class names
  * Update configuration that names the packages or classes, e.g. ProGuard or R8 rules, GraalVM settings and `module-info.java`
  * Compile the classes produced by the 2.x bytecode compiler again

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
