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
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.asm.ClassWriter;
import com.caoccao.swc4j.compiler.asm.CodeBuilder;
import com.caoccao.swc4j.compiler.constants.ConstantJavaMethod;
import com.caoccao.swc4j.compiler.constants.ConstantJavaType;
import com.caoccao.swc4j.compiler.jdk17.Argument;
import com.caoccao.swc4j.compiler.jdk17.GenericTypeInfo;
import com.caoccao.swc4j.compiler.jdk17.MemberResolver;
import com.caoccao.swc4j.compiler.jdk17.ReturnTypeInfo;
import com.caoccao.swc4j.compiler.jdk17.ast.BaseAstProcessor;
import com.caoccao.swc4j.compiler.jdk17.ast.expr.callexpr.*;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.AstUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.CallUtils;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

import java.util.List;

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

    private static ISwc4jAst getCallee(Swc4jAstCallExpr callExpr) {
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
            throw CallUtils.getNotFoundException(compiler, ast, ident.getSym(), args);
        }
        return function;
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
                generateCall(code, classWriter, callExpr, calleeExpr, callExpr.getArgs());
            }
        } else {
            throw new Swc4jByteCodeCompilerException(getSourceCode(), callExpr, "Call expression not yet supported");
        }
    }

    /**
     * Generate the call of a method, a function or a function value.
     *
     * @param code        the code
     * @param classWriter the class writer
     * @param ast         the call
     * @param callee      the callee
     * @param args        the arguments
     * @throws Swc4jByteCodeCompilerException if the callee cannot be called with the arguments
     */
    public void generateCall(
            CodeBuilder code,
            ClassWriter classWriter,
            ISwc4jAst ast,
            ISwc4jAstExpr callee,
            List<Swc4jAstExprOrSpread> args) throws Swc4jByteCodeCompilerException {
        if (callee instanceof Swc4jAstMemberExpr memberExpr) {
            memberProcessor.generate(code, classWriter, ast, memberExpr, args, false);
            return;
        }
        List<Argument> arguments = CallUtils.inferArguments(compiler, args, "function calls");
        MemberResolver.ResolvedMethod function = findFunction(ast, callee, arguments);
        if (function != null) {
            CallUtils.generateCall(compiler, code, classWriter, ast, arguments, function);
            return;
        }
        String functionType = getFunctionType(ast, callee);
        compiler.getExpressionProcessor().generateValue(code, classWriter, callee, functionType);
        functionalInterfaceProcessor.generateCall(code, classWriter, ast, functionType, args);
    }

    private String getFunctionType(ISwc4jAst ast, ISwc4jAstExpr callee) throws Swc4jByteCodeCompilerException {
        String type = compiler.getTypeResolver().inferTypeFromExpr(callee);
        if (functionalInterfaceProcessor.getReturnType(type) == null) {
            throw new Swc4jByteCodeCompilerException(getSourceCode(), ast, callee instanceof Swc4jAstIdent ident
                    ? "Function not found: " + ident.getSym()
                    : "Call expression not yet supported: the type of the callee is " + type);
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
     * Infer the type of a call together with the types of the elements of the result.
     *
     * @param callExpr the call
     * @return the types
     * @throws Swc4jByteCodeCompilerException if the called function cannot be determined
     */
    public GenericTypeInfo.ElementType inferElementType(Swc4jAstCallExpr callExpr)
            throws Swc4jByteCodeCompilerException {
        ISwc4jAst callee = getCallee(callExpr);
        if (!(callee instanceof ISwc4jAstExpr calleeExpr) || callee instanceof Swc4jAstSuperPropExpr
                || isImmediatelyInvoked(calleeExpr)
                || isStaticCall(callee, ConstantJavaType.TYPE_ALIAS_ARRAY)
                || isStaticCall(callee, ConstantJavaType.TYPE_ALIAS_JSON)) {
            return new GenericTypeInfo.ElementType(inferType(callExpr), null);
        }
        if (calleeExpr instanceof Swc4jAstMemberExpr memberExpr) {
            return memberProcessor.inferElementType(callExpr, memberExpr, callExpr.getArgs());
        }
        MemberResolver.ResolvedMethod function = findFunction(
                callExpr, calleeExpr, CallUtils.inferArguments(compiler, callExpr.getArgs(), "function calls"));
        return function == null ? new GenericTypeInfo.ElementType(inferType(callExpr), null)
                : new GenericTypeInfo.ElementType(function.methodInfo().returnType(),
                function.methodInfo().signature().returnTypeInfo());
    }

    /**
     * Infer the type of the result of a call.
     *
     * @param callExpr the call
     * @return the descriptor
     * @throws Swc4jByteCodeCompilerException if the callee cannot be called with the arguments
     */
    public String inferType(Swc4jAstCallExpr callExpr) throws Swc4jByteCodeCompilerException {
        ISwc4jAst callee = getCallee(callExpr);
        if (callee instanceof Swc4jAstSuper || callee instanceof Swc4jAstThisExpr) {
            return ConstantJavaType.ABBR_VOID;
        }
        if (callee instanceof Swc4jAstSuperPropExpr) {
            return superMethodProcessor.inferType(callExpr);
        }
        if (isStaticCall(callee, ConstantJavaType.TYPE_ALIAS_ARRAY)) {
            return isStaticMethod(callee, ConstantJavaMethod.METHOD_IS_ARRAY)
                    ? ConstantJavaType.ABBR_BOOLEAN : ConstantJavaType.LJAVA_UTIL_ARRAYLIST;
        }
        if (isStaticCall(callee, ConstantJavaType.TYPE_ALIAS_JSON)) {
            return isStaticMethod(callee, ConstantJavaMethod.METHOD_STRINGIFY)
                    ? ConstantJavaType.LJAVA_LANG_STRING : ConstantJavaType.LJAVA_LANG_OBJECT;
        }
        if (!(callee instanceof ISwc4jAstExpr calleeExpr)) {
            return ConstantJavaType.LJAVA_LANG_OBJECT;
        }
        return isImmediatelyInvoked(calleeExpr)
                ? iifeProcessor.inferType(callExpr) : inferType(callExpr, calleeExpr, callExpr.getArgs());
    }

    /**
     * Get the return type of a call.
     *
     * @param ast    the call
     * @param callee the callee
     * @param args   the arguments
     * @return the type descriptor
     * @throws Swc4jByteCodeCompilerException if the callee cannot be called with the arguments
     */
    public String inferType(ISwc4jAst ast, ISwc4jAstExpr callee, List<Swc4jAstExprOrSpread> args)
            throws Swc4jByteCodeCompilerException {
        if (callee instanceof Swc4jAstMemberExpr memberExpr) {
            return memberProcessor.inferType(ast, memberExpr, args);
        }
        MemberResolver.ResolvedMethod function =
                findFunction(ast, callee, CallUtils.inferArguments(compiler, args, "function calls"));
        return function != null
                ? function.methodInfo().returnType()
                : functionalInterfaceProcessor.getReturnType(getFunctionType(ast, callee));
    }

    /**
     * Check if the callee is a method of a JavaScript object that no variable and no class hides.
     */
    private boolean isStaticCall(ISwc4jAst callee, String objectName) throws Swc4jByteCodeCompilerException {
        return callee instanceof Swc4jAstMemberExpr memberExpr && memberExpr.getObj() instanceof Swc4jAstIdent ident
                && objectName.equals(ident.getSym())
                && compiler.getTypeResolver().getVariableType(objectName) == null
                && compiler.getTypeResolver().resolveClass(objectName) == null;
    }

    private boolean isStaticMethod(ISwc4jAst callee, String methodName) {
        return callee instanceof Swc4jAstMemberExpr memberExpr
                && methodName.equals(compiler.getTypeResolver().extractMemberExprPropName(memberExpr));
    }
}
