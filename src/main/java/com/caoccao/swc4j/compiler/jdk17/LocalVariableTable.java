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

package com.caoccao.swc4j.compiler.jdk17;

import com.caoccao.swc4j.ast.interfaces.ISwc4jAst;
import com.caoccao.swc4j.compiler.asm.CodeBuilder;
import com.caoccao.swc4j.compiler.constants.ConstantJavaType;
import com.caoccao.swc4j.compiler.memory.CapturedVariable;

import java.util.*;

/**
 * Manages the local variables of a method and their scopes.
 * <p>
 * The variable analysis declares the variables before the code is generated. The generation enters the same scopes
 * again and finds each variable by its declaration.
 */
public class LocalVariableTable {
    /**
     * The variables by their declarations. Shadowed variables have the same name, but different declarations.
     */
    private final Map<ISwc4jAst, LocalVariable> declaredVariables = new IdentityHashMap<>();
    private final List<LocalVariable> hoistedVariables = new ArrayList<>();
    /**
     * The slots that have a value when the method starts.
     */
    private final Set<Integer> parameterSlots = new HashSet<>();
    private final List<Map<String, LocalVariable>> scopes = new ArrayList<>();
    private final Map<Integer, String> typesByIndex = new HashMap<>();
    /**
     * The code that gets the debug information about the variables, or null if it is not needed.
     */
    private CodeBuilder codeBuilder;
    private int nextIndex;
    private int version;

    /**
     * Instantiates a new Local variable table.
     */
    public LocalVariableTable() {
        reset(false);
    }

    /**
     * Allocates a slot for a value that has no name in the source code.
     *
     * @param type the type descriptor
     * @return the slot index
     */
    public int allocateTemporary(String type) {
        int index = nextIndex;
        typesByIndex.put(index, type);
        // long and double take 2 slots
        nextIndex += type.equals(ConstantJavaType.ABBR_DOUBLE) || type.equals(ConstantJavaType.ABBR_LONG) ? 2 : 1;
        return index;
    }

    private void closeScope(Map<String, LocalVariable> scope) {
        if (codeBuilder == null) {
            return;
        }
        for (LocalVariable localVariable : scope.values()) {
            // The closures and the function use the holder only, so the slot of the initial value is not described
            if (localVariable.needsHolder()) {
                codeBuilder.endLocalVariable(localVariable.name() + "$holder", localVariable.getHolderType(),
                        localVariable.holderIndex(), false);
            } else {
                codeBuilder.endLocalVariable(localVariable.name(), localVariable.type(), localVariable.index(),
                        parameterSlots.contains(localVariable.index()));
            }
        }
    }

    /**
     * End the debug information of the variables that are still known at the end of the method.
     */
    public void closeScopes() {
        scopes.forEach(this::closeScope);
    }

    /**
     * Declares a variable around a class expression that is a parameter of the constructor. The array of a variable that
     * closures share is the holder of the parameter.
     *
     * @param capturedVariable the captured variable
     * @param slot             the slot of the parameter
     */
    public void declareCapturedVariable(CapturedVariable capturedVariable, int slot) {
        boolean isHolder = capturedVariable.isHolder();
        LocalVariable localVariable = new LocalVariable(capturedVariable.name(), capturedVariable.originalType(),
                isHolder ? allocateTemporary(capturedVariable.originalType()) : slot, capturedVariable.isMutable(),
                isHolder ? slot : -1, capturedVariable.details());
        scopes.get(scopes.size() - 1).put(capturedVariable.name(), localVariable);
        version++;
    }

    /**
     * Declares a variable in the current scope.
     *
     * @param declaration the declaration
     * @param name        the name
     * @param type        the type descriptor
     * @param mutable     true if the variable can be assigned
     * @param needsHolder true if closures share the variable
     * @param details     what is known beyond the type
     * @return the variable
     */
    public LocalVariable declareVariable(
            ISwc4jAst declaration,
            String name,
            String type,
            boolean mutable,
            boolean needsHolder,
            LocalVariable.Details details) {
        return declareVariable(declaration, name, type, allocateTemporary(type), mutable, needsHolder, details);
    }

