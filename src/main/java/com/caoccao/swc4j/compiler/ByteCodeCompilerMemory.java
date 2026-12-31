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

package com.caoccao.swc4j.compiler;

import com.caoccao.swc4j.ast.expr.Swc4jAstClassExpr;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAst;
import com.caoccao.swc4j.compiler.asm.ClassWriter;
import com.caoccao.swc4j.compiler.jdk17.AssignmentAnalyzer;
import com.caoccao.swc4j.compiler.jdk17.GenericTypeInfo;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.ClassExprUtils;
import com.caoccao.swc4j.compiler.memory.*;
import com.caoccao.swc4j.compiler.utils.ClassResolver;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

import java.util.HashMap;
import java.util.HashSet;
import java.util.IdentityHashMap;
import java.util.Map;
import java.util.Set;

/**
 * Memory management for the bytecode compiler, tracking all scoped registries and compilation state.
 */
public final class ByteCodeCompilerMemory {
    private final Map<String, byte[]> byteCodeMap;
    private final Map<ISwc4jAst, AssignmentAnalyzer> assignmentAnalyzers = new IdentityHashMap<>();
    private final Map<ISwc4jAst, GenericTypeInfo> callbackTypes = new IdentityHashMap<>();
    private final Map<String, Integer> classCounters = new HashMap<>();
    private final Map<Swc4jAstClassExpr, ClassExprUtils.ClassExprInfo> classExprInfos = new IdentityHashMap<>();
    /**
     * The names of the classes of the current file.
     */
    private final Set<String> classNames = new HashSet<>();
    private final Map<String, ClassWriter> classWriters = new HashMap<>();
    private final Map<ISwc4jAst, GenericTypeInfo.ElementType> defaultTypes = new IdentityHashMap<>();
    private final Map<String, String> functionAdapterNames = new HashMap<>();
    /**
     * The generated functional interfaces by their method descriptors, so that equal function types are one type.
     */
    private final Map<String, String> functionInterfaceNames = new HashMap<>();
    private final Map<String, String> memberAccessorNames = new HashMap<>();
    private final ClassResolver classResolver;
    private final InferredTypeRegistry inferredTypes = new InferredTypeRegistry();
    private final ScopedCompilationContext scopedCompilationContext;
    private final ScopedFunctionalInterfaceRegistry scopedFunctionalInterfaceRegistry;
    private final ScopedJavaTypeRegistry scopedJavaTypeRegistry;
    private final ScopedPackage scopedPackage;
    private final ScopedSourceCode scopedSourceCode;
    private final ScopedStandaloneFunctionRegistry scopedStandaloneFunctionRegistry;
    private final ScopedTemplateCacheRegistry scopedTemplateCacheRegistry;
    private final ScopedTypeAliasRegistry scopedTypeAliasRegistry;
    private final Map<ScopedTypeAliasRegistry.TypeAlias, GenericTypeInfo.ElementType> typeAliasTypes =
            new IdentityHashMap<>();

    /**
     * Constructs a new ByteCodeCompilerMemory instance.
     */
    public ByteCodeCompilerMemory() {
        this(new ClassResolver(null));
    }

    /**
     * Constructs a new ByteCodeCompilerMemory instance with the given class resolver.
     *
     * @param classResolver the class resolver used for every reflective lookup
     */
    public ByteCodeCompilerMemory(ClassResolver classResolver) {
        this.classResolver = classResolver;
        byteCodeMap = new HashMap<>();
        scopedCompilationContext = new ScopedCompilationContext();
        scopedFunctionalInterfaceRegistry = new ScopedFunctionalInterfaceRegistry();
        scopedJavaTypeRegistry = new ScopedJavaTypeRegistry();
        scopedPackage = new ScopedPackage();
        scopedSourceCode = new ScopedSourceCode();
        scopedStandaloneFunctionRegistry = new ScopedStandaloneFunctionRegistry();
        scopedTemplateCacheRegistry = new ScopedTemplateCacheRegistry();
        scopedTypeAliasRegistry = new ScopedTypeAliasRegistry();
        scopedJavaTypeRegistry.setClassResolver(classResolver);
        scopedFunctionalInterfaceRegistry.setClassResolver(classResolver);
        scopedJavaTypeRegistry.setScopedPackage(scopedPackage);
    }

    /**
     * Add the bytecode of a class.
     *
     * @param className the class name, with dots or slashes
     * @param byteCode  the content of the class file
     * @param ast       the declaration of the class for messages
     * @throws Swc4jByteCodeCompilerException if the program has another class with the same name
     */
    public void addByteCode(String className, byte[] byteCode, ISwc4jAst ast) throws Swc4jByteCodeCompilerException {
        String qualifiedName = className.replace('/', '.');
        if (!classNames.add(qualifiedName)) {
            throw new Swc4jByteCodeCompilerException(scopedSourceCode.getSourceCode(), ast,
                    "The class " + qualifiedName + " exists already");
        }
        byteCodeMap.put(qualifiedName, byteCode);
    }

