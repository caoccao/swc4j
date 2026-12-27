// The functions that the output of decorated classes calls. Each file gets the ones that it needs. They call functions
// with `Reflect.apply()` and use objects without a prototype, because a program can add any property to its functions, or
// to the objects, arrays, iterators and symbols of all code. It can even replace `Symbol`.

// Calls the decorators of a class or of a member, the last one first. Their list holds the receiver before each of
// them. Returns the final value of a class or a private member, and installs the one of any other method.
function _applyDecorators(target, name, kind, decorators, metadata, extraInitializers, initializers, access, descriptor) {
  "use strict";
  const isAccessor = kind === "accessor";
  const isClass = kind === "class";
  const isField = kind === "field";
  const part = kind === "getter" ? "get" : kind === "setter" ? "set" : "value";
  const isObject = (value) => typeof value === "function" || typeof value === "object" && value !== null;
  const toFunction = (value) => {
    if (value !== void 0 && typeof value !== "function") {
      throw new TypeError("A decorator of a " + kind + " can only return a function" + (isAccessor ? " in an object" : "") + " or undefined");
    }
    return value;
  };
  const toObject = (value) => {
    if (!isObject(value)) {
      throw new TypeError("The target of a decorator access must be an object");
    }
    return value;
  };
  // An argument does not get the name of a property, and only `has()` has one.
  const withoutName = (value) => value;
  // An assignment would call an inherited setter.
  const add = (list, value) => {
    Object.defineProperty(list, list.length, { __proto__: null, configurable: true, enumerable: true, value, writable: true });
  };
  const createAccess = () => {
    const get = withoutName((object) => access ? access.get(object) : toObject(object)[name]);
    const set = withoutName((object, value) => {
      if (access) {
        access.set(object, value);
      } else {
        toObject(object)[name] = value;
      }
    });
    const has = (object) => access ? access.has(object) : name in object;
    return kind === "setter" ? { set, has } : isAccessor || isField ? { get, set, has } : { get, has };
  };
  if (!isClass && !isField && !descriptor) {
    descriptor = Object.getOwnPropertyDescriptor(target, name);
  }
  let value = isClass ? target : isField ? void 0 : isAccessor ? { get: descriptor.get, set: descriptor.set } : descriptor[part];
  for (let i = decorators.length - 2; i >= 0; i -= 2) {
    let isFinished = false;
    const addInitializer = (initializer) => {
      if (isFinished) {
        throw new TypeError("addInitializer() can only be called while its decorator runs");
      }
      if (typeof initializer !== "function") {
        throw new TypeError("An initializer must be a function");
      }
      add(extraInitializers, initializer);
    };
    const context = isClass
      ? { kind, name, addInitializer, metadata: metadata?.value }
      : { kind, access: createAccess(), static: typeof target === "function", private: !!access, name, addInitializer, metadata: metadata?.value };
    const result = Reflect.apply(decorators[i + 1], decorators[i], [isAccessor ? { get: value.get, set: value.set } : value, context]);
    isFinished = true;
    if (isAccessor && isObject(result)) {
      value.get = toFunction(result.get) || value.get;
      value.set = toFunction(result.set) || value.set;
      const initializer = toFunction(result.init);
      if (initializer) {
        add(initializers, initializer);
      }
    } else if (toFunction(isAccessor && result !== void 0 ? null : result)) {
      if (isField) {
        add(initializers, result);
      } else {
        value = result;
      }
    }
  }
  if (isClass || isField || access) {
    return value;
  }
  if (isAccessor) {
    descriptor.get = value.get;
    descriptor.set = value.set;
  } else {
    descriptor[part] = value;
  }
  Object.defineProperty(target, name, Object.setPrototypeOf(descriptor, null));
}

// A function that has its receiver. Another value fails when it is called, after the evaluation of the arguments.
function _bind(target, receiver) {
  return typeof target === "function" ? (...args) => Reflect.apply(target, receiver, args) : target;
}

// Calls a function, which can have a property `call` of its own.
function _call(target, receiver, ...args) {
  return Reflect.apply(target, receiver, args);
}

// The constructor for the metadata of a type. Only a function can be one, and the name of a type can also stand for something
// else.
function _constructorOf(value) {
  return typeof value === "function" ? value : Object;
}

// The metadata of a class extends the one of its base class. A decorator can change `Symbol.metadata`.
function _createMetadata(target) {
  const key = typeof Symbol === "function" ? Symbol.metadata : void 0;
  if (!key) {
    return;
  }
  const base = Object.getPrototypeOf(target);
  // Without a base class, this is the prototype of all functions.
  const hasBase = base !== Object.getPrototypeOf(_createMetadata);
  return { key, value: Object.create(hasBase ? base[key] ?? null : null) };
}

// A property that only the code of a class can use.
function _createReference(get, set) {
  return {
    __proto__: null,
    get value() {
      return get();
    },
    set value(value) {
      set(value);
    }
  };
}

function _defineMetadata(target, metadata) {
  if (metadata) {
    Object.defineProperty(target, metadata.key, { __proto__: null, configurable: true, enumerable: true, value: metadata.value, writable: true });
  }
}

