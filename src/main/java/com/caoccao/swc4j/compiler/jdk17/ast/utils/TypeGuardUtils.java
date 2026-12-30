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

package com.caoccao.swc4j.compiler.jdk17.ast.utils;

import com.caoccao.swc4j.ast.clazz.Swc4jAstClassMethod;
import com.caoccao.swc4j.ast.clazz.Swc4jAstFunction;
import com.caoccao.swc4j.ast.enums.Swc4jAstBinaryOp;
import com.caoccao.swc4j.ast.enums.Swc4jAstUnaryOp;
import com.caoccao.swc4j.ast.expr.Swc4jAstAssignExpr;
import com.caoccao.swc4j.ast.expr.Swc4jAstBinExpr;
import com.caoccao.swc4j.ast.expr.Swc4jAstCallExpr;
import com.caoccao.swc4j.ast.expr.Swc4jAstIdent;
import com.caoccao.swc4j.ast.expr.Swc4jAstMemberExpr;
import com.caoccao.swc4j.ast.expr.Swc4jAstParenExpr;
import com.caoccao.swc4j.ast.expr.Swc4jAstThisExpr;
import com.caoccao.swc4j.ast.expr.Swc4jAstTsNonNullExpr;
import com.caoccao.swc4j.ast.expr.Swc4jAstUnaryExpr;
import com.caoccao.swc4j.ast.expr.Swc4jAstUpdateExpr;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAst;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstExpr;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstStmt;
import com.caoccao.swc4j.ast.miscs.Swc4jAstSwitchCase;
import com.caoccao.swc4j.ast.pat.Swc4jAstBindingIdent;
import com.caoccao.swc4j.ast.stmt.Swc4jAstBlockStmt;
import com.caoccao.swc4j.ast.stmt.Swc4jAstExprStmt;
import com.caoccao.swc4j.ast.stmt.Swc4jAstForInStmt;
import com.caoccao.swc4j.ast.stmt.Swc4jAstForOfStmt;
import com.caoccao.swc4j.ast.stmt.Swc4jAstIfStmt;
import com.caoccao.swc4j.ast.stmt.Swc4jAstReturnStmt;
import com.caoccao.swc4j.ast.stmt.Swc4jAstSwitchStmt;
import com.caoccao.swc4j.ast.stmt.Swc4jAstTryStmt;
import com.caoccao.swc4j.ast.stmt.Swc4jAstVarDecl;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.constants.ConstantJavaType;
import com.caoccao.swc4j.compiler.jdk17.GenericTypeInfo;
import com.caoccao.swc4j.compiler.jdk17.PendingTypeException;
import com.caoccao.swc4j.compiler.jdk17.TypeNarrowing;
import com.caoccao.swc4j.compiler.memory.CompilationContext;
import com.caoccao.swc4j.compiler.memory.JavaTypeInfo;
import com.caoccao.swc4j.compiler.memory.MethodInfo;
import com.caoccao.swc4j.compiler.utils.TypeConversionUtils;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

import java.math.BigDecimal;
import java.util.*;
import java.util.function.Predicate;

/**
 * Finds the types that a condition gives to variables and members, such as {@code x instanceof C},
 * {@code typeof x === "string"}, {@code shape.kind === "circle"} or the call of a function with the result
 * {@code x is C}.
 */
public final class TypeGuardUtils {
    private TypeGuardUtils() {
    }

    private static void add(
            ByteCodeCompiler compiler,
            ISwc4jAstExpr expr,
            GenericTypeInfo.ElementType type,
            Map<List<Object>, TypeNarrowing.NarrowedType> types) throws Swc4jByteCodeCompilerException {
        List<Object> reference = type == null ? null : ValueLocation.getReference(compiler, expr);
        if (reference != null) {
            types.put(reference, new TypeNarrowing.NarrowedType(type, getPath(expr)));
        }
    }

