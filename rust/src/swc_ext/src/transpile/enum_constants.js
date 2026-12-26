// The functions that the output needs to read constant enums of objects without a known type. Each file gets its own names for
// them. Other code can change or remove each function of the engine, or run code of its own when something reads it. So this
// file has no global name, and it only asks for such a function where the syntax of the language is not enough.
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

// The object in the middle of an optional chain, which the next expression takes at once.
var _link;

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

// Keeps an object for `_take()`.
function _hold(object) {
  return _link = object;
}

// Adds the enums of the base class to a class, and its own ones.
function _inheritEnums(object, enums) {
  if (!_constants.get(object)) {
    let base;
    try {
      const { getPrototypeOf } = {}.constructor;
      base = getPrototypeOf(object);
    } catch {
      // The class can have a property with the name `__proto__`.
      try {
        new class extends class {
          constructor() {
            return object;
          }
        } {
          constructor() {
            super();
            base = super.__proto__;
          }
        }();
      } catch {}
    }
    const known = _constants.get(base);
    if (known) _constants.set(object, { __proto__: known });
  }
  if (enums) _addEnums(object, enums);
}

// Whether the code after `?.` does not run. Otherwise it starts with `_take()`.
function _isMissing(object) {
  if (object === null || object === void 0) return true;
  _link = object;
  return false;
}

// Returns a class decorator after which the class still has its enums, also if the decorator returns another class. If the
// other class existed before, all code that knows it still finds its own values.
function _keepEnums(decorator, enums, isDerived) {
  return typeof decorator !== "function" ? decorator : (...args) => {
    const object = args[0];
    if (isDerived) _inheritEnums(object, enums);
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

// Returns a function that calls a method of the object, or the missing method.
function _methodOf(object, method) {
  if (method === null || method === void 0) return method;
  if (typeof object !== "function" && (typeof object !== "object" || object === null)) {
    // No constructor can return such a value.
    const { apply, bind, call } = () => {};
    if (apply && bind && call) {
      const run = call.bind(apply);
      return (...args) => run(method, object, args);
    }
    if (object === null || object === void 0) return (...args) => method(...args);
    object = {}.constructor(object);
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
      return (...args) => {
        // The iterator of an array can be code of the program, too.
        switch (args.length) {
          case 0:
            return super.method();
          case 1:
            return super.method(args[0]);
          case 2:
            return super.method(args[0], args[1]);
          default:
            return super.method(...args);
        }
      };
    }
  }();
}

// Returns the last object, and does not keep it any longer.
function _take() {
  const object = _link;
  _link = void 0;
  return object;
}

// All names of a script are global, so it has the functions in one variable, whose name depends on the text of the script. The
// scripts share the table, because one can extend the namespaces of another one. If the global object already has something
// else with this name, the script uses its own table.
{
  var _script = _script?._addEnums ? _script : ((scope) => {
    "functions";
    try {
      const name = "swc4j.constants";
      // The variable is no property of `this` in a function or in a module.
      if ("_script" in scope) {
        if (name in scope) {
          // Without these functions, there is no way to avoid a getter.
          const { getOwnPropertyDescriptor: one, getOwnPropertyDescriptors: all } = {}.constructor;
          const valueOf = (object, name) => ({ __proto__: null, ...one ? one(object, name) : all(object)[name] }).value;
          const table = valueOf(scope, name);
          let isTable = valueOf(table, "version") === _constants.version;
          for (const name in { __proto__: null, count: 0, get: 0, isNew: 0, set: 0 }) {
            isTable &&= typeof valueOf(table, name) === "function";
          }
          if (isTable) _constants = table;
        } else {
          // There is no setter with this name, either.
          scope[name] = _constants;
        }
      }
    } catch {}
    return {
      __proto__: null,
      _addEnums: _addEnums,
      _enumOf: _enumOf,
      _hold: _hold,
      _inheritEnums: _inheritEnums,
      _isMissing: _isMissing,
      _keepEnums: _keepEnums,
      _methodOf: _methodOf,
      _take: _take,
      values: "values"
    };
  })(this);
}