function _defineMethod(target, name, descriptor) {
  Object.defineProperty(target, name, descriptor);
}

// The arguments of a constructor for `super()`. Their own iterator uses the `next()` of all arrays.
function _iterate(args) {
  let i = 0;
  const next = () => i < args.length ? { __proto__: null, done: false, value: args[i++] } : { __proto__: null, done: true };
  return { __proto__: null, [Object.getOwnPropertySymbols(args)[0]]: () => ({ __proto__: null, next }) };
}

// Only the temporal dead zone can prevent reading a local variable.
function _readLocal(read) {
  try {
    return read();
  } catch {}
}

// The value of a name that other code declares, or that has no value yet. The metadata of a class can do without it. But the
// getter of a global object can also fail, and the program has to know that. Nothing else runs if the name has a value.
function _readName(read, globalName) {
  try {
    return read();
  } catch (error) {
    // Only an error of the engine itself can mean a missing name. The program can have replaced each of the functions that
    // tell the prototype of an error, so each result is compared with the real prototypes, which `instanceof` uses.
    const readers = [(value) => Reflect.getPrototypeOf(value), (value) => Object.getPrototypeOf(value), (value) => value.__proto__];
    const isReferenceError = (reference, other) => {
      for (let i = 0; i < readers.length; i++) {
        const Errors = function () {};
        try {
          Errors.prototype = readers[i](reference);
          if (!(reference instanceof Errors) || other instanceof Errors) {
            continue;
          }
        } catch {
          continue;
        }
        return error instanceof Errors && readers[i](error) === Errors.prototype;
      }
      return false;
    };
    let isMissing = false;
    try {
      let missing = missing;
    } catch (reference) {
      try {
        null.missing;
      } catch (other) {
        // The error can be a proxy, whose own errors must not replace it.
        try {
          isMissing = isReferenceError(reference, other);
        } catch {}
      }
    }
    if (isMissing) {
      // The getter still exists, unless it deleted itself or `globalThis` is another object.
      try {
        isMissing = !(globalName in globalThis);
      } catch {}
    }
    if (!isMissing) {
      throw error;
    }
  }
}

// The base class of a class whose fields belong to an existing object.
function _returnObject(object) {
  return object;
}

// Runs the functions that change the value of a field, the last one first, or the ones of `addInitializer()`.
function _runInitializers(receiver, initializers, value) {
  if (arguments.length > 2) {
    for (let i = initializers.length - 1; i >= 0; i--) {
      value = Reflect.apply(initializers[i], receiver, [value]);
    }
    return value;
  }
  for (let i = 0; i < initializers.length; i++) {
    Reflect.apply(initializers[i], receiver, []);
  }
}

// TypeScript uses the empty string for both absent and empty symbol descriptions. A static member can hide the constructor name.
function _setName(target, name) {
  if (typeof name === "symbol") {
    // Let the engine read the symbol description without invoking a user-defined getter.
    const { name: text } = { [name]: () => {} }[name];
    name = text === "[]" ? "" : text;
  }
  const descriptor = Object.getOwnPropertyDescriptor(target, "name");
  if (!descriptor || descriptor.value === "" && !descriptor.writable) {
    Object.defineProperty(target, "name", { __proto__: null, configurable: true, value: name });
  }
  return name;
}

// Removes a method with a temporary key, and gives its functions their names.
function _takeMethod(target, key, name) {
  const descriptor = Object.setPrototypeOf(Object.getOwnPropertyDescriptor(target, key), null);
  delete target[key];
  const { name: text } = { [name]: () => {} }[name];
  const setName = (part, prefix) => {
    if (descriptor[part]) {
      Object.defineProperty(descriptor[part], "name", { __proto__: null, configurable: true, value: prefix + text });
    } else {
      delete descriptor[part];
    }
  };
  setName("get", "get ");
  setName("set", "set ");
  setName("value", "");
  return descriptor;
}

// Converts the value of a computed key as a class does, but only once. A class has a prototype already, which only
// matters for the key of a static member that moves.
function _toKey(value, isStatic) {
  const object = { [value]: 0 };
  const names = Object.getOwnPropertyNames(object);
  const key = names.length > 0 ? names[0] : Object.getOwnPropertySymbols(object)[0];
  if (isStatic && key === "prototype") {
    throw new TypeError("Classes may not have a static property named 'prototype'");
  }
  return key;
}

// Lets the code of an `eval()` in the fields of a class use the base class of another one with `super`, which can change
// at any time.
function _withSuper(target, owner) {
  "use strict";
  const run = (method, receiver) => Reflect.apply(method, receiver, []);
  Object.setPrototypeOf(target.prototype, new Proxy({}, {
    __proto__: null,
    get: (_, key, receiver) => run({ __proto__: Object.getPrototypeOf(owner), get() { return super[key]; } }.get, receiver),
    set: (_, key, value, receiver) => {
      run({ __proto__: Object.getPrototypeOf(owner), set() { super[key] = value; } }.set, receiver);
      return true;
    }
  }));
  return target;
}