    /**
     * Select the types of a union by the constant values that a member can have.
     */
    private static void addMemberTypes(
            ByteCodeCompiler compiler,
            Swc4jAstMemberExpr memberExpr,
            Predicate<Set<?>> filter,
            Map<List<Object>, TypeNarrowing.NarrowedType> types) throws Swc4jByteCodeCompilerException {
        String memberName = compiler.getTypeResolver().extractMemberExprPropName(memberExpr);
        GenericTypeInfo.ElementType type = memberName == null ? null : getType(compiler, memberExpr.getObj());
        if (type != null && type.isKind(GenericTypeInfo.Kind.UNION)) {
            add(compiler, memberExpr.getObj(), select(compiler, type, unionType -> {
                GenericTypeInfo.ElementType memberType = compiler.getTypeResolver().getMemberType(unionType, memberName);
                Set<?> literals = memberType == null || memberType.genericTypeInfo() == null
                        ? null : memberType.genericTypeInfo().getLiterals();
                return literals == null || filter.test(literals);
            }), types);
        }
    }

    private static void collect(
            ByteCodeCompiler compiler,
            ISwc4jAstExpr testExpr,
            boolean outcome,
            Map<List<Object>, TypeNarrowing.NarrowedType> types) throws Swc4jByteCodeCompilerException {
        ISwc4jAstExpr expr = AstUtils.stripParentheses(testExpr);
        if (expr instanceof Swc4jAstUnaryExpr unaryExpr) {
            if (unaryExpr.getOp() == Swc4jAstUnaryOp.Bang) {
                collect(compiler, unaryExpr.getArg(), !outcome, types);
            }
        } else if (expr instanceof Swc4jAstIdent ident) {
            collectAlias(compiler, ident, outcome, types);
        } else if (expr instanceof Swc4jAstMemberExpr memberExpr) {
            // The member is true or false in each type of the union, as in result.ok
            addMemberTypes(compiler, memberExpr, literals -> literals.stream().anyMatch(
                    value -> isTruthy(value) == outcome), types);
        } else if (expr instanceof Swc4jAstCallExpr callExpr) {
            MethodInfo.TypeGuard typeGuard = compiler.getCallExpressionProcessor().findTypeGuard(callExpr);
            if (typeGuard != null && typeGuard.index() < callExpr.getArgs().size()) {
                ISwc4jAstExpr argExpr = callExpr.getArgs().get(typeGuard.index()).getExpr();
                if (typeGuard.elementType() == null) {
                    collect(compiler, argExpr, outcome, types);
                } else {
                    add(compiler, argExpr, narrowToClass(
                            compiler, getType(compiler, argExpr), typeGuard.elementType(), outcome), types);
                }
            } else if (typeGuard == null && callExpr.getArgs().size() == 1
                    && compiler.getCallExpressionProcessor().isArrayCheck(callExpr)) {
                ISwc4jAstExpr argExpr = callExpr.getArgs().get(0).getExpr();
                GenericTypeInfo.ElementType type = getType(compiler, argExpr);
                if (type != null && type.isKind(GenericTypeInfo.Kind.UNION)) {
                    add(compiler, argExpr, select(compiler, type, unionType ->
                            isArray(compiler, unionType.type()) == outcome), types);
                } else if (type != null && outcome && ArithmeticUtils.isUnknown(compiler, type)) {
                    add(compiler, argExpr, new GenericTypeInfo.ElementType(ConstantJavaType.LJAVA_UTIL_LIST,
                            GenericTypeInfo.ofArray(GenericTypeInfo.ElementType.OBJECT)), types);
                }
            }
        } else if (expr instanceof Swc4jAstBinExpr binExpr) {
            switch (binExpr.getOp()) {
                case LogicalAnd, LogicalOr -> {
                    if (outcome == (binExpr.getOp() == Swc4jAstBinaryOp.LogicalAnd)) {
                        // Both operands have the outcome
                        collect(compiler, binExpr.getLeft(), outcome, types);
                        collectNext(compiler, types, nextTypes ->
                                collect(compiler, binExpr.getRight(), outcome, nextTypes));
                    } else {
                        // The left operand has the outcome, or only the right one has it
                        Map<List<Object>, TypeNarrowing.NarrowedType> leftTypes = new HashMap<>();
                        collect(compiler, binExpr.getLeft(), outcome, leftTypes);
                        Map<List<Object>, TypeNarrowing.NarrowedType> rightTypes = new HashMap<>();
                        collect(compiler, binExpr.getLeft(), !outcome, rightTypes);
                        collectNext(compiler, rightTypes, nextTypes ->
                                collect(compiler, binExpr.getRight(), outcome, nextTypes));
                        types.putAll(join(compiler, leftTypes, rightTypes));
                    }
                }
                case In -> {
                    String name = LiteralUtils.getConstant(
                            compiler, binExpr.getLeft()) instanceof String text ? text : null;
                    GenericTypeInfo.ElementType type = name == null ? null : getType(compiler, binExpr.getRight());
                    if (type != null && type.isKind(GenericTypeInfo.Kind.UNION)) {
                        add(compiler, binExpr.getRight(), select(compiler, type, unionType -> {
                            boolean isPresent = compiler.getTypeResolver().hasMember(unionType, name);
                            return outcome ? isPresent || ArithmeticUtils.isUnknown(compiler, unionType) : !isPresent
                                    || compiler.getTypeResolver().getOptionalMembers(unionType).contains(name);
                        }), types);
                    }
                }
                case EqEq, EqEqEq, NotEq, NotEqEq -> {
                    boolean isEqual = binExpr.getOp() == Swc4jAstBinaryOp.EqEq || binExpr.getOp() == Swc4jAstBinaryOp.EqEqEq;
                    collectEquality(compiler, binExpr.getLeft(), binExpr.getRight(), outcome == isEqual, types);
                    collectEquality(compiler, binExpr.getRight(), binExpr.getLeft(), outcome == isEqual, types);
                }
                case InstanceOf -> {
                    String name = AstUtils.extractQualifiedName(binExpr.getRight());
                    JavaTypeInfo typeInfo = name == null ? null : compiler.getTypeResolver().resolveClass(name);
                    if (typeInfo != null) {
                        // Every exception of the JVM is an Error
                        String type = "L" + (ErrorApiUtils.isJsError(typeInfo.getInternalName())
                                ? ConstantJavaType.JAVA_LANG_THROWABLE : typeInfo.getInternalName()) + ";";
                        add(compiler, binExpr.getLeft(), narrowToClass(compiler, getType(compiler, binExpr.getLeft()),
                                new GenericTypeInfo.ElementType(type, null), outcome), types);
                    }
                }
                default -> {
                }
            }
        }
    }

