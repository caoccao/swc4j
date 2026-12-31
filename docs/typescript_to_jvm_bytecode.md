# TypeScript to JVM Bytecode Compiler

## Overview

The TypeScript to JVM Bytecode Compiler is an experimental feature in swc4j that compiles TypeScript-like code directly into Java 17 bytecode. This allows you to write TypeScript-style code that executes as native Java classes on the JVM, combining TypeScript's syntax with Java's type system and performance.

## What is This Feature?

This feature provides a compiler that:

- **Parses TypeScript-like syntax** using SWC's parser
- **Performs type inference** on variables and expressions
- **Generates JVM bytecode** that can be loaded and executed directly
- **Supports Java primitive types** (`int`, `long`, `float`, `double`, `char`, `short`, `byte`, `boolean`) and their wrapper types (`Integer`, `Long`, `Float`, `Double`, `Character`, `Short`, `Byte`, `Boolean`)
- **Enables type annotations** on variables, parameters, and return types
- **Compiles classes, methods, constructors, fields, and expressions** into executable Java classes

### Key Capabilities

**Classes and Objects:**
- Compile TypeScript namespaces to Java packages, including nested namespaces and dotted names (`namespace com.math`). A name is looked up from the inner to the outer namespace
- Compile TypeScript classes to Java classes
- Class inheritance (`extends`) with method overriding and `super` calls
- Implement Java interfaces (`implements`) via `import { Runnable } from 'java.lang'` or type alias maps
- Abstract classes and methods
- Constructors with parameter properties (`constructor(public x: int)`). Constructor defaults can refer to earlier parameters and to captured variables in a class expression. Parameter properties precede ordinary fields in `JSON.stringify()`, object spreads and `for-in`. `super()` can be called in a branch, but each path has to call it once and before it uses `this`
- Constructor overloading and chaining (`this(...)`)
- A class without a constructor has the constructors of its superclass, as in TypeScript
- Method overloading (same name, different parameter types/arity). A method that overrides another one needs at least the same access and a compatible result
- Static fields, methods, and static initialization blocks
- Private methods and fields (ES2022 `#method` syntax), which can have the name of another member, and the check `#x in o`
- Class fields with initializers. A `readonly` field can only be assigned in the constructor or the initializer. A field that a subclass declares again is the same field, as in JavaScript. Without an initializer, it keeps the value of the superclass
- Getters and setters, which are used like fields. `get x()` and `set x(v)` become the Java methods `getX()` and `setX()`, or `isX()` for a `boolean`
- String literals as member names, and the return type `this`
- Index signatures, e.g. `[k: string]: any`, which allow members that the class does not declare
- Access modifiers (`public`, `private`, `protected`)
- Generics. The class files use type erasure, but the compiler knows the type arguments, e.g. `new Box<number>(1).get()` is a `double`, also if they are inferred from the arguments. This includes Java classes such as `HashMap<string, number>`. An explicit type argument list can omit trailing parameters with defaults. Calls and constructors apply defaults in declaration order to each type parameter left open by inference. An integer argument takes precedence over an unrelated default such as `T = String` and can widen to a numeric default such as `T = double`. Multiple paths to the same parent must agree on the expanded arguments
- Extend Java standard library classes (e.g., `java.util.ArrayList`, `java.lang.Exception`), whose protected members the class and its arrow functions can use
- Named and anonymous class expressions. A class that uses the variables around it can only be instantiated directly, e.g. `new (class { ... })()`
- Cross-namespace class instantiation with qualified names (`new com.math.Adder()`)