    /**
     * Declares a variable with a slot in the current scope. The JVM passes parameters in consecutive slots, so the slots
     * of all parameters are allocated before the first one is declared.
     *
     * @param declaration the declaration
     * @param name        the name
     * @param type        the type descriptor
     * @param index       the slot
     * @param mutable     true if the variable can be assigned
     * @param needsHolder true if closures share the variable
     * @param details     what is known beyond the type
     * @return the variable
     */
    public LocalVariable declareVariable(
            ISwc4jAst declaration,
            String name,
            String type,
            int index,
            boolean mutable,
            boolean needsHolder,
            LocalVariable.Details details) {
        int holderIndex = needsHolder ? allocateTemporary(ConstantJavaType.ARRAY_PREFIX + type) : -1;
        LocalVariable localVariable = new LocalVariable(name, type, index, mutable, holderIndex, details);
        // The variable of a rest parameter is a list, but the slot starts with an array
        typesByIndex.put(index, type);
        scopes.get(scopes.size() - 1).put(name, localVariable);
        declaredVariables.put(declaration, localVariable);
        version++;
        return localVariable;
    }

    /**
     * Makes the variable of a declaration visible in the current scope.
     *
     * @param declaration the declaration
     * @return the variable or null if the declaration was not analyzed
     */
    public LocalVariable enterDeclaration(ISwc4jAst declaration) {
        LocalVariable localVariable = declaredVariables.get(declaration);
        if (localVariable != null && !isHoisted(localVariable)) {
            version++;
            scopes.get(scopes.size() - 1).put(localVariable.name(), localVariable);
        }
        return localVariable;
    }

    /**
     * Start a function or a part of a method that does not see the current variables. The slots stay in use.
     *
     * @return the current scopes for {@link #exitFunctionScope(Scopes)}
     */
    public Scopes enterFunctionScope() {
        version++;
        Scopes currentScopes = getScopes();
        scopes.clear();
        scopes.add(new HashMap<>());
        hoistedVariables.clear();
        return currentScopes;
    }

    /**
     * Enter a new scope.
     */
    public void enterScope() {
        scopes.add(new HashMap<>());
    }

    /**
     * End a part of a method that does not see the outer variables.
     *
     * @param outerScopes the result of {@link #enterFunctionScope()}
     */
    public void exitFunctionScope(Scopes outerScopes) {
        closeScopes();
        setScopes(outerScopes);
        hoistedVariables.clear();
    }

    /**
     * Exit the current scope.
     */
    public void exitScope() {
        if (scopes.size() > 1) {
            Map<String, LocalVariable> scope = scopes.remove(scopes.size() - 1);
            version += scope.isEmpty() ? 0 : 1;
            closeScope(scope);
        }
    }

    /**
     * Get the variables that belong to the function and not to the scope of their declaration. They have to be
     * initialized at the start of the function.
     *
     * @return the variables
     */
    public List<LocalVariable> getHoistedVariables() {
        return hoistedVariables;
    }

    /**
     * Gets max locals.
     *
     * @return the max locals
     */
    public int getMaxLocals() {
        return nextIndex;
    }

    /**
     * Get the current scopes.
     *
     * @return the scopes
     */
    public Scopes getScopes() {
        return new Scopes(List.copyOf(scopes));
    }

    /**
     * Get the declared type of a slot.
     *
     * @param index the slot index
     * @return the type descriptor or null if the slot is unknown
     */
    public String getTypeByIndex(int index) {
        return typesByIndex.get(index);
    }

    /**
     * Get the variable that a name refers to.
     *
     * @param name the name
     * @return the variable or null if there is none
     */
    public LocalVariable getVariable(String name) {
        for (int i = scopes.size() - 1; i >= 0; i--) {
            LocalVariable localVariable = scopes.get(i).get(name);
            if (localVariable != null) {
                return localVariable;
            }
        }
        return null;
    }

