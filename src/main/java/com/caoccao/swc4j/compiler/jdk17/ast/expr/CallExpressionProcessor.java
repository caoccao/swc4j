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

package com.caoccao.swc4j.compiler.jdk17.ast.expr;

import com.caoccao.swc4j.ast.clazz.Swc4jAstSuper;
import com.caoccao.swc4j.ast.expr.Swc4jAstCallExpr;
import com.caoccao.swc4j.ast.expr.Swc4jAstExprOrSpread;
import com.caoccao.swc4j.ast.expr.Swc4jAstIdent;
import com.caoccao.swc4j.ast.expr.Swc4jAstMemberExpr;
import com.caoccao.swc4j.ast.expr.Swc4jAstSuperPropExpr;
import com.caoccao.swc4j.ast.expr.Swc4jAstThisExpr;
import com.caoccao.swc4j.ast.expr.Swc4jAstTsInstantiation;
import com.caoccao.swc4j.ast.expr.Swc4jAstTsNonNullExpr;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAst;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstExpr;
import com.caoccao.swc4j.ast.ts.Swc4jAstTsTypeParamInstantiation;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.asm.ClassWriter;
import com.caoccao.swc4j.compiler.asm.CodeBuilder;
import com.caoccao.swc4j.compiler.constants.ConstantJavaMethod;
import com.caoccao.swc4j.compiler.constants.ConstantJavaType;
import com.caoccao.swc4j.compiler.jdk17.Argument;
import com.caoccao.swc4j.compiler.jdk17.GenericTypeInfo;
import com.caoccao.swc4j.compiler.jdk17.MemberResolver;
import com.caoccao.swc4j.compiler.jdk17.PendingTypeException;
import com.caoccao.swc4j.compiler.jdk17.ReturnTypeInfo;
import com.caoccao.swc4j.compiler.jdk17.ast.BaseAstProcessor;
import com.caoccao.swc4j.compiler.jdk17.ast.expr.callexpr.*;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.AstUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.CallUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.ValueLocation;
import com.caoccao.swc4j.compiler.memory.MethodInfo;
import com.caoccao.swc4j.compiler.utils.TypeConversionUtils;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

import java.util.List;
import java.util.Optional;

/**
 * Main processor for call expressions, delegates to specialized processors.
 */
public final class CallExpressionProcessor extends BaseAstProcessor<Swc4jAstCallExpr> {
    private final CallExpressionForArrayStaticProcessor arrayStaticProcessor;
    private final CallExpressionForFunctionalInterfaceProcessor functionalInterfaceProcessor;
    private final CallExpressionForIIFEProcessor iifeProcessor;
    private final CallExpressionForJsonStaticProcessor jsonStaticProcessor;
    private final CallExpressionForMemberProcessor memberProcessor;
    private final CallExpressionForSuperConstructorProcessor superConstructorProcessor;
    private final CallExpressionForSuperMethodProcessor superMethodProcessor;
    private final CallExpressionForThisConstructorProcessor thisConstructorProcessor;

    /**
     * Constructs a new CallExpressionProcessor.
     *
     * @param compiler the bytecode compiler instance
     */
    public CallExpressionProcessor(ByteCodeCompiler compiler) {
        super(compiler);
        arrayStaticProcessor = new CallExpressionForArrayStaticProcessor(compiler);
        functionalInterfaceProcessor = new CallExpressionForFunctionalInterfaceProcessor(compiler);
        iifeProcessor = new CallExpressionForIIFEProcessor(compiler, functionalInterfaceProcessor);
        jsonStaticProcessor = new CallExpressionForJsonStaticProcessor(compiler);
        memberProcessor = new CallExpressionForMemberProcessor(compiler, functionalInterfaceProcessor);
        superConstructorProcessor = new CallExpressionForSuperConstructorProcessor(compiler);
        superMethodProcessor = new CallExpressionForSuperMethodProcessor(compiler);
        thisConstructorProcessor = new CallExpressionForThisConstructorProcessor(compiler);
    }

