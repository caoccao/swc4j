// The functions that the output needs to read constant enums of objects without a known type. Each file gets its own names for
// them. Other code can replace the functions of the engine at any time, or use their names for something else. So this file has
// no global name, and it takes the few functions that it needs from new objects at its start.

// A private field has the enums of a namespace, because the program can see each property of an object.
var _constants = {
  __proto__: null,
  // Other code can already have removed these functions.
  apply: (() => {}).call?.bind?.((() => {}).apply) ?? ((method, object, args) => method.apply(object, args)),
  getOwnPropertySymbols: {}.constructor?.getOwnPropertySymbols,
  getPrototypeOf: {}.constructor?.getPrototypeOf ?? ((object) => object.__proto__),
  table: class Table extends class {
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
  }
};

// The object in the middle of an optional chain, which the next expression takes at once.
var _link;

// Adds enums to a namespace, which other scripts can extend. A class starts with the ones of its base class.
function _addEnums(object, enums) {
  const { getPrototypeOf, table } = _constants;
  let known = table.get(object);
  if (!known) {
    const base = typeof object === "function" ? table.get(getPrototypeOf(object)) : void 0;
    if (!base && !enums) return;
    known = { __proto__: base ?? null };
    table.set(object, known);
  }
  for (const name in enums) known[name] = { __proto__: null, ...known[name], ...enums[name] };
}

// Returns the enum `name` of the namespace `object` if it has the constant `member`, or the property of the object. The
// lookup runs no getter of the program, and no proxy. A key that is an object becomes a name only once.
function _enumOf(object, name, member) {
  const enums = _constants?.table.get(object);
  if (!enums) return object[name];
  const key = typeof name === "object" || typeof name === "function" ? _keyOf(name) : name;
  const values = enums[key];
  return values && member in values ? values : object[key];
}

// Keeps an object for `_take()`.
function _hold(object) {
  return _link = object;
}

// Whether the code after `?.` does not run. Otherwise it starts with `_take()`.
function _isMissing(object) {
  if (object === null || object === void 0) return true;
  _link = object;
  return false;
}

// Returns a class decorator after which the class still has its enums, also if the decorator returns another class. If the
// other class existed before, all code that knows it still finds its own values.
function _keepEnums(decorator, enums) {
  return typeof decorator !== "function" ? decorator : (...args) => {
    const { apply, table } = _constants;
    _addEnums(args[0], enums);
    const count = table.count();
    const result = apply(decorator, void 0, args);
    const known = table.get(args[0]);
    if (known && result !== args[0] && (typeof result === "function" || typeof result === "object" && result)) {
      const other = table.get(result);
      if (!other) table.set(result, known);
      else {
        const own = { __proto__: null };
        for (const name in table.isNew(result, count) ? { __proto__: null, ...other } : other) own[name] = other[name];
        _addEnums(result, known);
        _addEnums(result, own);
      }
    }
    return result;
  };
}

// The name for a key that is an object.
function _keyOf(object) {
  const names = { __proto__: null, [object]: 0 };
  for (const name in names) return name;
  return _constants.getOwnPropertySymbols(names)[0];
}

// Returns a function that calls a method of the object, or the missing method.
function _methodOf(object, method) {
  // Another module can call a function of this one before the variables have a value.
  const apply = _constants?.apply ?? (() => {}).call.bind((() => {}).apply);
  return method === null || method === void 0 ? method : (...args) => apply(method, object, args);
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
  var _script = _script ?? ((scope) => {
    "functions";
    try {
      const { defineProperty, getOwnPropertyDescriptor } = {}.constructor;
      const name = "swc4j.constants";
      // Without this function, there is no way to avoid a getter.
      const valueOf = (object, name) => getOwnPropertyDescriptor ? getOwnPropertyDescriptor(object, name).value : object[name];
      // The variable is no property of `this` in a function or in a module.
      if ("_script" in scope) {
        if (name in scope) {
          const shared = valueOf(scope, name);
          if (valueOf(shared, "version") === _constants.table.version) {
            // Something else could only look like a table.
            const object = {}, enums = {};
            shared.set(object, enums);
            if (shared.get(object) === enums && !shared.isNew(object, shared.count())) _constants.table = shared;
          }
        } else {
          defineProperty(scope, name, { __proto__: null, configurable: true, value: _constants.table, writable: true });
        }
      }
    } catch {}
    return {
      __proto__: null,
      _addEnums: _addEnums,
      _enumOf: _enumOf,
      _hold: _hold,
      _isMissing: _isMissing,
      _keepEnums: _keepEnums,
      _methodOf: _methodOf,
      _take: _take,
      values: "values"
    };
  })(this);
}
