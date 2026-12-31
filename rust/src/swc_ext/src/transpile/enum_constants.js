// Each file has its own helpers. The enum table needs no globals or built-in methods.
// Forwarding arguments and recovering an object key that converts to a symbol use the built-ins described below.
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

// Save only the enum table in the current evaluation. The extends expression takes the base back immediately,
// before validation, computed keys or decorators can run user code.
function _extend(base) {
  _link = base;
  // Only the closure can read the table, and it releases it after installing the inherited enums.
  let known = _constants?.get(base);
  return object => {
    if (known && !_constants.get(object)) _constants.set(object, { __proto__: known });
    known = void 0;
  };
}

// A computed field supplies its key once for all instances. Let the engine convert an object
// with the string hint. Only an object that converts to a symbol needs symbol enumeration.
function _fieldKey(value) {
  if (typeof value === "symbol" || typeof value === "string") return value;
  const object = { __proto__: null, [value]: 0 };
  for (const key in object) return key;
  return ({}).constructor.getOwnPropertySymbols(object)[0];
}

// Keeps an object for `_take()`.
function _hold(object) {
  return _link = object;
}

// Adds the enums of the base class to a class, and its own ones. A function can create a class before its module runs.
function _inheritEnums(object, inherit, enums) {
  inherit(object);
  if (enums) _addEnums(object, enums);
}

// Whether the code after `?.` does not run. Otherwise it starts with `_take()`.
function _isMissing(object) {
  if (object === null || object === void 0) return true;
  _link = object;
  return false;
}

// Whether an optional call did not run. Otherwise `_take()` returns its result. `run` calls the method, and it calls its second
// argument before the first argument of the method. This returns a list without arguments, which has an iterator of its own.
// The key can be code that runs only once.
function _isMissingCall(object, run, key) {
  let isCalled = false;
  const value = run(object, function() {
    isCalled = true;
    return arguments;
  }, key);
  if (isCalled) _link = value;
  return !isCalled;
}

// The same for a call without arguments. `run` only reads the method if it gets no second argument.
function _isMissingMethod(object, run, key) {
  // No constructor can return such a value, so only the call itself knows it.
  if (typeof object !== "function" && (typeof object !== "object" || object === null)) return _isMissingCall(object, run, key);
  const method = run(object, void 0, key);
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
      _link = super.method();
    }
  }();
  return false;
}

// The same for a call that stays in its function, whose first argument changes the object of `_start()`.
function _isSkipped(call, value) {
  if (call.isCalled) _link = value;
  return !call.isCalled;
}

// Returns a class decorator after which the class still has its enums, also if the decorator returns another class. If the
// other class existed before, all code that knows it still finds its own values.
function _keepEnums(decorator, enums, base) {
  return typeof decorator !== "function" ? decorator : (...args) => {
    const object = args[0];
    if (base) _inheritEnums(object, base(), enums);
    else if (enums) _addEnums(object, enums);
    const count = _constants?.count();
    const result = args.length === 1 ? decorator(object) : decorator(object, args[1]);
    const known = _constants?.get(object);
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

// Bind just the callee when the arguments must stay in the surrounding code. Decorators always have two arguments.
function _methodOf(object, method, variable) {
  if (method === null || method === void 0) return method;
  // Invoke the method itself, even if it has its own call or apply property. The arguments
  // are already evaluated. Applying an array-like object does not iterate a source spread twice.
  if (variable || typeof object !== "function" && typeof object !== "object") {
    return function() {
      return (function() {}).apply.call(method, object, arguments);
    };
  }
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

// Prepares an optional call, whose object is the next one for `_take()`.
function _start(object, key) {
  _link = object;
  return { __proto__: null, isCalled: false, key };
}

// Returns the last object, and does not keep it any longer.
function _take() {
  const object = _link;
  _link = void 0;
  return object;
}

// All names of a script are global, so it has the functions in one variable, whose name depends on the text of the script. The
// scripts share the table in another one, because one can extend the namespaces of another one. A script looks for no other
// variable, so that this runs no accessor and no proxy around the global object.
{
  var _shared;
  var _script = _script?._addEnums ? _script : (() => {
    "functions";
    _constants = _shared ??= _constants;
    return {
      __proto__: null,
      _addEnums: _addEnums,
      _enumOf: _enumOf,
      _extend: _extend,
      _fieldKey: _fieldKey,
      _hold: _hold,
      _inheritEnums: _inheritEnums,
      _isMissing: _isMissing,
      _isMissingCall: _isMissingCall,
      _isMissingMethod: _isMissingMethod,
      _isSkipped: _isSkipped,
      _keepEnums: _keepEnums,
      _methodOf: _methodOf,
      _none: _none,
      _start: _start,
      _take: _take,
      values: "values"
    };
  })();
}