    private void clearFile() {
        assignmentAnalyzers.clear();
        callbackTypes.clear();
        defaultTypes.clear();
        typeAliasTypes.clear();
        classExprInfos.clear();
        classWriters.clear();
        functionAdapterNames.clear();
        functionInterfaceNames.clear();
        memberAccessorNames.clear();
    }

    /**
     * Remember the generated classes, so that a failed or repeated compilation can be undone.
     *
     * @return the checkpoint for {@link #restore}
     */
    public Checkpoint createCheckpoint() {
        return new Checkpoint(new HashMap<>(byteCodeMap), new HashMap<>(classCounters));
    }

    /**
     * Enters a new scope for all registries.
     * Call this when starting to compile a new file.
     */
    public void enterScope() {
        classNames.clear();
        scopedFunctionalInterfaceRegistry.enterScope();
        scopedJavaTypeRegistry.enterScope();
        scopedSourceCode.enterScope();
        scopedStandaloneFunctionRegistry.enterScope();
        scopedTypeAliasRegistry.enterScope();
    }

    /**
     * Exits the current scope for all registries.
     * Call this when finishing compilation of a file. The names of the generated interfaces and adapters are
     * registered in the scope of the file, so they end with it.
     */
    public void exitScope() {
        clearFile();
        scopedFunctionalInterfaceRegistry.exitScope();
        scopedJavaTypeRegistry.exitScope();
        scopedSourceCode.exitScope();
        scopedStandaloneFunctionRegistry.exitScope();
        scopedTypeAliasRegistry.exitScope();
    }

    /**
     * Get the assignments of a program.
     *
     * @param program the program
     * @return the assignments
     */
    public AssignmentAnalyzer getAssignmentAnalyzer(ISwc4jAst program) {
        return assignmentAnalyzers.computeIfAbsent(program, AssignmentAnalyzer::new);
    }

    /**
     * Get the bytecode map containing generated bytecode for all compiled classes.
     *
     * @return the bytecode map
     */
    public Map<String, byte[]> getByteCodeMap() {
        return byteCodeMap;
    }

    /**
     * Get the types that a list passes to its callbacks and the type that it needs as their result.
     *
     * @return the function types by the syntax node of the function
     */
    public Map<ISwc4jAst, GenericTypeInfo> getCallbackTypes() {
        return callbackTypes;
    }

    /**
     * Get the types inferred from defaults in the scope of the preceding parameters.
     *
     * @return the types by parameter
     */
    public Map<ISwc4jAst, GenericTypeInfo.ElementType> getDefaultTypes() {
        return defaultTypes;
    }

    /**
     * Get the class expressions that are registered already.
     *
     * @return the map from the class expression to its class
     */
    public Map<Swc4jAstClassExpr, ClassExprUtils.ClassExprInfo> getClassExprInfos() {
        return classExprInfos;
    }

    /**
     * Gets the class resolver used for every reflective lookup during compilation.
     *
     * @return the class resolver
     */
    public ClassResolver getClassResolver() {
        return classResolver;
    }

    /**
     * Get the writers of the classes that are generated at the moment.
     *
     * @return the map from the internal class name to the class writer
     */
    public Map<String, ClassWriter> getClassWriters() {
        return classWriters;
    }

    /**
     * Get the current CompilationContext.
     *
     * @return the current compilation context
     */
    public CompilationContext getCompilationContext() {
        return scopedCompilationContext.current();
    }

    /**
     * Get the classes that adapt function values and refer to functions.
     *
     * @return the map from the types to the internal class name
     */
    public Map<String, String> getFunctionAdapterNames() {
        return functionAdapterNames;
    }

    /**
     * Gets the generated functional interfaces.
     *
     * @return the internal names by the method descriptors
     */
    public Map<String, String> getFunctionInterfaceNames() {
        return functionInterfaceNames;
    }

    /**
     * Get the types of the variables and the fields that become wider than their initializers.
     *
     * @return the inferred types
     */
    public InferredTypeRegistry getInferredTypes() {
        return inferredTypes;
    }

    /**
     * Get the static methods that give closures access to protected members of their outer class.
     *
     * @return the map from the class and the member to the method name
     */
    public Map<String, String> getMemberAccessorNames() {
        return memberAccessorNames;
    }

    /**
     * Gets the scoped compilation context storage.
     *
     * @return the scoped compilation context
     */
    public ScopedCompilationContext getScopedCompilationContext() {
        return scopedCompilationContext;
    }

    /**
     * Gets the scoped functional interface registry.
     *
     * @return the scoped functional interface registry
     */
    public ScopedFunctionalInterfaceRegistry getScopedFunctionalInterfaceRegistry() {
        return scopedFunctionalInterfaceRegistry;
    }

