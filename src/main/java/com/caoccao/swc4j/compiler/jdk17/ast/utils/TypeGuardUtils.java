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
import com.caoccao.swc4j.ast.enums.Swc4jAstAssignOp;
import com.caoccao.swc4j.ast.enums.Swc4jAstBinaryOp;
import com.caoccao.swc4j.ast.enums.Swc4jAstUnaryOp;
import com.caoccao.swc4j.ast.expr.Swc4jAstArrowExpr;
import com.caoccao.swc4j.ast.expr.Swc4jAstAssignExpr;
import com.caoccao.swc4j.ast.expr.Swc4jAstBinExpr;
import com.caoccao.swc4j.ast.expr.Swc4jAstCallExpr;
import com.caoccao.swc4j.ast.expr.Swc4jAstCondExpr;
import com.caoccao.swc4j.ast.expr.Swc4jAstExprOrSpread;
import com.caoccao.swc4j.ast.expr.Swc4jAstIdent;
import com.caoccao.swc4j.ast.expr.Swc4jAstMemberExpr;
import com.caoccao.swc4j.ast.expr.Swc4jAstNewExpr;
import com.caoccao.swc4j.ast.expr.Swc4jAstOptChainExpr;
import com.caoccao.swc4j.ast.expr.Swc4jAstParenExpr;
import com.caoccao.swc4j.ast.expr.Swc4jAstTaggedTpl;
import com.caoccao.swc4j.ast.expr.Swc4jAstThisExpr;
import com.caoccao.swc4j.ast.expr.Swc4jAstTsAsExpr;
import com.caoccao.swc4j.ast.expr.Swc4jAstTsNonNullExpr;
import com.caoccao.swc4j.ast.expr.Swc4jAstUnaryExpr;
import com.caoccao.swc4j.ast.expr.Swc4jAstUpdateExpr;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAst;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstExpr;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstStmt;
import com.caoccao.swc4j.ast.miscs.Swc4jAstOptCall;
import com.caoccao.swc4j.ast.miscs.Swc4jAstSwitchCase;
import com.caoccao.swc4j.ast.pat.Swc4jAstBindingIdent;
import com.caoccao.swc4j.ast.stmt.Swc4jAstBlockStmt;
import com.caoccao.swc4j.ast.stmt.Swc4jAstBreakStmt;
import com.caoccao.swc4j.ast.stmt.Swc4jAstDoWhileStmt;
import com.caoccao.swc4j.ast.stmt.Swc4jAstExprStmt;
import com.caoccao.swc4j.ast.stmt.Swc4jAstForInStmt;
import com.caoccao.swc4j.ast.stmt.Swc4jAstForOfStmt;
import com.caoccao.swc4j.ast.stmt.Swc4jAstForStmt;
import com.caoccao.swc4j.ast.stmt.Swc4jAstIfStmt;
import com.caoccao.swc4j.ast.stmt.Swc4jAstLabeledStmt;
import com.caoccao.swc4j.ast.stmt.Swc4jAstReturnStmt;
import com.caoccao.swc4j.ast.stmt.Swc4jAstSwitchStmt;
import com.caoccao.swc4j.ast.stmt.Swc4jAstTryStmt;
import com.caoccao.swc4j.ast.stmt.Swc4jAstVarDecl;
import com.caoccao.swc4j.ast.stmt.Swc4jAstVarDeclarator;
import com.caoccao.swc4j.ast.stmt.Swc4jAstWhileStmt;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.constants.ConstantJavaType;
import com.caoccao.swc4j.compiler.jdk17.AssignmentAnalyzer;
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
import java.util.function.BiPredicate;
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
            types.put(reference, new TypeNarrowing.NarrowedType(type, getPath(compiler, expr)));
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
        String memberName = ValueLocation.getConstantName(compiler, memberExpr);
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

    /**
     * Give the variables that are initialized with a doubtful value the type that the source code expects, because the
     * declared type of the value does not have the same members.
     */
    private static void addVariableTypes(ByteCodeCompiler compiler, Swc4jAstVarDecl varDecl)
            throws Swc4jByteCodeCompilerException {
        TypeNarrowing typeNarrowing = compiler.getMemory().getCompilationContext().getTypeNarrowing();
        Map<List<Object>, TypeNarrowing.NarrowedType> types = new HashMap<>();
        for (Swc4jAstVarDeclarator declarator : varDecl.getDecls()) {
            if (declarator.getInit().isPresent() && declarator.getName() instanceof Swc4jAstBindingIdent bindingIdent
                    && bindingIdent.getTypeAnn().isEmpty() && hasDoubtfulOperand(compiler, declarator.getInit().get())) {
                List<Object> reference = ValueLocation.getReference(compiler, bindingIdent);
                String type = compiler.getTypeResolver().inferTypeFromExpr(bindingIdent.getId());
                typeNarrowing.setTrusting(true);
                GenericTypeInfo.ElementType expectedType =
                        compiler.getTypeResolver().inferElementType(declarator.getInit().get());
                typeNarrowing.setTrusting(false);
                if (reference != null && expectedType.type() != null && !expectedType.type().equals(type)) {
                    types.put(reference, new TypeNarrowing.NarrowedType(
                            expectedType, List.of(bindingIdent.getId().getSym()), true));
                }
            }
        }
        if (!types.isEmpty()) {
            typeNarrowing.setTypes(types);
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
                    value -> isTruthy(getValue(compiler, value)) == outcome), types);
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
                        doubt(compiler, binExpr.getRight(), types);
                        collectNext(compiler, types, nextTypes ->
                                collect(compiler, binExpr.getRight(), outcome, nextTypes));
                    } else {
                        // The left operand has the outcome, or only the right one has it
                        Map<List<Object>, TypeNarrowing.NarrowedType> leftTypes = new HashMap<>();
                        collect(compiler, binExpr.getLeft(), outcome, leftTypes);
                        Map<List<Object>, TypeNarrowing.NarrowedType> rightTypes = new HashMap<>();
                        collect(compiler, binExpr.getLeft(), !outcome, rightTypes);
                        doubt(compiler, binExpr.getRight(), rightTypes);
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
                    } else if (outcome && type != null && type.isKind(GenericTypeInfo.Kind.OBJECT)
                            && type.genericTypeInfo().getOptionalMembers().contains(name)) {
                        add(compiler, binExpr.getRight(), withMember(type, name, null), types);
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
     * only valid if nothing changes the variables of the condition before the constant is used.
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
        if (constantExpr == null || AstUtils.stripParentheses(constantExpr) instanceof Swc4jAstIdent aliasIdent
                && aliasIdent.getSym().equals(name)) {
            return;
        }
        ISwc4jAst root = ident;
        while (root.getParent() != null && !(root instanceof Swc4jAstFunction || root instanceof Swc4jAstClassMethod)) {
            root = root.getParent();
        }
        ISwc4jAst function = root;
        if (AstUtils.stripParentheses(constantExpr) instanceof Swc4jAstIdent aliasIdent
                && AssignmentAnalyzer.getDeclarationCount(function, aliasIdent.getSym()) > 1) {
            // The name can be another constant here
            return;
        }
        Map<List<Object>, TypeNarrowing.NarrowedType> aliasTypes = new HashMap<>();
        try {
            collect(compiler, constantExpr, outcome, aliasTypes);
        } catch (Swc4jByteCodeCompilerException e) {
            // A function that uses the constant does not have to know the variables of its condition
            return;
        }
        aliasTypes.values().removeIf(type -> isAssignedBetween(compiler, function, constantExpr, ident, type.path())
                || AssignmentAnalyzer.getDeclarationCount(function, type.path().get(0)) > 1);
        aliasTypes.replaceAll((reference, type) -> type.type() != null
                && hasHiddenChangeBetween(compiler, function, constantExpr, ident, reference, type.path())
                ? new TypeNarrowing.NarrowedType(type.type(), type.path(), true) : type);
        types.putAll(aliasTypes);
    }

    private static void collectEquality(
            ByteCodeCompiler compiler,
            ISwc4jAstExpr expr,
            ISwc4jAstExpr otherExpr,
            boolean isEqual,
            Map<List<Object>, TypeNarrowing.NarrowedType> types) throws Swc4jByteCodeCompilerException {
        ISwc4jAstExpr innerExpr = AstUtils.stripParentheses(expr);
        if (AstUtils.stripParentheses(otherExpr) instanceof Swc4jAstIdent ident
                && compiler.getTypeResolver().getVariableType(ident.getSym()) == null) {
            // A loop's initializer is no longer in scope when its exit guards are collected.
            return;
        }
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
        Object comparedValue = getValue(compiler, value);
        Predicate<Set<?>> filter = literals -> {
            boolean isContained = literals.stream().anyMatch(
                    literal -> comparedValue.equals(getValue(compiler, literal)));
            return isEqual ? isContained : literals.size() > 1 || !isContained;
        };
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

    /** A condition checked in the body can refer to names that are out of scope at the exit. */
    private static void collectExit(
            ByteCodeCompiler compiler, ISwc4jAstExpr condition, boolean outcome,
            Map<List<Object>, TypeNarrowing.NarrowedType> types) {
        Map<List<Object>, TypeNarrowing.NarrowedType> guards = new HashMap<>();
        try {
            collect(compiler, condition, outcome, guards);
            types.putAll(guards);
        } catch (Swc4jByteCodeCompilerException ignored) {
            // The body was checked in its own scope. Do not retain partial guards from this path.
        }
    }

    /**
     * Collect guards on paths that reach a break. A null result means no path continues to the next statement.
     */
    private static Map<List<Object>, TypeNarrowing.NarrowedType> collectExits(
            ByteCodeCompiler compiler, ISwc4jAstStmt stmt, Map<List<Object>, TypeNarrowing.NarrowedType> types,
            List<Map<List<Object>, TypeNarrowing.NarrowedType>> exits) throws Swc4jByteCodeCompilerException {
        if (stmt instanceof Swc4jAstBlockStmt block) {
            for (ISwc4jAstStmt child : block.getStmts()) {
                types = collectExits(compiler, child, types, exits);
                if (types == null) {
                    break;
                }
            }
            return types;
        }
        if (stmt instanceof Swc4jAstBreakStmt) {
            exits.add(types);
            return null;
        }
        if (stmt instanceof Swc4jAstIfStmt branch) {
            forgetChanges(compiler, branch.getTest(), types);
            var yes = new HashMap<>(types);
            collectExit(compiler, branch.getTest(), true, yes);
            collectExit(compiler, branch.getTest(), false, types);
            var left = collectExits(compiler, branch.getCons(), yes, exits);
            var right = branch.getAlt().isEmpty() ? types : collectExits(compiler, branch.getAlt().get(), types, exits);
            return left == null ? right : right == null ? left : join(compiler, left, right);
        }
        if (ControlFlowUtils.hasBreak(stmt)) {
            // A nested control structure may also leave the enclosing statement.
            exits.add(Map.of());
        }
        if (ControlFlowUtils.isLeft(compiler, List.of(stmt))) {
            return null;
        }
        forgetChanges(compiler, stmt, types);
        return types;
    }

    private static boolean declares(ByteCodeCompiler compiler, ISwc4jAst ast, List<String> path) {
        if (ast instanceof Swc4jAstVarDeclarator declarator) {
            return isTarget(compiler, declarator.getName(), path.subList(0, 1));
        }
        return ast.getChildNodes().stream().anyMatch(child -> declares(compiler, child, path));
    }

    private static void forgetChanges(
            ByteCodeCompiler compiler, ISwc4jAst ast, Map<List<Object>, TypeNarrowing.NarrowedType> types) {
        if (!types.isEmpty()) {
            var hidden = getHiddenChanges(compiler, ast);
            types.entrySet().removeIf(entry -> isAssigned(compiler, ast, entry.getValue().path())
                    || hidden.test(entry.getKey(), entry.getValue().path()));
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
     * Remember the variables and the members that the next operand of a condition can change without naming them.
     */
    private static void doubt(
            ByteCodeCompiler compiler, ISwc4jAstExpr expr, Map<List<Object>, TypeNarrowing.NarrowedType> types) {
        if (!types.isEmpty()) {
            BiPredicate<List<Object>, List<String>> filter = getHiddenChanges(compiler, expr);
            types.replaceAll((reference, narrowedType) -> narrowedType.type() == null
                    || !filter.test(reference, narrowedType.path()) ? narrowedType
                    : new TypeNarrowing.NarrowedType(narrowedType.type(), narrowedType.path(), true));
        }
    }

    /**
     * Remember the variables and the members that a statement can change without naming them.
     */
    private static void doubt(ByteCodeCompiler compiler, ISwc4jAstStmt stmt) {
        compiler.getMemory().getCompilationContext().getTypeNarrowing().doubt(getHiddenChanges(compiler, stmt));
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
        enter(compiler, testExpr, outcome, path -> isAssigned(compiler, testExpr, path));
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
        enter(compiler, testExpr, outcome,
                path -> isAssigned(compiler, testExpr, path) || isAssignedEarly(compiler, expr, path));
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
        if (stmt instanceof Swc4jAstExprStmt expression && expression.getExpr() instanceof Swc4jAstAssignExpr assignment
                && assignment.getOp() == Swc4jAstAssignOp.Assign
                && assignment.getLeft() instanceof Swc4jAstMemberExpr member && member.getObj() instanceof Swc4jAstIdent id
                && ValueLocation.getClassReference(compiler, id) == null) {
            var object = compiler.getTypeResolver().inferElementType(id);
            String key = ValueLocation.getConstantName(compiler, member);
            if (key != null && object.isKind(GenericTypeInfo.Kind.OBJECT)
                    && (object.genericTypeInfo().getOptionalMembers().contains(key)
                    || !object.genericTypeInfo().hasDeclaredMembers() && !object.genericTypeInfo().getMembers().containsKey(key))) {
                var updated = withMember(object, key, object.genericTypeInfo().getMembers().containsKey(key)
                        ? null : compiler.getTypeResolver().inferElementType(assignment.getRight()));
                enter(compiler, types -> add(compiler, id, updated, types), path -> false);
                return true;
            }
        }
        if (stmt instanceof Swc4jAstSwitchStmt switchStmt) {
            // The statements after the switch statement only run if no label has the value
            boolean isLeft = ControlFlowUtils.isLeftByAllClauses(compiler, switchStmt);
            if (isLeft) {
                enter(compiler, types -> collectNoLabel(compiler, switchStmt, types),
                        path -> isAssigned(compiler, stmt, path));
            }
            return isLeft;
        }
        ISwc4jAstStmt body = stmt instanceof Swc4jAstWhileStmt loop ? loop.getBody()
                : stmt instanceof Swc4jAstDoWhileStmt loop ? loop.getBody()
                : stmt instanceof Swc4jAstForStmt loop ? loop.getBody()
                : stmt instanceof Swc4jAstLabeledStmt labeled ? labeled.getBody()
                : stmt instanceof Swc4jAstTryStmt attempt && attempt.getHandler().isEmpty() ? attempt.getBlock() : null;
        if (body != null) {
            ISwc4jAstExpr condition = stmt instanceof Swc4jAstWhileStmt loop ? loop.getTest()
                    : stmt instanceof Swc4jAstDoWhileStmt loop ? loop.getTest()
                    : stmt instanceof Swc4jAstForStmt loop ? loop.getTest().orElse(null) : null;
            boolean isLoop = !(stmt instanceof Swc4jAstLabeledStmt || stmt instanceof Swc4jAstTryStmt);
            if (isLoop && !ControlFlowUtils.hasBreak(body)) {
                if (condition == null) {
                    return false;
                }
                // The last evaluation follows the assignments in the body.
                enter(compiler, types -> collectExit(compiler, condition, false, types), path -> declares(compiler, stmt, path)
                        || isAssigned(compiler, condition, path));
                return true;
            }
            enter(compiler, types -> {
                List<Map<List<Object>, TypeNarrowing.NarrowedType>> exits = new ArrayList<>();
                if (condition != null && !Boolean.TRUE.equals(LiteralUtils.getConstant(condition))) {
                    Map<List<Object>, TypeNarrowing.NarrowedType> normal = new HashMap<>();
                    collectExit(compiler, condition, false, normal);
                    exits.add(normal);
                }
                var fallThrough = collectExits(compiler, body, new HashMap<>(), exits);
                if (!isLoop && fallThrough != null) {
                    exits.add(fallThrough);
                }
                exits.stream().reduce((a, b) -> join(compiler, a, b)).ifPresent(types::putAll);
                if (stmt instanceof Swc4jAstTryStmt attempt && attempt.getFinalizer().isPresent()) {
                    forgetChanges(compiler, attempt.getFinalizer().get(), types);
                }
            }, path -> declares(compiler, stmt, path));
            return true;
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
            enter(compiler, testExpr, outcome == null || outcome, path -> isAssigned(compiler, stmt, path));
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
        }, path -> isAssigned(compiler, switchStmt.getDiscriminant(), path) || activeCases
                .subList(0, activeCases.size() - 1).stream().anyMatch(switchCase -> isAssigned(compiler, switchCase, path)));
    }

    /**
     * Start an operator whose operands decide about its result at runtime. An operand that other code can have changed since
     * the last type guard has its declared type. {@link #exit} ends it.
     *
     * @param compiler the compiler
     * @param exprs    the operands
     * @return false if there is no such operand, so nothing has to be ended
     * @throws Swc4jByteCodeCompilerException the swc4j byte code compiler exception
     */
    public static boolean enterOperands(ByteCodeCompiler compiler, ISwc4jAstExpr... exprs)
            throws Swc4jByteCodeCompilerException {
        TypeNarrowing typeNarrowing = compiler.getMemory().getCompilationContext().getTypeNarrowing();
        if (typeNarrowing.isEmpty() || typeNarrowing.isTrusting()) {
            return false;
        }
        Map<List<Object>, TypeNarrowing.NarrowedType> types = new HashMap<>();
        for (ISwc4jAstExpr expr : exprs) {
            ISwc4jAstExpr innerExpr = AstUtils.stripParentheses(expr);
            while (innerExpr instanceof Swc4jAstTsAsExpr tsAsExpr) {
                innerExpr = AstUtils.stripParentheses(tsAsExpr.getExpr());
            }
            List<Object> reference = innerExpr instanceof Swc4jAstIdent || innerExpr instanceof Swc4jAstMemberExpr
                    ? ValueLocation.getReference(compiler, innerExpr) : null;
            TypeNarrowing.NarrowedType narrowedType = reference == null ? null : typeNarrowing.getNarrowedType(reference);
            if (narrowedType != null && narrowedType.isDoubtful() && narrowedType.type() != null) {
                types.put(reference, new TypeNarrowing.NarrowedType(null, narrowedType.path()));
            }
        }
        if (types.isEmpty()) {
            return false;
        }
        typeNarrowing.enterScope(types);
        return true;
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
            typeNarrowing.forget(path -> isAssignedEarly(compiler, stmt, path));
            if (!(stmt instanceof Swc4jAstBlockStmt || stmt instanceof Swc4jAstIfStmt || stmt instanceof Swc4jAstTryStmt)) {
                doubt(compiler, stmt);
            }
        }
    }

    /**
     * Start an expression whose value is converted to a type. A value that other code can have changed since the last type
     * guard has its declared type if the wanted type accepts it. {@link #exit} ends it.
     *
     * @param compiler   the compiler
     * @param expr       the expression
     * @param targetType the wanted type
     * @return false if the expression keeps its type, so nothing has to be ended
     * @throws Swc4jByteCodeCompilerException the swc4j byte code compiler exception
     */
    public static boolean enterValue(ByteCodeCompiler compiler, ISwc4jAstExpr expr, String targetType)
            throws Swc4jByteCodeCompilerException {
        if (!enterOperands(compiler, expr)) {
            return false;
        }
        String type = compiler.getTypeResolver().inferTypeFromExpr(expr);
        if (type != null && ClassHierarchyUtils.isAssignable(compiler, type, targetType)) {
            return true;
        }
        exit(compiler);
        return false;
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
     * @throws Swc4jByteCodeCompilerException the swc4j byte code compiler exception
     */
    public static void exitStatement(ByteCodeCompiler compiler, ISwc4jAstStmt stmt)
            throws Swc4jByteCodeCompilerException {
        TypeNarrowing typeNarrowing = compiler.getMemory().getCompilationContext().getTypeNarrowing();
        if (!typeNarrowing.isEmpty()) {
            typeNarrowing.forget(path -> isAssigned(compiler, stmt, path));
            doubt(compiler, stmt);
            if (stmt instanceof Swc4jAstVarDecl varDecl) {
                addVariableTypes(compiler, varDecl);
            }
        }
    }

    /**
     * Get the variables and the members that an expression or a loop assigns itself.
     */
    private static ISwc4jAst getAssignedTarget(ISwc4jAst ast) {
        ISwc4jAst target = ast instanceof Swc4jAstAssignExpr assignExpr ? assignExpr.getLeft()
                : ast instanceof Swc4jAstUnaryExpr unary && unary.getOp() == Swc4jAstUnaryOp.Delete
                && unary.getArg() instanceof Swc4jAstMemberExpr member ? member.getObj()
                : ast instanceof Swc4jAstUpdateExpr updateExpr ? updateExpr.getArg()
                : ast instanceof Swc4jAstForInStmt forInStmt ? forInStmt.getLeft()
                : ast instanceof Swc4jAstForOfStmt forOfStmt ? forOfStmt.getLeft() : null;
        return target instanceof Swc4jAstVarDecl ? null : target;
    }

    /**
     * Get a filter for the references that a part of the program can change without naming them: a function that it calls
     * can change them, or an assignment uses another name of the same object.
     */
    private static BiPredicate<List<Object>, List<String>> getHiddenChanges(ByteCodeCompiler compiler, ISwc4jAst ast) {
        boolean hasCall = hasCall(ast);
        ISwc4jAst root = ast;
        while (hasCall && root.getParent() != null) {
            root = root.getParent();
        }
        AssignmentAnalyzer assignmentAnalyzer = hasCall ? compiler.getMemory().getAssignmentAnalyzer(root) : null;
        return (reference, path) -> path.size() > 1 && isMemberAssigned(compiler, ast, path)
                || assignmentAnalyzer != null && assignmentAnalyzer.isChangedByCall(
                ast, path, reference.get(0) instanceof String name && !"this".equals(name));
    }

    private static List<String> getPath(ByteCodeCompiler compiler, ISwc4jAst ast) {
        if (ast instanceof Swc4jAstParenExpr parenExpr) {
            return getPath(compiler, parenExpr.getExpr());
        }
        if (ast instanceof Swc4jAstTsNonNullExpr tsNonNullExpr) {
            return getPath(compiler, tsNonNullExpr.getExpr());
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
        List<String> path = ast instanceof Swc4jAstMemberExpr memberExpr ? getPath(compiler, memberExpr.getObj()) : null;
        if (path == null) {
            return null;
        }
        String name;
        try {
            name = ValueLocation.getConstantName(compiler, (Swc4jAstMemberExpr) ast);
        } catch (Swc4jByteCodeCompilerException | PendingTypeException e) {
            // The key can be a variable that a later statement declares
            name = null;
        }
        List<String> memberPath = new ArrayList<>(path);
        memberPath.add(name == null ? AssignmentAnalyzer.ANY_NAME : name);
        return memberPath;
    }

    private static GenericTypeInfo.ElementType getType(ByteCodeCompiler compiler, ISwc4jAstExpr expr)
            throws Swc4jByteCodeCompilerException {
        ValueLocation location = ValueLocation.getReference(compiler, expr) == null
                ? null : ValueLocation.of(compiler, AstUtils.stripParentheses(expr));
        return location == null
                ? null : new GenericTypeInfo.ElementType(location.getType(), location.getGenericTypeInfo());
    }

    /**
     * Get the value that a constant of a type has at runtime.
     *
     * @param compiler the compiler
     * @param constant the constant
     * @return the value of a member of an enum, or the constant itself
     */
    public static Object getValue(ByteCodeCompiler compiler, Object constant) {
        if (!(constant instanceof GenericTypeInfo.EnumMember enumMember)) {
            return constant;
        }
        JavaTypeInfo typeInfo = compiler.getMemory().getScopedJavaTypeRegistry().resolveByInternalName(
                TypeConversionUtils.descriptorToInternalName(enumMember.type()));
        Object value = typeInfo == null ? null : typeInfo.getEnumValues().get(enumMember.name());
        return value == null ? constant
                : value instanceof Integer number ? new BigDecimal(number).stripTrailingZeros() : value;
    }

    private static boolean hasCall(ISwc4jAst ast) {
        return ast instanceof Swc4jAstCallExpr || ast instanceof Swc4jAstNewExpr || ast instanceof Swc4jAstOptCall
                || ast instanceof Swc4jAstTaggedTpl || ast.getChildNodes().stream().anyMatch(TypeGuardUtils::hasCall);
    }

    /**
     * Does the result of an operator or a reference depend on a value that other code can have changed.
     */
    private static boolean hasDoubtfulOperand(ByteCodeCompiler compiler, ISwc4jAstExpr expr)
            throws Swc4jByteCodeCompilerException {
        ISwc4jAstExpr innerExpr = AstUtils.stripParentheses(expr);
        if (innerExpr instanceof Swc4jAstBinExpr binExpr) {
            return hasDoubtfulOperand(compiler, binExpr.getLeft()) || hasDoubtfulOperand(compiler, binExpr.getRight());
        }
        boolean isEntered = enterOperands(compiler, innerExpr);
        if (isEntered) {
            exit(compiler);
        }
        return isEntered;
    }

    private static boolean isArray(ByteCodeCompiler compiler, String type) {
        return TypeConversionUtils.isArrayDescriptor(type)
                || ClassHierarchyUtils.isAssignable(compiler, type, ConstantJavaType.LJAVA_UTIL_LIST);
    }

    private static boolean isAssigned(ByteCodeCompiler compiler, ISwc4jAst ast, List<String> path) {
        ISwc4jAst target = getAssignedTarget(ast);
        return target != null && isTarget(compiler, target, path)
                || ast.getChildNodes().stream().anyMatch(child -> isAssigned(compiler, child, path));
    }

    /** Check alias writes and calls between a saved condition and its use. */
    private static boolean hasHiddenChangeBetween(ByteCodeCompiler compiler, ISwc4jAst ast, ISwc4jAstExpr expr,
                                                  Swc4jAstIdent use, List<Object> reference, List<String> path) {
        if (ast == expr) {
            return false;
        }
        if ((getAssignedTarget(ast) != null || ast instanceof Swc4jAstCallExpr || ast instanceof Swc4jAstOptCall)
                && isRunningBetween(ast, expr, use) && getHiddenChanges(compiler, ast).test(reference, path)) {
            return true;
        }
        return ast.getChildNodes().stream().anyMatch(child ->
                hasHiddenChangeBetween(compiler, child, expr, use, reference, path));
    }

    /**
     * Can a variable or a member change between the calculation of a condition that a constant holds and the use of the
     * constant. An assignment after the use only matters in a loop around the use, and one in another function can run at
     * any time.
     */
    private static boolean isAssignedBetween(
            ByteCodeCompiler compiler, ISwc4jAst ast, ISwc4jAstExpr constantExpr, Swc4jAstIdent use, List<String> path) {
        ISwc4jAst target = getAssignedTarget(ast);
        if (target != null && isTarget(compiler, target, path) && isRunningBetween(ast, constantExpr, use)) {
            return true;
        }
        return ast.getChildNodes().stream()
                .anyMatch(child -> isAssignedBetween(compiler, child, constantExpr, use, path));
    }

    /**
     * Can a statement or an expression use a variable or a member after it was assigned. The value of an assignment is
     * calculated before, and the statements of a block, of the branches of an if statement and of a try statement are
     * checked on their own.
     */
    private static boolean isAssignedEarly(ByteCodeCompiler compiler, ISwc4jAst ast, List<String> path) {
        if (!isAssigned(compiler, ast, path)) {
            return false;
        }
        if (ast instanceof Swc4jAstExprStmt exprStmt) {
            return isAssignedEarly(compiler, exprStmt.getExpr(), path);
        }
        if (ast instanceof Swc4jAstReturnStmt returnStmt) {
            return isAssignedEarly(compiler, returnStmt.getArg().get(), path);
        }
        if (ast instanceof Swc4jAstParenExpr parenExpr) {
            return isAssignedEarly(compiler, parenExpr.getExpr(), path);
        }
        if (ast instanceof Swc4jAstAssignExpr assignExpr) {
            return getPath(compiler, assignExpr.getLeft()) == null || isAssigned(compiler, assignExpr.getRight(), path);
        }
        return ast instanceof Swc4jAstIfStmt ifStmt ? isAssigned(compiler, ifStmt.getTest(), path)
                : !(ast instanceof Swc4jAstUpdateExpr || ast instanceof Swc4jAstBlockStmt || ast instanceof Swc4jAstTryStmt);
    }

    /**
     * Does a function assign a variable or a member, or does it compare or test the value.
     */
    private static boolean isChecked(
            ByteCodeCompiler compiler, ISwc4jAst ast, ISwc4jAstExpr ignoredExpr, List<String> path) {
        if (ast == ignoredExpr) {
            return false;
        }
        ISwc4jAst target = getAssignedTarget(ast);
        if (target != null && isTarget(compiler, target, path)) {
            return true;
        }
        List<? extends ISwc4jAst> tests = ast instanceof Swc4jAstIfStmt ifStmt ? List.of(ifStmt.getTest())
                : ast instanceof Swc4jAstCondExpr condExpr ? List.of(condExpr.getTest())
                : ast instanceof Swc4jAstWhileStmt whileStmt ? List.of(whileStmt.getTest())
                : ast instanceof Swc4jAstDoWhileStmt doWhileStmt ? List.of(doWhileStmt.getTest())
                : ast instanceof Swc4jAstForStmt forStmt ? forStmt.getTest().stream().toList()
                : ast instanceof Swc4jAstUnaryExpr unaryExpr && unaryExpr.getOp() == Swc4jAstUnaryOp.Bang
                ? List.of(unaryExpr.getArg())
                : ast instanceof Swc4jAstBinExpr binExpr && isTest(binExpr.getOp())
                ? List.of(binExpr.getLeft(), binExpr.getRight())
                : ast instanceof Swc4jAstExprStmt exprStmt && exprStmt.getExpr() instanceof Swc4jAstCallExpr callExpr
                ? callExpr.getArgs().stream().map(Swc4jAstExprOrSpread::getExpr).toList() : List.of();
        return tests.stream().anyMatch(test -> isMentioned(compiler, test, path)) || ast.getChildNodes().stream()
                .anyMatch(child -> isChecked(compiler, child, ignoredExpr, path));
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
        ISwc4jAstExpr expr = AstUtils.stripParentheses(switchStmt.getDiscriminant()) instanceof Swc4jAstUnaryExpr unaryExpr
                && unaryExpr.getOp() == Swc4jAstUnaryOp.TypeOf ? unaryExpr.getArg() : null;
        GenericTypeInfo.ElementType type = expr == null ? null : getType(compiler, expr);
        if (type == null || !type.isKind(GenericTypeInfo.Kind.UNION)) {
            return false;
        }
        Set<Object> labels = new HashSet<>();
        for (Swc4jAstSwitchCase switchCase : switchStmt.getCases()) {
            labels.add(switchCase.getTest().isEmpty()
                    ? null : LiteralUtils.getConstant(compiler, switchCase.getTest().get()));
        }
        if (!labels.contains("object") && isNullPossible(compiler, switchStmt, expr, type)) {
            return false;
        }
        return type.genericTypeInfo().getElementTypes().stream().allMatch(unionType -> labels.stream().anyMatch(
                label -> label instanceof String name && isTypeOf(compiler, unionType, name)));
    }

    /**
     * Does a statement assign a member with the name of one of the members of a reference.
     */
    private static boolean isMemberAssigned(ByteCodeCompiler compiler, ISwc4jAst ast, List<String> path) {
        ISwc4jAst callee = ast instanceof Swc4jAstCallExpr call ? call.getCallee()
                : ast instanceof Swc4jAstOptCall call ? call.getCallee() : null;
        if (callee instanceof Swc4jAstOptChainExpr chain) {
            callee = chain.getBase();
        }
        if (callee instanceof Swc4jAstMemberExpr member
                && path.stream().skip(1).anyMatch(name -> !name.isEmpty() && name.chars().allMatch(Character::isDigit))) {
            String name = compiler.getTypeResolver().extractMemberExprPropName(member);
            if (name != null && Set.of("copyWithin", "fill", "pop", "push", "reverse", "shift", "sort", "splice",
                    "unshift").contains(name)) {
                return true;
            }
        }
        ISwc4jAst target = getAssignedTarget(ast);
        return target != null && writesMember(compiler, target, path)
                || ast.getChildNodes().stream().anyMatch(child -> isMemberAssigned(compiler, child, path));
    }

    private static boolean writesMember(ByteCodeCompiler compiler, ISwc4jAst target, List<String> path) {
        if (!(target instanceof Swc4jAstMemberExpr)) {
            return target.getChildNodes().stream().anyMatch(child -> writesMember(compiler, child, path));
        }
        List<String> targetPath = target instanceof Swc4jAstMemberExpr ? getPath(compiler, target) : null;
        String name = target instanceof Swc4jAstMemberExpr memberExpr
                ? targetPath != null ? targetPath.get(targetPath.size() - 1)
                : compiler.getTypeResolver().extractMemberExprPropName(memberExpr) : null;
        return target instanceof Swc4jAstMemberExpr && (name == null || AssignmentAnalyzer.ANY_NAME.equals(name)
                || path.subList(1, path.size()).contains(name));
    }

    private static boolean isMentioned(ByteCodeCompiler compiler, ISwc4jAst ast, List<String> path) {
        return path.equals(getPath(compiler, ast))
                || ast.getChildNodes().stream().anyMatch(child -> isMentioned(compiler, child, path));
    }

    /**
     * Can the value of a switch statement be null although no clause checks it. The type guards do not remove null from a
     * type, so a variable that the function assigns or checks anywhere else counts as checked.
     *
     * @param compiler   the compiler
     * @param switchStmt the switch statement
     * @param expr       the discriminant or the operand of typeof in it
     * @param type       the type of the expression
     * @return true : yes, false : no
     */
    public static boolean isNullPossible(
            ByteCodeCompiler compiler,
            Swc4jAstSwitchStmt switchStmt,
            ISwc4jAstExpr expr,
            GenericTypeInfo.ElementType type) {
        if (type.genericTypeInfo() == null || !type.genericTypeInfo().isNullable()) {
            return false;
        }
        ISwc4jAst innerExpr = expr;
        while (innerExpr instanceof Swc4jAstParenExpr parenExpr) {
            innerExpr = parenExpr.getExpr();
        }
        if (innerExpr instanceof Swc4jAstTsNonNullExpr) {
            return false;
        }
        List<String> path = getPath(compiler, innerExpr);
        ISwc4jAst root = switchStmt;
        while (path != null && root.getParent() != null
                && !(root instanceof Swc4jAstFunction && !(root.getParent() instanceof ISwc4jAstExpr))) {
            root = root.getParent();
        }
        return path == null || !isChecked(compiler, root, switchStmt.getDiscriminant(), path);
    }

    /**
     * Can an assignment run after an expression and before the use of its value.
     */
    private static boolean isRunningBetween(ISwc4jAst assignment, ISwc4jAstExpr expr, Swc4jAstIdent use) {
        int start = assignment.getSpan().getStart();
        for (ISwc4jAst parent = assignment; parent != null; parent = parent.getParent()) {
            boolean isAroundUse = parent.getSpan().getStart() <= use.getSpan().getStart()
                    && parent.getSpan().getEnd() >= use.getSpan().getEnd();
            boolean isAroundExpr = parent.getSpan().getStart() <= expr.getSpan().getStart()
                    && parent.getSpan().getEnd() >= expr.getSpan().getEnd();
            if (isAroundUse && isAroundExpr) {
                break;
            }
            if (parent instanceof Swc4jAstFunction || parent instanceof Swc4jAstArrowExpr) {
                return true;
            }
            if (isAroundUse && (parent instanceof Swc4jAstWhileStmt || parent instanceof Swc4jAstDoWhileStmt
                    || parent instanceof Swc4jAstForStmt || parent instanceof Swc4jAstForInStmt
                    || parent instanceof Swc4jAstForOfStmt)) {
                return true;
            }
        }
        return start >= expr.getSpan().getStart() && start < use.getSpan().getStart()
                || use.getSpan().getEnd() <= use.getSpan().getStart();
    }

    private static boolean isTarget(ByteCodeCompiler compiler, ISwc4jAst target, List<String> path) {
        List<String> targetPath = getPath(compiler, target);
        if (targetPath == null) {
            return target.getChildNodes().stream().anyMatch(child -> isTarget(compiler, child, path));
        }
        for (int i = 0; i < Math.min(targetPath.size(), path.size()); i++) {
            // A key that is not known can be the one of each member
            if (!targetPath.get(i).equals(path.get(i))
                    && !(i > 0 && AssignmentAnalyzer.ANY_NAME.equals(targetPath.get(i)))) {
                return false;
            }
        }
        return targetPath.size() <= path.size();
    }

    /**
     * Can an operator tell null from another value.
     */
    private static boolean isTest(Swc4jAstBinaryOp op) {
        return switch (op) {
            case EqEq, EqEqEq, NotEq, NotEqEq, LogicalAnd, LogicalOr, NullishCoalescing, InstanceOf -> true;
            default -> false;
        };
    }

    private static boolean isTruthy(Object value) {
        return value instanceof Boolean bool ? bool : value instanceof String text ? !text.isEmpty()
                : !(value instanceof BigDecimal number) || number.signum() != 0;
    }

    private static boolean isTypeOf(ByteCodeCompiler compiler, GenericTypeInfo.ElementType type, String name) {
        // A member of an enum has the type of its value, and an object with one method is no function
        String result = TypeConversionUtils.getTypeOfResult(ArithmeticUtils.getValueType(compiler, type.type()));
        return name.equals(result != null ? result
                : compiler.getFunctionTypeResolver().isPureFunctionType(type.type()) ? "function" : "object");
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

    /** A successful presence test or a direct assignment establishes that this member exists. */
    private static GenericTypeInfo.ElementType withMember(
            GenericTypeInfo.ElementType type, String key, GenericTypeInfo.ElementType value) {
        var info = type.genericTypeInfo();
        var members = new LinkedHashMap<>(info.getMembers());
        if (value != null) {
            members.putIfAbsent(key, value);
        }
        var optional = new HashSet<>(info.getOptionalMembers());
        optional.remove(key);
        var updated = GenericTypeInfo.ofObject(List.of(members, optional), () -> members, () -> optional);
        return type.withTypeInfo(info.isReadonly() ? updated.asReadonly() : updated);
    }

    /** Preserve members already known by a predicate or by the element type of a filtered list. */
    public static GenericTypeInfo.ElementType narrowObject(
            ByteCodeCompiler compiler, GenericTypeInfo.ElementType type, GenericTypeInfo.ElementType target) {
        if (type == null || !target.isKind(GenericTypeInfo.Kind.OBJECT) && !target.isKind(GenericTypeInfo.Kind.INTERSECTION)
                && !compiler.getObjectLiteralProcessor().isInstanceType(target.type())) {
            return target;
        }
        if (!target.isKind(GenericTypeInfo.Kind.INTERSECTION) && compiler.getObjectLiteralProcessor().isInstanceType(target.type())
                && ClassHierarchyUtils.isAssignable(compiler, type.type(), target.type())) {
            return type;
        }
        var resolver = compiler.getTypeResolver();
        var members = resolver.getMemberTypes(type, true);
        if (type.isKind(GenericTypeInfo.Kind.UNION)) {
            var alternatives = type.genericTypeInfo().getElementTypes();
            members = new LinkedHashMap<>(resolver.getMemberTypes(alternatives.get(0), true));
            for (var part : alternatives.subList(1, alternatives.size())) {
                var other = resolver.getMemberTypes(part, true);
                members.keySet().retainAll(other.keySet());
                members.replaceAll((name, value) -> resolver.getCommonType(value, other.get(name)));
            }
        }
        if (members.isEmpty()) {
            return target;
        }
        var required = compiler.getTypeResolver().getMemberTypes(target, true);
        var known = members;
        if (!type.isKind(GenericTypeInfo.Kind.UNION) && !required.isEmpty() && required.entrySet().stream().allMatch(entry -> {
            var actual = known.get(entry.getKey());
            return actual != null && !resolver.getOptionalMembers(type).contains(entry.getKey())
                    && actual.getBoxedType().equals(entry.getValue().getBoxedType())
                    && Objects.equals(actual.genericTypeInfo(), entry.getValue().genericTypeInfo());
        })) {
            return type;
        }
        var combined = new LinkedHashMap<>(members);
        combined.putAll(required);
        var info = GenericTypeInfo.ofObject(combined, () -> combined);
        return GenericTypeInfo.ElementType.OBJECT.withTypeInfo(type.genericTypeInfo() != null
                && type.genericTypeInfo().isReadonly() ? info.asReadonly() : info);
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
        if (targetType.isKind(GenericTypeInfo.Kind.INTERSECTION) || targetType.isKind(GenericTypeInfo.Kind.OBJECT)
                || compiler.getObjectLiteralProcessor().isInstanceType(targetDescriptor) && (!isUnion
                || type.genericTypeInfo().getElementTypes().stream().noneMatch(part ->
                ClassHierarchyUtils.isAssignable(compiler, part.getBoxedType(), targetDescriptor)))) {
            return narrowObject(compiler, type, targetType);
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
            case "bigint" -> ConstantJavaType.LJAVA_MATH_BIGINTEGER;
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
