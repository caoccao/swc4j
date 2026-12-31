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

import com.caoccao.swc4j.ast.interfaces.ISwc4jAst;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstExpr;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstTsType;
import com.caoccao.swc4j.ast.stmt.Swc4jAstBlockStmt;
import com.caoccao.swc4j.ast.ts.Swc4jAstTsTypeParam;
import com.caoccao.swc4j.compiler.jdk17.BindingAnalyzer;
import com.caoccao.swc4j.compiler.jdk17.GenericTypeInfo;
import com.caoccao.swc4j.compiler.jdk17.LocalVariable;
import com.caoccao.swc4j.compiler.jdk17.LocalVariableTable;
import com.caoccao.swc4j.compiler.jdk17.TypeNarrowing;
import com.caoccao.swc4j.compiler.jdk17.TypeParameterScope;

import java.util.*;

/**
 * Compilation context for a single method.
 * Holds local variable table, label stacks, and type information.
 */
public class CompilationContext {
    private final Stack<LoopLabelInfo> breakLabels;
    private final Stack<Boolean> captureThisOverrides;
    private final Map<String, CapturedVariable> capturedVariables;
    private final Stack<String> classStack;
    private final Stack<CleanupScope> cleanupScopes;
    private final Stack<LoopLabelInfo> continueLabels;
    private final LocalVariableTable localVariableTable;
    private final Stack<String> pendingLabelNames;
    /**
     * The declarations of the variables that a nested function and another place share, because they are
     * changed after their initialization.
     */
    private final Set<ISwc4jAst> sharedDeclarations;
    /**
     * Those of the shared variables that a nested function captures before their declaration.
     */
    private final Set<ISwc4jAst> earlyDeclarations;
    private final Map<ISwc4jAstExpr, GenericTypeInfo.ElementType> expressionTypes = new IdentityHashMap<>();
    private final Map<Object, String> functionClassNames = new HashMap<>();
    private final TypeNarrowing typeNarrowing = new TypeNarrowing();
    private final Stack<TypeParameterScope> typeParameterScopes;
    /**
     * True if the function is a constructor, which has to call another constructor.
     */
    private boolean constructor;
    private int expressionTypesVersion;
    /**
     * The class that this and private names belong to inside of a lambda class.
     */
    private String lexicalClassInternalName;
    /**
     * The type arguments of the class that this belongs to or null.
     */
    private GenericTypeInfo lexicalClassTypeInfo;
    /**
     * True if the function returns undefined, but its interface wants an object.
     */
    private boolean returningUndefined;
    /**
     * True if there is no this, for example in a static method.
     */
    private boolean staticContext;

    /**
     * Constructs a new CompilationContext with empty state.
     */
    public CompilationContext() {
        breakLabels = new Stack<>();
        capturedVariables = new HashMap<>();
        classStack = new Stack<>();
        cleanupScopes = new Stack<>();
        continueLabels = new Stack<>();
        localVariableTable = new LocalVariableTable();
        sharedDeclarations = Collections.newSetFromMap(new IdentityHashMap<>());
        earlyDeclarations = Collections.newSetFromMap(new IdentityHashMap<>());
        typeParameterScopes = new Stack<>();
        captureThisOverrides = new Stack<>();
        pendingLabelNames = new Stack<>();
    }

    private static <T> List<T> removeFrom(List<T> list, int index) {
        List<T> tail = list.subList(index, list.size());
        List<T> removed = new ArrayList<>(tail);
        tail.clear();
        return removed;
    }

    /**
     * Mark a variable that has to exist before its declaration is reached.
     *
     * @param declaration the declaration
     */
    public void addEarlyDeclaration(ISwc4jAst declaration) {
        earlyDeclarations.add(declaration);
    }

    /**
     * Create a protected region that starts here. It is not entered yet.
     *
     * @param finallyBlock the finally block, or null
     * @param resourceSlot the slot of the resource to close, or null
     * @return the region
     */
    public CleanupScope createCleanupScope(Swc4jAstBlockStmt finallyBlock, Integer resourceSlot) {
        return new CleanupScope(
                finallyBlock, resourceSlot, breakLabels.size(), continueLabels.size(),
                localVariableTable.getScopes(), typeNarrowing.getDepth());
    }

    /**
     * Start a member of a class.
     *
     * @param internalName the internal name of the class
     * @param isStatic     true if the member is static
     */
    public void enterClass(String internalName, boolean isStatic) {
        classStack.push(internalName);
        lexicalClassInternalName = internalName;
        lexicalClassTypeInfo = null;
        staticContext = isStatic;
        expressionTypes.clear();
    }

