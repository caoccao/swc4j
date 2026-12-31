# Source Map

swc4j provides comprehensive support for JavaScript/TypeScript source maps through the `SourceMapUtils` class, enabling accurate mapping between generated code and original source code for debugging and error tracking.

## Overview

Source maps are JSON files that map positions in generated/transformed JavaScript code back to their original positions in the source TypeScript/JavaScript files. This is essential for:

- **Debugging transformed code** - Step through original source code when debugging minified/transpiled code
- **Error reporting** - Display errors at their original source locations
- **Code coverage** - Map coverage data from generated code back to source files
- **Development tools** - Enable browser DevTools to show original source code

swc4j's `SourceMapUtils` class parses [Source Map Revision 3](https://sourcemaps.info/spec.html) format and provides efficient position mapping with lazy parsing for optimal performance.

## What is a Source Map?

A source map is a JSON file with the following structure:

```json
{
  "version": 3,
  "sources": ["original.ts", "utils.ts"],
  "sourcesContent": ["const x = 1;", "export function fn() {}"],
  "names": ["myVar", "myFunc"],
  "mappings": "AAAA,SAAS,GAAG;ECAZ,OAAO"
}
```

**Key Fields:**

- `version` - Source map format version (swc4j supports version 3)
- `sources` - Array of original source file paths
- `sourcesContent` - Array of original source file contents (can contain `null`)
- `names` - Array of identifier names from the original code (can contain `null`)
- `mappings` - VLQ-encoded string representing position mappings

### VLQ Encoding

The `mappings` field uses **Variable-Length Quantity (VLQ)** encoding with Base64:

- Each segment represents a mapping from generated position to original position
- Segments are comma-separated within a line, lines are semicolon-separated
- Values are delta-encoded (relative to previous values)

**Segment Types:**

- **1 field**: `[generatedColumn]` - Position marker without source mapping
- **4 fields**: `[generatedColumn, sourceIndex, originalLine, originalColumn]`
- **5 fields**: `[generatedColumn, sourceIndex, originalLine, originalColumn, nameIndex]`

## Use Cases

### 1. Parsing Transform Output Source Maps

```java
import com.caoccao.swc4j.Swc4j;
import com.caoccao.swc4j.enums.Swc4jMediaType;
import com.caoccao.swc4j.enums.Swc4jSourceMapOption;
import com.caoccao.swc4j.options.Swc4jTransformOptions;
import com.caoccao.swc4j.outputs.Swc4jTransformOutput;
import com.caoccao.swc4j.utils.SourceMapUtils;

Swc4j swc4j = new Swc4j();

// Transform TypeScript with source map generation
String code = "const add = (a: number, b: number) => a + b;";
Swc4jTransformOptions transformOptions = new Swc4jTransformOptions()
    .setMediaType(Swc4jMediaType.TypeScript)
    .setSourceMap(Swc4jSourceMapOption.Separate);
Swc4jTransformOutput output = swc4j.transform(code, transformOptions);

// Parse the source map
SourceMapUtils sourceMap = SourceMapUtils.of(output.getSourceMap());

System.out.println("Sources: " + sourceMap.getSourceFilePaths());
System.out.println("Mappings: " + sourceMap.getMappings());
```

### 2. Mapping Generated Positions to Original Code

```java
// Get mapping for position in generated code (0-based line and column)
SourceMapUtils.SourceNode node = sourceMap.getNode(0, 15);

if (node != null) {
    System.out.println("Generated position: " +
        node.generatedPosition.line + ":" + node.generatedPosition.column);
    System.out.println("Original position: " +
        node.originalPosition.line + ":" + node.originalPosition.column);
    System.out.println("Source file: " +
        sourceMap.getSourceFilePaths().get(node.sourceFileIndex));

    // Check if this position has an associated name
    if (node.nameIndex >= 0) {
        System.out.println("Original name: " +
            sourceMap.getNames().get(node.nameIndex));
    }
}
```

### 3. Error Location Mapping