    /**
     * Collect the types of a condition that a constant holds, as in {@code const isText = typeof x === "string"}. They are
     * only valid if nothing changes the variables of the condition.
     */
    private static void collectAlias(
            ByteCodeCompiler compiler,
            Swc4jAstIdent ident,
            boolean outcome,
            Map<List<Object>, TypeNarrowing.NarrowedType> types) throws Swc4jByteCodeCompilerException {
        String name = ident.getSym();
        CompilationContext context = compiler.getMemory().getCompilationContext();
        ISwc4jAstExpr constantExpr = context.getInferredType(name, null) == null
                ? null : context.getVariableDetails(name).constantExpr();
        if (constantExpr == null || AstUtils.stripParentheses(constantExpr) instanceof Swc4jAstIdent) {
            return;
        }
        ISwc4jAst root = ident;
        while (root.getParent() != null && !(root instanceof Swc4jAstFunction || root instanceof Swc4jAstClassMethod)) {
            root = root.getParent();
        }
        ISwc4jAst function = root;
        Map<List<Object>, TypeNarrowing.NarrowedType> aliasTypes = new HashMap<>();
        try {
            collect(compiler, constantExpr, outcome, aliasTypes);
        } catch (Swc4jByteCodeCompilerException e) {
            // A function that uses the constant does not have to know the variables of its condition
            return;
        }
        aliasTypes.values().removeIf(type -> isAssigned(function, type.path())
                || getDeclarationCount(function, type.path().get(0)) > 1);
        types.putAll(aliasTypes);
    }