**Functions:**
- Standalone functions (compiled to static methods in a default `$` class), which other functions and classes can call by name
- Method parameters with type annotations
- Default and optional parameters (compiled to method overloads). An unannotated numeric parameter can take its type from a matching inherited signature. Otherwise its default value determines the type. When no other type is specified, `n = 2` gives `int` and `n = 2.0` gives `number`. With `n = 2`, even `n += 1.5` stores an integer. Use `n: number = 2` to accept fractions or keep fractional results. A default value can use earlier parameters. A function created as a default value can also capture a later parameter and read it after initialization. Passing `undefined` selects the default, also if a variable is only `undefined` at runtime, and in calls of functions in variables. `null` only selects it if the type of the parameter does not contain `null`. A parameter with a default value can precede required ones. A declared overload wins over a compiled one
- Rest parameters, which are lists unless they are declared as a Java array such as `...a: int[]`, and destructured parameters
- For TypeScript overload declarations followed by one implementation, the first matching declaration supplies the callback parameter types and the result type. An exact match takes precedence over one that omits optional members, converts numeric record keys to strings or unboxes a nullable number. A call must match a declaration. Matching includes object members, unions, list and record elements, generic arguments and `null`. If an argument with an unknown type leaves multiple declarations possible, the compiler uses the result type of the implementation. Optional calls, `super` calls and tagged templates follow the same rules.
- For methods with separate implementations the compiler tries conversions without boxing first, then with boxing, then rest parameters. If the type of an argument is only known at runtime and several overloads fit, the call is an error and needs a cast
- Variables and constants at the top level or in a namespace (compiled to static fields of the class `$`)
- Recursion and mutual recursion, also without a return type if one `return` does not depend on the function itself
- Arrow functions and closures, which share the captured variables and parameters with their surroundings. Each iteration of a loop has variables of its own. A function can use constants and functions that the block declares after it
- Arrow functions without a type implement the interface of `java.util.function` with exactly the same types, or a generated one with the method `call()`. Values are adapted when they move to a compatible function type, including a rest parameter that supplies the arguments of a fixed-arity function
- Functions and static methods as values, e.g. `list.map(parse)`, and named function expressions that call themselves. Every use of a name gives the same function, so `===` and `indexOf()` find it

**Type System:**
- Type inference for variables and expressions, including the members of objects, the elements of lists and the results of functions
- Type guards: `instanceof`, `typeof`, `in`, `Array.isArray()`, the comparison with a literal member of a union, a member that is `true` or `false`, functions with the result `x is T` or `asserts x is T`, and their combinations. They work in `if`, `switch`, conditional expressions and loops, after a branch that ends with `return`, `throw` or the call of a function with the result `never`, and in a constant such as `const isText = typeof x === "string"`, also if another constant has its value. A variable has the narrowed type until it is assigned. If a function that is called in between or another name of the same object can have changed a value, operators, conditions and conversions to the declared type use the value that it has at runtime
- Union and intersection types. Conditional expressions and lists of different object types can infer a union. Its common properties and methods are available even when the JVM type is `Object`. `T | null` and `T | undefined` have the type `T`, or its wrapper type for a primitive. The object type in `string & { __brand: "id" }` is only a mark. An intersection of interfaces exposes the members of all its parts and keeps the first interface in the JVM signature. An object literal cannot implement a class through an intersection cast.
- Explicit type annotations with Java types
- Primitive types and wrapper types (boxing/unboxing)
- Type aliases (`type MyInt = int`, also for arrays, functions and with type parameters, or via `typeAliasMap`). An object type alias used with `implements` or `extends`, or one that declares overloaded methods, becomes a JVM interface. An intersection used as a parent requires the members of each part
- `keyof T`, `T[K]`, `typeof x`, qualified queries such as `typeof config.db` and members of an enum as types. An integer index type such as `int` selects the element type of a tuple. Numeric records and index signatures keep their key type. The JVM represents an unresolved generic `keyof T` as `Object` so that callers can pass numbers or strings.
- Import Java types with `import { ArrayList } from 'java.util'` or `import { ArrayList as List } from 'java.util'`. Default imports and `import *` are not supported
- `as` type assertions, `as const`, whose lists and objects cannot be changed, and `satisfies`, which checks a value and gives types to the elements and the parameters of a literal. In a union, the type that fits the literal decides

