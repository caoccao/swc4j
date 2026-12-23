// The functions that the output of decorated classes calls. Each file gets the ones that it needs. They call functions
// with `Reflect.apply()` and use objects without a prototype, because a program can add any property to its functions, or
// to the objects and arrays of all code.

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
      extraInitializers[extraInitializers.length] = initializer;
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
        initializers[initializers.length] = initializer;
      }
    } else if (toFunction(isAccessor && result !== void 0 ? null : result)) {
      if (isField) {
        initializers[initializers.length] = result;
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

// Calls a function, which can have a property `call` of its own.
function _call(target, receiver, ...args) {
  return Reflect.apply(target, receiver, args);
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

function _defineMetadata(target, metadata) {
  if (metadata) {
    Object.defineProperty(target, metadata.key, { __proto__: null, configurable: true, enumerable: true, value: metadata.value, writable: true });
  }
}

function _defineMethod(target, name, descriptor) {
  Object.defineProperty(target, name, descriptor);
}

// A key that no other member of a class has.
function _hiddenKey() {
  return Symbol();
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

// Names an anonymous class, unless it has a static member with this key.
function _setName(target, name) {
  const descriptor = Object.getOwnPropertyDescriptor(target, "name");
  if (!descriptor || descriptor.value === "" && !descriptor.writable) {
    const value = typeof name !== "symbol" ? name : name.description === void 0 ? "" : "[" + name.description + "]";
    Object.defineProperty(target, "name", { __proto__: null, configurable: true, value });
  }
}

// Removes a method with a hidden key, and gives its functions their names.
function _takeMethod(target, key, name) {
  const descriptor = Object.setPrototypeOf(Object.getOwnPropertyDescriptor(target, key), null);
  delete target[key];
  const text = typeof name !== "symbol" ? name : name.description === void 0 ? "" : "[" + name.description + "]";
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

// Converts the value of a computed key as a class does, but only once.
function _toKey(value) {
  const object = { [value]: 0 };
  return Object.getOwnPropertyNames(object)[0] ?? Object.getOwnPropertySymbols(object)[0];
}

// Lets the fields of a class use the base class of another one with `super`.
function _withSuper(target, owner) {
  Object.setPrototypeOf(target.prototype, Object.getPrototypeOf(owner));
  return target;
}
