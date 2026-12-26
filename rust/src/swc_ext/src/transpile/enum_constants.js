// The functions that the output needs to read constant enums of objects without a known type. Each file gets its own names for
// them. The program can replace the functions of the engine later, so the file keeps the ones that it needs.

// The enums of the namespaces, in a map because the program can see each property of a namespace.
var _constants = {
  apply: Reflect.apply,
  get: WeakMap.prototype.get,
  getPrototypeOf: Reflect.getPrototypeOf,
  map: new WeakMap(),
  ownKeys: Reflect.ownKeys,
  set: WeakMap.prototype.set
};

// Adds enums to a namespace, which other scripts can extend. A class starts with the ones of its base class.
function _addEnums(object, enums) {
  const { apply, get, getPrototypeOf, map, set } = _constants;
  let known = apply(get, map, [object]);
  if (!known) {
    const base = typeof object === "function" ? apply(get, map, [getPrototypeOf(object)]) : void 0;
    if (!base && !enums) return;
    known = { __proto__: base ?? null };
    apply(set, map, [object, known]);
  }
  for (const name in enums) known[name] = { __proto__: null, ...known[name], ...enums[name] };
}

// Returns the enum `name` of the namespace `object` if it has the constant `member`, or the property of the object. The
// lookup runs no getter of the program, and no proxy. A key that is an object becomes a name only once.
function _enumOf(object, name, member) {
  const enums = _constants?.apply(_constants.get, _constants.map, [object]);
  if (!enums) return object[name];
  const key = typeof name === "string" ? name : _constants.ownKeys({ [name]: 0 })[0];
  const values = enums[key];
  return values && member in values ? values : object[key];
}

// Returns a class decorator after which the class still has its enums, also if the decorator returns another class.
function _keepEnums(decorator, enums) {
  return typeof decorator !== "function" ? decorator : (...args) => {
    const { apply, get, map, set } = _constants;
    _addEnums(args[0], enums);
    const result = apply(decorator, void 0, args);
    const known = apply(get, map, [args[0]]);
    if (known && (typeof result === "function" || typeof result === "object" && result)) {
      if (apply(get, map, [result])) _addEnums(result, known);
      else apply(set, map, [result, known]);
    }
    return result;
  };
}

// Returns a function that calls a method of the object, or the missing method.
function _methodOf(object, method) {
  const { apply } = _constants ?? Reflect;
  return method === null || method === void 0 ? method : (...args) => apply(method, object, args);
}

// Scripts share one object, because one can extend the namespaces of another one. The names of a script are visible to all
// other ones, so the object has no name.
{
  const _constants = globalThis["swc4j.constants"] ?? Object.defineProperty(globalThis, "swc4j.constants", {
    __proto__: null,
    value: (() => {
      "functions";
      return {
        _addEnums: _addEnums,
        _enumOf: _enumOf,
        _keepEnums: _keepEnums,
        _link: void 0,
        _methodOf: _methodOf,
        enums: {}
      };
    })()
  });
}