**Control Flow:**
- `if` / `else if` / `else`
- `while` and `do-while` loops
- `for` loops (C-style, `for-in`, `for-of`). `for-of` accepts every `Iterable`, maps, arrays and strings
- `switch` statements with numbers, `bigint` values, strings, booleans, enum members, `null` and the constants of Java enums, also with labels of several types. Labels must be constant. They can use typed constants, static readonly fields with constant initializers, nested properties of `as const` objects and Java compile-time constants. Supported constant expressions include addition, subtraction, multiplication, bitwise operations, string concatenation and template literals. Labels can also use named null constants, negated booleans and arithmetic with `bigint` constants. All clauses share one scope. If the clauses cover all members of an enum or a union, including `null` if the type contains it, and leave the function, no `return` is necessary after them
- `try` / `catch` / `finally`. The type of a `catch` clause is a `Throwable`, `any` or `unknown`
- `break` and `continue`, also with several labels
- `throw`

**Expressions:**
- Arithmetic operators (`+`, `-`, `*`, `/`, `%`, `**`)
- Comparison operators (`==`, `!=`, `<`, `>`, `<=`, `>=`, `===`, `!==`). Objects, lists and maps are only equal to themselves, as in JavaScript, and so they are for `indexOf()`, `includes()` and `switch`. `5n === 5` is `false`, but `5n == 5` is `true`
- Logical operators (`&&`, `||`, `!`, `??`)
- Bitwise operators (`&`, `|`, `^`, `~`, `<<`, `>>`, `>>>`). A `number` is converted to an integer of 32 bits, and the result is a `number`. `int` and `long` have the rules of Java
- Unary operators (`-`, `+`, `!`, `~`, `++`, `--`)
- Assignment operators (`=`, `+=`, `-=`, `*=`, `/=`, `**=`, `<<=`, `&&=`, `||=`, `??=`, etc.) for variables, fields, array and list elements, and map entries
- Conditional (ternary) operator (`? :`)
- String concatenation
- Template literals
- Tagged template literals with function values and type arguments. Each source location has its own `TemplateStringsArray` and reuses it on every call. List methods such as `map()` and `join()` work on its strings
- Optional chaining (`?.`)
- `new` expressions with qualified names
- Member expressions and method calls
- `delete` for the entries of objects, maps and lists. The fields of a class and the properties of an interface cannot be deleted. If the type of the object is not known, this throws a `TypeError`

**Literals:**
- Numbers (`int`, `long`, `float`, `double`). A literal with a decimal point or an exponent is a `double`, e.g. `5.0` and `1e3`
- Strings (basic, escape sequences, character literals)
- Booleans (`true`, `false`)
- `null`
- BigInt (compiled to `BigInteger`, also the type `bigint`). A shift or a power whose result has more than 2^30 bits throws a `RangeError`. Unary plus preserves a BigInt. Mixing a BigInt with a floating-point operand in arithmetic, powers or shifts is a type error, including when a value has type `any`
- `undefined`, which is `null`, `NaN` and `Infinity`
- Regular expressions, which are translated to Java patterns with the meaning that they have in JavaScript. Constructs without a Java equivalent are errors
- Arrays
- Objects, which are maps, or instances of an interface of the program if this is the declared type. An object literal for an interface can have methods, accessors and spreads, and `this` is the object. If the object is spread, the methods of the new object use the new one
- Template literals