    private static void collectEquality(
            ByteCodeCompiler compiler,
            ISwc4jAstExpr expr,
            ISwc4jAstExpr otherExpr,
            boolean isEqual,
            Map<List<Object>, TypeNarrowing.NarrowedType> types) throws Swc4jByteCodeCompilerException {
        ISwc4jAstExpr innerExpr = AstUtils.stripParentheses(expr);
        Object value = LiteralUtils.getConstant(compiler, otherExpr);
        if (value == null) {
            return;
        }
        if (innerExpr instanceof Swc4jAstUnaryExpr unaryExpr && unaryExpr.getOp() == Swc4jAstUnaryOp.TypeOf
                && value instanceof String name) {
            add(compiler, unaryExpr.getArg(),
                    narrowToTypeOf(compiler, getType(compiler, unaryExpr.getArg()), name, isEqual), types);
            return;
        }
        Predicate<Set<?>> filter = literals ->
                isEqual ? literals.contains(value) : literals.size() > 1 || !literals.contains(value);
        GenericTypeInfo.ElementType type = getType(compiler, innerExpr);
        if (type != null && type.isKind(GenericTypeInfo.Kind.UNION)) {
            add(compiler, innerExpr, select(compiler, type, unionType -> {
                Set<?> literals = unionType.genericTypeInfo() == null ? null : unionType.genericTypeInfo().getLiterals();
                return literals != null ? filter.test(literals) : !isEqual || value instanceof GenericTypeInfo.EnumMember
                        || isTypeOf(compiler, unionType, ObjectApiUtils.typeOf(value));
            }), types);
        }
        if (innerExpr instanceof Swc4jAstMemberExpr memberExpr) {
            // The object is one of the types whose member can have the value
            addMemberTypes(compiler, memberExpr, filter, types);
        }
    }

    /**
     * Collect the types of a condition that is only evaluated if the types so far are known.
     */
    private static void collectNext(
            ByteCodeCompiler compiler, Map<List<Object>, TypeNarrowing.NarrowedType> types, TypeCollector collector)
            throws Swc4jByteCodeCompilerException {
        TypeNarrowing typeNarrowing = compiler.getMemory().getCompilationContext().getTypeNarrowing();
        typeNarrowing.enterScope(types);
        try {
            collector.collect(types);
        } finally {
            typeNarrowing.exitScope();
        }
    }

    /**
     * Collect the types of the case that no label of a switch statement has the value.
     */
    private static void collectNoLabel(
            ByteCodeCompiler compiler, Swc4jAstSwitchStmt switchStmt, Map<List<Object>, TypeNarrowing.NarrowedType> types)
            throws Swc4jByteCodeCompilerException {
        for (Swc4jAstSwitchCase switchCase : switchStmt.getCases()) {
            if (switchCase.getTest().isPresent()) {
                collectNext(compiler, types, nextTypes -> collectEquality(
                        compiler, switchStmt.getDiscriminant(), switchCase.getTest().get(), false, nextTypes));
            }
        }
    }

    /**
     * Start a part of a function in which a condition has an outcome. {@link #exit} ends it. The statements in this part
     * call {@link #enterStatement} and {@link #exitStatement}, so a variable has the type until it changes.
     *
     * @param compiler the compiler
     * @param testExpr the condition
     * @param outcome  the outcome of the condition
     * @throws Swc4jByteCodeCompilerException the swc4j byte code compiler exception
     */
    public static void enter(ByteCodeCompiler compiler, ISwc4jAstExpr testExpr, boolean outcome)
            throws Swc4jByteCodeCompilerException {
        enter(compiler, testExpr, outcome, path -> isAssigned(testExpr, path));
    }

    /**
     * Start an expression that is only evaluated if a condition has an outcome. {@link #exit} ends it.
     *
     * @param compiler the compiler
     * @param testExpr the condition
     * @param outcome  the outcome of the condition
     * @param expr     the expression
     * @throws Swc4jByteCodeCompilerException the swc4j byte code compiler exception
     */
    public static void enter(
            ByteCodeCompiler compiler, ISwc4jAstExpr testExpr, boolean outcome, ISwc4jAstExpr expr)
            throws Swc4jByteCodeCompilerException {
        enter(compiler, testExpr, outcome, path -> isAssigned(testExpr, path) || isAssignedEarly(expr, path));
    }

    private static void enter(
            ByteCodeCompiler compiler, ISwc4jAstExpr testExpr, boolean outcome, Predicate<List<String>> filter)
            throws Swc4jByteCodeCompilerException {
        enter(compiler, types -> collect(compiler, testExpr, outcome, types), filter);
    }

    private static void enter(ByteCodeCompiler compiler, TypeCollector collector, Predicate<List<String>> filter)
            throws Swc4jByteCodeCompilerException {
        Map<List<Object>, TypeNarrowing.NarrowedType> types = new HashMap<>();
        try {
            collector.collect(types);
        } catch (PendingTypeException e) {
            // The types are found as soon as the type of the function is known
        }
        types.values().removeIf(type -> filter.test(type.path()));
        compiler.getMemory().getCompilationContext().getTypeNarrowing().enterScope(types);
    }

