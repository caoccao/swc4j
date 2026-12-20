# Migrate from v2 to v3

swc4j v3.0.0 changes the group ID from `com.caoccao.javet` to `com.caoccao.swc4j`, replaces deno_ast with `swc_ext`, swc4j's own crate on top of swc, and upgrades swc. This document lists the steps to migrate from v2 and every change in behavior.

## Migration Steps

* Change the group ID of `swc4j` and of each platform artifact
* Replace `com.caoccao.javet.swc4j` with `com.caoccao.swc4j` and `com.caoccao.javet.sanitizer` with `com.caoccao.swc4j.sanitizer`, also in TypeScript imports that the bytecode compiler resolves, e.g. `import { TemplateStringsArray } from 'com.caoccao.swc4j.compiler.jdk17.ast.utils'`
* Replace `JavetSanitizer` with `Sanitizer` in class names
* Replace `COM_CAOCCAO_JAVET_SWC4J` with `COM_CAOCCAO_SWC4J` in the names of `ConstantJavaType` constants, e.g. `COM_CAOCCAO_SWC4J_EXCEPTIONS_JS_ERROR` and `LCOM_CAOCCAO_SWC4J_COMPILER_JDK17_AST_UTILS_TEMPLATE_STRINGS_ARRAY`
* Update configuration that names the packages or classes, e.g. ProGuard or R8 rules, GraalVM settings and `module-info.java`
* Compile the classes produced by the 2.x bytecode compiler again

## Group ID

* Changed the group ID from `com.caoccao.javet` to `com.caoccao.swc4j`
  * Changed the package `com.caoccao.javet.swc4j` to `com.caoccao.swc4j`
  * Changed the package `com.caoccao.javet.sanitizer` to `com.caoccao.swc4j.sanitizer`
  * Changed the module name `com.caoccao.javet.swc4j` to `com.caoccao.swc4j`
  * Renamed Javet Sanitizer to swc4j Sanitizer, and the `JavetSanitizer*` classes to `Sanitizer*`, e.g. `JavetSanitizerOptions` to `SanitizerOptions`

## swc

* Replaced deno_ast with `swc_ext`, swc4j's own crate on top of swc
  * Removed the 24 swc crates that only deno_ast needed, such as `swc_bundler` and the `swc_ecma_compat_*` crates
* Upgraded swc to the crates of swc_core v88.0.0, e.g. swc_ecma_parser v48.1.1 and swc_ecma_ast v31.0.1
  * The automatic JSX runtime removes an unused `React` import, as TypeScript does
  * JSX directives such as `/** @jsx h */` count before any top-level statement, not only the first one. With the classic runtime, the factory they name is used and its import is kept. With the automatic runtime, `@jsx` and `@jsxFrag` there now fail, as they already did before the first statement. With the precompile runtime, the import of the factory is kept, although the templates do not use it, as it already was before the first statement

## Token Capture

* Changed token capture to swc's current parser instead of `swc_ecma_lexer`, which is no longer maintained, so that `captureTokens` no longer changes the parse result
  * The syntax tree, the parse mode and the error messages are the same as without `captureTokens`, e.g. a script with top-level `await` is a module, but `await /x.y/g` in a script without other module syntax is a script that divides `await`
  * Some code that failed to parse now parses, e.g. `import defer` with import attributes, or `cl\u0061ss` as a property name, whose token is an identifier
  * Some code that parsed now fails, e.g. `yield` written with a Unicode escape in a generator
  * A numeric separator right after `0x`, `0o` or `0b` in a BigInt no longer crashes the parser
  * `<T,>` in `.tsx` files is no longer a JSX tag, a backslash before a non-ASCII character no longer garbles a string, large hexadecimal numbers have the right value, and a template with line terminators no longer marks the next token as after a line break
  * A shift or a comparison after a type, e.g. `n as number >> 1`, is one token, `>>`, `>>>` or `>=`, instead of `>` and the rest
  * The cooked value of a template has one line feed for a CRLF, not two
  * JSX text keeps a CRLF in its value
  * A Unicode escape in JSX text, e.g. `<p>\u0061</p>`, now fails, as it already did without `captureTokens`. This is a bug in swc

## Fixes