**TypeScript-Specific:**
- TypeScript interfaces compiled to Java interfaces
- Interface property declarations generate abstract getter/setter methods. A public field with the name of the property or an accessor implements them, and `p.x` calls them. An assignment to a property that is a `readonly` field or only has a getter in the class throws a `TypeError`
- The call of an optional method that an object does not have throws a `TypeError`. `o.m?.()` is `undefined`
- Interface extends (single and multiple)
- Optional properties of a primitive type, whose accessors have the wrapper type, because the value can be `undefined`, e.g. `x?: int` becomes `Integer getX()`. An optional property that an object does not have can be assigned later
- An accessor whose name is taken, e.g. for the property `X` next to `x`, or for `x` next to the method `getX()`, gets the name `get$X()` or `get$x()`, and the next free one with more `$` if this one is taken as well. A property has the same name in all interfaces of a program and in the classes that extend each other. When a class method or one of its default overloads conflicts with an inherited property accessor, the compiler gives the method a reserved JVM name
- The compiler also reserves JVM names for methods that conflict with final methods of `java.lang.Object`. A program can declare both `notify()` and `notify$()`. The property `class` uses the accessor `get$class()`
- An interface that only requires a numeric `length` accepts strings, lists and arrays
- Interfaces with an index signature still require their named members. Extra entries use the index value type and can be deleted. Declared interface properties, including optional ones, cannot be deleted, even in an intersection with a record
- TypeScript enums compiled to Java enums with `getValue()`, `values()`, `valueOf()` and `fromValue()`. The values are strings or fit into an `int`. In expressions, conditions, `typeof`, text, JSON and as keys, a member is used as its value, so members with the same value are equal, and `0` and `""` are false. The members of a string enum have the methods and the characters of strings, e.g. in a `for-of` loop. A number that is assigned to an enum becomes the member with this value. If there is none, this throws a `RangeError`
- `using` declarations (resource management)
- Destructuring patterns (array, object, rest)

### Current Limitations

- **Experimental**: This is an active development feature
- **JDK 17 only**: Currently targets Java 17 bytecode
- No async/await and no generators
- No function or class declarations inside functions. Use an arrow function or move the declaration outside the function
- Limited generic type parameter support at runtime (type erasure)
- No conditional types and no utility types such as `Partial<T>` and `Pick<T, K>`. The compiler also lacks the TypeScript built-ins `ReadonlyArray<T>`, `Readonly<T>`, `Iterable<T>`, `ArrayLike<T>` and `Function`. The members of a mapped type are not known
- Statements outside of functions and classes are not supported, except declarations
- A method of a value whose type is not known can only be called after a cast. Its members can be read and written. A member that an instance does not have is `undefined`, but it cannot be created unless the class has an index signature
- An integer literal is an `int`, also for a variable without a declared type. `5 / 2` is `2`, but `5.0 / 2` is `2.5`, and `h >>> 0` does not change an `int`. Declare the type `number` to calculate as in JavaScript
- A combination of flags such as `E.A | E.B` is no member of an enum. Declare the variable as `number` or `int`
- `null` and `undefined` are the same value. `typeof` returns `"object"` for it, but `typeof x === "undefined"` is true. A method that is called through an interface cannot tell an argument `undefined` in front of another argument from `null` if the type of the parameter contains `null`
- A variable or a function without a declared type has the narrowed type of its value. If other code has changed the value to another type since the type guard, this throws a `ClassCastException`. Declare the type of the variable or the result
- The list of a `for-of` loop cannot change during the loop, which throws a `ConcurrentModificationException`
- No getters, setters and methods in object literals without an interface type
- Case-insensitive regular expressions use Java Unicode case folding. Without the JavaScript `u` flag, this can match more characters than JavaScript does
- No methods of `RegExp` such as `test()`, and no regular expressions in `replace()` and `split()`. Use the methods of `java.util.regex.Pattern`

## Usage

### Quick Start

```java
import com.caoccao.swc4j.compiler.*;

// Create a compiler targeting JDK 17
ByteCodeCompiler compiler = ByteCodeCompiler.of(
        ByteCodeCompilerOptions.builder()
                .jdkVersion(JdkVersion.JDK_17)
                .build());

// Compile a TypeScript function
ByteCodeRunner runner = compiler.compile("""
        export function add(a: int, b: int): int {
          return a + b
        }""");

// Invoke the compiled function
ByteCodeClassRunner classRunner = runner.createStaticRunner("$");
int result = classRunner.invoke("add", 1, 2);
// result == 3
```

### Classes and Namespaces

```typescript
namespace com {
  export class Calculator {
    add(a: int, b: int): int { return a + b }
    multiply(a: double, b: double): double { return a * b }
  }
}
```