    /**
     * Take the class and the type parameters of the context around a nested function.
     *
     * @param outerContext  the context around the function
     * @param internalName  the internal name of the class that the function becomes
     * @param staticContext true if the function has no this
     */
    public void enterNestedFunction(CompilationContext outerContext, String internalName, boolean staticContext) {
        classStack.push(internalName);
        lexicalClassInternalName = outerContext.getLexicalClassInternalName();
        lexicalClassTypeInfo = outerContext.lexicalClassTypeInfo;
        typeParameterScopes.addAll(outerContext.typeParameterScopes);
        this.staticContext = staticContext;
    }

    /**
     * Get a captured variable by name.
     *
     * @param name the variable name
     * @return the captured variable info, or null if not captured
     */
    public CapturedVariable getCapturedVariable(String name) {
        return capturedVariables.get(name);
    }

    /**
     * Get the variables of the outer functions by name.
     *
     * @return the captured variables
     */
    public Map<String, CapturedVariable> getCapturedVariables() {
        expressionTypes.clear();
        return capturedVariables;
    }

    /**
     * Get the number of the protected regions around the current place.
     *
     * @return the number
     */
    public int getCleanupDepth() {
        return cleanupScopes.size();
    }

    /**
     * Get a protected region around the current place.
     *
     * @param depth 0 for the outermost region
     * @return the region
     */
    public CleanupScope getCleanupScope(int depth) {
        return cleanupScopes.get(depth);
    }

    /**
     * Gets the current break label (innermost loop).
     *
     * @return the current break label, or null if not in a loop
     */
    public LoopLabelInfo getCurrentBreakLabel() {
        for (int i = breakLabels.size() - 1; i >= 0; i--) {
            if (!breakLabels.get(i).isNamedOnly()) {
                return breakLabels.get(i);
            }
        }
        return null;
    }

    /**
     * Get the internal name of the current class being compiled.
     * Used for resolving 'this' expressions.
     *
     * @return the internal class name (e.g., "com/example/MyClass"), or null if not in a class
     */
    public String getCurrentClassInternalName() {
        return classStack.isEmpty() ? null : classStack.peek();
    }

    /**
     * Gets the current continue label (innermost loop).
     *
     * @return the current continue label, or null if not in a loop
     */
    public LoopLabelInfo getCurrentContinueLabel() {
        if (continueLabels.isEmpty()) {
            return null;
        }
        return continueLabels.peek();
    }

    /**
     * Get the types of the expressions that are known already. They are valid as long as the visible names do not
     * change.
     *
     * @return the types by expression
     */
    public Map<ISwc4jAstExpr, GenericTypeInfo.ElementType> getExpressionTypes() {
        int version = localVariableTable.getVersion() + typeNarrowing.getVersion();
        if (version != expressionTypesVersion) {
            expressionTypes.clear();
            expressionTypesVersion = version;
        }
        return expressionTypes;
    }

    /**
     * Get the names of the classes of the nested functions and object literals. A finally block is generated once for
     * each exit, and its functions need only one class.
     *
     * @return the internal names by everything that the content of the class depends on
     */
    public Map<Object, String> getFunctionClassNames() {
        return functionClassNames;
    }

    /**
     * Get the type of a variable of the function or of the functions around it.
     *
     * @param name         the name of the variable
     * @param defaultValue the value if there is no such variable in the current scope
     * @return the type of the variable
     */
    public String getInferredType(String name, String defaultValue) {
        LocalVariable localVariable = localVariableTable.getVariable(name);
        if (localVariable != null) {
            return localVariable.type();
        }
        CapturedVariable capturedVariable = capturedVariables.get(name);
        return capturedVariable == null ? defaultValue : capturedVariable.originalType();
    }

    /**
     * Find a labeled break target by searching the stack from innermost to outermost.
     *
     * @param labelName the label name to find
     * @return the label info, or null if not found
     */
    public LoopLabelInfo getLabeledBreakLabel(String labelName) {
        for (int i = breakLabels.size() - 1; i >= 0; i--) {
            LoopLabelInfo labelInfo = breakLabels.get(i);
            if (labelInfo.hasLabel(labelName)) {
                return labelInfo;
            }
        }
        return null;
    }

