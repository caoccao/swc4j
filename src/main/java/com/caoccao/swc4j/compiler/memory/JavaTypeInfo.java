/*
 * Copyright (c) 2026-2027. caoccao.com Sam Cao
 *
 * Licensed under the Apache License, Version 2.0 (the "License");
 * you may not use this file except in compliance with the License.
 * You may obtain a copy of the License at
 *
 *     http://www.apache.org/licenses/LICENSE-2.0
 *
 * Unless required by applicable law or agreed to in writing, software
 * distributed under the License is distributed on an "AS IS" BASIS,
 * WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
 * See the License for the specific language governing permissions and
 * limitations under the License.
 */

package com.caoccao.swc4j.compiler.memory;

import com.caoccao.swc4j.ast.clazz.Swc4jAstFunction;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAst;
import com.caoccao.swc4j.ast.ts.Swc4jAstTsTypeParam;
import com.caoccao.swc4j.compiler.jdk17.GenericTypeInfo;
import com.caoccao.swc4j.compiler.utils.ClassResolver;
import com.caoccao.swc4j.compiler.utils.TypeConversionUtils;

import java.util.ArrayList;
import java.util.HashMap;
import java.util.HashSet;
import java.util.IdentityHashMap;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.Set;

/**
 * Stores metadata about an imported Java type (class, interface, or enum).
 * <p>
 * This class handles method overload resolution using a scoring-based system:
 * - All candidate methods are evaluated and scored (0.0 to 1.0)
 * - Exact type matches score 1.0
 * - Widening conversions score 0.95-0.99 (closer conversions score higher)
 * - Boxing/unboxing scores 0.7
 * - Varargs matches score slightly lower (0.95× actual score)
 * - The method with the highest average score wins
 * <p>
 * This approach properly handles:
 * - Method overloading with different parameter types
 * - Varargs methods (variable number of arguments)
 * - Primitive type widening following Java rules
 * - Boxing and unboxing conversions
 * <p>
 * For enums, this class stores the declared values of the enum members in the enumValues map.
 */
public final class JavaTypeInfo {
    /**
     * The name of the property that stands for the index signature of an interface.
     */
    public static final String INDEX_PROPERTY = "[]";
    private final String alias;
    private final List<CapturedVariable> capturedVariables = new ArrayList<>();
    private final Map<String, Object> enumValues;
    private final Map<String, FieldInfo> fields;
    private final String internalName;
    // Source overloads have no JVM methods. Preserve their order separately from default-argument overloads.
    private final Map<String, Map<Swc4jAstFunction, List<MethodInfo>>> declaredOverloads = new HashMap<>();
    private final Map<String, List<MethodInfo>> methods;
    /**
     * The methods of an interface that a class does not need to implement.
     */
    private final Set<MethodInfo> optionalMethods = new HashSet<>();
    private final String packageName;
    private final List<String> pendingMethods = new ArrayList<>();
    private final Map<String, List<GenericTypeInfo.ElementType>> parentTypeArguments = new HashMap<>();
    private final List<JavaTypeInfo> parentTypeInfos;
    private final Map<String, PropertyInfo> properties = new LinkedHashMap<>();
    private final Set<String> redeclaredFields = new HashSet<>();
    private final Set<String> hiddenNames = new HashSet<>();
    private final Map<ISwc4jAst, String> jvmNames = new IdentityHashMap<>();
    private final JavaType type;
    private final List<Swc4jAstTsTypeParam> typeParams = new ArrayList<>();
    private boolean abstractClass;
    /**
     * The class resolver used for reflective lookups, replaced by the registry with one that
     * resolves through the class loader configured in the options.
     */
    private ClassResolver classResolver;
    private boolean declaredInTypeScript;
    /**
     * True for the generated class of an arrow function or a function reference.
     */
    private boolean function;
    /**
     * False if the type can only be used in its own namespace.
     */
    private boolean exported = true;
    private boolean imported;
    private boolean pendingDeclarations;
    private GenericTypeInfo indexTypeInfo;

    /**
     * Constructs a JavaTypeInfo for a class type.
     *
     * @param alias        the import alias
     * @param packageName  the package name
     * @param internalName the internal JVM name
     */
    public JavaTypeInfo(String alias, String packageName, String internalName) {
        this(alias, packageName, internalName, JavaType.CLASS);
    }