    /**
     * Get the function that an expression calls, without the parentheses, the type arguments and the operator {@code !}
     * around it.
     *
     * @param callExpr the call
     * @return the function
     */
    public static ISwc4jAst getCallee(Swc4jAstCallExpr callExpr) {
        ISwc4jAst callee = callExpr.getCallee();
        while (true) {
            if (callee instanceof Swc4jAstTsInstantiation tsInstantiation) {
                callee = tsInstantiation.getExpr();
            } else if (callee instanceof Swc4jAstTsNonNullExpr tsNonNullExpr) {
                callee = tsNonNullExpr.getExpr();
            } else if (callee instanceof ISwc4jAstExpr expr && AstUtils.stripParentheses(expr) != expr
                    && !isImmediatelyInvoked(expr)) {
                callee = AstUtils.stripParentheses(expr);
            } else {
                return callee;
            }
        }
    }

    private static boolean isImmediatelyInvoked(ISwc4jAstExpr callee) {
        return AstUtils.extractArrowExpr(callee) != null || AstUtils.extractFunctionExpr(callee) != null;
    }

    /**
     * Report that the type of a function is not known yet, so the type of its call has to be inferred later.
     */
    private void checkPendingFunction(String name) {
        compiler.getMemberResolver().checkPendingMember(CallUtils.getFunctionOwner(compiler, name), name);
    }

    private MemberResolver.ResolvedMethod findFunction(
            ISwc4jAst ast, ISwc4jAstExpr callee, List<Argument> args)
            throws Swc4jByteCodeCompilerException {
        // A variable hides a function with the same name
        if (!(callee instanceof Swc4jAstIdent ident)
                || compiler.getTypeResolver().getVariableType(ident.getSym()) != null
                || !CallUtils.hasFunction(compiler, ident.getSym())) {
            return null;
        }
        MemberResolver.ResolvedMethod function = CallUtils.findFunction(compiler, ast, ident.getSym(), args);
        if (function == null) {
            checkPendingFunction(ident.getSym());
            throw CallUtils.getNotFoundException(compiler, ast, ident.getSym(), args);
        }
        return function;
    }

    /**
     * Find the type that the result true of a call gives to one of the arguments.
     *
     * @param callExpr the call
     * @return the type guard or null if the result of the function is no type predicate
     * @throws Swc4jByteCodeCompilerException the swc4j byte code compiler exception
     */
    public MethodInfo.TypeGuard findTypeGuard(Swc4jAstCallExpr callExpr) throws Swc4jByteCodeCompilerException {
        ISwc4jAst callee = getCallee(callExpr);
        MemberResolver.ResolvedMethod method = null;
        if (callee instanceof Swc4jAstIdent ident) {
            if (CallUtils.hasFunction(compiler, ident.getSym())) {
                method = findFunction(callExpr, ident,
                        CallUtils.inferArguments(compiler, callExpr.getArgs(), "function calls"));
            }
        } else if (callee instanceof Swc4jAstMemberExpr memberExpr
                && !isStaticCall(callee, ConstantJavaType.TYPE_ALIAS_ARRAY)
                && !isStaticCall(callee, ConstantJavaType.TYPE_ALIAS_JSON)) {
            method = memberProcessor.findMethod(callExpr, memberExpr, callExpr.getArgs());
        }
        return method == null ? null : CallUtils.getFullMethod(compiler, method).methodInfo().signature().typeGuard();
    }

