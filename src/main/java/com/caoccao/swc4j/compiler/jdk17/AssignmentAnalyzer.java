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

import com.caoccao.swc4j.ast.clazz.Swc4jAstClassMethod;
import com.caoccao.swc4j.ast.clazz.Swc4jAstComputedPropName;
import com.caoccao.swc4j.ast.clazz.Swc4jAstConstructor;
import com.caoccao.swc4j.ast.clazz.Swc4jAstFunction;
import com.caoccao.swc4j.ast.clazz.Swc4jAstPrivateMethod;
import com.caoccao.swc4j.ast.expr.*;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAst;
import com.caoccao.swc4j.ast.pat.Swc4jAstBindingIdent;
import com.caoccao.swc4j.ast.stmt.Swc4jAstForInStmt;
import com.caoccao.swc4j.ast.stmt.Swc4jAstForOfStmt;
import com.caoccao.swc4j.ast.stmt.Swc4jAstVarDecl;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.AstUtils;

import java.util.*;

/**
 * Finds the assignments of a program that a call can run, so that a type guard before the call tells nothing certain about
 * the value after it.
 */
public final class AssignmentAnalyzer {
    /**
     * The name of a member whose key is only known at runtime.
     */
    public static final String ANY_NAME = "*";
    private final Map<String, List<Assignment>> assignments = new HashMap<>();

    /**
     * Instantiates a new assignment analyzer.
     *
     * @param program the program
     */
    public AssignmentAnalyzer(ISwc4jAst program) {
        collect(program, null);
    }

    /**
     * Count the variables and the parameters with a name. The target of an assignment is no declaration.
     *
     * @param ast  the part of the program
     * @param name the name
     * @return the number of the declarations
     */
    public static int getDeclarationCount(ISwc4jAst ast, String name) {
        int count = ast instanceof Swc4jAstBindingIdent bindingIdent && name.equals(bindingIdent.getId().getSym()) ? 1 : 0;
        ISwc4jAst target = ast instanceof Swc4jAstAssignExpr assignExpr ? assignExpr.getLeft()
                : ast instanceof Swc4jAstForInStmt forInStmt ? forInStmt.getLeft()
                : ast instanceof Swc4jAstForOfStmt forOfStmt ? forOfStmt.getLeft() : null;
        for (ISwc4jAst child : ast.getChildNodes()) {
            count += child != target || child instanceof Swc4jAstVarDecl ? getDeclarationCount(child, name) : 0;
        }
        return count;
    }

    /**
     * Get the names of a variable and the members that an expression reads.
     *
     * @param ast the expression
     * @return the names or null if the expression is something else
     */
    private static List<String> getPath(ISwc4jAst ast) {
        if (ast instanceof Swc4jAstParenExpr parenExpr) {
            return getPath(parenExpr.getExpr());
        }
        if (ast instanceof Swc4jAstTsNonNullExpr tsNonNullExpr) {
            return getPath(tsNonNullExpr.getExpr());
        }
        if (ast instanceof Swc4jAstIdent ident) {
            return List.of(ident.getSym());
        }
        if (ast instanceof Swc4jAstBindingIdent bindingIdent) {
            return List.of(bindingIdent.getId().getSym());
        }
        if (ast instanceof Swc4jAstMemberExpr memberExpr) {
            // Only the last name matters, because every object can be the one of the reference
            String name = memberExpr.getProp() instanceof Swc4jAstComputedPropName computedPropName
                    ? AstUtils.extractPropertyName(computedPropName) : memberExpr.getProp().toString();
            return List.of("", name == null ? ANY_NAME : name);
        }
        return null;
    }

    private static boolean isInside(ISwc4jAst ast, ISwc4jAst outerAst) {
        for (ISwc4jAst parent = ast; parent != null; parent = parent.getParent()) {
            if (parent == outerAst) {
                return true;
            }
        }
        return false;
    }

    private void collect(ISwc4jAst ast, ISwc4jAst function) {
        ISwc4jAst target = ast instanceof Swc4jAstAssignExpr assignExpr ? assignExpr.getLeft()
                : ast instanceof Swc4jAstUpdateExpr updateExpr ? updateExpr.getArg()
                : ast instanceof Swc4jAstForInStmt forInStmt ? forInStmt.getLeft()
                : ast instanceof Swc4jAstForOfStmt forOfStmt ? forOfStmt.getLeft() : null;
        if (target != null && !(target instanceof Swc4jAstVarDecl) && function != null) {
            collectTargets(target, function);
        }
        boolean isFunction = ast instanceof Swc4jAstArrowExpr || ast instanceof Swc4jAstFunction
                && !(ast.getParent() instanceof Swc4jAstClassMethod) && !(ast.getParent() instanceof Swc4jAstPrivateMethod)
                || ast instanceof Swc4jAstClassMethod || ast instanceof Swc4jAstPrivateMethod;
        // A call cannot run the constructor of an object that exists already
        ISwc4jAst innerFunction = isFunction ? ast : ast instanceof Swc4jAstConstructor ? null : function;
        for (ISwc4jAst child : ast.getChildNodes()) {
            collect(child, innerFunction);
        }
    }

    private void collectTargets(ISwc4jAst target, ISwc4jAst function) {
        List<String> path = getPath(target);
        if (path != null) {
            assignments.computeIfAbsent(path.get(path.size() - 1), name -> new ArrayList<>())
                    .add(new Assignment(path.size() > 1, function));
        } else {
            target.getChildNodes().forEach(child -> collectTargets(child, function));
        }
    }

    /**
     * Can the call of a function change a variable or a member.
     *
     * @param stmt     the statement with the call
     * @param path     the names of the variable and the members
     * @param isModule true if the variable is declared outside of functions
     * @return true : yes, false : no
     */
    public boolean isChangedByCall(ISwc4jAst stmt, List<String> path, boolean isModule) {
        if (path.size() > 1) {
            for (String name : path.subList(1, path.size())) {
                if (isMemberChanged(stmt, name)) {
                    return true;
                }
            }
            return isMemberChanged(stmt, ANY_NAME) || isVariableChanged(stmt, path.get(0), isModule);
        }
        return isVariableChanged(stmt, path.get(0), isModule);
    }

    private boolean isMemberChanged(ISwc4jAst stmt, String name) {
        return assignments.getOrDefault(name, List.of()).stream().anyMatch(
                assignment -> assignment.isMember && !isInside(stmt, assignment.function));
    }

    private boolean isVariableChanged(ISwc4jAst stmt, String name, boolean isModule) {
        ISwc4jAst outerFunction = null;
        for (ISwc4jAst parent = stmt; parent != null; parent = parent.getParent()) {
            outerFunction = parent instanceof Swc4jAstFunction || parent instanceof Swc4jAstArrowExpr
                    || parent instanceof Swc4jAstConstructor ? parent : outerFunction;
        }
        for (Assignment assignment : assignments.getOrDefault(name, List.of())) {
            if (!assignment.isMember && !isInside(stmt, assignment.function)
                    && (isModule || isInside(assignment.function, outerFunction))
                    && getDeclarationCount(assignment.function, name) == 0) {
                return true;
            }
        }
        return false;
    }

    /**
     * An assignment in a function.
     *
     * @param isMember true for a member of an object, false for a variable
     * @param function the function
     */
    private record Assignment(boolean isMember, ISwc4jAst function) {
    }
}
