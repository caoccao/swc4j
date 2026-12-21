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

This option applies to TypeScript. With `Preserve`, a deferred or source import keeps its required binding in both static ES output and variable imports, even when only a type references it. JavaScript imports keep unused bindings. With static ES imports the loader validates requested exports before initialization. With variable imports the generated code checks names after each dynamic load.

### JSX

Options for transforming JSX. Defaults to `null`. The last effective runtime directive wins. `/* @jsxRuntime classic */ /* @jsxImportSource preact */` selects the automatic runtime with Preact and allows templates when precompilation is enabled. Reversing the comments selects the classic factory for the file. Use only the directive for the runtime you want.

Lowercase custom elements such as `<my-tag/>` are supported. A hyphen in a component identifier or a member such as `<X-Y/>` or `<UI.foo-bar/>` produces a diagnostic at the invalid name. Bind the component to a valid JavaScript identifier before using it as a tag.

* Automatic
  * Development - If JSX is automatic, if it is in development mode, meaning that it should import `jsx-dev-runtime` and transform JSX using `jsxDEV` import from the JSX import source as well as provide additional debug information to the JSX factory.
  * Import Source - The string module specifier to implicitly import JSX factories from when transpiling JSX.
* Classic
  * Factory - When transforming JSX, what value should be used for the JSX factory. Defaults to `React.createElement`.
  * Fragment Factory - When transforming JSX, what value should be used for the JSX fragment factory. Defaults to `React.Fragment`.
* Precompile
  * Automatic - The import source of the runtime functions. `<import source>/jsx-runtime` must export `jsx`, `Fragment`, `jsxTemplate`, `jsxAttr` and `jsxEscape`, as `preact/jsx-runtime` does, and `<import source>` must export `createElement` for an element with a key after a spread. React does not export the template functions, so the default import source `react` works only if something such as an import map resolves `react/jsx-runtime` to a runtime that does. Development mode is ignored, so the precompile transform always uses `jsx-runtime`, not `jsx-dev-runtime`.
  * Dynamic Props - JSX prop names to pass to `jsxAttr()` in templates. Use their source spelling, including the namespace in `xlink:href`. If a selected name requires translation, such as `htmlFor`, `className` or `strokeWidth` on an SVG descendant, the renderer handles the element so it can emit the correct attribute.
  * Skip Elements - List of elements that should not be precompiled when the JSX precompile transform is used.

Precompile uses templates for static markup. The runtime handles elements with keys, event props or development metadata, script and style contents, and props whose serialization depends on the value, including style objects and URL objects. Components receive element and fragment values with their props and children intact, including values passed through local bindings, objects and helper functions. Use a direct default JSX export for a render root. Use a named binding for values that other code will inspect. Variable imports keep named JSX values available for later REPL input, and code containing direct `eval` keeps those values available for inspection. When a descendant needs SVG context at runtime, the whole SVG subtree goes through the renderer.

Bare boolean attributes and literal `true` or `false` can be precompiled. The renderer handles other values, including `disabled={0}` and `checked=""`, consistently with its ordinary JSX output.

### Module Kind

By default, `.cjs` and `.cts` use CommonJS. A `.ts` or `.tsx` file uses CommonJS when an external `import x = require()` or `export =` remains after removing type-only and unused assignments. A local alias such as `import x = A.B` alone keeps ES output. Other files default to ES output. Declaration files emit no executable body.

ES output rejects external import assignments and export assignments that survive TypeScript elision. An unused import assignment or one used only in types can disappear without a diagnostic. A runtime use or `verbatimModuleSyntax` keeps the binding and triggers the diagnostic.

Static side-effect imports and empty re-exports such as `export {} from "m"` load their dependencies in source order. CommonJS emits these loads as `require()` calls after directives and before executable statements, regardless of `varDeclImports`. Explicit `require()` calls stay in place.

CommonJS rejects surviving ES value imports and exports, static import attributes, deferred and source imports, top-level `await`, `await using`, `for await` and `import.meta`. Use `Esm` for files that need those features.

### Var Decl Imports

In ES mode, this option turns imports into variable declarations using dynamic imports and removes exports for script contexts such as a REPL. The host must support `await` for generated loads. A surviving `import.meta` is an error because it needs a module context. Defaults to `false`.

* Each load completes before the next starts. Loads run in source order after directives and before the caller's other statements. A dependency with top-level `await` can delay later siblings or wait indefinitely for a signal from one of them. Use native ES imports with `varDeclImports=false` for interdependent asynchronous modules.
* Named imports, default imports and named re-exports check that each requested runtime name exists on the returned namespace. A missing name throws `SyntaxError` before the caller's body runs. A present value of `undefined` is valid. If the same input binds both `SyntaxError` and `globalThis`, the missing-export check uses the host's `self` or Node's `global` to reach the error constructor. The dependency has already evaluated by the time the check runs, so its side effects can occur even if a name is missing.
* Named and default bindings capture a snapshot at load time. Use native ES imports if you need live bindings or if a module exports a callable `then`. Promise resolution can invoke that function and replace the entire namespace before the generated checks or destructuring run.
* `import defer * as ns from "m"` becomes `const ns = await import.defer("m")`, and `import source s from "m"` becomes `const s = await import.source("m")`.
* Imports and exports of types are removed, the same way as without this option, and so is a specifier that the code uses only in types, e.g. `Foo` in `import { Foo } from "m"; let x: Foo;`, unless `verbatimModuleSyntax` is set or `Preserve` requires the binding for a deferred or source import. A specifier that the code does not use at all is kept, so that a REPL can use it later.
* In ES mode, exported declarations and expressions keep their local behavior. An export of a runtime binding and a classic JSX factory both count as value uses.

### Verbatim Module Syntax

`true` changes type stripping behavior so that _only_ `type` imports are stripped.
