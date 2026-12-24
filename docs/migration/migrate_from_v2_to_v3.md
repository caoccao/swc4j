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
  * Removed the 27 swc crates that nothing needs without deno_ast, such as `swc_bundler`, `swc_ecma_transforms_proposal` and the `swc_ecma_compat_*` crates
* Upgraded swc to the crates of swc_core v88.0.0, e.g. swc_ecma_parser v48.1.1 and swc_ecma_ast v31.0.1
  * The automatic JSX runtime removes an unused `React` import from TSX by default. JavaScript and JSX retain unused imports
  * JSX directives such as `/** @jsx h */` can appear before a later top-level statement. Within the effective directive group the last runtime choice wins. For example, `@jsxRuntime classic` followed by `@jsxImportSource preact` selects automatic JSX with Preact and allows precompilation. Reversing the order selects classic JSX
  * Classic factories and fragments resolve in the lexical scope of each JSX site. A parameter named `h` can supply the factory, so ordinary TypeScript import elision can remove a shadowed import. Source maps point to the opening tag. A sole spread such as `<C {...props}>{child()}</C>` copies the props and reads their getters before evaluating the children. The factory receives a fresh object
  * Malformed JSX directives are errors in each runtime. SWC skipped them or called another factory. `@jsx` and `@jsxFrag` take a name such as `h`, `UI.h` or `this.h`, and `@jsxFrag` also takes `null`. `@jsxRuntime` takes `classic` or `automatic`. `@jsxImportSource` takes a module specifier such as `preact`, `./foo` or `@scope/ui`. A missing value and an expression such as `@jsx h .x`, `@jsx h () note`, `@jsx h ? a : b` or `@jsx h || other note` are reported. A description can follow the value, e.g. `@jsx h (see README)` or `@jsx h - the factory`. Every other operator after the name belongs to an expression, even without an operand, e.g. in `@jsx h | x note`, `@jsx h ? a`, `@jsx h in`, `@jsx h in +` or `@jsx h in typeof a ||`, but `@jsx h in this file` is a description. This includes `--` and a comma, e.g. in `@jsx h -- note`. All JavaScript line breaks separate the lines
  * A classic factory option is a complete expression without assignments, `++`, `--`, `delete`, function bodies, classes, regular expressions, spread arguments of `import()` and options of `import.source()`, so `super.h` and `new.target.h` are invalid. For anything more complex, declare a function in the source and use its name. The error points to the first element where the generated call would not be valid JavaScript, such as a reserved word or the string `"\8"` in an ES module, `await h` outside an async function or inside a namespace or an enum, `import.meta.h` in CommonJS output, or `obj.#h` in a legacy decorator of the class itself. Elements in erased code are not checked. A tag such as `<arguments.X/>` in a class field is an error in each runtime
  * The import of the automatic and the precompiled JSX runtime turns a script, e.g. a `.jsx` file without imports, into an ES module. Code that a module does not allow is then an error, such as a variable named `await`, two parameters with the same name, a `with` statement, the string `"\8"`, or `return` outside of a function. CommonJS output loads the runtime with `require()` and accepts it. `await` at the top level awaits, as the same text does in a module, so `(await(p)).id` reads the property of the resolved value, and `await /x/g` has a regular expression. If a plugin changes such a script, its `await` stays a name, which is an error. Add `export {}` to the source to make it a module from the start. With `varDeclImports`, the generated `await import()` has the same effect on `await`, and the other rules of scripts stay
  * Automatic JSX rejects `@jsx` and `@jsxFrag`. In development mode it also rejects explicit `__self` and `__source` attributes because it supplies them itself. The same applies to a file that selects the classic runtime with `@jsxRuntime classic`. A direct element or fragment used as a key is lowered to JavaScript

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

## JSON Parsing

`SimpleJsonUtils.parse()` now requires one complete JSON value with optional surrounding whitespace. It throws `IllegalArgumentException` for trailing data, unclosed arrays or objects, missing separators and raw control characters inside strings. This also applies to JSON read by `SourceMapUtils.of()`.

Use a JSON escape for a newline inside a string. In Java source, double the backslash so the JSON parser receives `\n`.