    /**
     * Get the variable in a slot.
     *
     * @param index the slot index
     * @return the variable or null if the slot has no name in the source code
     */
    public LocalVariable getVariableByIndex(int index) {
        return declaredVariables.values().stream().filter(localVariable ->
                localVariable.index() == index || localVariable.holderIndex() == index).findFirst().orElse(null);
    }

    /**
     * Get a variable of the function, which is declared by var or as a parameter.
     *
     * @param name the name
     * @return the variable or null if there is none
     */
    public LocalVariable getVariableInFunctionScope(String name) {
        return scopes.get(0).get(name);
    }

    /**
     * Gets a variable of the current scope.
     *
     * @param name the name
     * @return the variable or null if the current scope does not declare it
     */
    public LocalVariable getVariableInScope(String name) {
        return scopes.get(scopes.size() - 1).get(name);
    }

    /**
     * Get a number that changes with the visible variables.
     *
     * @return the version
     */
    public int getVersion() {
        return version;
    }

    /**
     * Declare a variable of the current scope for the whole function, as var does.
     *
     * @param localVariable the variable
     */
    public void hoist(LocalVariable localVariable) {
        scopes.get(0).put(localVariable.name(), localVariable);
        if (scopes.size() > 1) {
            scopes.get(scopes.size() - 1).remove(localVariable.name());
        }
        hoistedVariables.add(localVariable);
        version++;
    }

    /**
     * Check if a variable is initialized at the start of the function.
     *
     * @param localVariable the variable
     * @return true for a variable that is declared by var
     */
    public boolean isHoisted(LocalVariable localVariable) {
        return hoistedVariables.contains(localVariable);
    }

    /**
     * Let another declaration refer to an existing variable, which happens if var declares a name twice.
     *
     * @param declaration   the declaration
     * @param localVariable the variable
     */
    public void redeclareVariable(ISwc4jAst declaration, LocalVariable localVariable) {
        declaredVariables.put(declaration, localVariable);
    }

    /**
     * Resets the table for a new method.
     *
     * @param isStatic true if the method has no this
     */
    public void reset(boolean isStatic) {
        codeBuilder = null;
        scopes.clear();
        typesByIndex.clear();
        declaredVariables.clear();
        hoistedVariables.clear();
        parameterSlots.clear();
        scopes.add(new HashMap<>());
        nextIndex = isStatic ? 0 : 1;
        version++;
    }

    /**
     * Set the code that gets the debug information about the variables.
     *
     * @param codeBuilder the code
     */
    public void setCodeBuilder(CodeBuilder codeBuilder) {
        this.codeBuilder = codeBuilder;
    }

    /**
     * Mark the slots that are allocated so far as parameters, which have a value when the method starts.
     */
    public void setParameters() {
        parameterSlots.addAll(typesByIndex.keySet());
    }

    /**
     * Replace the current scopes.
     *
     * @param newScopes the scopes
     */
    public void setScopes(Scopes newScopes) {
        scopes.clear();
        scopes.addAll(newScopes.scopes);
        version++;
    }

    /**
     * The scopes at a position in the source code.
     */
    public static final class Scopes {
        private final List<Map<String, LocalVariable>> scopes;

        private Scopes(List<Map<String, LocalVariable>> scopes) {
            this.scopes = scopes;
        }

        /**
         * Limit name resolution to the block that declared a constant and its enclosing scopes.
         *
         * @param name the visible constant
         * @return the scopes that can be used to evaluate its initializer
         */
        public Scopes atDeclaration(String name) {
            for (int i = scopes.size() - 1; i >= 0; i--) {
                if (scopes.get(i).containsKey(name)) {
                    return i == scopes.size() - 1 ? this : new Scopes(scopes.subList(0, i + 1));
                }
            }
            return empty();
        }

        /**
         * Get the scopes of a position that does not see any variable.
         *
         * @return the scopes
         */
        public static Scopes empty() {
            return new Scopes(List.of(new HashMap<>()));
        }
    }
}