    /**
     * Constructs a JavaTypeInfo with a specific type.
     *
     * @param alias        the import alias
     * @param packageName  the package name
     * @param internalName the internal JVM name
     * @param type         the Java type (class, interface, or enum)
     */
    public JavaTypeInfo(String alias, String packageName, String internalName, JavaType type) {
        this.alias = alias;
        this.packageName = packageName;
        this.internalName = internalName;
        this.type = type;
        this.methods = new LinkedHashMap<>();
        this.fields = new LinkedHashMap<>();
        this.parentTypeInfos = new ArrayList<>();
        this.enumValues = new LinkedHashMap<>();
        this.classResolver = new ClassResolver(null);
    }

    /**
     * Adds a field to this type.
     *
     * @param fieldName the field name
     * @param fieldInfo the field info
     */
    public void addField(String fieldName, FieldInfo fieldInfo) {
        fields.put(fieldName, fieldInfo);
    }

    /**
     * Add the name of a function or a variable that is only visible in its namespace.
     *
     * @param name the name
     */
    public void addHiddenName(String name) {
        hiddenNames.add(name);
    }

    /**
     * Adds a method to this type.
     *
     * @param methodName the method name
     * @param methodInfo the method info
     */
    public void addMethod(String methodName, MethodInfo methodInfo) {
        methods.computeIfAbsent(methodName, k -> new ArrayList<>()).add(methodInfo);
    }

    /**
     * Mark a method of an interface as optional.
     *
     * @param methodInfo the method
     */
    public void addOptionalMethod(MethodInfo methodInfo) {
        optionalMethods.add(methodInfo);
    }

    /**
     * Adds a parent type info (from extends or implements).
     *
     * @param parentTypeInfo the parent type info
     */
    public void addParentTypeInfo(JavaTypeInfo parentTypeInfo) {
        parentTypeInfos.add(parentTypeInfo);
    }

    /**
     * Add an accessor of a property.
     *
     * @param propertyName the property name
     * @param propertyInfo the getter or the setter, the other one can be added separately
     */
    public void addProperty(String propertyName, PropertyInfo propertyInfo) {
        properties.merge(propertyName, propertyInfo, (first, second) -> second.merge(first));
    }

    /**
     * Add the name of a field that a subclass declares again, so that the subclass can set it.
     *
     * @param fieldName the name in the class file
     */
    public void addRedeclaredField(String fieldName) {
        redeclaredFields.add(fieldName);
    }

    /**
     * Gets the import alias for this type.
     *
     * @return the alias
     */
    public String getAlias() {
        return alias;
    }

    /**
     * Get the variables around a class expression that the class uses. Each constructor has a parameter for each of them.
     *
     * @return the modifiable list of captured variables
     */
    public List<CapturedVariable> getCapturedVariables() {
        return capturedVariables;
    }

    /**
     * Gets the enum member ordinal value.
     *
     * @param memberName the enum member name
     * @return the ordinal value, or null if not found
     */
    public Integer getEnumMemberOrdinal(String memberName) {
        int ordinal = new ArrayList<>(enumValues.keySet()).indexOf(memberName);
        return ordinal < 0 ? null : ordinal;
    }

    /**
     * Get the declared values of the enum members in the order of their declaration, which are all {@link Integer}s or
     * all {@link String}s.
     *
     * @return the values by member name
     */
    public Map<String, Object> getEnumValues() {
        return enumValues;
    }

    /**
     * Gets a specific field by name.
     *
     * @param fieldName the field name
     * @return the field info, or null if not found
     */
    public FieldInfo getField(String fieldName) {
        return fields.get(fieldName);
    }

    /**
     * Gets all fields in this type.
     *
     * @return the map of field names to field infos
     */
    public Map<String, FieldInfo> getFields() {
        return fields;
    }

    /**
     * Get the types of the members that the index signature of a class allows.
     *
     * @return the types of the keys and the values, or null if the class has no index signature
     */
    public GenericTypeInfo getIndexTypeInfo() {
        return indexTypeInfo;
    }

    /**
     * Gets the internal JVM name of this type.
     *
     * @return the internal name
     */
    public String getInternalName() {
        return internalName;
    }

    /**
     * Get the name of a declared method in the class file.
     *
     * @param ast the declaration of the method
     * @return the name or null if the class does not declare the method
     */
    public String getJvmName(ISwc4jAst ast) {
        return jvmNames.get(ast);
    }

    /**
     * Gets all method overloads for the given method name.
     *
     * @param methodName the method name
     * @return the list of method overloads
     */
    public List<MethodInfo> getMethodOverloads(String methodName) {
        return methods.getOrDefault(methodName, new ArrayList<>());
    }

    /**
     * Are the member names or the arguments of a parent unresolved?
     *
     * @return whether the declaration is incomplete
     */
    public boolean hasPendingDeclarations() {
        return pendingDeclarations;
    }

