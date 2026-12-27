// The functions that the output needs to read constant enums of objects without a known type. Each file gets its own names for
// them. Other code can change or remove each function of the engine, or run code of its own when something reads it. So this
// file has no global name, and it uses the syntax of the language instead of such a function.
//
// A constructor can return any object, which is `this` in the class that extends it. This gives a function or a private field
// an object without `call()` or a property.

// A private field has the enums of a namespace, because the program can see each property of an object.
var _constants = class Table extends class {
  constructor(object) {
    return object;
  }
} {
  // The number of the entry, and how many ones there are.
  #entry;
  #enums;
  static #count = 0;
  static version = "swc4j 3";

  constructor(object, enums) {
    super(object);
    this.#entry = ++Table.#count;
    this.#enums = enums;
  }

  static count() {
    return Table.#count;
  }

  static get(object) {
    const isObject = typeof object === "function" || typeof object === "object" && object !== null;
    return isObject && #enums in object ? object.#enums : void 0;
  }

  // Whether the object got its enums after there were `count` entries.
  static isNew(object, count) {
    return object.#entry > count;
  }

  // Engines can refuse a private field for an object that no one can extend.
  static set(object, enums) {
    try {
      new Table(object, enums);
    } catch {}
  }
};

// The optional call that is about to read its method. A getter can start other ones, which are done before it ends.
var _call;

// The object in the middle of an optional chain, which the next expression takes at once.
var _link;

// The object without a method, for a call of `(o?.m)()`.
var _none = { __proto__: null };

// Adds enums to a namespace, which other scripts can extend.
function _addEnums(object, enums) {
  let known = _constants.get(object);
  if (!known) _constants.set(object, known = { __proto__: null });
  for (const name in enums) known[name] = { __proto__: null, ...known[name], ...enums[name] };
}

// Runs before the first argument of a call, so only if the method exists.
function _called() {
  _call.isCalled = true;
  _call = _call.outer;
}

// Returns the enum `name` of the namespace `object` if it has the constant `member`, or the property of the object. The
// lookup runs no getter of the program, and no proxy.
function _enumOf(object, name, member) {
  // Another module can call a function of this one before the variables have a value.
  const enums = _constants?.get(object);
  if (!enums) return object[name];
  if (typeof name === "object" || typeof name === "function") return _enumOfKey(object, enums, name, member);
  const values = enums[name];
  return values && member in values ? values : object[name];
}

// The same for a key that is an object. It becomes a name or a symbol only once, so there is only one lookup.
function _enumOfKey(object, enums, key, member) {
  const found = { __proto__: null };
  for (const name in enums) {
    if (member in enums[name]) found[name] = enums[name];
  }
  const base = function() {
    return object;
  };
  base.prototype = { __proto__: object, ...found };
  let value;
  new class extends base {
    constructor() {
      super();
      value = super[key];
    }
  }();
  return value;
}

// Keeps an object for `_take()`.
function _hold(object) {
  return _link = object;
}

// Adds the enums of the base class to a class, and its own ones.
function _inheritEnums(object, base, enums) {
  const known = _constants.get(base);
  if (known && !_constants.get(object)) _constants.set(object, { __proto__: known });
  if (enums) _addEnums(object, enums);
}

// Whether the code after `?.` does not run. Otherwise it starts with `_take()`.
function _isMissing(object) {
  if (object === null || object === void 0) return true;
  _link = object;
  return false;
}

// Whether the object has no such method. Otherwise it calls the method without arguments, and `_take()` returns the result.
// `run` gets the method or calls it. The key can be code that runs only once.
function _isMissingMethod(object, run, key) {
  let value;
  if (typeof object === "function" || typeof object === "object" && object !== null) {
    const method = run(object, false, key);
    if (method === null || method === void 0) return true;
    new class extends class {
      constructor() {
        return object;
      }

      get method() {
        return method;
      }
    } {
      constructor() {
        super();
        value = super.method();
      }
    }();
  } else {
    // No constructor can return such a value, so only the call itself knows it.
    value = run(object, true, key);
    if (value === void 0) {
      const method = run(object, false, key);
      if (method === null || method === void 0) return true;
    }
  }
  _link = value;
  return false;
}