    /**
     * Start the statements after another one that is only left if a condition has an outcome, such as an if statement
     * with a return or the call of a function that asserts something. {@link #exit} ends them.
     *
     * @param compiler the compiler
     * @param stmt     the statement
     * @return true if the statement has a condition, so that the following statements have to be ended
     * @throws Swc4jByteCodeCompilerException the swc4j byte code compiler exception
     */
    public static boolean enterAfter(ByteCodeCompiler compiler, ISwc4jAstStmt stmt) throws Swc4jByteCodeCompilerException {
        if (stmt instanceof Swc4jAstSwitchStmt switchStmt) {
            // The statements after the switch statement only run if no label has the value
            boolean isLeft = ControlFlowUtils.isLeftByAllClauses(compiler, switchStmt);
            if (isLeft) {
                enter(compiler, types -> collectNoLabel(compiler, switchStmt, types), path -> isAssigned(stmt, path));
            }
            return isLeft;
        }
        Boolean outcome = ControlFlowUtils.getOutcomeAfter(compiler, stmt);
        ISwc4jAstExpr testExpr = null;
        if (outcome != null) {
            testExpr = ((Swc4jAstIfStmt) stmt).getTest();
        } else if (stmt instanceof Swc4jAstExprStmt exprStmt
                && compiler.getCallExpressionProcessor().isAssertion(exprStmt.getExpr())) {
            testExpr = exprStmt.getExpr();
        }
        if (testExpr != null) {
            enter(compiler, testExpr, outcome == null || outcome, path -> isAssigned(stmt, path));
        }
        return testExpr != null;
    }

    /**
     * Start a list of statements, in which variables can lose their types. {@link #exit} ends it.
     *
     * @param compiler the compiler
     */
    public static void enterBlock(ByteCodeCompiler compiler) {
        compiler.getMemory().getCompilationContext().getTypeNarrowing().enterScope(Map.of());
    }

    /**
     * Start a clause of a switch statement, in which the value has one of the labels that lead to the clause. {@link #exit}
     * ends it.
     *
     * @param compiler   the compiler
     * @param switchStmt the switch statement
     * @param index      the index of the clause
     * @throws Swc4jByteCodeCompilerException the swc4j byte code compiler exception
     */
    public static void enterClause(ByteCodeCompiler compiler, Swc4jAstSwitchStmt switchStmt, int index)
            throws Swc4jByteCodeCompilerException {
        List<Swc4jAstSwitchCase> cases = switchStmt.getCases();
        int startIndex = index;
        while (startIndex > 0 && !ControlFlowUtils.isLeft(compiler, cases.get(startIndex - 1).getCons())) {
            // The clause before this one continues here
            startIndex--;
        }
        List<Swc4jAstSwitchCase> activeCases = cases.subList(startIndex, index + 1);
        enter(compiler, types -> {
            Map<List<Object>, TypeNarrowing.NarrowedType> commonTypes = null;
            for (Swc4jAstSwitchCase switchCase : activeCases) {
                Map<List<Object>, TypeNarrowing.NarrowedType> caseTypes = new HashMap<>();
                if (switchCase.getTest().isPresent()) {
                    collectEquality(
                            compiler, switchStmt.getDiscriminant(), switchCase.getTest().get(), true, caseTypes);
                } else {
                    collectNoLabel(compiler, switchStmt, caseTypes);
                }
                commonTypes = commonTypes == null ? caseTypes : join(compiler, commonTypes, caseTypes);
            }
            types.putAll(commonTypes);
        }, path -> isAssigned(switchStmt.getDiscriminant(), path) || activeCases.subList(0, activeCases.size() - 1)
                .stream().anyMatch(switchCase -> isAssigned(switchCase, path)));
    }

    /**
     * Start a statement. A variable has its declared type in the statement if the statement can use it after a change.
     *
     * @param compiler the compiler
     * @param stmt     the statement
     */
    public static void enterStatement(ByteCodeCompiler compiler, ISwc4jAstStmt stmt) {
        TypeNarrowing typeNarrowing = compiler.getMemory().getCompilationContext().getTypeNarrowing();
        if (!typeNarrowing.isEmpty()) {
            typeNarrowing.forget(path -> isAssignedEarly(stmt, path));
        }
    }