    /**
     * Find a labeled continue target by searching the stack from innermost to outermost.
     *
     * @param labelName the label name to find
     * @return the label info, or null if not found
     */
    public LoopLabelInfo getLabeledContinueLabel(String labelName) {
        for (int i = continueLabels.size() - 1; i >= 0; i--) {
            LoopLabelInfo labelInfo = continueLabels.get(i);
            if (labelInfo.hasLabel(labelName)) {
                return labelInfo;
            }
        }
        return null;
    }

    /**
     * Get the class that this and private names belong to.
     *
     * @return the internal name of the class, or null outside of a class
     */
    public String getLexicalClassInternalName() {
        return lexicalClassInternalName != null ? lexicalClassInternalName : getCurrentClassInternalName();
    }

    /**
     * Get the type arguments of the class that {@code this} belongs to.
     *
     * @return the type information or null if there are no type arguments
     */
    public GenericTypeInfo getLexicalClassTypeInfo() {
        return lexicalClassTypeInfo;
    }

    /**
     * Gets the local variable table for tracking variables and their slots.
     *
     * @return the local variable table
     */
    public LocalVariableTable getLocalVariableTable() {
        return localVariableTable;
    }

    /**
     * Get the type argument that replaces a type parameter.
     *
     * @param typeName the name of the type parameter
     * @return the type, or null if the type parameter is erased
     */
    public GenericTypeInfo.ElementType getTypeArgument(String typeName) {
        for (int i = typeParameterScopes.size() - 1; i >= 0; i--) {
            if (typeParameterScopes.get(i).isTypeParameter(typeName)) {
                return typeParameterScopes.get(i).getTypeArgument(typeName);
            }
        }
        return null;
    }

    /**
     * Get the types that type guards give to variables and members.
     *
     * @return the type narrowing
     */
    public TypeNarrowing getTypeNarrowing() {
        return typeNarrowing;
    }

    /**
     * Get the declaration of a visible type parameter.
     *
     * @param typeName the name
     * @return the declaration or null if it is not known
     */
    public Swc4jAstTsTypeParam getTypeParam(String typeName) {
        for (int i = typeParameterScopes.size() - 1; i >= 0; i--) {
            if (typeParameterScopes.get(i).isTypeParameter(typeName)) {
                return typeParameterScopes.get(i).getTypeParam(typeName);
            }
        }
        return null;
    }

    /**
     * Get the scopes of the visible type parameters.
     *
     * @return the scopes from the outermost to the innermost one
     */
    public List<TypeParameterScope> getTypeParameterScopes() {
        return List.copyOf(typeParameterScopes);
    }

    /**
     * Get what is known about a variable beyond its type.
     *
     * @param name the name
     * @return the details, which are empty for an unknown variable
     */
    public LocalVariable.Details getVariableDetails(String name) {
        LocalVariable localVariable = localVariableTable.getVariable(name);
        if (localVariable != null) {
            return localVariable.details();
        }
        CapturedVariable capturedVariable = capturedVariables.get(name);
        return capturedVariable == null ? LocalVariable.Details.EMPTY : capturedVariable.details();
    }

    /**
     * Take the type parameters of the context around a nested class or a member.
     *
     * @param outerContext the context around it
     */
    public void inheritTypeParameters(CompilationContext outerContext) {
        typeParameterScopes.addAll(outerContext.typeParameterScopes);
    }

    /**
     * Check if the current function is a constructor.
     *
     * @return true for a constructor
     */
    public boolean isConstructor() {
        return constructor;
    }

    /**
     * Check if a nested function captures a variable before its declaration.
     *
     * @param declaration the declaration of the variable
     * @return true if the holder has to exist at the start of the block
     */
    public boolean isEarlyDeclaration(ISwc4jAst declaration) {
        return earlyDeclarations.contains(declaration);
    }

    /**
     * Tell if a return without a value returns null.
     *
     * @return true in an arrow function that returns undefined although its interface wants an object
     */
    public boolean isReturningUndefined() {
        return returningUndefined;
    }

    /**
     * Check if a variable needs a holder that it shares with nested functions.
     *
     * @param declaration the declaration of the variable
     * @return true if it needs a holder
     */
    public boolean isSharedDeclaration(ISwc4jAst declaration) {
        return sharedDeclarations.contains(declaration);
    }

    /**
     * Check if there is no this.
     *
     * @return true in a static method, a static initializer and in an arrow function inside of them
     */
    public boolean isStaticContext() {
        return staticContext;
    }