```java
/**
 * Map an error from generated code back to original source.
 */
public void reportError(String sourceMapJson, int errorLine, int errorColumn, String message) {
    SourceMapUtils sourceMap = SourceMapUtils.of(sourceMapJson);
    SourceMapUtils.SourceNode node = sourceMap.getNode(errorLine, errorColumn);

    if (node != null) {
        String sourceFile = sourceMap.getSourceFilePaths().get(node.sourceFileIndex);
        int originalLine = node.originalPosition.line;
        int originalColumn = node.originalPosition.column;

        System.err.printf("Error in %s at line %d, column %d: %s%n",
            sourceFile, originalLine + 1, originalColumn + 1, message);

        // Optionally show the original source code line
        String sourceContent = sourceMap.getSourceContents().get(node.sourceFileIndex);
        if (sourceContent != null) {
            String[] lines = sourceContent.split("\\r\\n|[\\r\\n\\u2028\\u2029]", -1);
            if (originalLine < lines.length) {
                System.err.println("  " + lines[originalLine]);
            }
        }
    } else {
        System.err.printf("Error at generated position %d:%d: %s%n",
            errorLine + 1, errorColumn + 1, message);
    }
}
```

### 4. Lazy Parsing for Performance

```java
// SourceMapUtils uses lazy parsing - mappings are only decoded on demand
SourceMapUtils sourceMap = SourceMapUtils.of(largeSourceMapJson);

// Decoding starts at line zero and stops at the requested line
SourceMapUtils.SourceNode node1 = sourceMap.getNode(5, 10);  // Parses lines 0-5

// Subsequent requests for earlier lines use cached data
SourceMapUtils.SourceNode node2 = sourceMap.getNode(3, 8);   // Uses cached line 3

// Later lines trigger incremental parsing
SourceMapUtils.SourceNode node3 = sourceMap.getNode(100, 20); // Parses lines 6-100
```

## API Reference

### SourceMapUtils

**Factory Method:**

```java
static SourceMapUtils of(String sourceMapJson)
```

The factory reads one JSON object. It throws `IllegalArgumentException` for invalid JSON, missing required fields, unsupported versions or invalid field types.

- `version` must be a JSON number equal to 3. Both `3.0` and `3e0` work. The string `"3"` is invalid.
- `sources` must be an array. An empty array is valid.
- `mappings` must be a string. An empty string has no mapped positions.
- `names` and `sourcesContent` are optional arrays. Missing names default to an empty list. Missing source text is padded with `null` up to the number of sources. Array entries may be strings or `null`.

For example, `{"version":3.0,"sources":[],"mappings":""}` is valid and `getNode(0, 0)` returns `null`. Mapping segments are checked on demand, so a lookup can also throw `IllegalArgumentException`.

**Query Methods:**

```java
SourceNode getNode(int line, int column)
SourceNode getNode(SourcePosition position)
```

Both methods use zero-based lines and columns. On the requested line, the decoder selects the last segment at or before the requested column. The last duplicate wins. A mapped segment adds the distance from its generated start to its original column. A one-field segment marks an unmapped region until the next mapping on that line.

The decoder has no generated line lengths and does not check original text bounds. With mappings `"AAAA"` and original text `"x"`, `getNode(0, 100)` returns original column 100. Check the actual line and column against the source text before slicing it. Interpolation beyond `Integer.MAX_VALUE` throws `IllegalArgumentException`.

**Accessor Methods:**

```java
List<String> getSourceFilePaths()    // May contain null elements
List<String> getSourceContents()     // May contain null elements
List<String> getNames()               // May contain null elements
String getMappings()                  // Raw VLQ-encoded mappings string
```

### SourceNode

Represents a mapping between generated and original code positions.

**Fields:**

```java
SourcePosition generatedPosition    // Position in generated code
SourcePosition originalPosition     // Position in original source
int sourceFileIndex                 // Index into sources array (0-based)
int nameIndex                       // Index into names array (0-based, or -1 if no name)
```

**Factory Methods:**

```java
static SourceNode of()
static SourceNode of(SourceNode node)
static SourceNode of(SourcePosition originalPosition, SourcePosition generatedPosition)
static SourceNode of(SourcePosition originalPosition, SourcePosition generatedPosition, int sourceFileIndex)
static SourceNode of(SourcePosition originalPosition, SourcePosition generatedPosition, int sourceFileIndex, int nameIndex)
```

### SourcePosition

Represents a position in source code (0-based line and column).

**Fields:**

```java
int line      // 0-based line number
int column    // 0-based column number
```

**Factory Methods:**

```java
static SourcePosition of()                          // Returns (0, 0)
static SourcePosition of(int line, int column)
static SourcePosition of(SourcePosition position)   // Copy constructor
```

## Technical Details

### VLQ Decoding

SourceMapUtils implements the Source Map Revision 3 VLQ decoding algorithm:

1. **Base64 decoding** - Each character maps to a 6-bit value (0-63)
2. **Continuation bit** - Bit 5 indicates if more digits follow
3. **Sign bit** - Bit 0 of the final value indicates sign
4. **Delta encoding** - Values are relative to previous segment

Example VLQ decoding:

- `A` = `0` → Binary `000000` → Decimal `0`
- `C` = `2` → Binary `000010` → Decimal `1` (after sign bit processing)
- `AAAA` = `[0, 0, 0, 0]` → Generated column +0, source index +0, original line +0, original column +0

### Null Preservation

The source map specification allows `null` values in arrays to indicate missing or unavailable data. SourceMapUtils preserves these nulls to maintain correct index alignment:

```java
var sourceMap = SourceMapUtils.of("""
    {
      "version": 3,
      "sources": ["file1.js", null, "file3.js"],
      "sourcesContent": ["content1", null, "content3"],
      "mappings": ""
    }
    """);
var sources = sourceMap.getSourceFilePaths();
var contents = sourceMap.getSourceContents();
System.out.println(sources.get(1));  // null
System.out.println(contents.get(1)); // null
System.out.println(sources.get(2));  // file3.js
System.out.println(contents.get(2)); // content3
```

### Index Bounds Checking

SourceMapUtils validates all indices during parsing:

- **sourceFileIndex**: Must be `>= 0` and `< sources.length`
- **nameIndex**: Must be `>= -1` (where `-1` means "no name") and `< names.length`

Invalid indices throw `IllegalArgumentException` with descriptive error messages.

### Performance Characteristics

The first lookup decodes all lines through the requested line, including every segment of that line. Later lookups beyond the cache decode only the additional lines. A lookup at column 0 of a single-line bundle with 100,001 segments still decodes all 100,001 segments.

* Decoding costs `O(C + S + L)` for the newly visited lines, where `C` counts encoded characters, `S` counts segments and `L` counts lines. Each out-of-order line with `M` segments also costs up to `O(M log M)` to sort.
* Searching a cached line with `M` segments costs `O(log M)` by binary search. An empty line takes constant time.
* In addition to the mappings string and source tables, the cache uses space proportional to the total number of decoded lines and segments, including unmapped markers.

## Common Patterns

### Pattern 1: Full Source Map Information

```java
SourceMapUtils sourceMap = SourceMapUtils.of(sourceMapJson);

// Get complete mapping information
SourceNode node = sourceMap.getNode(line, column);
if (node != null) {
    String sourceFile = sourceMap.getSourceFilePaths().get(node.sourceFileIndex);
    String sourceContent = sourceMap.getSourceContents().get(node.sourceFileIndex);
    String originalName = node.nameIndex >= 0
        ? sourceMap.getNames().get(node.nameIndex)
        : null;

    System.out.printf("Position %d:%d in generated code maps to:%n",
        node.generatedPosition.line, node.generatedPosition.column);
    System.out.printf("  File: %s%n", sourceFile);
    System.out.printf("  Position: %d:%d%n",
        node.originalPosition.line, node.originalPosition.column);
    if (originalName != null) {
        System.out.printf("  Name: %s%n", originalName);
    }
}
```

### Pattern 2: Handling Null Sources

```java
SourceNode node = sourceMap.getNode(line, column);
if (node != null) {
    String sourceFile = sourceMap.getSourceFilePaths().get(node.sourceFileIndex);
    String sourceContent = sourceMap.getSourceContents().get(node.sourceFileIndex);

    // Handle potential null values
    if (sourceFile != null && sourceContent != null) {
        // Both source file path and content available
        displaySourceContext(sourceFile, sourceContent, node.originalPosition);
    } else if (sourceFile != null) {
        // Only file path available, content is null
        System.out.println("Source: " + sourceFile + " (content not available)");
    } else {
        // Source file path is null
        System.out.println("Source information not available");
    }
}
```

### Pattern 3: Looking Up Range Endpoints

Look up the two endpoints independently. A matching source file at both ends leaves the interior unknown.

```java
public void printEndpoint(SourceMapUtils map, int line, int column) {
    SourceNode node = map.getNode(line, column);
    if (node == null) {
        System.out.printf("%d:%d is unmapped%n", line, column);
    } else {
        System.out.printf("%d:%d maps to %s at %d:%d%n", line, column,
                map.getSourceFilePaths().get(node.sourceFileIndex),
                node.originalPosition.line, node.originalPosition.column);
    }
}
```