    /**
     * Gets the scoped Java type registry.
     *
     * @return the scoped Java type registry
     */
    public ScopedJavaTypeRegistry getScopedJavaTypeRegistry() {
        return scopedJavaTypeRegistry;
    }

    /**
     * Get the scoped package storage.
     *
     * @return the scoped package
     */
    public ScopedPackage getScopedPackage() {
        return scopedPackage;
    }

    /**
     * Get the scoped source code storage.
     *
     * @return the scoped source code
     */
    public ScopedSourceCode getScopedSourceCode() {
        return scopedSourceCode;
    }

    /**
     * Gets the scoped standalone function registry.
     *
     * @return the scoped standalone function registry
     */
    public ScopedStandaloneFunctionRegistry getScopedStandaloneFunctionRegistry() {
        return scopedStandaloneFunctionRegistry;
    }

    /**
     * Get the scoped template cache registry for tagged template literal optimization.
     *
     * @return the scoped template cache registry
     */
    public ScopedTemplateCacheRegistry getScopedTemplateCacheRegistry() {
        return scopedTemplateCacheRegistry;
    }

    /**
     * Gets the scoped type alias registry.
     *
     * @return the scoped type alias registry
     */
    public ScopedTypeAliasRegistry getScopedTypeAliasRegistry() {
        return scopedTypeAliasRegistry;
    }

    /**
     * Get the types of the type aliases that are resolved already.
     *
     * @return the types by type alias
     */
    public Map<ScopedTypeAliasRegistry.TypeAlias, GenericTypeInfo.ElementType> getTypeAliasTypes() {
        return typeAliasTypes;
    }

    /**
     * Get a class name that neither the program nor the compiler uses.
     *
     * @param prefix the internal class name without the number at its end
     * @return the internal class name
     */
    public String getUniqueClassName(String prefix) {
        String className;
        do {
            className = prefix + classCounters.merge(prefix, 1, Integer::sum);
        } while (scopedJavaTypeRegistry.resolveByInternalName(className) != null);
        return className;
    }

    /**
     * Pop the current compilation context from the stack.
     * Used when exiting a nested scope (like a lambda).
     *
     * @return the popped context
     */
    public CompilationContext popCompilationContext() {
        return scopedCompilationContext.exitScope();
    }

    /**
     * Push a new compilation context onto the stack.
     * Used when entering a nested scope (like a lambda).
     *
     * @param isStatic true if the new context is for a static method
     * @return the new context
     */
    public CompilationContext pushCompilationContext(boolean isStatic) {
        return scopedCompilationContext.enterScope(isStatic);
    }

    /**
     * Resets all compiler memory state including all registries and bytecode.
     */
    public void reset() {
        byteCodeMap.clear();
        classCounters.clear();
        clearFile();
        scopedCompilationContext.clear();
        scopedFunctionalInterfaceRegistry.clear();
        scopedJavaTypeRegistry.clear();
        scopedPackage.clear();
        scopedSourceCode.clear();
        scopedStandaloneFunctionRegistry.clear();
        scopedTemplateCacheRegistry.clear();
        scopedTypeAliasRegistry.clear();
    }

    /**
     * Reset the current compilation context for a new method. A method of a class expression can use the variables around
     * the class.
     *
     * @param isStatic whether this is a static method
     */
    public void resetCompilationContext(boolean isStatic) {
        scopedCompilationContext.resetCurrent(isStatic);
        CompilationContext context = scopedCompilationContext.current();
        String className = isStatic ? null : context.getCurrentClassInternalName();
        JavaTypeInfo typeInfo = className == null ? null : scopedJavaTypeRegistry.resolveByInternalName(className);
        if (typeInfo != null) {
            typeInfo.getCapturedVariables().forEach(capturedVariable ->
                    context.getCapturedVariables().put(capturedVariable.name(), capturedVariable));
        }
    }

    /**
     * Start with a new compilation context, so that nothing remains of a program that was compiled before.
     */
    public void resetCompilationContexts() {
        scopedCompilationContext.clear();
    }

    /**
     * Forget the classes that were generated since a checkpoint.
     *
     * @param checkpoint the checkpoint
     */
    public void restore(Checkpoint checkpoint) {
        byteCodeMap.clear();
        byteCodeMap.putAll(checkpoint.byteCodeMap);
        classCounters.clear();
        classCounters.putAll(checkpoint.classCounters);
    }

    /**
     * The generated classes at a point in time.
     */
    public static final class Checkpoint {
        private final Map<String, byte[]> byteCodeMap;
        private final Map<String, Integer> classCounters;

        private Checkpoint(Map<String, byte[]> byteCodeMap, Map<String, Integer> classCounters) {
            this.byteCodeMap = byteCodeMap;
            this.classCounters = classCounters;
        }
    }
}