    /**
     * Check if a type name is a type parameter in any active scope.
     *
     * @param typeName the type name to check
     * @return true if it's a type parameter
     */
    public boolean isTypeParameter(String typeName) {
        for (int i = typeParameterScopes.size() - 1; i >= 0; i--) {
            if (typeParameterScopes.get(i).isTypeParameter(typeName)) {
                return true;
            }
        }
        return false;
    }

    /**
     * Pops the current break label from the stack.
     */
    public void popBreakLabel() {
        if (!breakLabels.isEmpty()) {
            breakLabels.pop();
        }
    }

    /**
     * Pops the captureThis override flag from the stack.
     *
     * @return the override value, or null if the stack is empty
     */
    public Boolean popCaptureThisOverride() {
        if (!captureThisOverrides.isEmpty()) {
            return captureThisOverrides.pop();
        }
        return null;
    }

    /**
     * Pop class.
     */
    public void popClass() {
        if (!classStack.isEmpty()) {
            classStack.pop();
            expressionTypes.clear();
        }
    }

    /**
     * Leave the innermost protected region.
     */
    public void popCleanupScope() {
        cleanupScopes.pop();
    }

    /**
     * Pops the current continue label from the stack.
     */
    public void popContinueLabel() {
        if (!continueLabels.isEmpty()) {
            continueLabels.pop();
        }
    }

    /**
     * Take the labels of the statement that is generated next.
     *
     * @return the names of the labels
     */
    public List<String> popPendingLabelNames() {
        List<String> labelNames = List.copyOf(pendingLabelNames);
        pendingLabelNames.clear();
        return labelNames;
    }

    /**
     * Pop type parameter scope.
     */
    public void popTypeParameterScope() {
        if (!typeParameterScopes.isEmpty()) {
            typeParameterScopes.pop();
            expressionTypes.clear();
        }
    }

    /**
     * Pushes a break label onto the stack.
     *
     * @param labelInfo the break label info
     */
    public void pushBreakLabel(LoopLabelInfo labelInfo) {
        labelInfo.setCleanupDepth(cleanupScopes.size());
        breakLabels.push(labelInfo);
    }

    /**
     * Pushes a captureThis override flag onto the stack.
     *
     * @param value the override value
     */
    public void pushCaptureThisOverride(boolean value) {
        captureThisOverrides.push(value);
    }

    /**
     * Push class.
     *
     * @param internalName the internal name
     */
    public void pushClass(String internalName) {
        classStack.push(internalName);
        expressionTypes.clear();
    }

    /**
     * Enter a protected region.
     *
     * @param cleanupScope the region
     */
    public void pushCleanupScope(CleanupScope cleanupScope) {
        cleanupScopes.push(cleanupScope);
    }

    /**
     * Pushes a continue label onto the stack.
     *
     * @param labelInfo the continue label info
     */
    public void pushContinueLabel(LoopLabelInfo labelInfo) {
        labelInfo.setCleanupDepth(cleanupScopes.size());
        continueLabels.push(labelInfo);
    }

    /**
     * Pushes a pending label name onto the stack.
     *
     * @param labelName the label name
     */
    public void pushPendingLabelName(String labelName) {
        pendingLabelNames.push(labelName);
    }

    /**
     * Push type parameter scope.
     *
     * @param scope the scope
     */
    public void pushTypeParameterScope(TypeParameterScope scope) {
        if (scope != null && !scope.isEmpty()) {
            typeParameterScopes.push(scope);
            expressionTypes.clear();
        }
    }

    /**
     * Replace the class that {@code this} belongs to.
     *
     * @param lexicalClass the class
     * @return the class before
     */
    public LexicalClass replaceLexicalClass(LexicalClass lexicalClass) {
        LexicalClass outerClass = new LexicalClass(lexicalClassInternalName, lexicalClassTypeInfo, staticContext);
        lexicalClassInternalName = lexicalClass.internalName;
        lexicalClassTypeInfo = lexicalClass.genericTypeInfo;
        staticContext = lexicalClass.isStatic;
        expressionTypes.clear();
        return outerClass;
    }