* Fixed JSX text tokens, whose `getText()` returned the decoded text and `getValue()` the source text
* Fixed BigInt tokens with a numeric separator or a binary, octal or hexadecimal prefix, e.g. `1_000n` or `0xFFn`, which threw `NumberFormatException`
* Fixed the start and end of spans after a character outside the Basic Multilingual Plane, e.g. an emoji, which counted it as one Java char instead of two, so that `code.substring(start, end)` returned the wrong text
* Plugins receive spans indexed against the source after removal of one leading BOM. Existing nodes retain their positions, comments and source mappings across edits. New nodes without source positions use dummy spans
* Fixed the token after an HTML-style comment (`<!--`, or `-->` at the start of a line) or a merge conflict marker, which swc reads with the comment
  * The raw text of a string, a number or a BigInt, the name of an identifier and the text of a template had the comment in them, with or without `captureTokens`. The BigInt failed in Java, the template became broken JavaScript, and the identifier was another name, e.g. `<!-- c\nget` instead of `get`
  * A regular expression, a tagged template and the part of a template after `}` failed to parse or had the comment as their text, e.g. `x = <!-- c\n/a/g`
  * With `captureTokens`, a block comment after it that starts with a slash, e.g. `/*/ a */`, ended at its first star, which broke the next token
* Fixed the line and the column of spans and of transform errors after a carriage return without a line feed, U+2028 and U+2029, which did not end a line
* String, cooked template and JSX text values preserve unpaired UTF-16 surrogates such as `'\ud800'` in tokens, ASTs and plugin round trips
* BigInt plugin edits keep the spelling, magnitude and sign consistent, including edits to zero. `setValue()` requires a nonnegative magnitude. Use a unary minus expression for a negative JavaScript value. Invalid numeric separators now produce a located parse error in every capture mode
* Sanitizer and bytecode compiler errors retain the original input. Their detailed messages account for one leading byte order mark when extracting source excerpts. If you apply a span to the original input yourself, add one to both indices when the input starts with a byte order mark. Use the indices directly with `Swc4jParseOutput.getSourceText()`
* Fixed syntax error messages
  * The last line of a code excerpt, after `...`, had the wrong number, because the lines that `...` stands for were not counted
  * A carriage return without a line feed, U+2028 and U+2029 did not end a line, so the line, the column and the excerpt were wrong
  * A tab in a code excerpt is shown as two spaces, as wide as the column counts it, so that the `~` is under the error
* Fixed `import x = A.B.C` in CommonJS output, which lost its last name
* Fixed TypeScript CommonJS modules
  * A declaration of types, e.g. `import type` or `export type`, is removed. Before `import x = require()` or `export =`, it kept them as they were, and after them, it failed
  * CommonJS output rejects ES value imports and exports that survive type stripping. A side-effect import becomes `require()`. Declaration files retain the 2.x parse-mode rule based on the first module declaration and emit no executable body
  * A declaration of types decides nothing, also `import type x = require()`, so the parse mode of a file whose only module declaration is that is `Module`. It was `Script`
  * An internal alias such as `import x = A.B` can still give a file the `Script` parse mode. On its own it leaves `.ts` and `.tsx` output in ES mode, so automatic JSX uses an ES import. Choose `Cjs` to load the JSX runtime with `require()`. A `.cts` file with a surviving ES export such as `export default x` needs an explicit `Esm` target
  * CommonJS output of a module whose module declarations are all types, e.g. `import type { T } from "m"`, is a script, so that the JSX runtime is required instead of imported
  * `export default interface` and a namespace with only types are types too, so they are removed instead of failing
  * With `importsNotUsedAsValues=Preserve`, an import reduced to side effects, such as `import { type T } from "m"`, becomes `require("m")`. A re-export such as `export { type U } from "n"` is removed. With `verbatimModuleSyntax`, both modules load. Declaration-level `import type` and `export type` are erased in either mode
  * `export =` of a name that is only a type, e.g. an interface or a name of `import type`, is removed, as in TypeScript. It read a name that does not exist at runtime
  * `module.exports` is assigned at the end, as in TypeScript, so that `export = value;` before `const value = 1;` works. Several `export =` fail
  * A top-level declaration that would capture a generated reference to `require`, `exports` or `module` fails. This includes a `var` in a block or loop. Top-level lexical declarations also conflict with all five Node wrapper parameters, including `__filename` and `__dirname`
  * CommonJS output rejects top-level `await`, `for await` and uses of `import.meta` with a source location. Dynamic `import()` and `await` in async functions still work
  * By default, `.ts` and `.tsx` use CommonJS for an external `import x = require()` or `export =` that remains after type-only assignments are removed. ES output, including the default for `.mts`, reports an error for assignments that survive import elision. An unused or solely type-referenced import assignment can therefore disappear without an error. A runtime use or `verbatimModuleSyntax` keeps the binding and triggers the ES diagnostic
  * `import x = require()`, aliases such as `import x = A.B`, and `export =` in a declaration file, such as `.d.ts`, produce no code, as the rest of the file does
