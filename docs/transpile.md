# Transpile

`transpile()` transpiles the code from various languages into JavaScript.

## Features

* Custom JSX factory
* Custom JSX fragment factory
* Emit metadata
* Generate the source map
* Inline source code in the source map
* Keep the comments
* Precompile JSX
* Update the AST via plugins on-the-fly

## Options

The following options are shared with [Parse](parse.md).

* Media Type
* Parse Mode
* Plugin Host
* Specifier

The following options are shared with [Transform](transform.md).

* Inline Sources
* Keep Comments
* Source Map

### Decorators

Kind of decorators to use. Defaults to `None`. The values are as follows:

* None
* Ecma
* LegacyTypeScript
  * Emit Metadata - It determines when emit a legacy decorator, whether also emit experimental decorator meta data. Defaults to `false`.

### Imports Not Used As Values

What to do with import statements that only import types i.e. whether to remove them (`Remove`), keep them as side-effect imports (`Preserve`) or error (`Error`). Defaults to `Remove`. TypeScript reports the error of `Error` while it checks types. swc4j does not check types, so `Error` removes the imports as `Remove` does, and reports no error. The values are as follows:

* Remove
* Preserve
* Error

### JSX

Options for transforming JSX. Defaults to `null`. The values are as follows:

* Automatic
  * Development - If JSX is automatic, if it is in development mode, meaning that it should import `jsx-dev-runtime` and transform JSX using `jsxDEV` import from the JSX import source as well as provide additional debug information to the JSX factory.
  * Import Source - The string module specifier to implicitly import JSX factories from when transpiling JSX.
* Classic
  * Factory - When transforming JSX, what value should be used for the JSX factory. Defaults to `React.createElement`.
  * Fragment Factory - When transforming JSX, what value should be used for the JSX fragment factory. Defaults to `React.Fragment`.
* Precompile
  * Automatic - The import source of the runtime functions. `<import source>/jsx-runtime` must export `jsx`, `jsxTemplate`, `jsxAttr` and `jsxEscape`, as `preact/jsx-runtime` does, and `<import source>` must export `createElement` for an element with a key after a spread. React does not export the template functions, so the default import source `react` works only if something such as an import map resolves `react/jsx-runtime` to a runtime that does. Development mode is ignored, so the precompile transform always uses `jsx-runtime`, not `jsx-dev-runtime`.
  * Dynamic Props - List of properties/attributes that should always be treated as dynamic.
  * Skip Elements - List of elements that should not be precompiled when the JSX precompile transform is used.

### Module Kind

The kind of module being transpiled. Defaults to being derived from the parsed source: `.cjs` and `.cts` files are CommonJS, `.ts` and `.tsx` files are CommonJS if they use `import x = require()` or `export =`, and other files are ES modules. ES output cannot have `import x = require()` or `export =`, so transpiling fails on them, as in TypeScript.

### Var Decl Imports

Should import declarations be transformed to variable declarations using a dynamic import. This is useful for import and export declaration support in script contexts such as a REPL. Defaults to `false`.

* Imports and re-exports such as `export * from "m"` are loaded in their order before the other statements, after the directives, as a module loads them before it runs.
* `import d, { a } from "m"` becomes `const { "default": d, a } = await import("m")`, so the variables hold the values at the time of loading, not live bindings.
* `import defer * as ns from "m"` becomes `const ns = await import.defer("m")`, and `import source s from "m"` becomes `const s = await import.source("m")`.
* Imports and exports of types are removed, the same way as without this option, and so is a specifier that the code uses only in types, e.g. `Foo` in `import { Foo } from "m"; let x: Foo;`, unless `verbatimModuleSyntax` is set. A specifier that the code does not use at all is kept, so that a REPL can use it later.
* Exports are removed, and the exported declarations and expressions are kept.

### Verbatim Module Syntax

`true` changes type stripping behavior so that _only_ `type` imports are stripped.