    /**
     * Reset the compilation context for a new method.
     * Does NOT clear the class stack or type parameter scopes - class context is preserved across methods.
     *
     * @param isStatic true if this is for a static method (no 'this' parameter)
     */
    public void reset(boolean isStatic) {
        breakLabels.clear();
        capturedVariables.clear();
        continueLabels.clear();
        // Clear all inferred types scopes and reset to a single base scope
        localVariableTable.reset(isStatic);
        constructor = false;
        // A label or a captured this left behind by a method that failed to compile must not leak
        // into the next method of the same class
        pendingLabelNames.clear();
        captureThisOverrides.clear();
        cleanupScopes.clear();
        expressionTypes.clear();
        typeNarrowing.clear();
        sharedDeclarations.clear();
        earlyDeclarations.clear();
        lexicalClassInternalName = null;
        lexicalClassTypeInfo = null;
        returningUndefined = false;
        staticContext = isStatic;
        // Note: classStack and typeParameterScopes are NOT cleared - class context persists across method resets
    }

    /**
     * Resolve a type parameter to its constraint type (for type erasure).
     * Searches from innermost to outermost scope.
     *
     * @param typeName the type parameter name
     * @return the constraint type, or null if it's a type parameter with no constraint (erases to Object), or empty if not a type parameter at all
     */
    public Optional<ISwc4jAstTsType> resolveTypeParameter(String typeName) {
        for (int i = typeParameterScopes.size() - 1; i >= 0; i--) {
            TypeParameterScope scope = typeParameterScopes.get(i);
            if (scope.isTypeParameter(typeName)) {
                return scope.getConstraint(typeName);
            }
        }
        // Not found - return a special marker (we use Optional<Optional> pattern via empty)
        return Optional.empty();
    }

    /**
     * Run an action as if the current place was the start of a protected region.
     *
     * @param depth  the depth of the region, 0 for the outermost one
     * @param action the action
     * @param <E>    the type of the exception
     * @throws E the exception of the action
     */
    public <E extends Exception> void runBeforeCleanupScope(int depth, CleanupAction<E> action) throws E {
        CleanupScope cleanupScope = cleanupScopes.get(depth);
        List<CleanupScope> innerCleanupScopes = removeFrom(cleanupScopes, depth);
        List<LoopLabelInfo> innerBreakLabels = removeFrom(breakLabels, cleanupScope.getBreakLabelCount());
        List<LoopLabelInfo> innerContinueLabels = removeFrom(continueLabels, cleanupScope.getContinueLabelCount());
        LocalVariableTable.Scopes currentScopes = localVariableTable.getScopes();
        localVariableTable.setScopes(cleanupScope.getLocalVariableScopes());
        TypeNarrowing innerTypeNarrowing = typeNarrowing.removeFrom(cleanupScope.getTypeNarrowingDepth());
        try {
            action.run();
        } finally {
            typeNarrowing.addAll(innerTypeNarrowing);
            localVariableTable.setScopes(currentScopes);
            continueLabels.addAll(innerContinueLabels);
            breakLabels.addAll(innerBreakLabels);
            cleanupScopes.addAll(innerCleanupScopes);
        }
    }

    /**
     * Set if the current function is a constructor, which has to call another constructor.
     *
     * @param constructor true for a constructor
     */
    public void setConstructor(boolean constructor) {
        this.constructor = constructor;
    }

    /**
     * Set if a return without a value returns null.
     *
     * @param returningUndefined true if the function returns undefined although its interface wants an object
     */
    public void setReturningUndefined(boolean returningUndefined) {
        this.returningUndefined = returningUndefined;
    }

    /**
     * Set the declarations of the variables that need a holder.
     *
     * @param declarations the declarations
     */
    public void setSharedDeclarations(BindingAnalyzer.SharedDeclarations declarations) {
        sharedDeclarations.addAll(declarations.declarations());
        earlyDeclarations.addAll(declarations.earlyDeclarations());
    }

    /**
     * Replace the scopes of the visible type parameters.
     *
     * @param scopes the scopes from the outermost to the innermost one
     */
    public void setTypeParameterScopes(List<TypeParameterScope> scopes) {
        typeParameterScopes.clear();
        typeParameterScopes.addAll(scopes);
        expressionTypes.clear();
    }

    /**
     * The class that {@code this} belongs to.
     *
     * @param internalName    the internal name of the class or null for the current class
     * @param genericTypeInfo the type arguments of the class or null
     * @param isStatic        true if {@code this} is the class itself
     */
    public record LexicalClass(String internalName, GenericTypeInfo genericTypeInfo, boolean isStatic) {
    }

    /**
     * An action that can fail.
     *
     * @param <E> the type of the exception
     */
    @FunctionalInterface
    public interface CleanupAction<E extends Exception> {
        /**
         * Run the action.
         *
         * @throws E if it fails
         */
        void run() throws E;
    }
}