    /**
     * End the part of a function that {@link #enter} started.
     *
     * @param compiler the compiler
     */
    public static void exit(ByteCodeCompiler compiler) {
        compiler.getMemory().getCompilationContext().getTypeNarrowing().exitScope();
    }

    /**
     * End a statement. The variables that it changes have their declared type in the following statements.
     *
     * @param compiler the compiler
     * @param stmt     the statement
     */
    public static void exitStatement(ByteCodeCompiler compiler, ISwc4jAstStmt stmt) {
        TypeNarrowing typeNarrowing = compiler.getMemory().getCompilationContext().getTypeNarrowing();
        if (!typeNarrowing.isEmpty()) {
            typeNarrowing.forget(path -> isAssigned(stmt, path));
        }
    }

    private static int getDeclarationCount(ISwc4jAst ast, String name) {
        int count = ast instanceof Swc4jAstBindingIdent bindingIdent && name.equals(bindingIdent.getId().getSym()) ? 1 : 0;
        for (ISwc4jAst child : ast.getChildNodes()) {
            count += getDeclarationCount(child, name);
        }
        return count;
    }

    private static List<String> getPath(ISwc4jAst ast) {
        if (ast instanceof Swc4jAstParenExpr parenExpr) {
            return getPath(parenExpr.getExpr());
        }
        if (ast instanceof Swc4jAstTsNonNullExpr tsNonNullExpr) {
            return getPath(tsNonNullExpr.getExpr());
        }
        if (ast instanceof Swc4jAstThisExpr) {
            return List.of("this");
        }
        if (ast instanceof Swc4jAstIdent ident) {
            return List.of(ident.getSym());
        }
        if (ast instanceof Swc4jAstBindingIdent bindingIdent) {
            return List.of(bindingIdent.getId().getSym());
        }
        List<String> path = ast instanceof Swc4jAstMemberExpr memberExpr ? getPath(memberExpr.getObj()) : null;
        if (path == null) {
            return null;
        }
        List<String> memberPath = new ArrayList<>(path);
        memberPath.add(((Swc4jAstMemberExpr) ast).getProp().toString());
        return memberPath;
    }

    private static GenericTypeInfo.ElementType getType(ByteCodeCompiler compiler, ISwc4jAstExpr expr)
            throws Swc4jByteCodeCompilerException {
        ValueLocation location = ValueLocation.getReference(compiler, expr) == null
                ? null : ValueLocation.of(compiler, AstUtils.stripParentheses(expr));
        return location == null
                ? null : new GenericTypeInfo.ElementType(location.getType(), location.getGenericTypeInfo());
    }

    private static boolean isArray(ByteCodeCompiler compiler, String type) {
        return TypeConversionUtils.isArrayDescriptor(type)
                || ClassHierarchyUtils.isAssignable(compiler, type, ConstantJavaType.LJAVA_UTIL_LIST);
    }

    private static boolean isAssigned(ISwc4jAst ast, List<String> path) {
        ISwc4jAst target = ast instanceof Swc4jAstAssignExpr assignExpr ? assignExpr.getLeft()
                : ast instanceof Swc4jAstUpdateExpr updateExpr ? updateExpr.getArg()
                : ast instanceof Swc4jAstForInStmt forInStmt ? forInStmt.getLeft()
                : ast instanceof Swc4jAstForOfStmt forOfStmt ? forOfStmt.getLeft() : null;
        return target != null && !(target instanceof Swc4jAstVarDecl) && isTarget(target, path)
                || ast.getChildNodes().stream().anyMatch(child -> isAssigned(child, path));
    }

