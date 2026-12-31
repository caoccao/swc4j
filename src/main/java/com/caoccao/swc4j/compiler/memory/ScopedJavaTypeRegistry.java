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

import com.caoccao.swc4j.compiler.utils.ClassResolver;

import java.util.ArrayDeque;
import java.util.Deque;
import java.util.HashMap;
import java.util.Map;
import java.util.Stack;

/**
 * Manages Java type registrations (classes, interfaces, enums) in a scoped manner.
 * Each scope represents a file being compiled, preventing import leakage between files.
 * <p>
 * A type is registered under its qualified name, an imported class under its local name.
 */
public final class ScopedJavaTypeRegistry {
    /**
     * The class expressions around the current position that have a name. The name is only known inside.
     */
    private final Deque<Map.Entry<String, JavaTypeInfo>> localTypes = new ArrayDeque<>();
    private final Stack<Scope> scopeStack;
    /**
     * The class resolver used for reflective lookups, replaced by the compiler with one that
     * resolves through the class loader configured in the options.
     */
    private ClassResolver classResolver;
    /**
     * The namespace that a name is looked up from.
     */
    private ScopedPackage scopedPackage;

    /**
     * Instantiates a new Scoped java type registry.
     */
    public ScopedJavaTypeRegistry() {
        scopeStack = new Stack<>();
        // Push global scope
        scopeStack.push(new Scope());
        classResolver = new ClassResolver(null);
    }

    /**
     * Clears all scopes except the global scope.
     */
    public void clear() {
        scopeStack.clear();
        scopeStack.push(new Scope());
        localTypes.clear();
    }

    /**
     * Enter a class expression that has a name.
     *
     * @param name     the name, which is known inside the class only
     * @param typeInfo the class
     */
    public void enterLocalType(String name, JavaTypeInfo typeInfo) {
        localTypes.push(Map.entry(name, typeInfo));
    }

    /**
     * Enters a new scope (typically for a new file).
     */
    public void enterScope() {
        scopeStack.push(new Scope());
    }

    /**
     * Exit a class expression that has a name.
     */
    public void exitLocalType() {
        localTypes.pop();
    }

    /**
     * Exits the current scope (typically after finishing a file).
     * The global scope is never removed.
     */
    public void exitScope() {
        if (scopeStack.size() > 1) {
            scopeStack.pop();
        }
    }

    /**
     * Get the class expression around the current position that has a name.
     *
     * @param name the name
     * @return the class or null if there is none
     */
    public JavaTypeInfo getLocalType(String name) {
        for (Map.Entry<String, JavaTypeInfo> localType : localTypes) {
            if (localType.getKey().equals(name)) {
                return localType.getValue();
            }
        }
        return null;
    }

    /**
     * Gets the current scope depth.
     *
     * @return the number of scopes (1 = global only)
     */
    public int getScopeDepth() {
        return scopeStack.size();
    }

    /**
     * Get the type that is registered under a name and that can be used in the current namespace.
     *
     * @param name the qualified name of a type or the local name of an imported class
     * @return the type or null if there is none
     */
    public JavaTypeInfo getVisibleType(String name) {
        // Search from innermost to outermost scope
        for (int i = scopeStack.size() - 1; i >= 0; i--) {
            JavaTypeInfo typeInfo = scopeStack.get(i).typesByName.get(name);
            if (typeInfo != null) {
                return isVisible(typeInfo.isExported(), typeInfo.getPackageName()) ? typeInfo : null;
            }
        }
        return null;
    }

    /**
     * Check if a declaration can be used in the current namespace.
     *
     * @param isExported  true if the declaration is exported
     * @param packageName the namespace of the declaration
     * @return true if it is exported or if the current namespace is inside its namespace
     */
    public boolean isVisible(boolean isExported, String packageName) {
        return isExported || scopedPackage == null || packageName.isEmpty()
                || (scopedPackage.getCurrentPackage() + ".").startsWith(packageName + ".");
    }

    /**
     * Registers a Java type in the current scope.
     *
     * @param name         the qualified name of the type or the local name of an imported class
     * @param javaTypeInfo the Java type metadata
     */
    public void registerClass(String name, JavaTypeInfo javaTypeInfo) {
        javaTypeInfo.setClassResolver(classResolver);
        Scope scope = scopeStack.peek();
        scope.typesByName.put(name, javaTypeInfo);
        scope.typesByInternalName.put(javaTypeInfo.getInternalName(), javaTypeInfo);
    }

    /**
     * Registers an enum with its members in the current scope.
     *
     * @param enumName   the qualified enum name
     * @param enumValues the declared values of the members by name, in the order of their declaration
     * @return the registered JavaTypeInfo
     */
    public JavaTypeInfo registerEnum(String enumName, Map<String, Object> enumValues) {
        // Extract simple name and package
        int lastDot = enumName.lastIndexOf('.');
        String simpleName = lastDot >= 0 ? enumName.substring(lastDot + 1) : enumName;
        String packageName = lastDot >= 0 ? enumName.substring(0, lastDot) : "";
        JavaTypeInfo enumInfo =
                new JavaTypeInfo(simpleName, packageName, enumName.replace('.', '/'), JavaType.ENUM);
        enumInfo.setDeclaredInTypeScript(true);
        enumInfo.getEnumValues().putAll(enumValues);
        registerClass(enumName, enumInfo);
        return enumInfo;
    }

    /**
     * Resolves a Java type by internal name, searching from innermost to outermost scope.
     *
     * @param internalName the internal JVM name (e.g., "java/util/ArrayList")
     * @return the JavaTypeInfo or null if not found
     */
    public JavaTypeInfo resolveByInternalName(String internalName) {
        for (int i = scopeStack.size() - 1; i >= 0; i--) {
            JavaTypeInfo typeInfo = scopeStack.get(i).typesByInternalName.get(internalName);
            if (typeInfo != null) {
                return typeInfo;
            }
        }
        return null;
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
     * Set the namespace that names are looked up from.
     *
     * @param scopedPackage the namespace
     */
    public void setScopedPackage(ScopedPackage scopedPackage) {
        this.scopedPackage = scopedPackage;
    }

    private static final class Scope {
        private final Map<String, JavaTypeInfo> typesByInternalName = new HashMap<>();
        private final Map<String, JavaTypeInfo> typesByName = new HashMap<>();
    }
}
