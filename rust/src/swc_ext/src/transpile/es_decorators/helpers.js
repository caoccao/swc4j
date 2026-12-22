// The functions that the output of decorated classes calls. Each file gets the ones that it needs.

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
      extraInitializers.push(initializer);
    };
    const context = { kind };
    if (!isClass) {
      context.access = {};
      if (kind !== "setter") {
        context.access.get = access ? access.get : (object) => toObject(object)[name];
      }
      if (isField || isAccessor || kind === "setter") {
        context.access.set = access ? access.set : (object, value) => {
          toObject(object)[name] = value;
        };
      }
      context.access.has = access ? access.has : (object) => name in object;
      context.static = typeof target === "function";
      context.private = !!access;
    }
    context.name = name;
    context.addInitializer = addInitializer;
    context.metadata = metadata;
    const result = decorators[i + 1].call(decorators[i], isAccessor ? { get: value.get, set: value.set } : value, context);
    isFinished = true;
    if (isAccessor && isObject(result)) {
      value.get = toFunction(result.get) || value.get;
      value.set = toFunction(result.set) || value.set;
      const initializer = toFunction(result.init);
      if (initializer) {
        initializers.unshift(initializer);
      }
    } else if (toFunction(isAccessor && result !== void 0 ? null : result)) {
      if (isField) {
        initializers.unshift(result);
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
  Object.defineProperty(target, name, descriptor);
}

function _createMetadata(target) {
  const key = typeof Symbol === "function" ? Symbol.metadata : void 0;
  return key ? Object.create(Object.getPrototypeOf(target)[key] ?? null) : void 0;
}

// Adds a field to the final class, which another class can have declared.
function _defineField(target, name, value) {
  Object.defineProperty(target, name, { configurable: true, enumerable: true, value, writable: true });
}

function _defineMetadata(target, metadata) {
  if (metadata) {
    Object.defineProperty(target, Symbol.metadata, { configurable: true, enumerable: true, value: metadata, writable: true });
  }
}

function _defineMethod(target, name, descriptor) {
  Object.defineProperty(target, name, descriptor);
}

// A key that no other member of a class has.
function _hiddenKey() {
  return Symbol();
}

// The base class of a class whose private fields belong to an existing object.
function _returnObject(object) {
  return object;
}

function _runInitializers(receiver, initializers, value) {
  for (let i = 0; i < initializers.length; i++) {
    if (arguments.length > 2) {
      value = initializers[i].call(receiver, value);
    } else {
      initializers[i].call(receiver);
    }
  }
  return value;
}

// Removes a method with a hidden key, and gives its functions their names.
function _takeMethod(target, key, name) {
  const descriptor = Object.getOwnPropertyDescriptor(target, key);
  delete target[key];
  const text = typeof name !== "symbol" ? name : name.description === void 0 ? "" : "[" + name.description + "]";
  const setName = (part, prefix) => {
    if (descriptor[part]) {
      Object.defineProperty(descriptor[part], "name", { configurable: true, value: prefix + text });
    } else {
      delete descriptor[part];
    }
  };
  setName("get", "get ");
  setName("set", "set ");
  setName("value", "");
  return descriptor;
}