// Whether an optional call with arguments did not run. Otherwise `_take()` returns its result.
function _isSkipped(call, value) {
  const isSkipped = !call.isCalled && value === void 0;
  if (!call.isCalled) _call = call.outer;
  if (!isSkipped) _link = value;
  return isSkipped;
}

// Returns a class decorator after which the class still has its enums, also if the decorator returns another class. If the
// other class existed before, all code that knows it still finds its own values. The base class has its value when the
// decorator runs.
function _keepEnums(decorator, enums, baseOf) {
  return typeof decorator !== "function" ? decorator : (...args) => {
    const object = args[0];
    if (baseOf) _inheritEnums(object, baseOf(), enums);
    else if (enums) _addEnums(object, enums);
    const count = _constants.count();
    const result = args.length === 1 ? decorator(object) : decorator(object, args[1]);
    const known = _constants.get(object);
    if (known && result !== object && (typeof result === "function" || typeof result === "object" && result)) {
      const other = _constants.get(result);
      if (!other) _constants.set(result, known);
      else {
        const own = { __proto__: null };
        for (const name in _constants.isNew(result, count) ? { __proto__: null, ...other } : other) own[name] = other[name];
        _addEnums(result, known);
        _addEnums(result, own);
      }
    }
    return result;
  };
}

// Returns the key of the call that `_start()` got, and does not keep it any longer.
function _key() {
  const key = _call.key;
  _call.key = void 0;
  return key;
}

// Returns a function that calls a decorator with its object, or a missing decorator.
function _methodOf(object, method) {
  if (method === null || method === void 0) return method;
  // No constructor can return another value.
  if (typeof object !== "function" && typeof object !== "object") return (value, context) => method.call(object, value, context);
  return new class extends class {
    constructor() {
      return object;
    }

    get method() {
      return method;
    }
  } {
    constructor() {
      super();
      return (value, context) => super.method(value, context);
    }
  }();
}

// Prepares an optional call with arguments, whose object is the next one for `_take()`. A getter that throws an error leaves
// its call behind, so the number of the calls has a limit, which the stack does not reach.
function _start(object, key) {
  const depth = _call ? _call.depth + 1 : 0;
  const isFull = depth === 10000;
  _link = object;
  return _call = { __proto__: null, depth: isFull ? 0 : depth, isCalled: false, key, outer: isFull ? void 0 : _call };
}

// Returns the last object, and does not keep it any longer.
function _take() {
  const object = _link;
  _link = void 0;
  return object;
}

// All names of a script are global, so it has the functions in one variable, whose name depends on the text of the script. The
// scripts share the table, because one can extend the namespaces of another one. They find it by the names of the global
// variables, so that this code does not read any other value, which could be an accessor or a proxy.
{
  var _script = _script?._addEnums ? _script : ((scope) => {
    "functions";
    const isShared = (name) => {
      const start = "_constants_";
      if (name.length < 27) return false;
      for (let i = 0; i < name.length; i++) {
        const c = name[i];
        if (i < 11 ? c !== start[i] : (c < "0" || c > "9") && (c < "a" || c > "f")) return false;
      }
      return true;
    };
    // The variable is no property of `this` in a function or in a module.
    if ("_script" in scope) {
      for (const name in scope) {
        const other = isShared(name) ? scope[name] : void 0;
        if (other?.version === _constants.version) {
          _constants = other._constants;
          break;
        }
      }
    }
    return {
      __proto__: null,
      _addEnums: _addEnums,
      _called: _called,
      _constants: _constants,
      _enumOf: _enumOf,
      _hold: _hold,
      _inheritEnums: _inheritEnums,
      _isMissing: _isMissing,
      _isMissingMethod: _isMissingMethod,
      _isSkipped: _isSkipped,
      _keepEnums: _keepEnums,
      _key: _key,
      _methodOf: _methodOf,
      _none: _none,
      _start: _start,
      _take: _take,
      values: "values",
      version: _constants.version
    };
  })(this);
}
