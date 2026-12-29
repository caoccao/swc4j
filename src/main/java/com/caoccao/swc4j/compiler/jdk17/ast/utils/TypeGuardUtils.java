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
import com.caoccao.swc4j.ast.pat.Swc4jAstBindingIdent;
import com.caoccao.swc4j.ast.stmt.Swc4jAstBlockStmt;
import com.caoccao.swc4j.ast.stmt.Swc4jAstExprStmt;
import com.caoccao.swc4j.ast.stmt.Swc4jAstForInStmt;
import com.caoccao.swc4j.ast.stmt.Swc4jAstForOfStmt;
import com.caoccao.swc4j.ast.stmt.Swc4jAstIfStmt;
import com.caoccao.swc4j.ast.stmt.Swc4jAstReturnStmt;
import com.caoccao.swc4j.ast.stmt.Swc4jAstTryStmt;
import com.caoccao.swc4j.ast.stmt.Swc4jAstVarDecl;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.constants.ConstantJavaType;
import com.caoccao.swc4j.compiler.jdk17.GenericTypeInfo;
import com.caoccao.swc4j.compiler.jdk17.PendingTypeException;
import com.caoccao.swc4j.compiler.jdk17.TypeNarrowing;
import com.caoccao.swc4j.compiler.memory.JavaTypeInfo;
import com.caoccao.swc4j.compiler.memory.MethodInfo;
import com.caoccao.swc4j.compiler.utils.TypeConversionUtils;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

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
                }
            }
        } else if (expr instanceof Swc4jAstBinExpr binExpr) {
            switch (binExpr.getOp()) {
                case LogicalAnd, LogicalOr -> {
                    if (outcome == (binExpr.getOp() == Swc4jAstBinaryOp.LogicalAnd)) {
                        // Both operands have the outcome
                        collect(compiler, binExpr.getLeft(), outcome, types);
                        var typeNarrowing = compiler.getMemory().getCompilationContext().getTypeNarrowing();
                        typeNarrowing.enterScope(types);
                        try {
                            collect(compiler, binExpr.getRight(), outcome, types);
                        } finally {
                            typeNarrowing.exitScope();
                        }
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

    private static void collectEquality(
            ByteCodeCompiler compiler,
            ISwc4jAstExpr expr,
            ISwc4jAstExpr otherExpr,
            boolean isEqual,
            Map<List<Object>, TypeNarrowing.NarrowedType> types) throws Swc4jByteCodeCompilerException {
        ISwc4jAstExpr innerExpr = AstUtils.stripParentheses(expr);
        Object value = LiteralUtils.getConstant(otherExpr);
        if (value == null) {
            return;
        }
        if (innerExpr instanceof Swc4jAstUnaryExpr unaryExpr && unaryExpr.getOp() == Swc4jAstUnaryOp.TypeOf
                && value instanceof String name) {
            add(compiler, unaryExpr.getArg(),
                    narrowToTypeOf(compiler, getType(compiler, unaryExpr.getArg()), name, isEqual), types);
        } else if (innerExpr instanceof Swc4jAstMemberExpr memberExpr) {
            // The object is one of the types whose member can have the value
            String memberName = compiler.getTypeResolver().extractMemberExprPropName(memberExpr);
            GenericTypeInfo.ElementType type = memberName == null ? null : getType(compiler, memberExpr.getObj());
            if (type != null && type.isKind(GenericTypeInfo.Kind.UNION)) {
                add(compiler, memberExpr.getObj(), select(compiler, type, unionType -> {
                    GenericTypeInfo.ElementType memberType = compiler.getTypeResolver().getMemberType(unionType, memberName);
                    Set<?> literals = memberType == null || memberType.genericTypeInfo() == null
                            ? null : memberType.genericTypeInfo().getLiterals();
                    return literals == null || (isEqual ? literals.contains(value)
                            : literals.size() > 1 || !literals.contains(value));
                }), types);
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
        Map<List<Object>, TypeNarrowing.NarrowedType> types = new HashMap<>();
        try {
            collect(compiler, testExpr, outcome, types);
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

    private static boolean isTarget(ISwc4jAst target, List<String> path) {
        List<String> targetPath = getPath(target);
        return targetPath != null
                ? targetPath.size() <= path.size() && targetPath.equals(path.subList(0, targetPath.size()))
                : target.getChildNodes().stream().anyMatch(child -> isTarget(child, path));
    }

    private static boolean isTypeOf(ByteCodeCompiler compiler, GenericTypeInfo.ElementType type, String name) {
        String result = TypeConversionUtils.getTypeOfResult(type.type());
        return name.equals(result != null ? result
                : compiler.getFunctionTypeResolver().isFunctionType(type.type()) ? "function" : "object");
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
        if (type.isKind(GenericTypeInfo.Kind.UNION)) {
            return select(compiler, type, unionType -> isTypeOf(compiler, unionType, name) == isEqual);
        }
        if (!isEqual || !ConstantJavaType.LJAVA_LANG_OBJECT.equals(type.type())) {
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
        if (types.isEmpty() || types.size() == unionTypes.size()) {
            return null;
        }
        GenericTypeInfo.ElementType commonType = types.get(0);
        for (GenericTypeInfo.ElementType otherType : types) {
            commonType = compiler.getTypeResolver().getCommonType(commonType, otherType);
        }
        return types.size() == 1
                ? new GenericTypeInfo.ElementType(commonType.getBoxedType(), commonType.genericTypeInfo())
                : new GenericTypeInfo.ElementType(commonType.getBoxedType(), GenericTypeInfo.ofUnion(types, () -> types));
    }
}
