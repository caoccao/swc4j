// The functions that the output needs to read constant enums of objects without a known type. Each file gets its own names for
// them.

// Returns an object with the enum `name` of the namespace `object`, or `object` itself if it has no such enum. The enums are in
// a map, because the program can see each property of a namespace. The lookup runs no getter of the program, and no proxy.
function _withConstants(object, name, member) {
  const values = _constants?.get(object)?.[name];
  return values && member in values ? { [name]: values } : object;
}

// Returns a function for the call `object[name]?.()`, which must not read the method twice.
function _methodOf(object, name) {
  const method = object[name];
  return method === null || method === undefined ? method : (...args) => Reflect.apply(method, object, args);
}
