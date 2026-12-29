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
import com.caoccao.swc4j.compiler.constants.ConstantJavaType;

import java.util.*;

/**
 * Manages local variables and their scope in bytecode generation.
 */
public class LocalVariableTable {
    // All allocated variables for maxLocals calculation
    private final List<LocalVariable> allVariables;
    /**
     * The variables by their declarations, because several variables can have the same name.
     */
    private final Map<ISwc4jAst, LocalVariable> declaredVariables = new IdentityHashMap<>();
    // List of scope maps - index 0 is outermost, last index is innermost (current) scope
    // Variables are looked up from innermost to outermost - no copying needed
    private final List<Map<String, LocalVariable>> scopes;
    /**
     * The descriptors of the slots, with those of the holders and of the temporary variables.
     */
    private final Map<Integer, String> typesByIndex = new HashMap<>();
    /**
     * The variables of var declarations in nested blocks, which exist from the start of the function on.
     */
    private final List<LocalVariable> hoistedVariables = new ArrayList<>();
    private int nextIndex; // 0 is reserved for 'this'

    /**
     * Constructs a new LocalVariableTable.
     */
    public LocalVariableTable() {
        allVariables = new ArrayList<>();
        scopes = new ArrayList<>();
        // Initialize with a base scope
        scopes.add(new HashMap<>());
        nextIndex = 1;
    }

    /**
     * Allocate a holder slot for a mutable captured variable and update the variable record.
     *
     * @param name the variable name
     * @return the holder slot index, or -1 if variable not found
     */
    public int allocateHolderForVariable(String name) {
        LocalVariable existing = getVariable(name);
        if (existing == null) {
            return -1;
        }

        // Allocate holder array slot
        int holderIndex = nextIndex;
        nextIndex += 1; // arrays always take 1 slot

        // Create new LocalVariable with holder info and update all references
        LocalVariable updated = existing.withHolder(holderIndex);
        updateVariable(name, updated);
        typesByIndex.put(holderIndex, updated.getHolderType());
        return holderIndex;
    }

    /**
     * Allocate a slot for a value of the compiler. It has no name, so it cannot hide a variable.
     *
     * @param type the descriptor of the value
     * @return the slot
     */
    public int allocateTemporary(String type) {
        int index = nextIndex;
        typesByIndex.put(index, type);
        nextIndex += (type.equals(ConstantJavaType.ABBR_DOUBLE) || type.equals(ConstantJavaType.ABBR_LONG)) ? 2 : 1;
        return index;
    }

    /**
     * Allocates a variable with default mutability (immutable).
     *
     * @param name the variable name
     * @param type the JVM type descriptor
     * @return the allocated slot index
     */
    public int allocateVariable(String name, String type) {
        return allocateVariable(name, type, false);
    }

    /**
     * Allocate a variable with mutability tracking.
     *
     * @param name    the variable name
     * @param type    the JVM type descriptor
     * @param mutable true if declared with 'let' or 'var'
     * @return the allocated slot index
     */
    public int allocateVariable(String name, String type, boolean mutable) {
        int index = nextIndex;
        LocalVariable var = new LocalVariable(name, type, index, mutable);
        scopes.get(scopes.size() - 1).put(name, var);
        allVariables.add(var);
        typesByIndex.put(index, type);
        // Doubles and longs take 2 slots
        nextIndex += (type.equals(ConstantJavaType.ABBR_DOUBLE) || type.equals(ConstantJavaType.ABBR_LONG)) ? 2 : 1;
        return index;
    }

    /**
     * Allocate a variable for a declaration and add it to the current scope.
     *
     * @param declaration the declaration
     * @param name        the name
     * @param type        the descriptor
     * @param mutable     true if the variable can be assigned
     * @param needsHolder true if the variable is shared with nested functions
     * @return the variable
     */
    public LocalVariable declareVariable(
            ISwc4jAst declaration, String name, String type, boolean mutable, boolean needsHolder) {
        allocateVariable(name, type, mutable);
        if (needsHolder) {
            allocateHolderForVariable(name);
        }
        LocalVariable localVariable = getVariable(name);
        declaredVariables.put(declaration, localVariable);
        return localVariable;
    }

    /**
     * Add the variable of a declaration to the current scope.
     *
     * @param declaration the declaration
     * @return the variable, or null if it is not declared yet
     */
    public LocalVariable enterDeclaration(ISwc4jAst declaration) {
        LocalVariable localVariable = declaredVariables.get(declaration);
        if (localVariable != null) {
            scopes.get(scopes.size() - 1).put(localVariable.name(), localVariable);
        }
        return localVariable;
    }