    /**
     * Can a statement or an expression use a variable or a member after it was assigned. The value of an assignment is
     * calculated before, and the statements of a block, of the branches of an if statement and of a try statement are
     * checked on their own.
     */
    private static boolean isAssignedEarly(ISwc4jAst ast, List<String> path) {
        if (!isAssigned(ast, path)) {
            return false;
        }
        if (ast instanceof Swc4jAstExprStmt exprStmt) {
            return isAssignedEarly(exprStmt.getExpr(), path);
        }
        if (ast instanceof Swc4jAstReturnStmt returnStmt) {
            return isAssignedEarly(returnStmt.getArg().get(), path);
        }
        if (ast instanceof Swc4jAstParenExpr parenExpr) {
            return isAssignedEarly(parenExpr.getExpr(), path);
        }
        if (ast instanceof Swc4jAstAssignExpr assignExpr) {
            return getPath(assignExpr.getLeft()) == null || isAssigned(assignExpr.getRight(), path);
        }
        return ast instanceof Swc4jAstIfStmt ifStmt ? isAssigned(ifStmt.getTest(), path)
                : !(ast instanceof Swc4jAstUpdateExpr || ast instanceof Swc4jAstBlockStmt || ast instanceof Swc4jAstTryStmt);
    }

    private static boolean isClass(ByteCodeCompiler compiler, String type) {
        return TypeConversionUtils.isObjectDescriptor(type)
                && !ClassHierarchyUtils.isInterface(compiler, TypeConversionUtils.descriptorToInternalName(type));
    }

    /**
     * Do the labels of {@code switch (typeof x)} name all types of a union.
     *
     * @param compiler   the compiler
     * @param switchStmt the switch statement
     * @return true : yes, false : no, or the discriminant is something else
     * @throws Swc4jByteCodeCompilerException the swc4j byte code compiler exception
     */
    public static boolean isExhaustive(ByteCodeCompiler compiler, Swc4jAstSwitchStmt switchStmt)
            throws Swc4jByteCodeCompilerException {
        GenericTypeInfo.ElementType type =
                AstUtils.stripParentheses(switchStmt.getDiscriminant()) instanceof Swc4jAstUnaryExpr unaryExpr
                        && unaryExpr.getOp() == Swc4jAstUnaryOp.TypeOf ? getType(compiler, unaryExpr.getArg()) : null;
        if (type == null || !type.isKind(GenericTypeInfo.Kind.UNION)) {
            return false;
        }
        Set<Object> labels = new HashSet<>();
        for (Swc4jAstSwitchCase switchCase : switchStmt.getCases()) {
            labels.add(switchCase.getTest().isEmpty()
                    ? null : LiteralUtils.getConstant(compiler, switchCase.getTest().get()));
        }
        return type.genericTypeInfo().getElementTypes().stream().allMatch(unionType -> labels.stream().anyMatch(
                label -> label instanceof String name && isTypeOf(compiler, unionType, name)));
    }

    private static boolean isTarget(ISwc4jAst target, List<String> path) {
        List<String> targetPath = getPath(target);
        return targetPath != null
                ? targetPath.size() <= path.size() && targetPath.equals(path.subList(0, targetPath.size()))
                : target.getChildNodes().stream().anyMatch(child -> isTarget(child, path));
    }

    private static boolean isTruthy(Object value) {
        return value instanceof Boolean bool ? bool : value instanceof String text ? !text.isEmpty()
                : !(value instanceof BigDecimal number) || number.signum() != 0;
    }

    private static boolean isTypeOf(ByteCodeCompiler compiler, GenericTypeInfo.ElementType type, String name) {
        String result = TypeConversionUtils.getTypeOfResult(type.type());
        return name.equals(result != null ? result
                : compiler.getFunctionTypeResolver().isFunctionType(type.type()) ? "function" : "object");
    }

    /**
     * Get the types that the references have if one of two conditions is true.
     */
    private static Map<List<Object>, TypeNarrowing.NarrowedType> join(
            ByteCodeCompiler compiler,
            Map<List<Object>, TypeNarrowing.NarrowedType> types1,
            Map<List<Object>, TypeNarrowing.NarrowedType> types2) {
        Map<List<Object>, TypeNarrowing.NarrowedType> types = new HashMap<>();
        types1.forEach((reference, narrowedType) -> {
            TypeNarrowing.NarrowedType otherType = types2.get(reference);
            if (otherType != null) {
                Set<GenericTypeInfo.ElementType> unionTypes = new LinkedHashSet<>();
                for (GenericTypeInfo.ElementType type : List.of(narrowedType.type(), otherType.type())) {
                    unionTypes.addAll(type.isKind(GenericTypeInfo.Kind.UNION)
                            ? type.genericTypeInfo().getElementTypes() : List.of(type));
                }
                types.put(reference, new TypeNarrowing.NarrowedType(
                        toUnionType(compiler, List.copyOf(unionTypes)), narrowedType.path()));
            }
        });
        return types;
    }