    @Override
    public void generate(
            CodeBuilder code,
            ClassWriter classWriter,
            Swc4jAstCallExpr callExpr,
            ReturnTypeInfo returnTypeInfo) throws Swc4jByteCodeCompilerException {
        ISwc4jAst callee = getCallee(callExpr);
        if (callee instanceof Swc4jAstSuper) {
            superConstructorProcessor.generate(code, classWriter, callExpr, returnTypeInfo);
        } else if (callee instanceof Swc4jAstThisExpr) {
            thisConstructorProcessor.generate(code, classWriter, callExpr, returnTypeInfo);
        } else if (callee instanceof Swc4jAstSuperPropExpr) {
            superMethodProcessor.generate(code, classWriter, callExpr, returnTypeInfo);
        } else if (isStaticCall(callee, ConstantJavaType.TYPE_ALIAS_ARRAY)) {
            arrayStaticProcessor.generate(code, classWriter, callExpr, returnTypeInfo);
        } else if (isStaticCall(callee, ConstantJavaType.TYPE_ALIAS_JSON)) {
            jsonStaticProcessor.generate(code, classWriter, callExpr, returnTypeInfo);
        } else if (callee instanceof ISwc4jAstExpr calleeExpr) {
            if (isImmediatelyInvoked(calleeExpr)) {
                iifeProcessor.generate(code, classWriter, callExpr, returnTypeInfo);
            } else {
                generateCall(code, classWriter, callExpr, calleeExpr, callExpr.getArgs(), callExpr.getTypeArgs(),
                        returnTypeInfo);
            }
        } else {
            throw new Swc4jByteCodeCompilerException(getSourceCode(), callExpr, "Call expression not yet supported");
        }
    }

    /**
     * Generate the call of a method, a function or a value of a function type.
     *
     * @param code        the code builder
     * @param classWriter the class writer
     * @param ast         the call
     * @param callee      the callee
     * @param args        the arguments
     * @param typeArgs    the type arguments
     * @param returnTypeInfo the wanted type or null
     * @throws Swc4jByteCodeCompilerException the swc4j byte code compiler exception
     */
    public void generateCall(
            CodeBuilder code,
            ClassWriter classWriter,
            ISwc4jAst ast,
            ISwc4jAstExpr callee,
            List<Swc4jAstExprOrSpread> args,
            Optional<Swc4jAstTsTypeParamInstantiation> typeArgs,
            ReturnTypeInfo returnTypeInfo) throws Swc4jByteCodeCompilerException {
        if (callee instanceof Swc4jAstMemberExpr memberExpr) {
            memberProcessor.generate(code, classWriter, ast, memberExpr, args, typeArgs, returnTypeInfo, false, null);
            return;
        }
        List<Argument> arguments = CallUtils.inferArguments(compiler, args, "function calls");
        MemberResolver.ResolvedMethod function = findFunction(ast, callee, arguments);
        if (function != null) {
            CallUtils.generateCall(compiler, code, classWriter, ast, arguments, function,
                    CallUtils.getTypeArguments(compiler, null, function, typeArgs, arguments));
            return;
        }
        GenericTypeInfo.ElementType functionType =
                functionalInterfaceProcessor.resolveTypeArguments(getFunctionType(ast, callee), typeArgs, args);
        compiler.getExpressionProcessor().generateValue(code, classWriter, callee, functionType.type());
        functionalInterfaceProcessor.generateCall(code, classWriter, ast, functionType, args);
    }

    private GenericTypeInfo.ElementType getFunctionType(ISwc4jAst ast, ISwc4jAstExpr callee)
            throws Swc4jByteCodeCompilerException {
        GenericTypeInfo.ElementType type = compiler.getTypeResolver().inferElementType(callee);
        if (functionalInterfaceProcessor.getReturnType(type.type()) == null) {
            throw new Swc4jByteCodeCompilerException(getSourceCode(), ast, callee instanceof Swc4jAstIdent ident
                    ? "Function not found: " + ident.getSym() + ". A value of the type "
                    + (type.type() == null ? "null" : TypeConversionUtils.descriptorToTypeName(type.type()))
                    + " can only be called after a cast to a function type"
                    : "Call expression not yet supported: the type of the callee is "
                    + TypeConversionUtils.descriptorToTypeName(type.type()));
        }
        return type;
    }