* Fixed `varDeclImports`
  * The specifiers of types, e.g. `type T` in `import { type T } from "m"`, and `export type` re-exports were loaded at runtime. They are removed, as without `varDeclImports`
  * An import after the statements that used it was loaded after them. Imports and re-exports are loaded in their order before the other statements
  * `import defer` and `import source` lost their phase. They become `import.defer()` and `import.source()`
  * `import d, * as ns from "m"` imported the module twice
  * `export default class` without a name was removed with its static blocks and initializers. It is kept as a class expression, whose name is still `default`
  * `export default` of a name that is only a type, e.g. an interface, was kept as a read of the name. It is removed, as without `varDeclImports`
  * A name that the code uses only in types, e.g. `Foo` in `let x: Foo`, was loaded. It is not, as without `varDeclImports`. A name that the code does not use at all is still loaded, so that a REPL can use it later
  * A string after an import, e.g. `"use server"`, became a directive when the import was moved before it or removed. It stays an expression
  * The loads had no positions in the source map, and the comments before and after an import were dropped. The loads have the positions of their declarations, and the comments stay before and after them
* Fixed the precompile JSX transform
  * It crashed on a dynamic property with an expression as its value
  * It declared the templates after an `export default` that used them, and before directives such as `"use client"`
  * In a CommonJS script, it used the runtime functions and templates without declaring them. It now requires them, as the automatic runtime does
  * A component whose name starts with `_`, `$` or a non-ASCII letter, e.g. `<_Component/>`, became an HTML string. As in the JSX transform, only a name that starts with a lowercase ASCII letter is an HTML element, and `<this/>` is `this`
  * It dropped an element or a fragment as a property value without braces, e.g. `icon=<Icon/>`, spread children, e.g. `{...items}`, and the children of a void element, e.g. `<img>{run()}</img>`, with the code in them. It now keeps them, as the automatic runtime does
  * A string literal child, e.g. `{"&"}`, was escaped for HTML in the `children` of a component, and twice in a template with other children. It is escaped once, and only in templates
  * `key` and `ref` with a literal in braces, e.g. `key={"a"}`, became HTML attributes. They go to `jsxAttr()`, as with a quoted value
  * A boolean attribute with a literal value, e.g. `disabled={0}` or `disabled=""`, was present whatever the value was. It is present only if the value is truthy, as with a variable, and without a value, e.g. `disabled`
  * With several `key` attributes, only the last one was evaluated. Each one is evaluated, and the last one is the key. As in the automatic runtime, the key is evaluated after the other attributes and the children
  * An empty standalone fragment renders nothing. At a component boundary, each fragment, including an empty fragment, occupies one child slot and uses the runtime’s `Fragment`
  * A quoted `key`, `ref` or dynamic attribute was written as its JSX text, so that a backslash or a line break broke the code, and an entity such as `&amp;` was not decoded
  * A component without props got `null` as props, which React fails on. It gets `{}`, as in the automatic runtime
  * A key after a spread, e.g. `<C {...p} key="k"/>`, lost to the key in the spread. Such an element is created with `createElement()`, as in the automatic runtime. A key without a value fails, as in the automatic runtime
  * JSX line trimming preserves entity-encoded spaces and tabs as well as nonbreaking spaces. Template folding retains unpaired surrogate code units in expressions
  * Arrays go directly to the renderer, so interpolating a frozen or shared array preserves its contents and avoids escaping strings twice
  * The runtime handles form state, repeated props and boolean ARIA, data and enumerated attributes. Dynamic prop names are matched against the original JSX spelling, including names such as `xlink:href`
  * The children of a component keep their values, their types and their number, as in the automatic runtime, e.g. `<C>{1}{2}</C>` has `[1, 2]` instead of `"12"`. Only HTML elements become templates
  * The props of a runtime call keep their JSX names, e.g. `className` and `onClick`. HTML names, such as `class`, are only in templates
  * An element with a `children` attribute is created by the runtime, which renders it as the content. It became an HTML attribute
  * A number in a template is written as JavaScript writes it, e.g. `1e+30` and `0` for `-0`
  * A prop named `__proto__` is a prop. It set the prototype of the props
  * In a CommonJS script, a binding of `require` is renamed, so that the runtime is loaded with the global `require`, as in the automatic runtime
  * The calls had no positions in the source map. They have the positions of their JSX
