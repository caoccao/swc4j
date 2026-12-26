# Transform

`transform()` transforms the code, but does not transpile the code.

## Features

* Minify the code
* Generate the source map
* Inline source code in the source map
* Keep the comments
* Escape non-ASCII characters where the syntax permits
* Specify the target ES version
* Update the AST via plugins on-the-fly

## Options

The following options are shared with [Parse](parse.md).

* Media Type
* Parse Mode
* Plugin Host
* Specifier

### ASCII Only

With `asciiOnly=true`, the generator escapes non-ASCII characters in ordinary strings and uses numeric character references in JSX text and quoted attribute values. A JSX attribute with a non-ASCII name becomes a spread with a quoted property key when this preserves evaluation order.

JSX tag names cannot contain JavaScript escapes. A non-ASCII tag name such as `<A.é/>` or `<svg:é/>` produces a located error. The same applies to a non-ASCII attribute before `key` if introducing a spread would change how the automatic JSX runtime evaluates the props, children and key. For example, `<div é="hi" key={read()}/>` needs `asciiOnly=false`. An existing spread before the key already selects the spread-aware runtime call.

Tagged templates preserve their raw spelling because the tag can read `strings.raw`. For example, `` tag`é` `` keeps the literal character. Retained comments also keep their original text. If your destination requires ASCII bytes, check the final output before writing it.

### Emit Assert for Import Attributes

It determines whether to emit assert for import attributes. Defaults to `false`.

### Inline Sources

It determines whether the sources to be inlined in the source map. Defaults to `true`.

### Keep Comments

Keeps comments in the output. Existing source map directives are removed in every source map mode. Defaults to `false`.

### Minify

It determines whether to minify the code. Defaults to `true`.

### Omit Last Semi

Omits optional trailing semicolons, including at the end of blocks. An empty loop or conditional body such as `while (ready);` keeps its required semicolon. Defaults to `false`.

### Source Map

It determines how and if source maps should be generated. Defaults to `Inline`. The values are as follows:

| Source Map Option | Description                                             |
| ----------------- | ------------------------------------------------------- |
| Inline            | Source map should be inlined into the source. (Default) |
| Separate          | Source map should be generated as a separate file.      |
| None              | Source map should not be generated at all.              |

### Target

The target runtime environment. This defaults to `EsVersion.Latest` because it preserves input as much as possible.

Note: This does not verify if output is valid for the target runtime. e.g. `const foo = 1;` with `EsVersion.Es3` will emit as `const foo = 1` without verification. This is because it's not a concern of the code generator.

The values are as follows:

| ES Version | Name   |
| ---------- | ------ |
| ES3        | es3    |
| ES5        | es5    |
| ES2015     | es2015 |
| ES2016     | es2016 |
| ES2017     | es2017 |
| ES2018     | es2018 |
| ES2019     | es2019 |
| ES2020     | es2020 |
| ES2021     | es2021 |
| ES2022     | es2022 |
| ES2023     | es2023 |
| ES2024     | es2024 |
| ESNext     | esnext |