    /**
     * Get the processor for the functions that are values.
     *
     * @return the processor
     */
    public CallExpressionForFunctionalInterfaceProcessor getFunctionalInterfaceProcessor() {
        return functionalInterfaceProcessor;
    }

    /**
     * Get the processor for the calls of members.
     *
     * @return the processor
     */
    public CallExpressionForMemberProcessor getMemberProcessor() {
        return memberProcessor;
    }

    /**
     * Infer the type of a call.
     *
     * @param callExpr the call
     * @return the type
     * @throws Swc4jByteCodeCompilerException the swc4j byte code compiler exception
     */
    public GenericTypeInfo.ElementType inferElementType(Swc4jAstCallExpr callExpr)
            throws Swc4jByteCodeCompilerException {
        ISwc4jAst callee = getCallee(callExpr);
        if (callee instanceof Swc4jAstSuper || callee instanceof Swc4jAstThisExpr) {
            return new GenericTypeInfo.ElementType(ConstantJavaType.ABBR_VOID, null);
        }
        if (callee instanceof Swc4jAstSuperPropExpr) {
            return superMethodProcessor.inferElementType(callExpr);
        }
        if (isStaticCall(callee, ConstantJavaType.TYPE_ALIAS_ARRAY)) {
            return isStaticMethod(callee, ConstantJavaMethod.METHOD_IS_ARRAY)
                    ? new GenericTypeInfo.ElementType(ConstantJavaType.ABBR_BOOLEAN, null)
                    : new GenericTypeInfo.ElementType(ConstantJavaType.LJAVA_UTIL_ARRAYLIST,
                    arrayStaticProcessor.inferTypeInfo(callExpr));
        }
        if (isStaticCall(callee, ConstantJavaType.TYPE_ALIAS_JSON)) {
            return isStaticMethod(callee, ConstantJavaMethod.METHOD_STRINGIFY)
                    ? new GenericTypeInfo.ElementType(ConstantJavaType.LJAVA_LANG_STRING, null)
                    : GenericTypeInfo.ElementType.OBJECT;
        }
        if (!(callee instanceof ISwc4jAstExpr calleeExpr)) {
            return GenericTypeInfo.ElementType.OBJECT;
        }
        return isImmediatelyInvoked(calleeExpr) ? iifeProcessor.inferElementType(callExpr)
                : inferElementType(callExpr, calleeExpr, callExpr.getArgs(), callExpr.getTypeArgs());
    }

    /**
     * Infer the type of the call of a method, a function or a value of a function type.
     *
     * @param ast      the call
     * @param callee   the callee
     * @param args     the arguments
     * @param typeArgs the type arguments
     * @return the type
     * @throws Swc4jByteCodeCompilerException the swc4j byte code compiler exception
     */
    public GenericTypeInfo.ElementType inferElementType(
            ISwc4jAst ast,
            ISwc4jAstExpr callee,
            List<Swc4jAstExprOrSpread> args,
            Optional<Swc4jAstTsTypeParamInstantiation> typeArgs) throws Swc4jByteCodeCompilerException {
        if (callee instanceof Swc4jAstMemberExpr memberExpr) {
            return memberProcessor.inferElementType(ast, memberExpr, args, typeArgs);
        }
        List<Argument> arguments = CallUtils.inferArguments(compiler, args, "function calls");
        MemberResolver.ResolvedMethod function = findFunction(ast, callee, arguments);
        return function != null ? CallUtils.getReturnType(function,
                CallUtils.getTypeArguments(compiler, null, function, typeArgs, arguments))
                : functionalInterfaceProcessor.getReturnElementType(
                functionalInterfaceProcessor.resolveTypeArguments(getFunctionType(ast, callee), typeArgs, args));
    }