    /**
     * Has this parent been resolved, even when it takes no type arguments?
     *
     * @param internalName the internal name of the parent
     * @return whether its arguments have been recorded
     */
    public boolean hasParentTypeArguments(String internalName) {
        return parentTypeArguments.containsKey(internalName);
    }

    /**
     * Get the TypeScript overload declarations, including pending signatures in source order.
     *
     * @return the overloads grouped by method name and declaration
     */
    public Map<String, Map<Swc4jAstFunction, List<MethodInfo>>> getDeclaredOverloads() {
        return declaredOverloads;
    }

    /**
     * Get the methods emitted in the class file.
     *
     * @return the map of method names to method lists
     */
    public Map<String, List<MethodInfo>> getMethods() {
        return methods;
    }

    /**
     * Gets the package name of this type.
     *
     * @return the package name
     */
    public String getPackageName() {
        return packageName;
    }

    /**
     * Get the type arguments that the declaration passes to a superclass or an interface.
     *
     * @param internalName the internal name of the superclass or the interface
     * @return the type arguments
     */
    public List<GenericTypeInfo.ElementType> getParentTypeArguments(String internalName) {
        return parentTypeArguments.getOrDefault(internalName, List.of());
    }

    /**
     * Gets the list of parent type infos (from extends and implements).
     *
     * @return the list of parent type infos
     */
    public List<JavaTypeInfo> getParentTypeInfos() {
        return parentTypeInfos;
    }

    /**
     * Get the names of the methods whose return types are being inferred. The name of an overloaded method occurs several
     * times.
     *
     * @return the modifiable list of names
     */
    public List<String> getPendingMethods() {
        return pendingMethods;
    }

    /**
     * Get all properties that methods read and write.
     *
     * @return the map from the property name to the property
     */
    public Map<String, PropertyInfo> getProperties() {
        return properties;
    }

    /**
     * Get a property that methods read and write.
     *
     * @param propertyName the property name
     * @return the property or null if the type does not declare it
     */
    public PropertyInfo getProperty(String propertyName) {
        return properties.get(propertyName);
    }

    /**
     * Gets the Java type (Class, Interface, or Enum).
     *
     * @return the Java type
     */
    public JavaType getType() {
        return type;
    }

    /**
     * Get the type parameters.
     *
     * @return the modifiable list of type parameters
     */
    public List<Swc4jAstTsTypeParam> getTypeParams() {
        return typeParams;
    }

    /**
     * Check if no instance of the class can be created.
     *
     * @return true for an abstract class
     */
    public boolean isAbstract() {
        return abstractClass;
    }

    /**
     * Checks if this type is assignable to the given type.
     * This checks if any of the parent types (including transitive parents) match the given type.
     *
     * @param typeDescriptor the type descriptor to check (e.g., "Ljava/util/List;")
     * @return true if this type is assignable to the given type
     */
    public boolean isAssignableTo(String typeDescriptor) {
        try {
            return isAssignableTo(classResolver.resolve(TypeConversionUtils.descriptorToQualifiedName(typeDescriptor)));
        } catch (ClassNotFoundException e) {
            return isAssignableTo(typeDescriptor, true);
        }
    }

    /**
     * Checks if this type is assignable to the given class.
     *
     * @param clazz the target class
     * @return true if assignable
     */
    public boolean isAssignableTo(Class<?> clazz) {
        try {
            return clazz.isAssignableFrom(classResolver.resolve(internalName.replace('/', '.')));
        } catch (ClassNotFoundException e) {
            // Check direct match
            if (internalName.equals(clazz.getName().replace(".", "/"))) {
                return true;
            }
            // Check parent types recursively
            for (JavaTypeInfo parent : parentTypeInfos) {
                if (parent.isAssignableTo(clazz)) {
                    return true;
                }
            }
            return false;
        }
    }

    /**
     * Checks if this type is assignable to the given type descriptor.
     *
     * @param typeDescriptor     the type descriptor
     * @param ignoreClassForName whether to ignore ClassForName lookup
     * @return true if assignable
     */
    public boolean isAssignableTo(String typeDescriptor, boolean ignoreClassForName) {
        // Check direct match
        String thisDescriptor = "L" + internalName + ";";
        if (thisDescriptor.equals(typeDescriptor)) {
            return true;
        }
        // Check parent types recursively
        for (JavaTypeInfo parent : parentTypeInfos) {
            if (parent.isAssignableTo(typeDescriptor, true)) {
                return true;
            }
        }
        return false;
    }