```java
String json = "\"first\\nsecond\"";
String value = SimpleJsonUtils.parse(json).asText().getValue();
```

## Source Maps

`SourceMapUtils` uses zero-based coordinates. A one-field segment starts an unmapped region, so `getNode()` can return `null`. An unnamed segment has `nameIndex == -1`. Omitted `names` gives an empty list. Missing source text is represented by a `null` entry for each affected source. Handle `IllegalArgumentException` both when reading the map and when looking up a position because mappings are decoded lazily.

```java
try {
    var map = SourceMapUtils.of(json);
    var node = map.getNode(line, column);
    if (node != null) {
        String source = map.getSourceContents().get(node.sourceFileIndex);
        String name = node.nameIndex < 0 ? null : map.getNames().get(node.nameIndex);
        if (source != null) {
            System.out.println(source);
        }
        if (name != null) {
            System.out.println(name);
        }
    }
} catch (IllegalArgumentException e) {
    System.err.println(e.getMessage());
}
```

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
* The Java source string must contain valid UTF-16. An unpaired surrogate in the input reports its zero-based UTF-16 offset. JavaScript escape sequences such as `'\ud800'` remain valid
* When a plugin edits a string, number, JSX text node or template element, swc4j passes `raw` and `value` or `cooked` to SWC independently. Applications are responsible for keeping these fields consistent. For strings and numbers, supply matching raw text or call `setRaw(null)` to let SWC print the value. For JSX text and template elements, supply the matching raw text explicitly. Template tags can observe the exact spelling
* For quoted JSX attributes, supply a matching JSX spelling or clear the string's raw text. The emitter uses character references when a JavaScript escape would change the attribute value. Both emitters handle negative numbers supplied by a plugin, including negative zero, in expressions and property keys
* Non-finite numeric keys in TypeScript signatures become string keys. For numeric literal types, a plugin can clear the raw text of positive or negative infinity to emit `1e999` or `-1e999`. A NaN literal type has no numeric spelling and produces a diagnostic
* With [ASCII Only](../transform.md#ascii-only), JSX names that cannot be represented without changing syntax or evaluation order produce a located error. Disable this option to preserve their original spelling
* `Swc4jAstBigInt.setRaw()` requires a valid BigInt literal ending in lowercase `n`. Empty or malformed text throws `NumberFormatException` and leaves the previous literal intact. Passing `null` clears the spelling and resets the value to zero. Java's `toString()`, `asString()` and SWC all produce `0n` in that case
* The native bridge validates plugin BigInt spellings and rejects a minus sign on a nonzero literal. Use a unary minus expression for a negative JavaScript value. Invalid numeric separators now produce a located parse error in every capture mode
* Sanitizer and bytecode compiler errors retain the original input. Their detailed messages account for one leading byte order mark when extracting source excerpts. If you apply a span to the original input yourself, add one to both indices when the input starts with a byte order mark. Use the indices directly with `Swc4jParseOutput.getSourceText()`
* Compiler excerpts use AST coordinates and fall back to the original message for invalid spans. Sanitizer excerpts keep surrogate pairs intact
* Source maps and development JSX locations recognize CR, LF, CRLF, U+2028 and U+2029. Emission removes obsolete source map directives and preserves the source text and captured comments
* With `omitLastSemi`, optional semicolons may also disappear at the end of blocks. Required empty statements after a loop or conditional keep their semicolon
* Fixed syntax error messages
  * The last line of a code excerpt, after `...`, had the wrong number, because the lines that `...` stands for were not counted
  * A carriage return without a line feed, U+2028 and U+2029 did not end a line, so the line, the column and the excerpt were wrong
  * A tab in a code excerpt is shown as two spaces, as wide as the column counts it, so that the `~` is under the error
* Fixed `import x = A.B.C` in CommonJS output, which lost its last name
* ES output retains JavaScript value imports even when unused. An empty re-export such as `export {} from "m"` still loads the dependency. Preserved `import defer` and `import source` declarations keep their required bindings
* Type erasure preserves directive boundaries at the top level, inside functions and in namespace wrappers
* Nested namespaces and enums reuse only own members. Namespace exports and enum members named `__proto__` become own data properties. The property in `{ __proto__ }` also stays one, although the variable can get another name
* JSX transforms report a diagnostic for hyphenated component identifiers such as `<X-Y/>`. Lowercase custom elements such as `<my-tag/>` remain supported
* CommonJS removes assignments that export only a type, including types from `declare global` and the ES2022 library. A module's own namespace named `global` is separate from the global declarations. A local value such as `const Record = 42` still supplies a value for `export = Record`
* With TypeScript import and export assignments, a `const enum` declared in the file supplies constants. For example, `declare const enum E { A = 42 }` with `import V = E` and `export = V.A` exports `42`. Exporting the constant enum itself exports nothing. A reference to a member whose value cannot be resolved reports a diagnostic. Ordinary enums remain objects
* A qualified TypeScript alias such as `import V = A.x` can use an own static member, including one with `declare`, or a function property assigned in the enclosing scope. If a namespace declares only a type named `x`, an inherited static alone leaves the alias erased. An ordinary expression such as `A.x` still follows the prototype chain
  * A computed key such as `F[k] = 42` or `static [K.b]() {}` declares a property if the type of the name is one literal, as in TypeScript. swc4j infers such types from the declarations, type annotations, calls, assignments and conditions of the file, with the rules of TypeScript 5.9 and the types of its library for ES2022. A key with a type such as `string` or `"x" | "z"` and any other expression, e.g. `["x" + ""]`, declare nothing. An alias that the program uses as a value stays
  * The comparison uses the value exports of a namespace, including exported aliases, and the properties assigned to a function in its declaring scope. These include assignments in branches and chains. Numeric keys and unique symbols keep their types. Repeated assignments contribute a union of their widened types. For example, `keyof typeof N` includes the value exports of all declarations of `N`. Two private namespaces with the same name in separate blocks stay separate. A subclass inherits static properties, has its own `prototype`, and requires `new` even if its base is callable, as in `class D extends Date {}`
  * If the type is unknown, e.g. the one of an import, a very complex one, or one that depends on a member that only newer libraries have, such as `toSorted` in `keyof string[]`, the generated code looks for an own property, e.g. `const _object = A, _own = Object.getOwnPropertyDescriptor(_object, "x"), V = _own ? _object.x : void 0`. So an inherited getter does not run, and the object is only read once. Without the property, the alias is `undefined`. `export = V` and `export import V = A.x` then export nothing in CommonJS output, and a namespace does not get the member. The same applies to aliases of the alias, e.g. `export import W = V`. An ES module exports `undefined`
  * If such a property exists, the generated code reads it, although TypeScript might treat the alias as a type. A getter with side effects then runs, and a proxy sees one more operation. Give the key a type that swc4j knows, or declare the type with `type V = A.x`, to avoid that
  * If such a property does not exist, the alias counts as a type, although the class can declare the member, e.g. with `declare static [k]: number`, or delete it before. TypeScript would then export `undefined`
  * If the class is only declared, e.g. with `declare class A`, the generated code first checks that `A` exists. Before the class in the same file, such an alias is always a type, because TypeScript does not allow a value there
* An alias such as `import k = K.b` uses `var` instead of `const` if other code can read it earlier, or if the file calls `eval()` directly. The read gives `undefined`, as in TypeScript
* Namespace exports of a class with a base class become own properties, even when the base class has a setter or a read-only property when the assignment runs. An existing own property is assigned as usual and keeps its flags, so a property that the program makes read-only stays so. This includes the member for a nested namespace or enum. An export that nothing assigns, such as `export let x: number`, leaves the class unchanged. The same applies to `name`, `length`, `caller` and `arguments` of all functions and classes. The built-in `name` and `length` are replaced if they still have their first values. An existing `caller` or `arguments`, which only functions in non-strict code have at first, is assigned as usual and can reject the value
  * Without an `extends` clause, the other exports are ordinary assignments, as in TypeScript. A setter of a prototype that `Object.setPrototypeOf()` installs receives them
* Decorator helpers preserve user binding names and use the globals visible where the helpers run. When both `Reflect` and `globalThis` are shadowed at the helper, legacy decorators run without optional reflection hooks. If the transform cannot reach a required intrinsic such as `Symbol` or `TypeError` because both it and `globalThis` are shadowed at the helper or the decorated class, transpilation reports a diagnostic. In non-strict code, a function in a block also shadows the name in the function around it, unless a declaration such as `let` of the same name is between them. Names in other scopes and erased types have no effect. Checks for absent names in metadata and failures for uninitialized or immutable class bindings use lexical operations, so replacing a global error constructor cannot change the error they detect or produce
* Legacy decorators run as in TypeScript 5 with `experimentalDecorators`. v2 used SWC's transform, and swc4j now has its own one
  * The decorators of instance members run first, then the ones of static members, and then the ones of the class and its constructor parameters. SWC used the order of the source
  * A getter and a setter with the same name share one call, which also has the decorators of the setter's parameter. If both accessors have decorators, that is an error. The names can also be constants, enum members, symbols, parameters with a literal type, or the results of functions and getters, e.g. in `@d get [k]() {} set [k](@p v) {}`. TypeScript 5.9 drops the decorator of the parameter there, and swc4j keeps it
  * A computed key is evaluated in its place, and no longer before the class
  * The code of a class uses the result of its own decorators. So if a decorator returns another class, `new C()` in a method of `C` creates an object of that class. An export of a namespace is the result, too
  * `accessor x` becomes a getter, a setter and a private field, also without a decorator. The decorators of an `abstract accessor` run
  * The decorators of members and constructor parameters can use the private names of their class. When a decorator also needs the surrounding function, an arrow created in a computed key captures both environments. Only the creation of the arrow runs there. The expression still runs in decorator order, after static initialization. Direct `eval()` can see the same private names. A nested class can shadow them
  * A class in the value of a field or in the default value of a parameter is new for each evaluation, also if its decorators evaluate the same code again
  * `export default @d class {}` has the name `default`, and `const C = @d class {}` the name `C`. TypeScript does not allow legacy decorators in class expressions, but swc4j does. The code of such a class with a name uses the original class, and so do the decorators of its members. An assignment to that name throws `TypeError`. Each evaluation in a loop gives callbacks the class from that iteration. A decorator that needs the surrounding function, for example to evaluate `eval("this")`, can use a separate lexical constant for the class. The generated arrow runs in strict mode even in a classic script. This also applies to a constructor parameter. A decorator expression that itself suspends with `await` or `yield` can only use the name directly. A string passed to `eval()` there sees the surrounding scope. A decorator expression that both suspends and requires the private environment, including direct `eval()` when the class declares private names, reports a diagnostic
  * The metadata is the one of TypeScript 5.9. Aliases, interfaces, enums and type parameters of the file have the constructor of their values, or `Object`. A class of the file stays itself, also in its own members. A missing annotation gives `Object`, a rest parameter the type of its elements, and an accessor the type of its setter. The metadata of a class only has `design:paramtypes`. A generic alias has the constructor of its declaration, whatever its arguments are
  * If a variable or a parameter hides the name of a class or of its namespace, the metadata has `Object`, and the variable keeps its name
  * If a variable has the same name as a type in the same scope, e.g. in `const A = class {}; type A = InstanceType<typeof A>`, the metadata has the variable if it creates objects, as in TypeScript. If swc4j does not know that, e.g. for `const A = f()` with an imported `f`, the generated code checks it, and an error because the variable has no value yet gives `Object`
  * The type of another file is unknown, so the generated code checks it, e.g. `typeof A === "function" ? A : Object`. An imported enum then gives `Object`. TypeScript does the same if it cannot resolve the import. A name such as `a.B` is only read once, and so is one of a class that is only declared, e.g. with `declare class A`. If it does not exist at runtime, the metadata has `Object`. Errors thrown by a global getter propagate. If a local binding hides `globalThis` from the helper, it cannot distinguish a getter throwing `ReferenceError` from an absent name and uses `Object` in both cases. An alias such as `import B = a.B` is a value then, so its module is loaded
  * swc4j knows the types of the ECMAScript library for ES2022 and their members, e.g. that `DateConstructor` is a function and `ReturnType<Date["toISOString"]>` a string. The metadata has the constructors of this library, such as `Promise`, without a check. Only `Iterator` and `SharedArrayBuffer`, which an environment might not have, are checked. swc4j does not know the types of other libraries. So an alias or a callable interface of the DOM, e.g. `EventListener`, gives `Object`, where TypeScript finds `Function`, `String` or `Number`
  * A top-level interface in a script and an interface inside `declare global` can add members to the library types of that file. An interface local to a module stays separate. Global `var` and function declarations contribute to `keyof typeof globalThis`. Global lexical declarations such as `const` and classes stay separate from the object's properties. A type such as `globalThis.A` can name a type from a script or a global augmentation. TypeScript serializes a direct annotation differently from an alias in some cases. For example, `p: globalThis.Date` gives `Function`, `type T = globalThis.Date` followed by `p: T` gives `Object`, and `p: Date` gives `Date`
  * As in TypeScript, metadata with a class that the file declares later throws `ReferenceError`
* ES decorators follow the current version of the [proposal](https://github.com/tc39/proposal-decorators), as in TypeScript 5. v2 used SWC's transform for the version of March 2022, and swc4j now has its own one
  * The decorators of the methods and accessors run first, then the ones of the fields, and then the ones of the class. In both groups, the static members come first
  * The initializers that `addInitializer()` adds to a method run before the first field, also if that one is private. The ones of a field or an accessor run right after it, and the ones of a class run after its static fields and blocks
  * `context.access` uses the object that it receives, so it finds its own and inherited properties. It always has `has()`. For a private member, it throws `TypeError` if the object does not have the member
  * `context.metadata` is an object if the program defines `Symbol.metadata`, as the proposal for decorator metadata expects. Otherwise, it is `undefined`
  * A decorator such as `@o.d` receives `o` as `this`
  * If a decorator replaces a class, the static fields and blocks belong to the final class, and so does the name of the class in its own code. The private static methods work for both classes
  * A private method stays a method. It keeps its name and `super`, and `new` cannot call it. A decorator of a private member of v2 received an ordinary function
  * Several methods with the same key each have their own decorators. v2 threw an error at runtime
* With ES decorators, each class is evaluated in its place, as without them. SWC moved computed keys and decorators in front of the statement around the class, so that they ran in another order, with other variables and even if the program did not reach the class
  * A class without decorators and `accessor` keeps its code. Another class can become the result of a function that holds its variables, e.g. `let C = (() => { let _init_x = []; return class C { x = 1; } })()`. The first static block or the computed keys evaluate the decorators
  * Each evaluation of a class, e.g. in a loop, a function or a field, has its own decorators and initializers. SWC used the last ones for all of them
  * Classes and functions keep their names, e.g. in `const X = @d class {}`, `{ [key]: @d class {} }` and `@d x = () => 1`. `export default @d class {}` has the name `default`
  * The name of a class has no value until all of its decorators ran, so reading it in a decorator throws `ReferenceError`. A later assignment to the variable with the same name does not change the name in the class
  * In a namespace, `export const C = @d class {}` assigns the class to a property of the namespace. So the class has an empty name, also in `context.name`, as in TypeScript. v2 used the name `C`
  * A class and a namespace with the same name can both have values, and an alias such as `import V = C.x` finds the members of a decorated class
  * The base class, the keys and the decorators can use `await` and `yield`. The function waits and yields exactly as often as for the same class without decorators, because the class stays in it, as a part of another class that holds its variables
  * A direct `eval()` keeps its environment, e.g. the name of the class, and no `arguments` in a static field. In a file that calls it, the generated variables and private names do not use the names in any string, also if they have escape sequences, but code that the program composes can find them. In a file with a `with` statement, they do not use the names of properties either. If a constructor calls `eval()` and the base class returns the same object twice, the second time throws `TypeError`. If a class waits or yields, `eval()` finds the original class by its name, already while the decorators run and also after one of them replaced it. In a decorated class, `super[key]` in the code of such an `eval()` in a static field looks for the base class after it converted the key
  * The decorators of a class have strict mode, as its other parts do. So `@("\8", d) class C {}` and `@(yield) class C {}` are errors in a script, too
  * A decorator is a name, a member such as `@a.b`, or a call of one of them. Other expressions need parentheses, e.g. `@(a?.b)` and `@(a[0])`
  * The generated code uses the key of a method or field several times. If `/*#__KEY__*/` or `/*@__MANGLE_PROP__*/` marks the key, each use has such an annotation. A marked string such as `/*@__KEY__*/ ["a"]` becomes `[/*@__KEY__*/ "a"]`, because tools do not agree about the other positions. This includes the key of a property or a field with a decorated class without a name, which gets its name from the key. The methods with temporary keys, e.g. `_method`, have them in variables, so tools can also rename all properties that start with `_`. A key without quotes that starts or ends with `_`, e.g. the one of `@d _a() {}`, gets an annotation for its other uses even without a mark, because these are the names that tools usually rename. If a tool renames other names, mark them with `/*@__MANGLE_PROP__*/`. The annotations are comments, so this needs `keepComments`
  * The computed keys of ambient classes and abstract fields are not evaluated
* Decorators before code that cannot have them are an error with each decorator option, e.g. before a constructor, a static block, a function, an overload, an abstract method, `const a = 1`, or the parameter of a method in an object literal. SWC dropped them, applied them to other code or left them in the output. Legacy decorators cannot decorate private members, and ES decorators no fields with `abstract` or `declare`. `declare accessor x` is an error in each case, as in TypeScript. The legacy decorators of an ambient class, e.g. of `declare class A { @d x: number }`, no longer run. In JavaScript, the decorators of an exported class can also be before `export`, as in TypeScript
* The name of a class expression also belongs to its base class, e.g. in `(class A extends f(() => A) {})`, but not to its decorators. SWC looked for it around the class
* Nested base classes, decorators of classes and decorators of parameters no longer double the time and the memory with each level
* The names of functions in blocks stay as they are in non-strict code, e.g. in `{ let f = 1; { function f() {} } }`. SWC mixed up variables with the same name and renamed some of them, which could call another function or change `f.name`
* More invalid code is an error, also if the parser recovers from it. Examples are `!()`, `({ a = 1 })`, `let x; let x;`, `import(...a)`, `(...a, b) => 1`, two private members with the same name, two exports with the same name, a getter with the name `constructor`, `arguments` in a class field, `await` in the parameters of an async function, `if (a) class A {}`, and `with` or `'\8'` in strict code. Others are `(...a,) => 1`, `using let = a`, the string `"\u{1_2}"`, a name with such an escape sequence, a name that starts with an escaped joiner or `#`, such as `a.\u0023x`, `new import("m")`, a private name that is not on the left of `in`, and two import attributes with the same name or one with a number. The strings and names of imports, exports and import attributes follow these rules as well, even if CommonJS output or `varDeclImports` replaces the declaration, and so does the text of a classic JSX factory option. The name in `import { "\uD800" as a } from "m"` needs a complete surrogate pair. An ES module cannot have `return` or `new.target` outside of a function. A file is a module if it has an ES import or export, `import.meta`, or a media type or parse mode for modules. The output was not valid JavaScript. Regular expressions are not checked, and neither is code that TypeScript erases, or whether the names in export lists exist
* With `keepComments`, `transpile()` prints each comment once. If the code around a comment disappears, or SWC does not print comments at its position, e.g. after the brace in `{ /* a */ x: 1 }`, it moves to the next position that can hold it. The annotations `PURE`, `NO_SIDE_EFFECTS`, `INLINE`, `NOINLINE`, `KEY` and `MANGLE_PROP`, e.g. `/*#__PURE__*/`, stay right before the code that they precede and disappear with it, so that they never describe other code. This includes property names, e.g. `o./*@__MANGLE_PROP__*/p`, and the arguments of decorators. If the source and the JSX transform both mark an element as pure, one annotation is printed. Folded JSX notices stay in the generated JavaScript outside the HTML template. The output of a declaration file is empty and has no comments
* With `varDeclImports`, a computed property name in an erased conditional type can use an imported value even if an inferred type has the same spelling. A type-only use can therefore remove the runtime load
* An imported type can have the same name as a value of the file, also if the file only declares the value or if it is a `var` in a block, e.g. `import { P } from "./p"; declare const P: P`. With `varDeclImports`, and with a `var` in a block in each mode, the output declared the name twice or loaded the module of the type
* In a module, an operand can follow `await` on the next line, e.g. in `[...await` before `load()]`, unless `await` is the name of a member. In a script, `await` can be the name of a function or a list, also of a parameter, and a call, an index or a template can follow it on the next line. SWC ended the expression after `await`
* In a script, a static field can use the variable `await`, but V8 does not accept that. The output reads it in a function, e.g. `static x = (() => await)()`. An arrow function with a parameter of this name gets another one around it
* In non-strict code, the variable `let` keeps its parentheses where it would start a declaration, e.g. in `(let)[0] = 1` and `for ((let) of a) {}`
* Fixed TypeScript CommonJS modules
  * Forward references and closures resolve to the original alias. Merged and nested namespaces keep their value members. Type-only aliases and erased computed members no longer retain runtime loads
  * Side-effect imports load in source order after directives and before executable statements with either setting of `varDeclImports`. Explicit `require()` calls stay in place. Retained static import attributes, deferred imports and source imports produce a diagnostic
  * An exported alias named `__proto__` creates an own data property and leaves the prototype of `exports` intact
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
  * CommonJS output rejects top-level `await`, `await using`, `for await` and uses of `import.meta` with a source location. Dynamic `import()` and `await` in async functions still work
  * By default, `.ts` and `.tsx` use CommonJS for an external `import x = require()` or `export =` that remains after type-only and unused assignments are removed. ES output, including the default for `.mts`, reports an error for assignments that survive import elision. An unused or solely type-referenced import assignment can therefore disappear without an error. A runtime use or `verbatimModuleSyntax` keeps the binding and triggers the ES diagnostic
  * `import x = require()`, aliases such as `import x = A.B`, and `export =` in a declaration file, such as `.d.ts`, produce no code, as the rest of the file does
* Fixed `varDeclImports`
  * Named and default imports and named re-exports now throw `SyntaxError` if a requested runtime export is missing. The dependency has already evaluated, but the caller's body has not run. An existing export whose value is `undefined` remains valid. See [variable imports](../transpile.md#var-decl-imports) for serial loading, snapshot bindings and the effect of a callable `then` export
  * ES variable imports require a host that supports `await`. A surviving `import.meta` produces a diagnostic because the resulting script has no module context
  * The specifiers of types, e.g. `type T` in `import { type T } from "m"`, and `export type` re-exports were loaded at runtime. They are removed, as without `varDeclImports`
  * An import after the statements that used it was loaded after them. Imports and re-exports are loaded in their order before the other statements
  * `import defer` and `import source` lost their phase. They become `import.defer()` and `import.source()`. With `importsNotUsedAsValues=Preserve`, they also keep their bindings when used only in types
  * `import d, * as ns from "m"` imported the module twice
  * `export default class` without a name was removed with its static blocks and initializers. It is kept as a class expression, whose name is still `default`
  * `export default` of a name that is only a type, e.g. an interface, was kept as a read of the name. It is removed, as without `varDeclImports`
  * Ordinary imports used only in types, e.g. `Foo` in `let x: Foo`, are removed unless `verbatimModuleSyntax` is enabled. A name that the code does not use at all is still loaded, so that a REPL can use it later
  * A string after an import, e.g. `"use server"`, became a directive when the import was moved before it or removed. It stays an expression
  * The loads had no positions in the source map, and the comments before and after an import were dropped. The loads have the positions of their declarations, and the comments stay before and after them
* Fixed the precompile JSX transform
  * A file's `@jsxImportSource` overrides the configured default for template helpers and `createElement`
  * The renderer handles event props, `__self`, `__source`, script and style contents, and by default URL and style objects. Selecting a template prop in [`dynamicProps`](../transpile.md#jsx) opts into the runtime’s `jsxAttr()` semantics. For Preact, pass `href={url.href}` or omit `href` from the list to avoid losing the URL. Leave `style` off the list for nullable styles
  * SVG templates keep namespace and case distinctions such as `xmlns:xlink` and `filterRes`. The renderer handles names that it writes in lower case outside of SVG and at its root, e.g. `contentScriptType`. The renderer handles the whole SVG subtree when a descendant needs runtime context or contains `foreignObject`
  * It crashed on a dynamic property with an expression as its value
  * It declared the templates after an `export default` that used them, and before directives such as `"use client"`
  * In a CommonJS script, it used the runtime functions and templates without declaring them. It now requires them, as the automatic runtime does
  * A component whose name starts with `_`, `$` or a non-ASCII letter, e.g. `<_Component/>`, became an HTML string. As in the JSX transform, only a name that starts with a lowercase ASCII letter is an HTML element, and `<this/>` is `this`
  * It dropped an element or a fragment as a property value without braces, e.g. `icon=<Icon/>`, spread children, e.g. `{...items}`, and the children of a void element, e.g. `<img>{run()}</img>`, with the code in them. It now keeps them, as the automatic runtime does
  * A string literal child, e.g. `{"&"}`, was escaped for HTML in the `children` of a component, and twice in a template with other children. It is escaped once, and only in templates
  * An element with a `key` or a `ref` uses the runtime, and neither becomes a literal HTML attribute. With `ref` in `dynamicProps`, the template passes it to `jsxAttr()`, which can call `valueOf()` of the reference
  * Bare boolean attributes and literal booleans can be precompiled. The renderer handles other values. With Preact, `disabled={0}` and `checked=""` both produce present attributes, including when ARIA or data props are added
  * With several `key` attributes, only the last one was evaluated. Each one is evaluated, and the last one is the key. As in the automatic runtime, the key is evaluated after the other attributes and the children
  * An empty standalone fragment renders nothing. At a component boundary, each fragment, including an empty fragment, occupies one child slot and uses the runtime’s `Fragment`
  * A quoted `key`, `ref` or dynamic attribute was written as its JSX text, so that a backslash or a line break broke the code, and an entity such as `&amp;` was not decoded
  * A component without props got `null` as props, which React fails on. It gets `{}`, as in the automatic runtime
  * A key after a spread, e.g. `<C {...p} key="k"/>`, lost to the key in the spread. Such an element is created with `createElement()`, as in the automatic runtime. A key without a value fails, as in the automatic runtime
  * JSX line trimming preserves entity-encoded spaces and tabs as well as nonbreaking spaces. Template folding retains unpaired surrogate code units in expressions
  * Dynamic children use the renderer’s normal child handling. Objects avoid premature string conversion, frozen and shared arrays keep their contents, and strings are escaped once
  * The runtime handles form state, repeated props and boolean ARIA, data and enumerated attributes. Dynamic prop names are matched against the original JSX spelling, including names such as `xlink:href`. The renderer handles dynamic names that need translation, such as `htmlFor` and `className`. SVG-specific spelling applies inside SVG content and stops at HTML content under `foreignObject`
  * The children of a component keep their values, their types and their number, as in the automatic runtime, e.g. `<C>{1}{2}</C>` has `[1, 2]` instead of `"12"`. Elements and fragments passed to components as children or props retain their identity, including in arrays and conditional expressions
  * The props of a runtime call keep their JSX names, e.g. `className` and `onClick`. HTML names, such as `class`, are only in templates
  * An element with a `children` attribute is created by the runtime, which renders it as the content. It became an HTML attribute
  * A number in a template is written as JavaScript writes it, e.g. `1e+30` and `0` for `-0`
  * A prop named `__proto__` is a prop. It set the prototype of the props
  * In CommonJS, a top-level binding of `require` conflicts with a generated JSX runtime load. Both automatic JSX and precompilation report the binding location when JSX survives type erasure
  * The calls had no positions in the source map. They have the positions of their JSX
