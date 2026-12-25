// The functions that the output needs to read constant enums of objects that cannot have them as properties. Each file gets
// its own names for them.

// Returns an object that has the constants of `object` as its member `name`, or `object` itself if it has no such constants.
// They are in a list of their own, because a class or a namespace shows its properties to the program. A class also has the
// ones of its base classes. Without a name, the object has all names.
function _withConstants(object, name, member, owner = object) {
  if (typeof owner !== "function" && (typeof owner !== "object" || owner === null)) {
    return object;
  }
  let result = _withConstants(object, name, member, Object.getPrototypeOf(owner));
  for (let entry = _constants; entry; entry = entry.next) {
    if (entry.owner === owner && (name === void 0 || name === entry.name) && member in entry.values) {
      result = { __proto__: result, [entry.name]: entry.values };
    }
  }
  return result;
}