    /**
     * Add the variable of a var declaration to the scope of the function.
     *
     * @param declaration   the declaration
     * @param localVariable the variable, or null to use the one with the name
     * @param name          the name
     * @return the variable, or null if the function has none with the name yet
     */
    public LocalVariable enterFunctionDeclaration(ISwc4jAst declaration, LocalVariable localVariable, String name) {
        Map<String, LocalVariable> functionScope = scopes.get(0);
        if (localVariable == null) {
            localVariable = functionScope.get(name);
        } else {
            functionScope.put(name, localVariable);
            if (scopes.size() > 1 || localVariable.needsHolder()) {
                hoistedVariables.add(localVariable);
            }
        }
        if (localVariable != null) {
            declaredVariables.put(declaration, localVariable);
        }
        return localVariable;
    }

    /**
     * Enters a new scope.
     */
    public void enterScope() {
        scopes.add(new HashMap<>());
    }

    /**
     * Exits the current scope.
     */
    public void exitScope() {
        if (scopes.size() > 1) {
            scopes.remove(scopes.size() - 1);
        }
    }

    /**
     * Gets all allocated variables.
     *
     * @return collection of all variables
     */
    public Collection<LocalVariable> getAllVariables() {
        return allVariables;
    }

    /**
     * Get the variables that have to be initialized at the start of the function.
     *
     * @return the variables of var declarations in nested blocks
     */
    public List<LocalVariable> getHoistedVariables() {
        return hoistedVariables;
    }

    /**
     * Gets the maximum number of local variable slots needed.
     *
     * @return the max locals count
     */
    public int getMaxLocals() {
        return nextIndex;
    }

    /**
     * Get the names that are visible now.
     *
     * @return the scopes, which are not a copy, so later declarations are visible in them, too
     */
    public Scopes getScopes() {
        return new Scopes(List.copyOf(scopes));
    }

    /**
     * Get the descriptor of the value in a slot. Every slot belongs to one variable only.
     *
     * @param index the slot
     * @return the descriptor, or null if no variable has the slot
     */
    public String getTypeByIndex(int index) {
        return typesByIndex.get(index);
    }

    /**
     * Gets a variable by name, searching from innermost to outermost scope.
     *
     * @param name the variable name
     * @return the local variable, or null if not found
     */
    public LocalVariable getVariable(String name) {
        // Search from innermost scope to outermost
        for (int i = scopes.size() - 1; i >= 0; i--) {
            LocalVariable var = scopes.get(i).get(name);
            if (var != null) {
                return var;
            }
        }
        return null;
    }

    /**
     * Gets a variable in the current scope only.
     *
     * @param name the variable name
     * @return the local variable in current scope, or null if not found
     */
    public LocalVariable getVariableInCurrentScope(String name) {
        return scopes.get(scopes.size() - 1).get(name);
    }

    /**
     * Resets the table for instance methods (slot 0 is 'this').
     */
    public void reset() {
        reset(false);
    }

    /**
     * Reset the local variable table.
     *
     * @param isStatic true if this is for a static method (slot 0 is first parameter),                 false for instance methods (slot 0 is 'this')
     */
    public void reset(boolean isStatic) {
        allVariables.clear();
        scopes.clear();
        typesByIndex.clear();
        declaredVariables.clear();
        hoistedVariables.clear();
        scopes.add(new HashMap<>());
        nextIndex = isStatic ? 0 : 1;
    }

    /**
     * Set the names that are visible.
     *
     * @param newScopes the scopes from {@link #getScopes()}
     */
    public void setScopes(Scopes newScopes) {
        scopes.clear();
        scopes.addAll(newScopes.scopes);
    }

    /**
     * Update a variable with new information (e.g., holder index).
     * Updates the variable in all scope maps where it appears.
     *
     * @param name    the variable name
     * @param updated the updated LocalVariable
     */
    public void updateVariable(String name, LocalVariable updated) {
        // Update in scopes. The slot has to match as well, otherwise an outer variable that is
        // shadowed by an inner one of the same name would be replaced by the inner one.
        for (Map<String, LocalVariable> scope : scopes) {
            LocalVariable existing = scope.get(name);
            if (existing != null && existing.index() == updated.index()) {
                scope.put(name, updated);
            }
        }
        // Update in allVariables list
        for (int i = 0; i < allVariables.size(); i++) {
            if (allVariables.get(i).name().equals(name) &&
                    allVariables.get(i).index() == updated.index()) {
                allVariables.set(i, updated);
            }
        }
    }

    /**
     * The visible names.
     */
    public static final class Scopes {
        private final List<Map<String, LocalVariable>> scopes;

        private Scopes(List<Map<String, LocalVariable>> scopes) {
            this.scopes = scopes;
        }
    }
}