```java
ByteCodeRunner runner = compiler.compile(code);
ByteCodeClassRunner classRunner = runner.createInstanceRunner("com.Calculator");
int sum = classRunner.invoke("add", 3, 4);       // 7
double product = classRunner.invoke("multiply", 2.5, 4.0);  // 10.0
```

### Inheritance and Interfaces

```typescript
import { Runnable } from 'java.lang'

namespace com {
  export abstract class Shape {
    abstract area(): double
  }
  export class Circle extends Shape implements Runnable {
    radius: double
    constructor(r: double) {
      this.radius = r
    }
    area(): double { return 3.14159 * this.radius * this.radius }
    run(): void { }
  }
}
```

### TypeScript Interfaces

```typescript
namespace com {
  export interface Named {
    name: String
  }
  export interface Aged {
    age: int
  }
  export interface Person extends Named, Aged {
    greet(): String
  }
  export class Student implements Person {
    name: String = ""
    age: int = 0
    constructor(name: String, age: int) {
      this.name = name
      this.age = age
    }
    getName(): String { return this.name }
    setName(name: String): void { this.name = name }
    getAge(): int { return this.age }
    setAge(age: int): void { this.age = age }
    greet(): String { return this.name + " (" + this.age + ")" }
  }
}
```

### Extending Java Classes

```typescript
namespace com {
  export class MyList extends java.util.ArrayList<Object> {
    addItem(item: String): void {
      this.add(item)
    }
    getCount(): int {
      return this.size()
    }
  }
}
```

### Type Alias Map

```java
ByteCodeCompiler compiler = ByteCodeCompiler.of(
        ByteCodeCompilerOptions.builder()
                .jdkVersion(JdkVersion.JDK_17)
                .typeAliasMap(Map.of(
                        "int", "int",
                        "void", "void",
                        "String", "java.lang.String",
                        "Runnable", "java.lang.Runnable"))
                .build());
```

Note: calling `typeAliasMap()` on the builder **replaces** the default aliases (which include primitives, `String`, `Object`, etc.), so include all types the code needs.

### Debug Information

```java
ByteCodeCompiler compiler = ByteCodeCompiler.of(
        ByteCodeCompilerOptions.builder()
                .jdkVersion(JdkVersion.JDK_17)
                .debug(true)
                .sourceFileName("main.ts")
                .build());
```

The classes contain the line numbers, the variables with their scopes and the name of the source file, which is `$.ts` by default. Stack traces show them, e.g. `$.add(main.ts:2)`. A variable that a closure shares is in an array of one element, which a debugger shows as `x$holder`.

### Package Prefix

```java
ByteCodeCompiler compiler = ByteCodeCompiler.of(
        ByteCodeCompilerOptions.builder()
                .jdkVersion(JdkVersion.JDK_17)
                .packagePrefix("com.mycompany")
                .build());
```

## Technical Design

### Architecture

The compiler follows a **multi-phase compilation pipeline**:

![Bytecode Compiler Architecture](images/bytecode-compiler-architecture.jpg)

### Core Components

#### ByteCodeCompiler

The main entry point:

- `ByteCodeCompiler.of(options)`: Factory method to create a compiler
- `compile(String code)`: Compiles TypeScript code, returns `ByteCodeRunner`

#### ByteCodeRunner

Wraps the compiled bytecode and provides class loading:

- `createInstanceRunner(className, constructorArgs...)`: Create an instance and invoke methods
- `createStaticRunner(className)`: Invoke static methods
- `getClass(className)`: Get the loaded `Class<?>` object
- `getDefaultClass()`: Get the default `$` class

#### ByteCodeClassRunner

Wraps a loaded class for method invocation:

- `invoke(methodName, args...)`: Invoke a method with automatic parameter matching
- `getInstance()`: Get the underlying object instance

#### ASM Layer

Low-level bytecode generation:

- **ClassWriter**: Generates JVM class file structure (constant pool, methods, fields, attributes)
- **CodeBuilder**: Fluent API for JVM bytecode instructions