With sources `["a", "b"]`, the mappings `"AAAA,CCAA,CDAA"` select `a`, `b`, then `a` at columns 0, 1 and 2. With `"AAAA,C,CAAA"`, the middle column is unmapped. In both examples, `printEndpoint(map, 0, 0)` and `printEndpoint(map, 0, 2)` report `a`. Mapping the entire range requires inspecting every intervening line and segment boundary and splitting at source changes and unmapped regions.

## Integration with swc4j

Use the imports from the first example. Select `Separate` to read the map from `getSourceMap()`.

```java
Swc4j swc4j = new Swc4j();
String code = "const value: number = 42;";
Swc4jTransformOptions options = new Swc4jTransformOptions()
    .setMediaType(Swc4jMediaType.TypeScript)
    .setSourceMap(Swc4jSourceMapOption.Separate);
Swc4jTransformOutput output = swc4j.transform(code, options);
SourceMapUtils sourceMap = SourceMapUtils.of(output.getSourceMap());
```

With `Inline`, `getSourceMap()` returns `null`. Debuggers can read the data URL in `getCode()` directly. To decode it in Java, continue the example with the same input and options.

```java
var inline = swc4j.transform(code, options.setSourceMap(Swc4jSourceMapOption.Inline));
String generated = inline.getCode();
String prefix = "//# sourceMappingURL=data:application/json;base64,";
int offset = generated.lastIndexOf(prefix);
if (offset >= 0) {
    String data = generated.substring(offset + prefix.length()).trim();
    byte[] bytes = java.util.Base64.getDecoder().decode(data);
    var inlineMap = SourceMapUtils.of(new String(bytes, java.nio.charset.StandardCharsets.UTF_8));
    System.out.println(inlineMap.getSourceFilePaths());
}
```

**Source Map Options:**

- `Swc4jSourceMapOption.None` - No source map generated
- `Swc4jSourceMapOption.Inline` - Source map embedded in output code
- `Swc4jSourceMapOption.Separate` - Source map returned separately

## Error Handling

### Invalid JSON or Mappings

Keep construction and lookup inside the same handler. For example, a map with `"mappings":"!"` fails when the first line is decoded.

```java
try {
    SourceMapUtils sourceMap = SourceMapUtils.of(sourceMapJson);
    var node = sourceMap.getNode(line, column);
    if (node != null) {
        System.out.println(node.originalPosition.line);
    }
} catch (IllegalArgumentException e) {
    System.err.println("Invalid source map: " + e.getMessage());
}
```

- Construction checks the required numeric `version` equal to 3, the `sources` array and the `mappings` string. Empty sources are valid. The optional `names` and `sourcesContent` arrays are checked when present.
- Lookup checks VLQ encoding, segment lengths and source and name indices as it decodes each line.

### Position Not Found

`getNode` returns `null` for a negative index, a missing line, a column before the first segment or a position in an explicitly unmapped region. Whitespace can inherit a mapping. A large column can also inherit one, even past the end of the line.

```java
SourceNode node = sourceMap.getNode(line, column);
if (node == null) {
    System.out.println("No source mapping for this position");
}
```

## Best Practices

1. **Cache SourceMapUtils instances** - Parsing is lazy but initial setup has overhead
2. **Check for null** - Source file paths, contents, and names can be `null`
3. **Use 0-based indices** - All positions and indices are 0-based
4. **Validate nameIndex** - Check `>= 0` before accessing names array
5. **Handle missing mappings** - Not all generated positions have source mappings

## Limitations

- Only Source Map Revision 3 is supported (version 3)
- Source map must be valid JSON
- All VLQ segments must be properly encoded
- Large source maps are parsed incrementally but still consume memory for cached lines

## References

- [Source Map Revision 3 Specification](https://sourcemaps.info/spec.html)
- [Source Map Introduction](https://developer.mozilla.org/en-US/docs/Tools/Debugger/How_to/Use_a_source_map)
- [VLQ Encoding Explanation](https://www.lucidchart.com/techblog/2019/08/22/decode-encoding-base64-vlqs-source-maps/)

## See Also

- [Transform](../transform.md) - Generate source maps during transformation
- [Transpile](../transpile.md) - TypeScript transpilation with source maps
- [Parse](../parse.md) - Parse JavaScript/TypeScript code