    private static GenericTypeInfo.ElementType narrowToClass(
            ByteCodeCompiler compiler,
            GenericTypeInfo.ElementType type,
            GenericTypeInfo.ElementType targetType,
            boolean outcome) throws Swc4jByteCodeCompilerException {
        if (type == null || TypeConversionUtils.isPrimitiveType(type.type())) {
            return null;
        }
        boolean isUnion = type.isKind(GenericTypeInfo.Kind.UNION);
        String targetDescriptor = targetType.getBoxedType();
        if (!outcome) {
            return !isUnion ? null : select(compiler, type,
                    unionType -> !ClassHierarchyUtils.isAssignable(compiler, unionType.getBoxedType(), targetDescriptor));
        }
        if (ClassHierarchyUtils.isAssignable(compiler, type.type(), targetDescriptor)) {
            return null;
        }
        if (!isUnion && isClass(compiler, type.type()) && isClass(compiler, targetDescriptor)
                && !ClassHierarchyUtils.isAssignable(compiler, targetDescriptor, type.type())) {
            // No object is an instance of both classes
            return null;
        }
        GenericTypeInfo.ElementType selectedType = !isUnion ? null : select(compiler, type,
                unionType -> ClassHierarchyUtils.isAssignable(compiler, unionType.getBoxedType(), targetDescriptor));
        return selectedType != null && !ConstantJavaType.LJAVA_LANG_OBJECT.equals(selectedType.type())
                ? selectedType : new GenericTypeInfo.ElementType(targetDescriptor, targetType.genericTypeInfo());
    }

    private static GenericTypeInfo.ElementType narrowToTypeOf(
            ByteCodeCompiler compiler, GenericTypeInfo.ElementType type, String name, boolean isEqual)
            throws Swc4jByteCodeCompilerException {
        if (type == null || TypeConversionUtils.isPrimitiveType(type.type())) {
            return null;
        }
        boolean isUnion = type.isKind(GenericTypeInfo.Kind.UNION);
        if (isUnion && (!isEqual || type.genericTypeInfo().getElementTypes().stream()
                .anyMatch(unionType -> isTypeOf(compiler, unionType, name)))) {
            return select(compiler, type, unionType -> isTypeOf(compiler, unionType, name) == isEqual);
        }
        if (!isEqual || !isUnion && !ConstantJavaType.LJAVA_LANG_OBJECT.equals(type.type())) {
            return null;
        }
        String targetType = switch (name) {
            case "boolean" -> ConstantJavaType.LJAVA_LANG_BOOLEAN;
            case "number" -> ConstantJavaType.LJAVA_LANG_NUMBER;
            case "string" -> ConstantJavaType.LJAVA_LANG_STRING;
            default -> null;
        };
        return targetType == null ? null : new GenericTypeInfo.ElementType(targetType, null);
    }

    private static GenericTypeInfo.ElementType select(
            ByteCodeCompiler compiler,
            GenericTypeInfo.ElementType type,
            Predicate<GenericTypeInfo.ElementType> filter) {
        List<GenericTypeInfo.ElementType> unionTypes = type.genericTypeInfo().getElementTypes();
        List<GenericTypeInfo.ElementType> types = unionTypes.stream().filter(filter).toList();
        return types.isEmpty() || types.size() == unionTypes.size() ? null : toUnionType(compiler, types);
    }

    private static GenericTypeInfo.ElementType toUnionType(
            ByteCodeCompiler compiler, List<GenericTypeInfo.ElementType> types) {
        GenericTypeInfo.ElementType commonType = types.get(0);
        for (GenericTypeInfo.ElementType otherType : types) {
            commonType = compiler.getTypeResolver().getCommonType(commonType, otherType);
        }
        return types.size() == 1
                ? new GenericTypeInfo.ElementType(commonType.getBoxedType(), commonType.genericTypeInfo())
                : new GenericTypeInfo.ElementType(commonType.getBoxedType(), GenericTypeInfo.ofUnion(types, () -> types));
    }

    @FunctionalInterface
    private interface TypeCollector {
        void collect(Map<List<Object>, TypeNarrowing.NarrowedType> types) throws Swc4jByteCodeCompilerException;
    }
}