    /**
     * Is a call {@code Array.isArray(x)}.
     *
     * @param callExpr the call
     * @return true : yes, false : no
     * @throws Swc4jByteCodeCompilerException the swc4j byte code compiler exception
     */
    public boolean isArrayCheck(Swc4jAstCallExpr callExpr) throws Swc4jByteCodeCompilerException {
        ISwc4jAst callee = getCallee(callExpr);
        return isStaticMethod(callee, "isArray") && isStaticCall(callee, ConstantJavaType.TYPE_ALIAS_ARRAY);
    }

    /**
     * Is an expression the call of a function such as {@code (x: any): asserts x is A}.
     *
     * @param expr the expression
     * @return true : yes, false : no
     */
    public boolean isAssertion(ISwc4jAstExpr expr) {
        String name = expr instanceof Swc4jAstCallExpr callExpr && getCallee(callExpr) instanceof Swc4jAstIdent ident
                ? ident.getSym() : null;
        return name != null && CallUtils.hasFunction(compiler, name)
                && compiler.getMemberResolver().getMethods(CallUtils.getFunctionOwner(compiler, name), name).stream()
                .map(method -> method.methodInfo().signature().typeGuard())
                .anyMatch(typeGuard -> typeGuard != null && typeGuard.isAsserted());
    }

    /**
     * Is an expression the call of a function that never returns. The arguments are not checked, because the variables in
     * them do not have to be visible any more.
     *
     * @param expr the expression
     * @return true : yes, false : no
     */
    public boolean isReturningNever(ISwc4jAstExpr expr) {
        if (!(AstUtils.stripParentheses(expr) instanceof Swc4jAstCallExpr callExpr)
                || !(getCallee(callExpr) instanceof ISwc4jAstExpr callee)) {
            return false;
        }
        try {
            String name = null;
            String owner = null;
            if (callee instanceof Swc4jAstIdent ident
                    && compiler.getTypeResolver().getVariableType(ident.getSym()) == null) {
                name = ident.getSym();
                owner = CallUtils.getFunctionOwner(compiler, name);
            } else if (callee instanceof Swc4jAstMemberExpr memberExpr) {
                name = compiler.getTypeResolver().extractMemberExprPropName(memberExpr);
                owner = ValueLocation.getClassReference(compiler, memberExpr.getObj());
                String type = owner != null || name == null
                        ? null : compiler.getTypeResolver().inferTypeFromExpr(memberExpr.getObj());
                owner = TypeConversionUtils.isObjectDescriptor(type)
                        ? TypeConversionUtils.descriptorToInternalName(type) : owner;
            }
            List<MemberResolver.ResolvedMethod> methods = name == null || owner == null
                    ? List.of() : compiler.getMemberResolver().getMethods(owner, name);
            if (methods.isEmpty() && ValueLocation.of(compiler, callee) == null) {
                return false;
            }
            return methods.isEmpty() ? functionalInterfaceProcessor.getReturnElementType(
                    getFunctionType(callExpr, callee)).isKind(GenericTypeInfo.Kind.NEVER)
                    : methods.stream().allMatch(method ->
                    method.methodInfo().getReturnElementType().isKind(GenericTypeInfo.Kind.NEVER));
        } catch (Swc4jByteCodeCompilerException | PendingTypeException e) {
            // The statement itself reports the error
            return false;
        }
    }

    /**
     * Check if the callee is a method of a JavaScript object that no variable, class or namespace hides.
     */
    private boolean isStaticCall(ISwc4jAst callee, String objectName) throws Swc4jByteCodeCompilerException {
        return callee instanceof Swc4jAstMemberExpr memberExpr && memberExpr.getObj() instanceof Swc4jAstIdent ident
                && objectName.equals(ident.getSym())
                && compiler.getTypeResolver().getVariableType(objectName) == null
                && ValueLocation.getClassReference(compiler, ident) == null;
    }

    private boolean isStaticMethod(ISwc4jAst callee, String methodName) {
        return callee instanceof Swc4jAstMemberExpr memberExpr
                && methodName.equals(compiler.getTypeResolver().extractMemberExprPropName(memberExpr));
    }
}