#### Processors (50+)

Specialized processors for each AST node type:

- **Expression Processors**: ArrayLiteral, Arrow, Assign, Binary, Call, Conditional, Function, Member, New, Unary, Update, OptionalChain, etc.
- **Statement Processors**: If, For, ForIn, ForOf, While, DoWhile, Switch, Try, Throw, Break, Continue, VarDecl, Using, etc.
- **Class Processors**: Class, ClassMethod, ClassExpr, PrivateMethod, BridgeMethod, Constructor
- **Module Processors**: DeclarationCollector, ImportDecl
- **Type Processors**: TypeResolver, MemberResolver, FunctionTypeResolver, VariableAnalyzer, TypeAliasCollector, ClassCollector, EnumCollector, TsInterfaceCollector

### Type System

**Primitive Types:**

| Type | JVM Descriptor | Size |
|------|---------------|------|
| `boolean` | Z | 1 byte |
| `byte` | B | 1 byte |
| `char` | C | 2 bytes |
| `short` | S | 2 bytes |
| `int` | I | 4 bytes |
| `long` | J | 8 bytes (2 slots) |
| `float` | F | 4 bytes |
| `double` | D | 8 bytes (2 slots) |

**Wrapper Types:** `Boolean`, `Byte`, `Character`, `Short`, `Integer`, `Long`, `Float`, `Double`, `String`, `Object`, `Number`

**Type Inference:**
- Integer literals → `int`, or `long` if they need it
- Decimal literals, also `5.0` and `1e3` → `double`
- String literals → `String`
- Boolean literals → `boolean`
- `null` → the type of the surroundings, or `Object` for a variable or a return value
- Variables → declared type, or type of the initializer. A number without a declared type gets a wider type if it is assigned a value that needs it, e.g. `let sum = 0; sum += 0.5` makes `sum` a `double`, also for fields and module variables. `let sum: int = 0` stays an `int`
- Conditional expressions, `&&`, `||` and `??` → common type of the operands
- Optional chains → type of the last member, with the wrapper type for a primitive, because the chain can be `null`
- Arrow functions → functional interface
- Elements of `Array<T>`, tuples and `Record<K, V>` → declared type
- Members of object literals and object types → type of the value or declared type
- Parameters of list callbacks → type of the elements
- `new` expressions → class type
- Constants and `readonly` fields without a declared type → their value, e.g. `readonly kind = "circle"` has the type `"circle"`
- Method calls → return type from registry or reflection

**Type Conversions:**
- Explicit annotations override inference (e.g., `const a: float = 123.456`)
- Automatic boxing/unboxing for wrapper types
- Primitive conversions to the type of the variable, the parameter or the return value, e.g. `let a: int = 5; a *= 2.5` sets `a` to `12`
- Narrow types wrap at their width, e.g. `127` of type `byte` becomes `-128` after `++`
- A literal that does not fit into its declared type is an error, e.g. `let b: byte = 300`. A cast such as `300 as byte` changes the value
- Elements of `Array<T>`, tuples and `Record<K, V>` are converted to the declared type when they are stored, e.g. `const r: Record<string, number> = {a: 1}` contains the `double` `1.0`
- An instance of a class or interface declared in the program can be used as `Record<string, any>`. Reading or writing an existing public property through the record accesses the original object. A generic function with this constraint can return the same instance.
- In a union such as `string | number`, numeric values are stored as doubles. An explicitly integral alternative preserves integer arithmetic
- Values whose type is not known have the type `Object`. The compiler converts them where a type is known, e.g. `let x: int = a[0]`, and calculates with their types at runtime, e.g. in `a[0] += 2`. Their members are the entries of a map, the elements of a list, or public fields and accessors
- A list that is assigned to a Java array such as `int[]` is copied, and a Java array that is assigned to a list as well
- An object that has the members of an interface of the program can be used as this interface, although its class does not implement it. The generated adapter changes the object itself, and it is equal to it. The arguments and the results of its methods are adapted, too, a method can have fewer parameters than the one of the interface, and the arguments select an overload at runtime. If a member is missing or no method fits, this is an error at compile time for a class, and the value `undefined` for a map. A cast back to the class gives the object itself, and a cast to another interface checks the object at runtime.
- A method or function property cannot accept a narrower numeric argument than its interface allows. For a method argument or property write checked at runtime, conversion to an integer raises a `TypeError` if it would change the value. Conversions to `float` and `double` allow floating-point rounding. For example, an `int` field exposed as `double` accepts `5` and rejects `2.5`.
- String concatenation via `StringBuilder`

