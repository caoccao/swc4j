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
* Ecma - The current version of the [decorators proposal](https://github.com/tc39/proposal-decorators), as in TypeScript 5 without `experimentalDecorators`. The proposal has no decorators for parameters, so these stay in the output. The output needs an engine with private members and static blocks (ES2022).
* LegacyTypeScript - The decorators of TypeScript with `experimentalDecorators`. The output needs an engine with private members and static blocks (ES2022).
  * Member and constructor parameter decorators can capture private names together with the surrounding function's `this`, `arguments`, `super` and `new.target`. In a classic script, non-suspending expressions for these decorators keep the strict semantics of the class. A direct `eval()` can use private names without leaking its variables into the surrounding scope. The expression cannot itself suspend with `await` or `yield` if it needs the private environment.
  * Emit Metadata - Emit type information for legacy decorators. Defaults to `false`. The transform resolves declarations in the file and uses the ES2022 library. A same-named variable can supply a constructor. For example, in `type X = string` with `const X = Array.from.bind(null)`, the bound function has no construct signature, so a decorated field of type `X` keeps `String`. See the [migration guide](migration/migrate_from_v2_to_v3.md) for namespace merging, library types and the runtime checks for missing names.

### Imports Not Used As Values

What to do with import statements that only import types i.e. whether to remove them (`Remove`), keep them as side-effect imports (`Preserve`) or error (`Error`). Defaults to `Remove`. TypeScript reports the error of `Error` while it checks types. swc4j does not check types, so `Error` removes the imports as `Remove` does, and reports no error. The values are as follows:

* Remove
* Preserve
* Error

This option applies to TypeScript. With `Preserve`, a deferred or source import keeps its required binding in both static ES output and variable imports, even when only a type references it. JavaScript imports keep unused bindings. With static ES imports the loader validates requested exports before initialization. With variable imports the generated code checks names after each dynamic load.

### JSX

Options for transforming JSX. Defaults to `null`. The last effective runtime directive wins. `/* @jsxRuntime classic */ /* @jsxImportSource preact */` selects the automatic runtime with Preact and allows templates when precompilation is enabled. Reversing the comments selects the classic factory for the file. Use only the directive for the runtime you want.

`/** @jsx h */` and `/** @jsxFrag Fragment */` select the classic factories of a file. Their value is a name or a dotted name such as `UI.h`, and `@jsxFrag` also accepts `null`. The value of `@jsxRuntime` is `classic` or `automatic`. The value of `@jsxImportSource` is a module specifier, e.g. `preact`, `./foo` or `@scope/ui`. A missing value or another expression, such as `@jsx h()`, `@jsx h .x`, `@jsx h () note`, `@jsx h ()||`, `@jsx h ? a : b`, `@jsx h instanceof UI`, `@jsx h in typeof a ||` or `@jsx h || other note`, is an error. Several directives can share a line, and a description can follow a value, e.g. `@jsx h (see README)`, `@jsx h in this file`, `@jsx h in app (see README)` or `@jsx h - the factory`.

Lowercase custom elements such as `<my-tag/>` are supported. A hyphen in a component identifier or a member such as `<X-Y/>` or `<UI.foo-bar/>` produces a diagnostic at the invalid name. A member tag needs a valid JavaScript reference at its root. For example, `<class.X/>` is rejected while `<UI.class/>` and `<this.X/>` are valid.

* Automatic
  * Development - If JSX is automatic, if it is in development mode, meaning that it should import `jsx-dev-runtime` and transform JSX using `jsxDEV` import from the JSX import source as well as provide additional debug information to the JSX factory.
  * Import Source - The string module specifier to implicitly import JSX factories from when transpiling JSX.
* Classic
  * Factory - When transforming JSX, what value should be used for the JSX factory. Defaults to `React.createElement`. It is a complete JavaScript expression without assignments, `++`, `--`, `delete`, function bodies, classes, regular expressions, spread arguments of `import()` and options of `import.source()`. For anything more complex, declare a function in the source and use its name. Expressions that need a method or a constructor around them, such as `super.h` and `new.target.h`, are invalid. The generated call must be valid at every element. For example, `await h` works only in async functions and at the top level of ES modules, but not in namespaces and enums, which become functions. `obj.#h` works only inside the class that declares `#h`, including legacy decorators of members and constructor parameters. A legacy decorator on the class itself runs outside that environment.
  * Fragment Factory - When transforming JSX, what value should be used for the JSX fragment factory. Defaults to `React.Fragment`. The same rules apply at every fragment.
* Precompile
  * Automatic - The import source of the runtime functions. `<import source>/jsx-runtime` must export `jsx`, `Fragment`, `jsxTemplate`, `jsxAttr` and `jsxEscape`, as `preact/jsx-runtime` does, and `<import source>` must export `createElement` for an element with a key after a spread. React does not export the template functions, so the default import source `react` works only if something such as an import map resolves `react/jsx-runtime` to a runtime that does. Development mode is ignored, so the precompile transform always uses `jsx-runtime`, not `jsx-dev-runtime`.
  * Dynamic Props - JSX prop names to pass to `jsxAttr()` in templates. Use their source spelling, including the namespace in `xlink:href`. If a selected name requires translation, such as `htmlFor`, `defaultSelected`, `tabIndex` in HTML or `strokeWidth` on an SVG descendant, the renderer handles the element.
  * Skip Elements - List of elements that should not be precompiled when the JSX precompile transform is used.

For attributes eligible for templates, `dynamicProps` takes precedence over the normal fallback for object values. The selected runtime's `jsxAttr()` determines which values it can serialize. With Preact 10.29.8 and preact-render-to-string 6.8.4, selecting `href` can omit a URL object and selecting `style` can turn `null` into `style=""`. Pass a string such as `href={url.href}` or leave `href` and `style` out of `dynamicProps` to use the renderer for those values.

The following examples show Preact's attribute spelling. `defaultSelected` changes the attribute's meaning. The other examples show differences in case or punctuation.

| JSX prop | HTML element | Custom element | SVG descendant |
| --- | --- | --- | --- |
| `defaultSelected` | `selected` | `selected` | `selected` |
| `tabIndex` | `tabindex` | `tabindex` | `tabIndex` |
| `colorInterpolation` | `colorinterpolation` | `colorinterpolation` | `color-interpolation` |
| `strokeWidth` | `strokeWidth` | `strokeWidth` | `stroke-width` |

Precompile uses templates for static markup. The runtime handles elements with keys, references, event props or development metadata, script and style contents, and props whose serialization depends on the value, including style objects and URL objects unless explicitly selected for `jsxAttr()`. Components receive element and fragment values with their props and children intact, including values passed through local bindings, objects and helper functions. Use a direct default JSX export for a render root. Use a named binding for values that other code will inspect. Variable imports keep named JSX values available for later REPL input, and code containing direct `eval` keeps those values available for inspection. When a descendant needs SVG context at runtime, the whole SVG subtree goes through the renderer.

Bare boolean attributes and literal `true` or `false` can be precompiled. The renderer handles other values, including `disabled={0}` and `checked=""`, consistently with its ordinary JSX output.

### Module Kind

By default, `.cjs` and `.cts` use CommonJS. A `.ts` or `.tsx` file uses CommonJS when an external `import x = require()` or `export =` remains after removing type-only and unused assignments. A local alias such as `import x = A.B` alone keeps ES output and preserves the global declarations of a script. In a script, the alias becomes a global `var` and stays even if the file does not use it, unless it is only a type. Other files default to ES output. Declaration files emit no executable body.

CommonJS output drops assignments that export only a type or a constant enum. A bare export uses the local declaration. For example, with `type Date = string`, `export = Date` disappears and `export = Date.name` reads the name of the global constructor.

Scripts and modules inline members of constant enums declared in the file, including local enums. Access can use aliases, optional chains and constant keys such as `N[key].A` with `const key = "E"`. For example, `declare const enum E { A = 42 }` followed by `import V = E` and `export = V.A` emits `module.exports = 42`. A computed key can also identify the enum by its type, if all names of this type lead to the same enum. The type at the position of the access decides, as in TypeScript, including assertions, conditions and type parameters. If `key()` has return type `"E"` and `N.E` is a constant enum, inlining `N[key()].A` removes the call to `key()`. If swc4j does not know the type of the object, `o.E.A` stays an ordinary read of the object. If the program passes a namespace with such an enum on as a value, e.g. in `f(N)`, the file also keeps its constants in a separate table, and the read looks there first. The namespace gets no additional property. Scripts share this table, but each of them is transpiled on its own, so a script finds the constants of another one only if both of them declare and read such an enum. See the [migration guide](migration/migrate_from_v2_to_v3.md) for the details. A namespace containing only constant enums disappears. If the namespace instead exports an import alias of a constant enum, the namespace object remains and the alias disappears.

ES output rejects external import assignments and export assignments that survive TypeScript elision. An unused import assignment or one used only in types can disappear without a diagnostic. A runtime use or `verbatimModuleSyntax` keeps the binding and triggers the diagnostic.

The [input parse mode](parse.md#parse-mode-shared) applies first. With `Cjs`, the default `Program` parses a script, so a static import fails before the output kind is applied. Select `Module` explicitly to allow a side-effect import. With `Cts`, the default already uses the module grammar.

```java
var options = new Swc4jTranspileOptions()
        .setMediaType(Swc4jMediaType.Cjs)
        .setParseMode(Swc4jParseMode.Module)
        .setSourceMap(Swc4jSourceMapOption.None);
String code = swc4j.transpile("import \"./dep7.mjs\";", options).getCode();
// require("./dep7.mjs");
```

Static side-effect imports and empty re-exports such as `export {} from "m"` load their dependencies in source order. CommonJS emits these loads as `require()` calls after directives and before executable statements, regardless of `varDeclImports`. The output of a module also gets the directive `"use strict"`, as in TypeScript. Explicit `require()` calls stay in place.

CommonJS rejects surviving ES value imports and exports, static import attributes, deferred and source imports, top-level `await`, `await using`, `for await` and `import.meta`. Use `Esm` for files that need those features.

### Var Decl Imports

In ES mode, this option turns imports into variable declarations using dynamic imports and removes exports for script contexts such as a REPL. The host must support `await` for generated loads. A surviving `import.meta` is an error because it needs a module context. Defaults to `false`.

* Each load completes before the next starts. Loads run in source order after directives and before the caller's other statements. A dependency with top-level `await` can delay later siblings or wait indefinitely for a signal from one of them. Use native ES imports with `varDeclImports=false` for interdependent asynchronous modules.
* Named imports, default imports and named re-exports check that each requested runtime name exists on the returned namespace. A missing name throws `SyntaxError` before the caller's body runs. A present value of `undefined` is valid. The check preserves local bindings named `SyntaxError`, `globalThis`, `self` or `global`, including bindings read by later REPL commands. The dependency has already evaluated by the time the check runs, so its side effects can occur even if a name is missing.
* Named and default bindings capture a snapshot at load time. Use native ES imports if you need live bindings or if a module exports a callable `then`. Promise resolution can invoke that function and replace the entire namespace before the generated checks or destructuring run.
* `import defer * as ns from "m"` becomes `const ns = await import.defer("m")`, and `import source s from "m"` becomes `const s = await import.source("m")`. `import.source()` takes no import attributes, so a source import with them is an error.
* Imports and exports of types are removed, the same way as without this option. An import that shares its name with a value of the file is one of them, also if the file only declares the value, e.g. with `declare const P: P`. So is a specifier that the code uses only in types, e.g. `Foo` in `import { Foo } from "m"; let x: Foo;`, unless `verbatimModuleSyntax` is set or `Preserve` requires the binding for a deferred or source import. A specifier that the code does not use at all is kept, so that a REPL can use it later.
* In ES mode, exported declarations and expressions keep their local behavior. An export of a runtime binding and a classic JSX factory both count as value uses.

### Verbatim Module Syntax

`true` changes type stripping behavior so that _only_ `type` imports are stripped.