    /**
     * Checks whether this type was declared in the compiled TypeScript source rather than imported
     * from a Java class through reflection.
     * <p>
     * Call sites use this to tell a class whose members were discovered by reflection, and whose
     * descriptors are therefore complete, from a class that is being compiled right now.
     *
     * @return true if the type was declared in TypeScript
     */
    public boolean isDeclaredInTypeScript() {
        return declaredInTypeScript;
    }

    /**
     * Checks if this type is an enum.
     *
     * @return true if this is an enum type
     */
    public boolean isEnum() {
        return type == JavaType.ENUM;
    }

    /**
     * Check if the type can be used outside of its namespace.
     *
     * @return true if it can be used
     */
    public boolean isExported() {
        return exported;
    }

    /**
     * Checks if this type is the generated class of a function.
     *
     * @return true if the only purpose of the type is to be called
     */
    public boolean isFunction() {
        return function;
    }

    /**
     * Is a function or a variable only visible in its namespace.
     *
     * @param name the name
     * @return true : yes, false : no
     */
    public boolean isHiddenName(String name) {
        return hiddenNames.contains(name);
    }

    /**
     * Check if the type is a Java class that the program imports.
     *
     * @return true if the program imports the class
     */
    public boolean isImported() {
        return imported;
    }

    /**
     * Checks if this type is an interface.
     *
     * @return true if this is an interface type
     */
    public boolean isInterface() {
        return type == JavaType.INTERFACE;
    }

    /**
     * Tell if a class does not need to implement a method of the interface.
     *
     * @param methodInfo the method
     * @return true if the method belongs to an optional member
     */
    public boolean isOptionalMethod(MethodInfo methodInfo) {
        return optionalMethods.contains(methodInfo);
    }

    /**
     * Is the return type of a method being inferred.
     *
     * @param name the name of the method
     * @return true : yes, false : no
     */
    public boolean isPendingMethod(String name) {
        return pendingDeclarations || pendingMethods.contains(name);
    }

    /**
     * Does a subclass declare a field again.
     *
     * @param fieldName the name in the class file
     * @return true : yes, false : no
     */
    public boolean isRedeclaredField(String fieldName) {
        return redeclaredFields.contains(fieldName);
    }

    /**
     * Set if no instance of the class can be created.
     *
     * @param abstractClass true for an abstract class
     */
    public void setAbstract(boolean abstractClass) {
        this.abstractClass = abstractClass;
    }

    /**
     * Mark the interval before member names and inherited members have been registered.
     *
     * @param pendingDeclarations whether a missing member can still be declared
     */
    public void setPendingDeclarations(boolean pendingDeclarations) {
        this.pendingDeclarations = pendingDeclarations;
    }

    /**
     * Sets the class resolver used for reflective lookups.
     *
     * @param classResolver the class resolver
     */
    public void setClassResolver(ClassResolver classResolver) {
        this.classResolver = classResolver;
    }

    /**
     * Marks this type as declared in the compiled TypeScript source.
     *
     * @param declaredInTypeScript whether the type was declared in TypeScript
     */
    public void setDeclaredInTypeScript(boolean declaredInTypeScript) {
        this.declaredInTypeScript = declaredInTypeScript;
    }

    /**
     * Set if the type can be used outside of its namespace.
     *
     * @param exported true if it can be used
     */
    public void setExported(boolean exported) {
        this.exported = exported;
    }

    /**
     * Marks this type as the generated class of a function.
     *
     * @param function whether the type is a function
     */
    public void setFunction(boolean function) {
        this.function = function;
    }

    /**
     * Set if the type is a Java class that the program imports.
     *
     * @param imported true if the program imports the class
     */
    public void setImported(boolean imported) {
        this.imported = imported;
    }

    /**
     * Set the types of the members that the index signature of a class allows.
     *
     * @param indexTypeInfo the types of the keys and the values
     */
    public void setIndexTypeInfo(GenericTypeInfo indexTypeInfo) {
        this.indexTypeInfo = indexTypeInfo;
    }

    /**
     * Set the name of a declared method in the class file.
     *
     * @param ast     the declaration of the method
     * @param jvmName the name
     */
    public void setJvmName(ISwc4jAst ast, String jvmName) {
        jvmNames.put(ast, jvmName);
    }

    /**
     * Set the type arguments that the declaration passes to a superclass or an interface.
     *
     * @param internalName  the internal name of the superclass or the interface
     * @param typeArguments the type arguments
     */
    public void setParentTypeArguments(String internalName, List<GenericTypeInfo.ElementType> typeArguments) {
        parentTypeArguments.put(internalName, typeArguments);
    }
}