**Text:** Template literals, `+`, `join()` and `toString()` write values as JavaScript does. A `double` without a fraction has no `.0`, the elements of a list are joined with commas, and an object literal uses its own `toString()` when present. Its default text is `[object Object]`. Other Java objects have the text of `toString()`.

**Conditions:** `if`, loops, `!`, `&&`, `||` and `? :` follow JavaScript. `null`, `0`, `NaN`, `""` and `false` are false, also as wrapper types.

**Objects:** An object literal without an interface type is a `LinkedHashMap`. Its keys are strings, and `Record<number, V>` has numbers as keys, which `o[1]` and `o["1"]` both find. Enum keys use their underlying string or number. An existing object or a parsed JSON object used as a numeric record keeps its identity. Reads, writes and deletion also recognize its string keys. Numeric records keep their key type when empty and treat both signs of zero as one key. `for-in` and `JSON.stringify()` write integer keys first, as in JavaScript. Spreads, `for-in` and `JSON.stringify()` use the public fields of an instance, but no accessors and no methods. Spread and object rest copy enumerable indexes of lists and strings. They read each member once in key order and skip keys deleted before their turn. A later member replaces an earlier one. The copy keeps extra members even when its interface does not declare them. `JSON.stringify()` calls `toJSON(key)` if the object has this method, before the replacer gets the value. A list as the replacer selects the members and their order. Returning `undefined` from a replacer writes `null` for that property because the two values share one representation. A function at the root produces the text `"undefined"`. Members are read as soon as they are written, and the ones that are left out are not read. Optional properties appear in creation order. An absent optional property is skipped and `in` returns false. Assigning explicit `null` to a nullable optional property creates it. The fields of a class always exist, so `undefined` is written as `null`.

**Errors:** `new Error("m")` creates a `JsError`, whose `name` and `message` can be assigned. An `Error` annotation or cast accepts a JVM exception, and `e instanceof Error` is true for it. Reading its `name` and `message` works. Assigning either property on a JVM exception throws a `TypeError`. A `NullPointerException` and a `ClassCastException` are a `TypeError`, and an `ArithmeticException` is a `RangeError`. `JSON.parse()` throws a `SyntaxError`.

**Lists:** An array literal without an array type is an `ArrayList`. As in JavaScript, reading an absent element and removing from an empty list return `null`, and setting an element or `length` after the end fills the gap with `null`. A `length` that is negative or no integer throws a `RangeError`. `in` finds the indexes, `length` and the methods of a list, and `l["1"]` is an element, but `l["01"]` is not. An empty element, e.g. in `[1, , 3]`, is `null`. The callbacks of `map()`, `filter()`, `reduce()` and other methods can take the index and the list, and the result of a predicate can have any type. An out-of-range index in `with()` throws a `RangeError`. Writing a non-index list property other than `length` or deleting `length` throws a `TypeError`. A tuple initializer must fit the declared length. Reading a required tuple position removed by a list operation throws a `RangeError`. The size of a Java array such as `int[]` is fixed.

## Testing

The compiler has 283 test files covering:

| Category | Count | Covers |
|----------|-------|--------|
| Class tests | 15+ | Basic, inheritance, constructors, fields, static, private, abstract, generics, implements, nested |
| Function tests | 9 | Basic, params, return types, inference, overloading, default params, varargs, without class |
| Arrow functions | 16 | Basic, body, closure, params, destructuring, generic, IIFE, nested, type inference |
| Binary expressions | 28 | Add, Sub, Mul, Div, Mod, bitwise, logical, comparison, shifts |
| Statements | 55+ | If/else, while, do-while, for, for-in, for-of, switch, try-catch, using, debugger |
| Literals | 30+ | Numbers, strings, booleans, null, BigInt, regex, arrays, objects, templates |
| TypeScript | 15+ | Interfaces, enums, type coverage, expressions |
| Other | 20+ | Patterns, optional chaining, super props, class expressions, conditional, unary, update |

## Tutorials

See the [Bytecode Compiler tutorials](tutorials/README.md) for a progressive guide from basics to advanced features.

## Troubleshooting

### Swc4jByteCodeCompilerException

A circular type parameter default, constraint, indexed access or computed name can depend on its own result. Break the cycle by supplying a concrete type or a constant value.

If you get a compilation exception:
- **"Unresolved type"** or **"cannot be found"**: Import the type with `import { X } from 'java.pkg'` or register it in `typeAliasMap`
- **"Cannot infer return type"** or **"cannot be inferred"**: Add an explicit return type annotation to the method
- **"depends on a function that depends on it"**: Functions of a block call each other. Add a return type to one of them
- **"because the type of ... is not known"**: Declare the type of the value, check it with `typeof` or `instanceof`, or cast it
- **"does not have exactly one abstract method"**: A function is assigned to an interface that is no function type
- **"cannot override"**: Use the same or a wider access and a compatible result, and do not mix static and other members, or fields and accessors
- **"Method not found"** or **"Constructor not found"**: Check parameter types match the method signature. All arguments have to fit
- **"has to return a value on every path"**: Add the missing `return` or `throw`
- **"is not abstract and does not implement"**: Implement the methods of the interface or of the abstract superclass
- **"is ambiguous"**: Cast the argument to the type of the overload
- **"is used before it has a value"**: Initialize the variable on every path
- **"does not fit the type"**: Use a larger type, or a cast with `as` if the value may change
- **"is not one of the values"**: A constant is assigned to a type such as `0 | 1` or `"a" | "b"` that does not contain it
- **"type arguments, but got"**: An explicit type argument list has too few or too many arguments
- **"is not accessible here"**: A private or protected member of another class is used
- **"Duplicate declaration"**: Two classes, interfaces, enums, variables or parameters of a scope have the same name
- **"cannot be converted to"**: Use a cast with `as`, or a variable of a fitting type
- **"does not satisfy the type"**: The value in front of `satisfies` does not have the members, the elements or the values of the type
- **"cannot follow an optional parameter"**: Move the required parameter to the front, or give the optional one a default value
- **"it is not mutable"**: A `const` variable is assigned
- **"but the limit is"**: Split the method or the program. The class file format allows 65,535 bytes of code and 255 parameter slots per method, and 65,535 constant pool entries per class

### VerifyError

The compiler checks the types of all values and calculates the stack map frames itself. If you get a `VerifyError`, it is a bug of the compiler. Please report it with the TypeScript code.

### ClassCastException

If you get a `ClassCastException` when invoking methods:
- Method returns wrong type — ensure type annotations match expected types

## Performance

- **Compilation time**: Parsing and bytecode generation add overhead
- **Runtime performance**: Generated bytecode runs at native JVM speed (same as compiled Java)
- **Memory**: Each compiled class consumes memory for bytecode and loaded class metadata

For production use, consider:
- Caching compiled `ByteCodeRunner` instances
- Using a custom parent ClassLoader for class unloading
- Monitoring memory usage

## Conclusion

The TypeScript to JVM Bytecode Compiler bridges TypeScript syntax and JVM execution. It supports classes, inheritance, interfaces, control flow, constructors, fields, generics, enums, and interoperability with Java standard library classes.

For questions or contributions, please visit the [swc4j GitHub repository](https://github.com/caoccao/swc4j).
