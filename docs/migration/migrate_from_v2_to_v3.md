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
  * An identifier right after an HTML-style comment (`<!--`) has the comment in its name, as it already had without `captureTokens`. This is a bug in swc

## Fixes

* Fixed JSX text tokens, whose `getText()` returned the decoded text and `getValue()` the source text
* Fixed BigInt tokens with a numeric separator or a binary, octal or hexadecimal prefix, e.g. `1_000n` or `0xFFn`, which threw `NumberFormatException`
* Fixed the start and end of spans after a character outside the Basic Multilingual Plane, e.g. an emoji, which counted it as one Java char instead of two, so that `code.substring(start, end)` returned the wrong text
* Fixed the spans that plugins receive for a file that starts with a byte order mark, which did not match the spans of the output
* Fixed syntax error messages
  * The last line of a code excerpt, after `...`, had the wrong number, because the lines that `...` stands for were not counted
  * A carriage return without a line feed, U+2028 and U+2029 did not end a line, so the line, the column and the excerpt were wrong
* Fixed `import x = A.B.C` in CommonJS output, which lost its last name
* Fixed TypeScript CommonJS modules
  * A declaration of types, e.g. `import type` or `export type`, is removed. Before `import x = require()` or `export =`, it kept them as they were, and after them, it failed
  * An ES import or export fails before `import x = require()` or `export =` as well, as it did after them, and the parse mode is `Script` either way. Declaration files, such as `.d.ts`, have only types and keep the behavior of 2.x
  * A top-level declaration of `require`, `exports` or `module` that the output refers to fails, as in TypeScript. It captured the references of the output, e.g. `module.exports = value` wrote to a local `module`
* Fixed `varDeclImports`
  * The specifiers of types, e.g. `type T` in `import { type T } from "m"`, and `export type` re-exports were loaded at runtime. They are removed, as without `varDeclImports`
  * An import after the statements that used it was loaded after them. Imports and re-exports are loaded in their order before the other statements
  * `import defer` and `import source` lost their phase. They become `import.defer()` and `import.source()`
  * `import d, * as ns from "m"` imported the module twice
  * `export default class` without a name was removed with its static blocks and initializers. It is kept as a class expression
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
  * A nested fragment that is empty or has only comments, e.g. `<><></></>`, was left to the classic runtime, which needs `React`. It is `null`, as an empty fragment is
